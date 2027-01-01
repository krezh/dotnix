package manager

import (
	"context"
	"errors"
	"fmt"
	"math"
	"os"
	"path/filepath"
	"sort"
	"strings"
	"time"

	"kopia-manager/internal/ui"

	"github.com/kopia/kopia/fs"
	"github.com/kopia/kopia/fs/localfs"
	"github.com/kopia/kopia/repo"
	"github.com/kopia/kopia/snapshot"
	"github.com/kopia/kopia/snapshot/policy"
	"github.com/kopia/kopia/snapshot/restore"
	"github.com/kopia/kopia/snapshot/snapshotfs"
	"github.com/kopia/kopia/snapshot/upload"
)

const (
	automatedPrefix = "Automated backup: "
	manualPrefix    = "Manual backup: "
)

// SnapshotManager handles snapshot-related operations
type SnapshotManager struct {
	km *KopiaManager
}

// SnapshotFilter narrows a snapshot selection. Zero values match everything.
// Before is exclusive, After is inclusive.
type SnapshotFilter struct {
	Group    string
	Hostname string
	Username string
	Before   time.Time
	After    time.Time
}

type restoreItem struct {
	snapshot *snapshot.Manifest
	target   string
}

// NewSnapshotManager creates a new SnapshotManager
func NewSnapshotManager(km *KopiaManager) *SnapshotManager {
	return &SnapshotManager{km: km}
}

func (f SnapshotFilter) matches(m *snapshot.Manifest) bool {
	t := m.StartTime.ToTime()

	return (f.Group == "" || ExtractBackupName(manifestToSummary(m)) == f.Group) &&
		(f.Hostname == "" || m.Source.Host == f.Hostname) &&
		(f.Username == "" || m.Source.UserName == f.Username) &&
		(f.Before.IsZero() || t.Before(f.Before)) &&
		(f.After.IsZero() || !t.Before(f.After))
}

func (f SnapshotFilter) String() string {
	var parts []string
	if f.Group != "" {
		parts = append(parts, "group="+f.Group)
	}
	if f.Hostname != "" {
		parts = append(parts, "host="+f.Hostname)
	}
	if f.Username != "" {
		parts = append(parts, "user="+f.Username)
	}
	if !f.Before.IsZero() {
		parts = append(parts, "before="+f.Before.Format(time.RFC3339))
	}
	if !f.After.IsZero() {
		parts = append(parts, "after="+f.After.Format(time.RFC3339))
	}
	return strings.Join(parts, ", ")
}

// scopeToClient limits a filter without a host to this host, and to this user if it has no user either
func (f SnapshotFilter) scopeToClient(client repo.ClientOptions) SnapshotFilter {
	if f.Hostname != "" {
		return f
	}
	f.Hostname = client.Hostname
	if f.Username == "" {
		f.Username = client.Username
	}
	return f
}

func findSnapshots(ctx context.Context, r repo.Repository, filter SnapshotFilter) ([]*snapshot.Manifest, error) {
	ids, err := snapshot.ListSnapshotManifests(ctx, r, nil, nil)
	if err != nil {
		return nil, fmt.Errorf("failed to list snapshots: %w", err)
	}
	snapshots, err := snapshot.LoadSnapshots(ctx, r, ids)
	if err != nil {
		return nil, fmt.Errorf("failed to load snapshots: %w", err)
	}

	var found []*snapshot.Manifest
	for _, snap := range snapshots {
		if filter.matches(snap) {
			found = append(found, snap)
		}
	}
	return found, nil
}

// findSnapshot returns the only snapshot whose ID starts with partialID
func findSnapshot(ctx context.Context, r repo.Repository, partialID string) (*snapshot.Manifest, error) {
	snapshots, err := findSnapshots(ctx, r, SnapshotFilter{})
	if err != nil {
		return nil, err
	}

	var match *snapshot.Manifest
	for _, snap := range snapshots {
		if !strings.HasPrefix(string(snap.ID), partialID) {
			continue
		}
		if match != nil {
			return nil, fmt.Errorf("multiple snapshots match ID %s", partialID)
		}
		match = snap
	}
	if match == nil {
		return nil, fmt.Errorf("no snapshots found matching ID: %s", partialID)
	}
	return match, nil
}

