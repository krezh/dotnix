package manager

import (
	"encoding/json"
	"os"
	"path/filepath"
	"testing"
	"time"

	"github.com/kopia/kopia/fs"
	"github.com/kopia/kopia/snapshot"
)

func writeBackupsFile(t *testing.T, paths ...string) {
	t.Helper()
	data, err := json.Marshal([]configuredBackup{{Name: "test", Paths: paths}})
	if err != nil {
		t.Fatal(err)
	}
	file := filepath.Join(t.TempDir(), "backups.json")
	if err := os.WriteFile(file, data, 0600); err != nil {
		t.Fatal(err)
	}
	t.Setenv("KM_BACKUPS_FILE", file)
}

func assertContent(t *testing.T, file, want string) {
	t.Helper()
	got, err := os.ReadFile(file)
	if err != nil {
		t.Fatal(err)
	}
	if string(got) != want {
		t.Fatalf("%s contains %q, want %q", file, got, want)
	}
}

func TestRestoreAll(t *testing.T) {
	km, _ := newTestManager(t)
	home := t.TempDir()
	lost, kept := filepath.Join(home, "lost"), filepath.Join(home, "kept")
	lostFile, keptFile := filepath.Join(lost, "file"), filepath.Join(kept, "file")
	for _, dir := range []string{lost, kept} {
		if err := os.Mkdir(dir, 0700); err != nil {
			t.Fatal(err)
		}
		if err := os.WriteFile(filepath.Join(dir, "file"), []byte("backup"), 0600); err != nil {
			t.Fatal(err)
		}
	}
	if err := km.CreateBackup([]string{lost, kept}, "test"); err != nil {
		t.Fatal(err)
	}
	writeBackupsFile(t, lost, kept, filepath.Join(home, "never-backed-up"))

	if err := os.RemoveAll(lost); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(keptFile, []byte("newer"), 0600); err != nil {
		t.Fatal(err)
	}

	answer(t, "no")
	if err := km.RestoreAll(SnapshotFilter{}, false); err != nil {
		t.Fatal(err)
	}
	if _, err := os.Stat(lost); !os.IsNotExist(err) {
		t.Fatalf("declining the prompt still restored: %v", err)
	}

	answer(t, "yes")
	if err := km.RestoreAll(SnapshotFilter{}, false); err != nil {
		t.Fatal(err)
	}
	assertContent(t, lostFile, "backup")
	assertContent(t, keptFile, "newer")

	answer(t, "yes")
	if err := km.RestoreAll(SnapshotFilter{}, true); err != nil {
		t.Fatal(err)
	}
	assertContent(t, keptFile, "backup")

	if err := km.RestoreAll(SnapshotFilter{Hostname: "other"}, false); err == nil {
		t.Fatal("expected an error when no configured backup has a snapshot")
	}
}

func TestPlanRestoreAllPicksLatestComplete(t *testing.T) {
	path := filepath.Join(t.TempDir(), "data")
	now := time.Now()
	snap := func(age time.Duration, incomplete string) *snapshot.Manifest {
		return &snapshot.Manifest{
			Source:           snapshot.SourceInfo{Path: path},
			StartTime:        fs.UTCTimestampFromTime(now.Add(-age)),
			IncompleteReason: incomplete,
		}
	}
	want := snap(time.Hour, "")

	plan, err := planRestoreAll([]string{path}, []*snapshot.Manifest{snap(2*time.Hour, ""), want, snap(0, "canceled")}, false)
	if err != nil {
		t.Fatal(err)
	}
	if len(plan.restore) != 1 || plan.restore[0].snapshot != want {
		t.Fatalf("unexpected plan: %+v", plan)
	}
}
