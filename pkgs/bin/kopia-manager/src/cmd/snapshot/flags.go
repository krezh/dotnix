package snapshot

import (
	"time"

	"kopia-manager/internal/util"

	"charm.land/log/v2"
	"github.com/spf13/cobra"
)

func dateFlag(cmd *cobra.Command, name string) time.Time {
	value, _ := cmd.Flags().GetString(name)
	if value == "" {
		return time.Time{}
	}
	t, err := util.ParseDateTime(value)
	if err != nil {
		log.Fatalf("Invalid --%s value: %v", name, err)
	}
	return t
}