// latestComplete returns the latest snapshot per key, skipping interrupted backups
func latestComplete[K comparable](snapshots []*snapshot.Manifest, key func(*snapshot.Manifest) K) map[K]*snapshot.Manifest {
	latest := make(map[K]*snapshot.Manifest)
	for _, snap := range snapshots {
		if snap.IncompleteReason != "" {
			continue
		}
		k := key(snap)
		if current, ok := latest[k]; !ok || snap.StartTime.After(current.StartTime) {
			latest[k] = snap
		}
	}
	return latest
}

// ListSnapshots returns snapshots, optionally filtered by hostname and username
func (sm *SnapshotManager) ListSnapshots(hostname, username string) ([]SnapshotSummary, error) {
	ctx := context.Background()
	r, err := sm.km.openRepository(ctx)
	if err != nil {
		return nil, err
	}
	defer r.Close(ctx)

	found, err := findSnapshots(ctx, r, SnapshotFilter{Hostname: hostname, Username: username})
	if err != nil {
		return nil, err
	}

	summaries := make([]SnapshotSummary, 0, len(found))
	for _, snap := range found {
		summaries = append(summaries, manifestToSummary(snap))
	}

	return summaries, nil
}

// GetSnapshotInfo returns detailed information about a specific snapshot
func (sm *SnapshotManager) GetSnapshotInfo(snapshotID string) (string, error) {
	ctx := context.Background()
	r, err := sm.km.openRepository(ctx)
	if err != nil {
		return "", err
	}
	defer r.Close(ctx)

	snap, err := findSnapshot(ctx, r, snapshotID)
	if err != nil {
		return "", err
	}

	var result strings.Builder
	fmt.Fprintf(&result, "Snapshot ID:         %s\n", snap.ID)
	fmt.Fprintf(&result, "Description:         %s\n", snap.Description)
	fmt.Fprintf(&result, "Source:              %s\n", snap.Source)
	fmt.Fprintf(&result, "Start Time:          %s\n", snap.StartTime.ToTime().Format(time.RFC3339))
	fmt.Fprintf(&result, "End Time:            %s\n", snap.EndTime.ToTime().Format(time.RFC3339))
	fmt.Fprintf(&result, "Total Size:          %s\n", ui.FormatSize(snap.Stats.TotalFileSize))
	fmt.Fprintf(&result, "File Count:          %d\n", summarize(snap).TotalFileCount)
	fmt.Fprintf(&result, "Directory Count:     %d\n", snap.Stats.TotalDirectoryCount)
	fmt.Fprintf(&result, "Cached Files:        %d\n", snap.Stats.CachedFiles)
	fmt.Fprintf(&result, "Non-Cached Files:    %d\n", snap.Stats.NonCachedFiles)
	fmt.Fprintf(&result, "Error Count:         %d\n", snap.Stats.ErrorCount)

	if snap.IncompleteReason != "" {
		fmt.Fprintf(&result, "Incomplete Reason:   %s\n", snap.IncompleteReason)
	}

	if len(snap.Tags) > 0 {
		result.WriteString("Tags:\n")
		for key, value := range snap.Tags {
			fmt.Fprintf(&result, "  %s: %s\n", key, value)
		}
	}

	return result.String(), nil
}

// CreateBackup creates a backup of the specified paths, listed under the given backup name
func (sm *SnapshotManager) CreateBackup(paths []string, name string) error {
	ctx := context.Background()
	r, err := sm.km.openRepository(ctx)
	if err != nil {
		return err
	}
	defer r.Close(ctx)

	return repo.WriteSession(ctx, r, repo.WriteSessionOptions{
		Purpose:        "snapshot",
		FlushOnFailure: true,
	}, func(ctx context.Context, w repo.RepositoryWriter) error {
		var failures []error

		for i, path := range paths {
			spin := ui.NewSpinner(fmt.Sprintf("Uploading backup [%d/%d]: %s", i+1, len(paths), ui.ShortenPath(path)))
			spin.Start()

			manifest, err := backupPath(ctx, w, path, manualPrefix+name)
			if err != nil {
				spin.Fail(fmt.Sprintf("Backup of %s failed: %v", ui.ShortenPath(path), err))
				failures = append(failures, fmt.Errorf("%s: %w", path, err))
				continue
			}

			spin.Success(fmt.Sprintf("Snapshot created: %s", manifest.ID))
			if ignored := summarize(manifest).IgnoredErrorCount; ignored > 0 {
				ui.Warningf("Ignored %d error(s) while backing up %s", ignored, path)
			}
		}

		return errors.Join(failures...)
	})
}

