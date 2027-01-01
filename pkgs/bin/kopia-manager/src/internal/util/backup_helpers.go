package util

import (
	"fmt"
	"os"
	"sort"
	"time"

	"kopia-manager/internal/manager"
)

// dateTimeLayouts are the accepted layouts for --before/--after flags.
var dateTimeLayouts = []string{
	time.RFC3339,
	"2006-01-02 15:04:05",
	"2006-01-02T15:04:05",
	"2006-01-02",
	"01/02/2006",
	"01/02/2006 15:04:05",
}

// ParseDateTime parses a user-supplied date/time string into a time.Time.
// Values without a timezone are local; a date without a time is the start of that day.
func ParseDateTime(value string) (time.Time, error) {
	var lastErr error
	for _, layout := range dateTimeLayouts {
		t, err := time.ParseInLocation(layout, value, time.Local)
		if err != nil {
			lastErr = err
			continue
		}
		return t, nil
	}
	return time.Time{}, fmt.Errorf("unrecognized date/time %q (use e.g. 2006-01-02 or 2006-01-02T15:04:05): %w", value, lastErr)
}

// FormatHostUserGroupKey formats a hostname and username into a group key for display.
func FormatHostUserGroupKey(hostname, username string) string {
	if hostname == "" {
		hostname = "unknown"
	}
	if username == "" {
		username = "unknown"
	}
	return fmt.Sprintf("%s@%s", username, hostname)
}

// GetCurrentHostname returns the current system hostname
func GetCurrentHostname() string {
	hostname, err := os.Hostname()
	if err != nil {
		return ""
	}
	return hostname
}

// GetAvailableSnapshotIDs returns all snapshot IDs for completion
func GetAvailableSnapshotIDs(km *manager.KopiaManager, hostname, username string) []string {
	if hostname == "" {
		hostname = GetCurrentHostname()
	}

	snapshots, err := km.ListSnapshots(hostname, username)
	if err != nil {
		return []string{}
	}

	var ids []string
	for _, snap := range snapshots {
		ids = append(ids, snap.ID)
	}
	sort.Strings(ids)
	return ids
}

// GetAvailableBackupGroups groups snapshots by their logical backup name
func GetAvailableBackupGroups(km *manager.KopiaManager, hostname, username string) []string {
	if hostname == "" {
		hostname = GetCurrentHostname()
	}

	snapshots, err := km.ListSnapshots(hostname, username)
	if err != nil {
		return []string{}
	}

	groups := make(map[string]bool)
	for _, snap := range snapshots {
		groups[manager.ExtractBackupName(snap)] = true
	}

	var groupNames []string
	for name := range groups {
		groupNames = append(groupNames, name)
	}
	sort.Strings(groupNames)
	return groupNames
}
