package manager

import (
	"cmp"
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"slices"

	"kopia-manager/internal/ui"

	"github.com/kopia/kopia/snapshot"
)

// configuredBackup is a backup declared in the home-manager module
type configuredBackup struct {
	Name  string   `json:"name"`
	Paths []string `json:"paths"`
}

type restoreAllPlan struct {
	restore  []restoreItem
	occupied []restoreItem
	missing  []string
}

func backupsFilePath() string {
	homeDir, _ := os.UserHomeDir()
	return cmp.Or(os.Getenv("KM_BACKUPS_FILE"), filepath.Join(homeDir, ".config", "kopia", "backups.json"))
}

func loadConfiguredPaths(file string) ([]string, error) {
	data, err := os.ReadFile(file)
	if err != nil {
		return nil, fmt.Errorf("failed to read configured backups: %w", err)
	}

	var backups []configuredBackup
	if err := json.Unmarshal(data, &backups); err != nil {
		return nil, fmt.Errorf("failed to parse %s: %w", file, err)
	}

	var paths []string
	for _, backup := range backups {
		for _, path := range backup.Paths {
			if !filepath.IsAbs(path) {
				return nil, fmt.Errorf("backup '%s' has a relative path: %s", backup.Name, path)
			}
			paths = append(paths, filepath.Clean(path))
		}
	}
	slices.Sort(paths)
	paths = slices.Compact(paths)

	if len(paths) == 0 {
		return nil, fmt.Errorf("no backups are configured in %s", file)
	}
	return paths, nil
}

// isOccupied reports whether restoring to path could overwrite something
func isOccupied(path string) (bool, error) {
	info, err := os.Stat(path)
	if errors.Is(err, os.ErrNotExist) {
		return false, nil
	}
	if err != nil {
		return false, err
	}
	if !info.IsDir() {
		return true, nil
	}
	entries, err := os.ReadDir(path)
	return len(entries) > 0, err
}

// planRestoreAll picks the latest complete snapshot of each path
func planRestoreAll(paths []string, snapshots []*snapshot.Manifest, force bool) (restoreAllPlan, error) {
	latest := latestComplete(snapshots, func(m *snapshot.Manifest) string { return m.Source.Path })

	var plan restoreAllPlan
	for _, path := range paths {
		snap, ok := latest[path]
		if !ok {
			plan.missing = append(plan.missing, path)
			continue
		}

		occupied, err := isOccupied(path)
		if err != nil {
			return plan, fmt.Errorf("failed to check %s: %w", path, err)
		}
		if occupied && !force {
			plan.occupied = append(plan.occupied, restoreItem{snap, path})
			continue
		}
		plan.restore = append(plan.restore, restoreItem{snap, path})
	}
	return plan, nil
}

func (p restoreAllPlan) print() {
	var rows [][]string
	add := func(items []restoreItem, action string) {
		for _, item := range items {
			rows = append(rows, []string{
				ui.ShortenPath(item.target),
				item.snapshot.StartTime.ToTime().Local().Format("2006-01-02 15:04:05"),
				ui.FormatSize(item.snapshot.Stats.TotalFileSize),
				fmt.Sprintf("%d", summarize(item.snapshot).TotalFileCount),
				action,
			})
		}
	}
	add(p.restore, "Restore")
	add(p.occupied, "Skip (not empty)")
	for _, path := range p.missing {
		rows = append(rows, []string{ui.ShortenPath(path), "-", "-", "-", "No snapshot found"})
	}

	ui.Println(ui.RenderTable("Restore Plan", []string{"Path", "Snapshot", "Size", "Files", "Action"}, rows))
}

// RestoreAll restores the latest snapshot of every configured backup to its original location.
// An empty hostname or username in the filter means the current ones.
func (sm *SnapshotManager) RestoreAll(filter SnapshotFilter, force bool) error {
	paths, err := loadConfiguredPaths(backupsFilePath())
	if err != nil {
		return err
	}

	ctx := context.Background()
	r, err := sm.km.openRepository(ctx)
	if err != nil {
		return err
	}
	defer r.Close(ctx)

	filter.Hostname = cmp.Or(filter.Hostname, r.ClientOptions().Hostname)
	filter.Username = cmp.Or(filter.Username, r.ClientOptions().Username)

	snapshots, err := findSnapshots(ctx, r, filter)
	if err != nil {
		return err
	}

	plan, err := planRestoreAll(paths, snapshots, force)
	if err != nil {
		return err
	}

	ui.Infof("Snapshots matching: %s", filter)
	plan.print()

	if len(plan.occupied) > 0 {
		ui.Help("Use --force to restore into folders that already contain files.")
	}
	if len(plan.missing) == len(paths) {
		return fmt.Errorf("no snapshots found for any configured backup (%s)", filter)
	}
	if len(plan.restore) == 0 {
		ui.Info("Nothing to restore.")
		return nil
	}

	question := fmt.Sprintf("Restore %d path(s)?", len(plan.restore))
	if force {
		question = fmt.Sprintf("Restore %d path(s), overwriting existing files with the same name?", len(plan.restore))
	}
	if !confirm(question) {
		return nil
	}

	var failures []error
	for _, item := range plan.restore {
		progressBar := ui.NewSimpleProgressBar("Restoring "+ui.ShortenPath(item.target), item.snapshot.Stats.TotalFileSize)
		if _, err := restoreTo(ctx, r, item.snapshot, item.target, progressBar.Update); err != nil {
			progressBar.Close()
			ui.Errorf("Failed to restore %s: %v", item.target, err)
			failures = append(failures, fmt.Errorf("%s: %w", item.target, err))
			continue
		}
		progressBar.Finish()
	}

	ui.Summaryf("Restored %d of %d configured path(s)", len(plan.restore)-len(failures), len(paths))
	return errors.Join(failures...)
}
