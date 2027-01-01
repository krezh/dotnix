package manager

import (
	"context"
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"regexp"
	"strings"
	"syscall"
	"time"

	"kopia-manager/internal/ui"
)

const mountTimeout = 30 * time.Second

// Full snapshot IDs have 32 hex digits
var partialSnapshotID = regexp.MustCompile(`^[0-9a-f]{1,31}$`)

// MountManager handles snapshot mount/unmount operations
type MountManager struct {
	km *KopiaManager
}

// MountInfo represents information about an active mount.
type MountInfo struct {
	MountPoint string
	Source     string
	Type       string
}

// NewMountManager creates a new MountManager
func NewMountManager(km *KopiaManager) *MountManager {
	return &MountManager{km: km}
}

// MountSnapshot mounts a snapshot using kopia CLI
func (mm *MountManager) MountSnapshot(snapshotID, mountPoint string) error {
	password, err := os.ReadFile(mm.km.PasswordPath)
	if err != nil {
		return fmt.Errorf("failed to read password file: %w", err)
	}

	target, err := mm.resolveMountTarget(snapshotID)
	if err != nil {
		return err
	}

	// Create mount point if it doesn't exist
	if err := os.MkdirAll(mountPoint, 0755); err != nil {
		return fmt.Errorf("failed to create mount point: %w", err)
	}
	mountPoint, err = filepath.EvalSymlinks(mountPoint)
	if err != nil {
		return fmt.Errorf("failed to resolve mount point: %w", err)
	}

	mounted, err := isKopiaMount(mountPoint)
	if err != nil {
		return err
	}
	if mounted {
		return fmt.Errorf("a snapshot is already mounted at %s", mountPoint)
	}

	output, err := os.CreateTemp("", "km-mount-*.log")
	if err != nil {
		return fmt.Errorf("failed to create mount log: %w", err)
	}
	defer output.Close()
	defer os.Remove(output.Name())

	cmd := exec.Command("kopia", "mount", "--config-file", mm.km.ConfigPath, target, mountPoint)
	cmd.Env = append(os.Environ(),
		"KOPIA_CHECK_FOR_UPDATES=false",
		"KOPIA_PASSWORD="+strings.TrimSpace(string(password)),
	)
	cmd.Stdout = output
	cmd.Stderr = output
	cmd.SysProcAttr = &syscall.SysProcAttr{Setsid: true}

	ui.Infof("Mounting snapshot %s at %s...", snapshotID, mountPoint)

	if err := cmd.Start(); err != nil {
		return fmt.Errorf("failed to start mount: %w", err)
	}

	exited := make(chan error, 1)
	go func() {
		exited <- cmd.Wait()
	}()

	if err := waitForMount(mountPoint, exited, mountTimeout); err != nil {
		_ = cmd.Process.Signal(syscall.SIGTERM)
		if details, readErr := os.ReadFile(output.Name()); readErr == nil && len(details) > 0 {
			return fmt.Errorf("%w\nOutput: %s", err, strings.TrimSpace(string(details)))
		}
		return err
	}

	ui.Successf("Successfully mounted snapshot %s at %s", snapshotID, mountPoint)
	ui.Helpf("Use 'km unmount %s' to unmount when done.", mountPoint)
	return nil
}

// resolveMountTarget expands partial snapshot IDs; full IDs, "all" and object IDs are passed through to kopia
func (mm *MountManager) resolveMountTarget(snapshotID string) (string, error) {
	if !partialSnapshotID.MatchString(snapshotID) {
		return snapshotID, nil
	}

	ctx := context.Background()
	r, err := mm.km.openRepository(ctx)
	if err != nil {
		return "", err
	}
	defer r.Close(ctx)

	snap, err := findSnapshot(ctx, r, snapshotID)
	if err != nil {
		return "", err
	}
	return string(snap.ID), nil
}

// UnmountSnapshot unmounts a mounted snapshot
func (mm *MountManager) UnmountSnapshot(mountPoint string) error {
	// Use fusermount to unmount FUSE filesystems
	cmd := exec.Command("fusermount", "-u", mountPoint)
	output, err := cmd.CombinedOutput()

	if err != nil {
		// Try umount as fallback
		cmd = exec.Command("umount", mountPoint)
		output, err = cmd.CombinedOutput()

		if err != nil {
			outputStr := strings.TrimSpace(string(output))
			if outputStr != "" {
				return fmt.Errorf("failed to unmount %s: %w\nOutput: %s", mountPoint, err, outputStr)
			}
			return fmt.Errorf("failed to unmount %s: %w", mountPoint, err)
		}
	}

	ui.Successf("Successfully unmounted %s", mountPoint)
	return nil
}

// waitForMount blocks until kopia has mounted the mount point, the process exits or the timeout expires.
func waitForMount(mountPoint string, exited <-chan error, timeout time.Duration) error {
	deadline := time.After(timeout)
	ticker := time.NewTicker(200 * time.Millisecond)
	defer ticker.Stop()

	for {
		select {
		case err := <-exited:
			return fmt.Errorf("kopia mount exited before %s was mounted: %v", mountPoint, err)
		case <-deadline:
			return fmt.Errorf("%s was not mounted within %s", mountPoint, timeout)
		case <-ticker.C:
			mounted, err := isKopiaMount(mountPoint)
			if err != nil {
				return err
			}
			if mounted {
				return nil
			}
		}
	}
}

func isKopiaMount(mountPoint string) (bool, error) {
	mounts, err := ListActiveMounts()
	if err != nil {
		return false, err
	}
	for _, mount := range mounts {
		if mount.MountPoint == mountPoint {
			return true, nil
		}
	}
	return false, nil
}

// ListActiveMounts returns the active kopia FUSE mounts.
func ListActiveMounts() ([]MountInfo, error) {
	data, err := os.ReadFile("/proc/self/mounts")
	if err != nil {
		return nil, fmt.Errorf("failed to read mounts: %w", err)
	}
	return parseKopiaMounts(string(data)), nil
}

func parseKopiaMounts(data string) []MountInfo {
	unescape := strings.NewReplacer(`\040`, " ", `\011`, "\t", `\012`, "\n", `\134`, `\`)

	var mounts []MountInfo
	for line := range strings.Lines(data) {
		fields := strings.Fields(line)
		if len(fields) < 3 || fields[2] != "fuse.kopia" {
			continue
		}
		mounts = append(mounts, MountInfo{
			MountPoint: unescape.Replace(fields[1]),
			Source:     unescape.Replace(fields[0]),
			Type:       fields[2],
		})
	}
	return mounts
}
