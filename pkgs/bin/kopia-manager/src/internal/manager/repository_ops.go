package manager

import (
	"context"
	"fmt"

	"kopia-manager/internal/ui"

	"github.com/kopia/kopia/repo"
	"github.com/kopia/kopia/repo/blob"
	"github.com/kopia/kopia/repo/maintenance"
	"github.com/kopia/kopia/repo/object"
	"github.com/kopia/kopia/snapshot"
	"github.com/kopia/kopia/snapshot/policy"
	"github.com/kopia/kopia/snapshot/snapshotfs"
	"github.com/kopia/kopia/snapshot/snapshotmaintenance"
)

const maxVerifyErrors = 1000

// RepositoryOps handles repository maintenance and status operations
type RepositoryOps struct {
	km *KopiaManager
}

// NewRepositoryOps creates a new RepositoryOps
func NewRepositoryOps(km *KopiaManager) *RepositoryOps {
	return &RepositoryOps{km: km}
}

// GetStatus returns the repository status
func (ro *RepositoryOps) GetStatus() (string, error) {
	ctx := context.Background()
	r, err := ro.km.openRepository(ctx)
	if err != nil {
		return "", err
	}
	defer r.Close(ctx)

	clientOpts := r.ClientOptions()

	// Get repository statistics
	sources, err := snapshot.ListSources(ctx, r)
	if err != nil {
		return "", fmt.Errorf("failed to list sources: %w", err)
	}

	// Count total snapshots
	totalSnapshots := 0
	for _, source := range sources {
		snapshots, err := snapshot.ListSnapshots(ctx, r, source)
		if err != nil {
			continue
		}
		totalSnapshots += len(snapshots)
	}

	// Create table with repository status
	headers := []string{"Property", "Value"}
	rows := [][]string{
		{"Config file", ro.km.ConfigPath},
		{"Description", clientOpts.Description},
		{"Hostname", clientOpts.Hostname},
		{"Username", clientOpts.Username},
		{"Read-only", fmt.Sprintf("%v", clientOpts.ReadOnly)},
		{"Sources", fmt.Sprintf("%d", len(sources))},
		{"Snapshots", fmt.Sprintf("%d", totalSnapshots)},
	}

	return ui.RenderTable("Repository Status", headers, rows), nil
}

// RunMaintenance runs repository maintenance
func (ro *RepositoryOps) RunMaintenance(unsafe bool) error {
	ctx := context.Background()
	r, err := ro.km.openRepository(ctx)
	if err != nil {
		return err
	}
	defer r.Close(ctx)

	// Cast to DirectRepository to access maintenance functions
	dr, ok := r.(repo.DirectRepository)
	if !ok {
		return fmt.Errorf("repository does not support direct access")
	}

	// Create and start spinner
	safetyMode := "full"
	if unsafe {
		safetyMode = "unsafe"
	}
	spin := ui.NewSpinner(fmt.Sprintf("Running repository maintenance (%s mode)", safetyMode))
	spin.Start()

	safety := maintenance.SafetyFull
	if unsafe {
		safety = maintenance.SafetyNone
	}

	err = repo.DirectWriteSession(ctx, dr, repo.WriteSessionOptions{
		Purpose: "maintenance",
	}, func(ctx context.Context, w repo.DirectRepositoryWriter) error {
		return snapshotmaintenance.Run(ctx, w, maintenance.ModeFull, false, safety)
	})

	if err != nil {
		spin.Fail("Maintenance failed")
		return err
	}

	spin.Success("Repository maintenance completed successfully")
	return nil
}

// VerifyRepository checks that all snapshot data exists and reads back the given percentage of files
func (ro *RepositoryOps) VerifyRepository(readPercent float64) error {
	ctx := context.Background()
	r, err := ro.km.openRepository(ctx)
	if err != nil {
		return err
	}
	defer r.Close(ctx)

	// Create and start spinner
	spin := ui.NewSpinner("Verifying repository integrity")
	spin.Start()

	defer spin.Stop()

	snapshots, err := findSnapshots(ctx, r, SnapshotFilter{})
	if err != nil {
		return err
	}

	opts := snapshotfs.VerifierOptions{MaxErrors: maxVerifyErrors, VerifyFilesPercent: readPercent}
	if dr, ok := r.(repo.DirectRepository); ok {
		opts.BlobMap, err = blob.ReadBlobMap(ctx, dr.BlobReader())
		if err != nil {
			return fmt.Errorf("failed to list blobs: %w", err)
		}
	}

	problems, stats := verifySnapshots(ctx, r, snapshots, opts, func(done int) {
		spin.UpdateMessage(fmt.Sprintf("Verifying repository integrity (%d/%d snapshots)", done, len(snapshots)))
	})

	spin.Stop()

	if len(problems) > 0 {
		ui.Warning("Verification found the following problems:")
		for _, problem := range problems {
			ui.Itemf("- %v", problem)
		}
		return fmt.Errorf("verification found %d problem(s) in %d snapshots", len(problems), len(snapshots))
	}

	ui.Summaryf("Verification completed: %d snapshots, %d files and directories OK, %d files read in full (%s)",
		len(snapshots), stats.ProcessedObjectCount, stats.ReadFileCount, ui.FormatSize(stats.ReadBytes))
	return nil
}

