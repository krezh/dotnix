package manager

import (
	"cmp"
	"context"
	"fmt"
	"os"
	"path/filepath"
	"strings"

	"github.com/kopia/kopia/repo"
)

// Paths set by the --config and --password-file flags
var (
	ConfigPathFlag   string
	PasswordPathFlag string
)

// NewKopiaManager creates a new KopiaManager instance
func NewKopiaManager() *KopiaManager {
	homeDir, _ := os.UserHomeDir()
	configPath := cmp.Or(ConfigPathFlag, os.Getenv("KM_CONFIG_FILE"),
		filepath.Join(homeDir, ".config", "kopia", "repository.config"))
	if abs, err := filepath.Abs(configPath); err == nil {
		configPath = abs
	}

	return &KopiaManager{
		ConfigPath: configPath,
		PasswordPath: cmp.Or(PasswordPathFlag, os.Getenv("KM_PASSWORD_FILE"),
			filepath.Join(homeDir, ".config", "kopia", "repository.password")),
	}
}

// openRepository opens a connection to the repository, which the caller must close
func (km *KopiaManager) openRepository(ctx context.Context) (repo.Repository, error) {
	password, err := os.ReadFile(km.PasswordPath)
	if err != nil {
		return nil, fmt.Errorf("failed to read password file: %w", err)
	}

	r, err := repo.Open(ctx, km.ConfigPath, strings.TrimSpace(string(password)), &repo.Options{})
	if err != nil {
		return nil, fmt.Errorf("failed to open repository: %w", err)
	}

	return r, nil
}

// Snapshots returns a SnapshotManager for snapshot operations
func (km *KopiaManager) Snapshots() *SnapshotManager {
	return NewSnapshotManager(km)
}

// Repository returns a RepositoryOps for repository operations
func (km *KopiaManager) Repository() *RepositoryOps {
	return NewRepositoryOps(km)
}

// Estimator returns a BackupEstimator for size estimation
func (km *KopiaManager) Estimator() *BackupEstimator {
	return NewBackupEstimator(km)
}

// Mounts returns a MountManager for mount operations
func (km *KopiaManager) Mounts() *MountManager {
	return NewMountManager(km)
}

// Services returns a ServiceManager for systemd service operations
func Services() *ServiceManager {
	return NewServiceManager()
}
