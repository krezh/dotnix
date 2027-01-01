package snapshot

import (
	"kopia-manager/internal/manager"
	"kopia-manager/internal/ui"

	"charm.land/log/v2"
	"github.com/spf13/cobra"
)

// InfoCmd shows detailed information about a snapshot
var InfoCmd = &cobra.Command{
	Use:   "info [snapshot-id]",
	Short: "Show detailed information about a snapshot",
	Args:  cobra.ExactArgs(1),
	Run: func(cmd *cobra.Command, args []string) {
		km := manager.NewKopiaManager()

		info, err := km.GetSnapshotInfo(args[0])
		if err != nil {
			log.Fatal("Failed to get snapshot info", "error", err)
		}

		ui.Print(info)
	},
}

func init() {
	InfoCmd.Flags().StringP("host", "H", "", "Tab-complete snapshot IDs from this hostname")
	InfoCmd.Flags().StringP("user", "U", "", "Tab-complete snapshot IDs from this username")
}
