package manager

import "time"

// This file provides backward-compatible wrapper methods for existing code during migration to specialized managers.

func (km *KopiaManager) ListSnapshots(hostname, username string) ([]SnapshotSummary, error) {
	return km.Snapshots().ListSnapshots(hostname, username)
}

func (km *KopiaManager) GetSnapshotInfo(snapshotID string) (string, error) {
	return km.Snapshots().GetSnapshotInfo(snapshotID)
}

func (km *KopiaManager) CreateBackup(paths []string, name string) error {
	return km.Snapshots().CreateBackup(paths, name)
}

func (km *KopiaManager) LastAutomatedBackups() (map[string]time.Time, error) {
	return km.Snapshots().LastAutomatedBackups()
}

func (km *KopiaManager) RestoreSnapshot(snapshotID, targetDir string) error {
	return km.Snapshots().RestoreSnapshot(snapshotID, targetDir)
}

func (km *KopiaManager) DeleteSnapshot(snapshotID string) error {
	return km.Snapshots().DeleteSnapshot(snapshotID)
}

func (km *KopiaManager) DeleteSnapshots(filter SnapshotFilter, allHosts bool) error {
	return km.Snapshots().DeleteSnapshots(filter, allHosts)
}

func (km *KopiaManager) DiffSnapshots(snapshot1, snapshot2 string) (string, error) {
	return km.Snapshots().DiffSnapshots(snapshot1, snapshot2)
}

func (km *KopiaManager) RestoreBackupGroup(targetDir string, filter SnapshotFilter) error {
	return km.Snapshots().RestoreBackupGroup(targetDir, filter)
}

func (km *KopiaManager) RestoreAll(filter SnapshotFilter, force bool) error {
	return km.Snapshots().RestoreAll(filter, force)
}

func (km *KopiaManager) GetStatus() (string, error) {
	return km.Repository().GetStatus()
}

func (km *KopiaManager) RunMaintenance(unsafe bool) error {
	return km.Repository().RunMaintenance(unsafe)
}

func (km *KopiaManager) VerifyRepository(readPercent float64) error {
	return km.Repository().VerifyRepository(readPercent)
}

func (km *KopiaManager) ShowPolicy(path string) (string, error) {
	return km.Repository().ShowPolicy(path)
}

func (km *KopiaManager) EstimateBackupSize(paths []string, uploadSpeed int) (string, error) {
	return km.Estimator().EstimateBackupSize(paths, uploadSpeed)
}

func (km *KopiaManager) MountSnapshot(snapshotID, mountPoint string) error {
	return km.Mounts().MountSnapshot(snapshotID, mountPoint)
}

func (km *KopiaManager) UnmountSnapshot(mountPoint string) error {
	return km.Mounts().UnmountSnapshot(mountPoint)
}

func (km *KopiaManager) GetServicesStatus() (string, error) {
	return Services().GetServicesStatus()
}

func (km *KopiaManager) GetServiceLogs(lines int) (string, error) {
	return Services().GetServiceLogs(lines)
}

func (km *KopiaManager) FollowServiceLogs(lines int) error {
	return Services().FollowServiceLogs(lines)
}

func (km *KopiaManager) TriggerBackupService(backupName string) error {
	return Services().TriggerBackupService(backupName)
}

func (km *KopiaManager) ListBackupServices() ([]string, error) {
	return Services().ListBackupServices()
}