// openSource resolves a local path to its source, policies and filesystem entry
func openSource(ctx context.Context, r repo.Repository, path string) (snapshot.SourceInfo, *policy.Tree, fs.Entry, error) {
	client := r.ClientOptions()

	source, err := snapshot.ParseSourceInfo(path, client.Hostname, client.Username)
	if err != nil {
		return source, nil, nil, fmt.Errorf("failed to parse source info: %w", err)
	}

	policyTree, err := policy.TreeForSource(ctx, r, source)
	if err != nil {
		return source, nil, nil, fmt.Errorf("failed to get policy: %w", err)
	}

	entry, err := localfs.NewEntry(source.Path)
	if err != nil {
		return source, nil, nil, fmt.Errorf("failed to access path: %w", err)
	}

	return source, policyTree, entry, nil
}

func backupPath(ctx context.Context, w repo.RepositoryWriter, path, description string) (*snapshot.Manifest, error) {
	source, policyTree, entry, err := openSource(ctx, w, path)
	if err != nil {
		return nil, err
	}

	previous, err := snapshot.FindPreviousManifests(ctx, w, source, nil)
	if err != nil {
		return nil, fmt.Errorf("failed to find previous snapshots: %w", err)
	}

	u := upload.NewUploader(w)
	u.Progress = &upload.CountingUploadProgress{}

	manifest, err := u.Upload(ctx, entry, policyTree, source, previous...)
	if err != nil {
		return nil, fmt.Errorf("failed to upload: %w", err)
	}

	manifest.Description = description

	if _, err := snapshot.SaveSnapshot(ctx, w, manifest); err != nil {
		return nil, fmt.Errorf("failed to save snapshot: %w", err)
	}

	if manifest.IncompleteReason != "" {
		return nil, fmt.Errorf("snapshot %s is incomplete: %s", manifest.ID, manifest.IncompleteReason)
	}
	if fatal := summarize(manifest).FatalErrorCount; fatal > 0 {
		return nil, fmt.Errorf("snapshot %s was saved with %d unreadable item(s)", manifest.ID, fatal)
	}

	if _, err := policy.ApplyRetentionPolicy(ctx, w, source, true); err != nil {
		return nil, fmt.Errorf("snapshot %s was saved, but applying retention failed: %w", manifest.ID, err)
	}

	return manifest, nil
}

// restoreTo restores a snapshot, creating the parent of targetDir. progress receives the bytes restored so far.
func restoreTo(ctx context.Context, r repo.Repository, snap *snapshot.Manifest, targetDir string, progress func(restored int64)) (restore.Stats, error) {
	if err := os.MkdirAll(filepath.Dir(targetDir), 0755); err != nil {
		return restore.Stats{}, fmt.Errorf("failed to create target directory: %w", err)
	}

	output := &restore.FilesystemOutput{
		TargetPath:             targetDir,
		OverwriteDirectories:   true,
		OverwriteFiles:         true,
		OverwriteSymlinks:      true,
		SkipOwners:             true,
		IgnorePermissionErrors: true,
	}

	if err := output.Init(ctx); err != nil {
		return restore.Stats{}, fmt.Errorf("failed to initialize output: %w", err)
	}

	rootEntry, err := snapshotfs.SnapshotRoot(r, snap)
	if err != nil {
		return restore.Stats{}, fmt.Errorf("failed to create snapshot root entry: %w", err)
	}
	defer rootEntry.Close()

	stats, err := restore.Entry(ctx, r, output, rootEntry, restore.Options{
		Parallel:               4,
		RestoreDirEntryAtDepth: math.MaxInt32, // Unlimited depth for full restore
		ProgressCallback: func(_ context.Context, s restore.Stats) {
			progress(s.RestoredTotalFileSize)
		},
	})
	if err != nil {
		return stats, fmt.Errorf("failed to restore snapshot %s: %w", snap.ID, err)
	}

	return stats, nil
}

// RestoreSnapshot restores a snapshot to the target directory
func (sm *SnapshotManager) RestoreSnapshot(snapshotID, targetDir string) error {
	ctx := context.Background()
	r, err := sm.km.openRepository(ctx)
	if err != nil {
		return err
	}
	defer r.Close(ctx)

	snap, err := findSnapshot(ctx, r, snapshotID)
	if err != nil {
		return err
	}

	if err := os.MkdirAll(targetDir, 0755); err != nil {
		return fmt.Errorf("failed to create target directory: %w", err)
	}

	progressBar := ui.NewSimpleProgressBar(fmt.Sprintf("Restoring snapshot %s", snapshotID), snap.Stats.TotalFileSize)
	defer progressBar.Close()

	stats, err := restoreTo(ctx, r, snap, targetDir, progressBar.Update)
	if err != nil {
		return err
	}

	progressBar.Finish()

	ui.Summaryf("Restore completed: %d files, %d directories, %s",
		stats.RestoredFileCount, stats.RestoredDirCount, ui.FormatSize(stats.RestoredTotalFileSize))
	return nil
}

