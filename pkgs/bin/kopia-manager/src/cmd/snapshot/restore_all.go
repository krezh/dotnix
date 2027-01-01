package snapshot

import (
	"kopia-manager/internal/manager"

	"charm.land/log/v2"
	"github.com/spf13/cobra"
)

// RestoreAllCmd restores every configured backup to its original location
var RestoreAllCmd = &cobra.Command{
	Use:   "restore-all",
	Short: "Restore the latest snapshot of every configured backup to its original location",
	Long: `Restore the latest snapshot of every configured backup to its original location.

Shows what will be restored and asks for confirmation. Folders that already
contain files are skipped unless --force is given. --force overwrites files with
the same name and leaves other files alone.

Examples:
  km restore-all                       # Restore everything after a reinstall
  km restore-all --before 2026-12-31   # Ignore snapshots from 2026-12-31 onwards
  km restore-all --host old-name       # Restore backups made under another hostname`,
	Args: cobra.NoArgs,
	Run: func(cmd *cobra.Command, args []string) {
		km := manager.NewKopiaManager()
		hostname, _ := cmd.Flags().GetString("host")
		username, _ := cmd.Flags().GetString("user")
		force, _ := cmd.Flags().GetBool("force")

		filter := manager.SnapshotFilter{Hostname: hostname, Username: username, Before: dateFlag(cmd, "before")}

		if err := km.RestoreAll(filter, force); err != nil {
			log.Fatal("Restore failed", "error", err)
		}
	},
}

func init() {
	RestoreAllCmd.Flags().StringP("host", "H", "", "Restore snapshots from this hostname (default: this computer)")
	RestoreAllCmd.Flags().StringP("user", "U", "", "Restore snapshots from this username (default: current user)")
	RestoreAllCmd.Flags().String("before", "", "Only use snapshots started before this date/time (e.g. 2026-12-31 or 2026-12-31T23:59:59)")
	RestoreAllCmd.Flags().BoolP("force", "f", false, "Restore into folders that already contain files")
}
