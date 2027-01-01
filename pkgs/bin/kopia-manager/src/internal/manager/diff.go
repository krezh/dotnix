package manager

import (
	"context"
	"fmt"
	"maps"
	"path"
	"slices"
	"strings"
	"time"

	"kopia-manager/internal/ui"

	"charm.land/lipgloss/v2"
	"github.com/kopia/kopia/fs"
	"github.com/kopia/kopia/repo/object"
	"github.com/kopia/kopia/snapshot"
	"github.com/kopia/kopia/snapshot/snapshotfs"
)

type changeKind int

const (
	changeAdded changeKind = iota
	changeRemoved
	changeModified
	changeMode
)

var changeStyles = [...]struct {
	prefix string
	style  lipgloss.Style
}{
	changeAdded:    {"+", ui.SuccessStyle},
	changeRemoved:  {"-", ui.ErrorStyle},
	changeModified: {"~", ui.WarningStyle},
	changeMode:     {"m", ui.InfoStyle},
}

type fileChange struct {
	kind   changeKind
	path   string
	detail string
}

// DiffSnapshots lists the files and directories that differ between two snapshots
func (sm *SnapshotManager) DiffSnapshots(snapshot1, snapshot2 string) (string, error) {
	ctx := context.Background()
	r, err := sm.km.openRepository(ctx)
	if err != nil {
		return "", err
	}
	defer r.Close(ctx)

	var snaps [2]*snapshot.Manifest
	var roots [2]fs.Entry
	for i, id := range []string{snapshot1, snapshot2} {
		snaps[i], err = findSnapshot(ctx, r, id)
		if err != nil {
			return "", err
		}
		roots[i], err = snapshotfs.SnapshotRoot(r, snaps[i])
		if err != nil {
			return "", fmt.Errorf("failed to open snapshot %s: %w", id, err)
		}
	}

	changes, err := diffEntries(ctx, "", roots[0], roots[1])
	if err != nil {
		return "", fmt.Errorf("failed to compare snapshots: %w", err)
	}

	return renderDiff(snaps, changes), nil
}

func entryObjectID(e fs.Entry) object.ID {
	if h, ok := e.(object.HasObjectID); ok {
		return h.ObjectID()
	}
	return object.EmptyID
}

// diffEntries compares two entries at the same path; either may be nil
func diffEntries(ctx context.Context, name string, before, after fs.Entry) ([]fileChange, error) {
	if before != nil && after != nil && before.Mode().Type() != after.Mode().Type() {
		removed, err := diffEntries(ctx, name, before, nil)
		if err != nil {
			return nil, err
		}
		added, err := diffEntries(ctx, name, nil, after)
		return append(removed, added...), err
	}

	present := after
	if present == nil {
		present = before
	}
	isDir := present.IsDir()

	display, size := name, ui.FormatSize(present.Size())
	if isDir {
		display, size = name+"/", ""
	}

	var changes []fileChange
	switch {
	case before == nil:
		changes = append(changes, fileChange{changeAdded, display, size})
	case after == nil:
		changes = append(changes, fileChange{changeRemoved, display, size})
	default:
		sameContent := entryObjectID(before) == entryObjectID(after)
		if !isDir && !sameContent {
			changes = append(changes, fileChange{changeModified, display, ui.FormatSize(before.Size()) + " → " + size})
		}
		if before.Mode() != after.Mode() {
			changes = append(changes, fileChange{changeMode, display, fmt.Sprintf("%v → %v", before.Mode(), after.Mode())})
		}
		if sameContent {
			return changes, nil
		}
	}

	if !isDir {
		return changes, nil
	}

	oldChildren, err := childEntries(ctx, before)
	if err != nil {
		return nil, fmt.Errorf("%s: %w", display, err)
	}
	newChildren, err := childEntries(ctx, after)
	if err != nil {
		return nil, fmt.Errorf("%s: %w", display, err)
	}

	names := slices.AppendSeq(slices.Collect(maps.Keys(oldChildren)), maps.Keys(newChildren))
	slices.Sort(names)

	for _, child := range slices.Compact(names) {
		childChanges, err := diffEntries(ctx, path.Join(name, child), oldChildren[child], newChildren[child])
		if err != nil {
			return nil, err
		}
		changes = append(changes, childChanges...)
	}
	return changes, nil
}

func childEntries(ctx context.Context, e fs.Entry) (map[string]fs.Entry, error) {
	children := make(map[string]fs.Entry)
	if e == nil {
		return children, nil
	}
	dir, ok := e.(fs.Directory)
	if !ok {
		return nil, fmt.Errorf("not a readable directory")
	}
	entries, err := fs.GetAllEntries(ctx, dir)
	if err != nil {
		return nil, err
	}
	for _, entry := range entries {
		children[entry.Name()] = entry
	}
	return children, nil
}

func renderDiff(snaps [2]*snapshot.Manifest, changes []fileChange) string {
	var out strings.Builder
	for i, snap := range snaps {
		fmt.Fprintf(&out, "Snapshot %d: %s (%s)\n", i+1, snap.ID, snap.StartTime.ToTime().Local().Format(time.RFC3339))
		fmt.Fprintf(&out, "  Source: %s\n", snap.Source)
		fmt.Fprintf(&out, "  Size: %s, Files: %d\n", ui.FormatSize(snap.Stats.TotalFileSize), summarize(snap).TotalFileCount)
	}
	out.WriteString("\n")

	if len(changes) == 0 {
		out.WriteString("No differences.\n")
		return out.String()
	}

	var counts [len(changeStyles)]int
	for _, change := range changes {
		counts[change.kind]++

		line := changeStyles[change.kind].prefix + " " + change.path
		if change.detail != "" {
			line += " (" + change.detail + ")"
		}
		out.WriteString(changeStyles[change.kind].style.Render(line) + "\n")
	}

	sizeDiff := snaps[1].Stats.TotalFileSize - snaps[0].Stats.TotalFileSize
	sign := ""
	if sizeDiff > 0 {
		sign = "+"
	}
	fmt.Fprintf(&out, "\n%d added, %d removed, %d modified, %d permission changes, size %s%s\n",
		counts[changeAdded], counts[changeRemoved], counts[changeModified], counts[changeMode], sign, ui.FormatSize(sizeDiff))
	return out.String()
}
