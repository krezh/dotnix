package snapshot

import (
	"fmt"
	"os"
	"strings"

	"kopia-manager/internal/manager"
	"kopia-manager/internal/ui"

	"charm.land/log/v2"

	"github.com/spf13/cobra"
)

var deleteAll bool

// DeleteCmd deletes a specific snapshot or backup group with --all
var DeleteCmd = &cobra.Command{
	Use:   "delete [snapshot-id-or-backup-name]",
	Short: "Delete a specific snapshot or all snapshots from a backup group with --all",
	Long: `Delete snapshots from the repository.

Without --all flag: Deletes a specific snapshot by ID
With --all flag: Deletes all snapshots, or those of one backup group, optionally
  filtered by --host, --user, --before and --after

Only snapshots made by this user on this computer are deleted, unless --host,
--user or --all-hosts says otherwise.

The --before and --after flags filter snapshots by their start time. They can
be combined with --host/--user to narrow the selection. Dates and times are
local unless they include a timezone. A date without a time means the start of
that day: --after includes that day, --before does not.

Examples:
  km delete 12e9406f405955816e93                     # Delete specific snapshot
  km delete --all group                              # Delete all snapshots from "group" backup group
  km delete --all                                    # Delete all snapshots from this computer
  km delete --all --host default --user user         # Delete all snapshots for a specific host/user
  km delete --all --all-hosts                        # Delete ALL snapshots in the repository
  km delete --all --before 2024-01-01                # Delete snapshots started before 2024-01-01
  km delete --all --after 2024-01-01 --before 2024-02-01  # Delete snapshots from Jan 2024`,
	Args: cobra.MaximumNArgs(1),
	Run: func(cmd *cobra.Command, args []string) {
		km := manager.NewKopiaManager()

		if deleteAll {
			hostname, _ := cmd.Flags().GetString("host")
			username, _ := cmd.Flags().GetString("user")
			allHosts, _ := cmd.Flags().GetBool("all-hosts")

			filter := manager.SnapshotFilter{
				Hostname: hostname,
				Username: username,
				Before:   dateFlag(cmd, "before"),
				After:    dateFlag(cmd, "after"),
			}
			if len(args) == 1 {
				if args[0] == "" {
					log.Fatal("Backup group name must not be empty")
				}
				filter.Group = args[0]
			}

			if err := km.DeleteSnapshots(filter, allHosts); err != nil {
				log.Fatal("Delete failed", "error", err)
			}
			return
		}

		for _, name := range []string{"host", "user", "all-hosts", "before", "after"} {
			if cmd.Flags().Changed(name) {
				log.Fatalf("--%s can only be used with --all", name)
			}
		}

		if len(args) != 1 {
			fmt.Fprintln(os.Stderr, ui.ErrorStyle.Render("You must specify a snapshot ID."))
			os.Exit(2)
		}

		snapshotID := args[0]
		ui.Print(ui.Promptf("Are you sure you want to delete snapshot %s? (y/N): ", snapshotID))
		var response string
		fmt.Scanln(&response)
		if strings.ToLower(response) != "y" {
			ui.Info("Operation cancelled.")
			return
		}

		if err := km.DeleteSnapshot(snapshotID); err != nil {
			log.Fatal("Delete failed", "error", err)
		}
	},
}

func init() {
	DeleteCmd.Flags().BoolVarP(&deleteAll, "all", "a", false, "Delete all snapshots")
	DeleteCmd.Flags().StringP("host", "H", "", "Delete snapshots from this hostname (default: this computer)")
	DeleteCmd.Flags().StringP("user", "U", "", "Delete snapshots from this username (default: current user, or all users with --host)")
	DeleteCmd.Flags().Bool("all-hosts", false, "Delete snapshots from every host and user in the repository")
	DeleteCmd.MarkFlagsMutuallyExclusive("all-hosts", "host")
	DeleteCmd.Flags().String("before", "", "Only delete snapshots started before this date/time (e.g. 2024-01-31 or 2024-01-31T23:59:59)")
	DeleteCmd.Flags().String("after", "", "Only delete snapshots started at or after this date/time (e.g. 2024-01-01)")
}
