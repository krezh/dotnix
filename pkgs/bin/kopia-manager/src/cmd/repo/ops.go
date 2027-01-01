package repo

import (
	"kopia-manager/internal/manager"

	"charm.land/log/v2"
	"github.com/spf13/cobra"
)

// MaintenanceCmd runs repository maintenance with an optional --unsafe flag.
var MaintenanceCmd = &cobra.Command{
	Use:   "maintenance",
	Short: "Run repository maintenance",
	Run: func(cmd *cobra.Command, args []string) {
		km := manager.NewKopiaManager()
		unsafe, _ := cmd.Flags().GetBool("unsafe")

		if err := km.RunMaintenance(unsafe); err != nil {
			log.Fatal("Maintenance failed", "error", err)
		}
	},
}

// VerifyCmd verifies repository integrity
var VerifyCmd = &cobra.Command{
	Use:   "verify",
	Short: "Verify repository integrity",
	Long: `Verify repository integrity.

Checks that the data behind every file in every snapshot exists. Use
--read-percent to also read a random sample of files, which finds corrupted data.

Examples:
  km verify                     # Check that all data exists
  km verify --read-percent 5    # Also read 5% of the files
  km verify --read-percent 100  # Read everything (slow)`,
	Args: cobra.NoArgs,
	Run: func(cmd *cobra.Command, args []string) {
		readPercent, _ := cmd.Flags().GetFloat64("read-percent")
		if !(readPercent >= 0 && readPercent <= 100) {
			log.Fatal("--read-percent must be between 0 and 100")
		}

		km := manager.NewKopiaManager()
		if err := km.VerifyRepository(readPercent); err != nil {
			log.Fatal("Verification failed", "error", err)
		}
	},
}

func init() {
	MaintenanceCmd.Flags().BoolP("unsafe", "u", false, "Run unsafe maintenance (skip safety checks)")
	VerifyCmd.Flags().Float64("read-percent", 0, "Percentage of files to read in full, chosen at random")
}
