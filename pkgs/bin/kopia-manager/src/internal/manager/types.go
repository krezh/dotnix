package manager

import (
	"time"

	"github.com/kopia/kopia/fs"
	"github.com/kopia/kopia/snapshot"
)

// KopiaManager is the main entry point for Kopia operations
// It coordinates access to specialized managers for different operation types
type KopiaManager struct {
	ConfigPath   string
	PasswordPath string
}

// SnapshotSummary provides a simplified view of snapshot for CLI display
type SnapshotSummary struct {
	ID          string
	Source      string
	Hostname    string
	Username    string
	Description string
	StartTime   time.Time
	TotalSize   int64
}

const AppName = "km"

// AppVersion is set at build time
var AppVersion = "dev"

// summarize returns the root directory summary, which unlike Stats counts unchanged files
func summarize(m *snapshot.Manifest) fs.DirectorySummary {
	if m.RootEntry != nil && m.RootEntry.DirSummary != nil {
		return *m.RootEntry.DirSummary
	}
	return fs.DirectorySummary{
		TotalFileCount:    int64(m.Stats.TotalFileCount),
		FatalErrorCount:   int(m.Stats.ErrorCount),
		IgnoredErrorCount: int(m.Stats.IgnoredErrorCount),
	}
}

// Convert Kopia snapshot.Manifest to our SnapshotSummary for display
func manifestToSummary(m *snapshot.Manifest) SnapshotSummary {
	return SnapshotSummary{
		ID:          string(m.ID),
		Source:      m.Source.Path,
		Hostname:    m.Source.Host,
		Username:    m.Source.UserName,
		Description: m.Description,
		StartTime:   m.StartTime.ToTime(),
		TotalSize:   m.Stats.TotalFileSize,
	}
}
