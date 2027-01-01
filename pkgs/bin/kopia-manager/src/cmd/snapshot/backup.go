package snapshot

import (
	"time"

	"kopia-manager/internal/manager"

	"charm.land/log/v2"
	"github.com/spf13/cobra"
)

// BackupCmd creates a backup of specified paths
var BackupCmd = &cobra.Command{
	Use:   "backup [paths...]",
	Short: "Create a backup of specified paths",
	Args:  cobra.MinimumNArgs(1),
	Run: func(cmd *cobra.Command, args []string) {
		km := manager.NewKopiaManager()
		name, _ := cmd.Flags().GetString("name")
		if name == "" {
			name = time.Now().Format("2006-01-02 15:04:05")
		}

		if err := km.CreateBackup(args, name); err != nil {
			log.Fatal("Backup failed", "error", err)
		}
	},
}

func init() {
	BackupCmd.Flags().StringP("name", "n", "", "Backup name to list the snapshots under (default: current time)")
}