// verifySnapshots walks every file and directory of the snapshots and checks that the data backing them exists
func verifySnapshots(ctx context.Context, r repo.Repository, snapshots []*snapshot.Manifest, opts snapshotfs.VerifierOptions, progress func(done int)) ([]error, snapshotfs.VerifierStats) {
	var problems []error

	result, err := snapshotfs.NewVerifier(ctx, r, opts).InParallel(ctx, func(tw *snapshotfs.TreeWalker) error {
		for i, snap := range snapshots {
			if tw.TooManyErrors() {
				break
			}

			label := fmt.Sprintf("%s (%s)", snap.Source, snap.ID)
			if snap.RootObjectID() == object.EmptyID {
				problems = append(problems, fmt.Errorf("%s: snapshot has no root object", label))
				continue
			}

			root, err := snapshotfs.SnapshotRoot(r, snap)
			if err != nil {
				problems = append(problems, fmt.Errorf("%s: %w", label, err))
				continue
			}

			_ = tw.Process(ctx, root, label)
			progress(i + 1)
		}
		return nil
	})

	problems = append(problems, result.Errors...)
	if err != nil && len(result.Errors) == 0 {
		problems = append(problems, err)
	}

	return problems, result.Stats
}

// ShowPolicy shows the backup policy for a path
func (ro *RepositoryOps) ShowPolicy(path string) (string, error) {
	ctx := context.Background()
	r, err := ro.km.openRepository(ctx)
	if err != nil {
		return "", err
	}
	defer r.Close(ctx)

	// Get client options to build complete source info
	clientOpts := r.ClientOptions()
	sourceInfo, err := snapshot.ParseSourceInfo(path, clientOpts.Hostname, clientOpts.Username)
	if err != nil {
		return "", fmt.Errorf("failed to parse source info: %w", err)
	}

	// Get detailed policy information including sources
	effective, definition, _, err := policy.GetEffectivePolicy(ctx, r, sourceInfo)
	if err != nil {
		return "", fmt.Errorf("failed to get policy: %w", err)
	}

	// Helper function to check if a setting is defined for this target
	isDefinedForTarget := func(defSource snapshot.SourceInfo) bool {
		return defSource.Path == sourceInfo.Path && defSource.Host == sourceInfo.Host && defSource.UserName == sourceInfo.UserName
	}

	// Create table
	title := fmt.Sprintf("Policy for %s@%s:%s", sourceInfo.UserName, sourceInfo.Host, sourceInfo.Path)
	headers := []string{"Setting", "Value", "Source"}
	var rows [][]string

	// Compression
	compSource := "Inherited"
	if definition != nil && definition.CompressionPolicy.CompressorName.Path != "" {
		if isDefinedForTarget(definition.CompressionPolicy.CompressorName) {
			compSource = "Defined"
		}
	}
	rows = append(rows, []string{"Compression", string(effective.CompressionPolicy.CompressorName), compSource})

	// Retention policy
	annual := 0
	if effective.RetentionPolicy.KeepAnnual != nil {
		annual = effective.RetentionPolicy.KeepAnnual.OrDefault(0)
	}
	monthly := 0
	if effective.RetentionPolicy.KeepMonthly != nil {
		monthly = effective.RetentionPolicy.KeepMonthly.OrDefault(0)
	}
	weekly := 0
	if effective.RetentionPolicy.KeepWeekly != nil {
		weekly = effective.RetentionPolicy.KeepWeekly.OrDefault(0)
	}
	daily := 0
	if effective.RetentionPolicy.KeepDaily != nil {
		daily = effective.RetentionPolicy.KeepDaily.OrDefault(0)
	}
	hourly := 0
	if effective.RetentionPolicy.KeepHourly != nil {
		hourly = effective.RetentionPolicy.KeepHourly.OrDefault(0)
	}
	latest := 0
	if effective.RetentionPolicy.KeepLatest != nil {
		latest = effective.RetentionPolicy.KeepLatest.OrDefault(0)
	}

	retentionSource := "Inherited"
	if definition != nil && definition.RetentionPolicy.KeepDaily.Path != "" {
		if isDefinedForTarget(definition.RetentionPolicy.KeepDaily) {
			retentionSource = "Defined"
		}
	}
	retentionValue := fmt.Sprintf("%dy/%dm/%dw/%dd/%dh/%dl", annual, monthly, weekly, daily, hourly, latest)
	rows = append(rows, []string{"Retention", retentionValue, retentionSource})

	// Files policy
	if len(effective.FilesPolicy.IgnoreRules) > 0 {
		ignoreSource := "Inherited"
		if definition != nil && definition.FilesPolicy.IgnoreRules.Path != "" {
			if isDefinedForTarget(definition.FilesPolicy.IgnoreRules) {
				ignoreSource = "Defined"
			}
		}
		// Show first rule, then add additional rows for remaining rules
		for i, rule := range effective.FilesPolicy.IgnoreRules {
			setting := "Ignore Rules"
			if i > 0 {
				setting = "" // Empty for continuation rows
			}
			source := ignoreSource
			if i > 0 {
				source = "" // Empty for continuation rows
			}
			rows = append(rows, []string{setting, rule, source})
		}
	}

	return ui.RenderTable(title, headers, rows), nil
}