func deleteManifests(ctx context.Context, w repo.RepositoryWriter, snapshots []*snapshot.Manifest) error {
	failed := 0
	for _, snap := range snapshots {
		if err := w.DeleteManifest(ctx, snap.ID); err != nil {
			ui.Errorf("Failed to delete snapshot %s: %v", snap.ID, err)
			failed++
		} else {
			ui.Successf("Deleted snapshot %s", snap.ID)
		}
	}
	if failed > 0 {
		return fmt.Errorf("failed to delete %d of %d snapshots", failed, len(snapshots))
	}
	return nil
}

func confirm(question string) bool {
	ui.Print(ui.Promptf("%s Type 'yes' to confirm: ", question))
	var input string
	fmt.Scanln(&input)
	if input != "yes" {
		ui.Info("Aborted.")
		return false
	}
	return true
}

// DeleteSnapshot deletes a specific snapshot
func (sm *SnapshotManager) DeleteSnapshot(snapshotID string) error {
	ctx := context.Background()
	r, err := sm.km.openRepository(ctx)
	if err != nil {
		return err
	}
	defer r.Close(ctx)

	snap, err := findSnapshot(ctx, r, snapshotID)
	if err != nil {
		return err
	}

	return repo.WriteSession(ctx, r, repo.WriteSessionOptions{
		Purpose: "delete-snapshot",
	}, func(ctx context.Context, w repo.RepositoryWriter) error {
		return deleteManifests(ctx, w, []*snapshot.Manifest{snap})
	})
}

// DeleteSnapshots deletes all snapshots matching the filter after confirmation.
// Without allHosts, a filter without a host is limited to this host and user.
func (sm *SnapshotManager) DeleteSnapshots(filter SnapshotFilter, allHosts bool) error {
	ctx := context.Background()
	r, err := sm.km.openRepository(ctx)
	if err != nil {
		return err
	}
	defer r.Close(ctx)

	if !allHosts {
		filter = filter.scopeToClient(r.ClientOptions())
	}

	what := "ALL snapshots"
	if desc := filter.String(); desc != "" {
		what = "snapshots matching: " + desc
	}

	snapshots, err := findSnapshots(ctx, r, filter)
	if err != nil {
		return err
	}
	if len(snapshots) == 0 {
		ui.Infof("Nothing to delete for %s", what)
		return nil
	}

	ui.Warningf("The following %d snapshot(s) will be deleted:", len(snapshots))
	for _, snap := range snapshots {
		ui.Itemf("- %s (%s @ %s)", snap.ID, snap.Source, snap.StartTime.ToTime().Local().Format(time.RFC3339))
	}
	if !confirm(fmt.Sprintf("Are you sure you want to delete %s?", what)) {
		return nil
	}

	return repo.WriteSession(ctx, r, repo.WriteSessionOptions{
		Purpose:        "delete-snapshots",
		FlushOnFailure: true,
	}, func(ctx context.Context, w repo.RepositoryWriter) error {
		err := deleteManifests(ctx, w, snapshots)
		if filter.Group == "" {
			return err
		}
		return errors.Join(err, removeUnusedPolicies(ctx, w, snapshots))
	})
}

// removeUnusedPolicies removes the policies of the deleted snapshots' sources that have no snapshots left
func removeUnusedPolicies(ctx context.Context, w repo.RepositoryWriter, deleted []*snapshot.Manifest) error {
	var failures []error
	affectedSources := make(map[snapshot.SourceInfo]struct{})
	for _, snap := range deleted {
		affectedSources[snap.Source] = struct{}{}
	}

	for source := range affectedSources {
		remaining, err := snapshot.ListSnapshots(ctx, w, source)
		if err != nil {
			failures = append(failures, fmt.Errorf("failed to check remaining snapshots for %s: %w", source, err))
			continue
		}
		if len(remaining) > 0 {
			continue
		}

		_, err = policy.GetDefinedPolicy(ctx, w, source)
		if errors.Is(err, policy.ErrPolicyNotFound) {
			ui.Infof("Source %s is now empty (no policy to remove).", source)
			continue
		}
		if err != nil {
			failures = append(failures, fmt.Errorf("failed to check policy for %s: %w", source, err))
			continue
		}

		if err := policy.RemovePolicy(ctx, w, source); err != nil {
			failures = append(failures, fmt.Errorf("failed to remove policy for %s: %w", source, err))
			continue
		}
		ui.Successf("Removed policy for empty source %s", source)
	}

	return errors.Join(failures...)
}

