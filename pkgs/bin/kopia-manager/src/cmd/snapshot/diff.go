package snapshot

import (
	"kopia-manager/internal/manager"
	"kopia-manager/internal/ui"

	"charm.land/log/v2"

	"github.com/spf13/cobra"
)

// DiffCmd lists the files that differ between two snapshots
var DiffCmd = &cobra.Command{
	Use:   "diff [snapshot-id-1] [snapshot-id-2]",
	Short: "List files added, removed or changed between two snapshots",
	Args:  cobra.ExactArgs(2),
	Run: func(cmd *cobra.Command, args []string) {
		km := manager.NewKopiaManager()

		diff, err := km.DiffSnapshots(args[0], args[1])
		if err != nil {
			log.Fatal("Failed to diff snapshots", "error", err)
		}

		ui.Print(diff)
	},
}

func init() {
	DiffCmd.Flags().StringP("host", "H", "", "Tab-complete snapshot IDs from this hostname")
	DiffCmd.Flags().StringP("user", "U", "", "Tab-complete snapshot IDs from this username")
}
