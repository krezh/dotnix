package snapshot

import (
	"kopia-manager/internal/manager"

	"charm.land/log/v2"
	"github.com/spf13/cobra"
)

// RestoreCmd restores a specific snapshot or an entire backup group
var RestoreCmd = &cobra.Command{
	Use:   "restore [snapshot-id-or-backup-name] [target-directory]",
	Short: "Restore a snapshot or latest snapshots from a backup group to target directory",
	Long: `Restore a snapshot or backup group to a target directory.

Without --all flag: Restores a specific snapshot by ID
With --all flag: Restores the latest complete snapshot of each source in a
  backup group, optionally filtered by --host and --user. Sources that share a
  directory name are restored to <target>/<user>@<host>/<path>

Examples:
  km restore 12e9406f405955816e93 /restore/path    # Restore specific snapshot
  km restore --all downloads /restore/path        # Restore backup group

Tab completion:
  - Without --all: Shows snapshot IDs
  - With --all: Shows backup group names`,
	Args: cobra.ExactArgs(2),
	Run: func(cmd *cobra.Command, args []string) {
		km := manager.NewKopiaManager()
		identifier := args[0]
		targetDir := args[1]
		restoreAll, _ := cmd.Flags().GetBool("all")

		if restoreAll {
			if identifier == "" {
				log.Fatal("Backup group name must not be empty")
			}
			hostname, _ := cmd.Flags().GetString("host")
			username, _ := cmd.Flags().GetString("user")
			filter := manager.SnapshotFilter{Group: identifier, Hostname: hostname, Username: username}
			if err := km.RestoreBackupGroup(targetDir, filter); err != nil {
				log.Fatal("Restore failed", "error", err)
			}
		} else {
			// Restore single snapshot
			if err := km.RestoreSnapshot(identifier, targetDir); err != nil {
				log.Fatal("Restore failed", "error", err)
			}
		}
	},
}

func init() {
	RestoreCmd.Flags().BoolP("all", "a", false, "Restore the latest snapshot of each source in a backup group")
	RestoreCmd.Flags().StringP("host", "H", "", "With --all: only restore snapshots from this hostname. Otherwise: tab-complete its snapshot IDs")
	RestoreCmd.Flags().StringP("user", "U", "", "With --all: only restore snapshots from this username. Otherwise: tab-complete its snapshot IDs")
}