// ExtractBackupName extracts the backup name from a snapshot's description or source path
func ExtractBackupName(snap SnapshotSummary) string {
	if name, ok := strings.CutPrefix(snap.Description, automatedPrefix); ok {
		return name
	}
	if name, ok := strings.CutPrefix(snap.Description, manualPrefix); ok {
		return name
	}
	if snap.Description != "" {
		return snap.Description
	}
	return snap.Source
}

// LastAutomatedBackups returns the time of the latest complete scheduled backup of this user and host, by backup name
func (sm *SnapshotManager) LastAutomatedBackups() (map[string]time.Time, error) {
	ctx := context.Background()
	r, err := sm.km.openRepository(ctx)
	if err != nil {
		return nil, err
	}
	defer r.Close(ctx)

	snapshots, err := findSnapshots(ctx, r, SnapshotFilter{}.scopeToClient(r.ClientOptions()))
	if err != nil {
		return nil, err
	}

	last := make(map[string]time.Time)
	for _, snap := range snapshots {
		name, ok := strings.CutPrefix(snap.Description, automatedPrefix)
		if !ok || snap.IncompleteReason != "" {
			continue
		}
		if start := snap.StartTime.ToTime(); start.After(last[name]) {
			last[name] = start
		}
	}
	return last, nil
}

// planGroupRestore picks the latest complete snapshot of each source and a distinct target directory for it
func planGroupRestore(snapshots []*snapshot.Manifest, targetDir string) []restoreItem {
	latest := latestComplete(snapshots, func(m *snapshot.Manifest) snapshot.SourceInfo { return m.Source })

	baseName := func(source snapshot.SourceInfo) string {
		base := filepath.Base(source.Path)
		if base == "." || base == "/" {
			return "root"
		}
		return base
	}

	baseCount := make(map[string]int)
	for source := range latest {
		baseCount[baseName(source)]++
	}

	items := make([]restoreItem, 0, len(latest))
	for source, snap := range latest {
		target := filepath.Join(targetDir, baseName(source))
		if baseCount[baseName(source)] > 1 {
			target = filepath.Join(targetDir, source.UserName+"@"+source.Host, source.Path)
		}
		items = append(items, restoreItem{snap, target})
	}
	sort.Slice(items, func(i, j int) bool { return items[i].target < items[j].target })

	return items
}

// RestoreBackupGroup restores the latest snapshot of each source in a backup group to the target directory
func (sm *SnapshotManager) RestoreBackupGroup(targetDir string, filter SnapshotFilter) error {
	ctx := context.Background()
	r, err := sm.km.openRepository(ctx)
	if err != nil {
		return err
	}
	defer r.Close(ctx)

	snapshots, err := findSnapshots(ctx, r, filter)
	if err != nil {
		return err
	}

	items := planGroupRestore(snapshots, targetDir)
	if len(items) == 0 {
		return fmt.Errorf("no complete snapshots found matching: %s", filter)
	}

	totalSize := int64(0)
	for _, item := range items {
		totalSize += item.snapshot.Stats.TotalFileSize
	}

	progressBar := ui.NewSimpleProgressBar(fmt.Sprintf("Restoring backup group '%s'", filter.Group), totalSize)
	defer progressBar.Close()
	restoredSize := int64(0)

	for _, item := range items {
		_, err := restoreTo(ctx, r, item.snapshot, item.target, func(restored int64) {
			progressBar.Update(restoredSize + restored)
		})
		if err != nil {
			return err
		}

		restoredSize += item.snapshot.Stats.TotalFileSize
		progressBar.Update(restoredSize)
	}

	progressBar.Finish()

	for _, item := range items {
		ui.Itemf("- %s -> %s", item.snapshot.Source, item.target)
	}
	ui.Successf("Successfully restored backup group '%s' to %s", filter.Group, targetDir)
	return nil
}
