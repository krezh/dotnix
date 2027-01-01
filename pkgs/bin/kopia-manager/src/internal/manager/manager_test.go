package manager

import (
	"context"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/charmbracelet/x/ansi"
	"github.com/kopia/kopia/fs"
	"github.com/kopia/kopia/repo"
	"github.com/kopia/kopia/repo/blob/filesystem"
	"github.com/kopia/kopia/snapshot"
	"github.com/kopia/kopia/snapshot/policy"
)

const testPassword = "test-password"

func newTestManager(t *testing.T) (*KopiaManager, string) {
	t.Helper()
	ctx := context.Background()
	dir := t.TempDir()
	t.Setenv("XDG_CACHE_HOME", filepath.Join(dir, "cache"))
	t.Setenv("HOME", dir)

	repoDir := filepath.Join(dir, "repo")
	if err := os.Mkdir(repoDir, 0700); err != nil {
		t.Fatal(err)
	}
	st, err := filesystem.New(ctx, &filesystem.Options{Path: repoDir}, true)
	if err != nil {
		t.Fatal(err)
	}
	if err := repo.Initialize(ctx, st, &repo.NewRepositoryOptions{}, testPassword); err != nil {
		t.Fatal(err)
	}

	km := &KopiaManager{
		ConfigPath:   filepath.Join(dir, "repository.config"),
		PasswordPath: filepath.Join(dir, "repository.password"),
	}
	if err := os.WriteFile(km.PasswordPath, []byte(testPassword+"\n"), 0600); err != nil {
		t.Fatal(err)
	}
	err = repo.Connect(ctx, km.ConfigPath, st, testPassword, &repo.ConnectOptions{
		ClientOptions: repo.ClientOptions{Hostname: "host1", Username: "user1"},
	})
	if err != nil {
		t.Fatal(err)
	}
	return km, repoDir
}

func writeSession(t *testing.T, km *KopiaManager, fn func(ctx context.Context, w repo.RepositoryWriter) error) {
	t.Helper()
	ctx := context.Background()
	r, err := km.openRepository(ctx)
	if err != nil {
		t.Fatal(err)
	}
	defer r.Close(ctx)
	if err := repo.WriteSession(ctx, r, repo.WriteSessionOptions{}, fn); err != nil {
		t.Fatal(err)
	}
}

func addSnapshot(t *testing.T, km *KopiaManager, source snapshot.SourceInfo, group string, start time.Time) {
	t.Helper()
	writeSession(t, km, func(ctx context.Context, w repo.RepositoryWriter) error {
		_, err := snapshot.SaveSnapshot(ctx, w, &snapshot.Manifest{
			Source:      source,
			Description: "Automated backup: " + group,
			StartTime:   fs.UTCTimestampFromTime(start),
			EndTime:     fs.UTCTimestampFromTime(start),
		})
		return err
	})
}

func answer(t *testing.T, text string) {
	t.Helper()
	r, w, err := os.Pipe()
	if err != nil {
		t.Fatal(err)
	}
	if _, err := w.WriteString(text + "\n"); err != nil {
		t.Fatal(err)
	}
	w.Close()
	old := os.Stdin
	os.Stdin = r
	t.Cleanup(func() {
		os.Stdin = old
		r.Close()
	})
}

func list(t *testing.T, km *KopiaManager) []SnapshotSummary {
	t.Helper()
	snapshots, err := km.ListSnapshots("", "")
	if err != nil {
		t.Fatal(err)
	}
	return snapshots
}

func TestPathOverrides(t *testing.T) {
	t.Setenv("HOME", "/home/test")
	t.Setenv("KM_CONFIG_FILE", "")
	t.Setenv("KM_PASSWORD_FILE", "/env/password")
	ConfigPathFlag = "/flag/config"
	t.Cleanup(func() { ConfigPathFlag = "" })

	km := NewKopiaManager()
	if km.ConfigPath != "/flag/config" || km.PasswordPath != "/env/password" {
		t.Fatalf("got %q and %q", km.ConfigPath, km.PasswordPath)
	}

	ConfigPathFlag = ""
	if got := NewKopiaManager().ConfigPath; got != "/home/test/.config/kopia/repository.config" {
		t.Fatalf("got default %q", got)
	}
}

func TestDeleteBackupGroupHonoursFilters(t *testing.T) {
	km, _ := newTestManager(t)
	day := func(d int) time.Time { return time.Date(2026, 10, d, 12, 0, 0, 0, time.UTC) }
	host1 := snapshot.SourceInfo{Host: "host1", UserName: "user1", Path: "/data"}
	host2 := snapshot.SourceInfo{Host: "host2", UserName: "user1", Path: "/data"}

	addSnapshot(t, km, host1, "downloads", day(1))
	addSnapshot(t, km, host1, "downloads", day(20))
	addSnapshot(t, km, host2, "downloads", day(1))
	addSnapshot(t, km, host1, "other", day(1))

	filter := SnapshotFilter{Group: "downloads", Before: day(10)}

	answer(t, "no")
	if err := km.DeleteSnapshots(filter, false); err != nil {
		t.Fatal(err)
	}
	if got := len(list(t, km)); got != 4 {
		t.Fatalf("declining the prompt left %d snapshots, want 4", got)
	}

	answer(t, "yes")
	if err := km.DeleteSnapshots(filter, false); err != nil {
		t.Fatal(err)
	}
	left := list(t, km)
	if len(left) != 3 {
		t.Fatalf("got %d snapshots, want 3: %v", len(left), left)
	}
	for _, snap := range left {
		if snap.Hostname == "host1" && ExtractBackupName(snap) == "downloads" && snap.StartTime.Before(day(10)) {
			t.Fatalf("matching snapshot was not deleted: %v", snap)
		}
	}
}

func TestDeleteBackupGroupRemovesPolicyOfEmptySource(t *testing.T) {
	km, _ := newTestManager(t)
	source := snapshot.SourceInfo{Host: "host1", UserName: "user1", Path: "/data"}
	addSnapshot(t, km, source, "downloads", time.Now())
	writeSession(t, km, func(ctx context.Context, w repo.RepositoryWriter) error {
		return policy.SetPolicy(ctx, w, source, &policy.Policy{})
	})

	answer(t, "yes")
	if err := km.DeleteSnapshots(SnapshotFilter{Group: "downloads"}, true); err != nil {
		t.Fatal(err)
	}

	writeSession(t, km, func(ctx context.Context, w repo.RepositoryWriter) error {
		if _, err := policy.GetDefinedPolicy(ctx, w, source); err != policy.ErrPolicyNotFound {
			t.Errorf("policy still defined: %v", err)
		}
		return nil
	})
}

func TestBackupRestoreAndVerify(t *testing.T) {
	km, repoDir := newTestManager(t)
	source := t.TempDir()
	secret := filepath.Join(source, "secret")
	if err := os.WriteFile(secret, []byte("content"), 0600); err != nil {
		t.Fatal(err)
	}

	keepOne, keepNone := policy.OptionalInt(1), policy.OptionalInt(0)
	writeSession(t, km, func(ctx context.Context, w repo.RepositoryWriter) error {
		return policy.SetPolicy(ctx, w, snapshot.SourceInfo{Host: "host1", UserName: "user1", Path: source}, &policy.Policy{
			RetentionPolicy: policy.RetentionPolicy{
				KeepLatest: &keepOne, KeepHourly: &keepNone, KeepDaily: &keepNone,
				KeepWeekly: &keepNone, KeepMonthly: &keepNone, KeepAnnual: &keepNone,
			},
		})
	})

	for range 2 {
		if err := km.CreateBackup([]string{source}, "test"); err != nil {
			t.Fatal(err)
		}
	}
	snapshots := list(t, km)
	if len(snapshots) != 1 {
		t.Fatalf("retention kept %d snapshots, want 1", len(snapshots))
	}

	target := filepath.Join(t.TempDir(), "restored")
	if err := km.RestoreSnapshot(snapshots[0].ID, target); err != nil {
		t.Fatal(err)
	}
	info, err := os.Stat(filepath.Join(target, "secret"))
	if err != nil {
		t.Fatal(err)
	}
	if info.Mode().Perm() != 0600 {
		t.Fatalf("restored mode %v, want 0600", info.Mode().Perm())
	}

	if err := km.VerifyRepository(100); err != nil {
		t.Fatalf("verify of intact repository: %v", err)
	}

	forEachPackBlob(t, repoDir, func(path string, size int64) error {
		return os.WriteFile(path, make([]byte, size), 0600)
	})
	if err := km.VerifyRepository(0); err != nil {
		t.Fatalf("verify without reading should not notice corruption: %v", err)
	}
	if err := km.VerifyRepository(100); err == nil {
		t.Fatal("verify read corrupted data without reporting it")
	}

	forEachPackBlob(t, repoDir, func(path string, _ int64) error {
		return os.Remove(path)
	})
	if err := km.VerifyRepository(0); err == nil {
		t.Fatal("verify succeeded although file data is missing")
	}
}

func forEachPackBlob(t *testing.T, repoDir string, fn func(path string, size int64) error) {
	t.Helper()
	count := 0
	err := filepath.WalkDir(repoDir, func(path string, d os.DirEntry, err error) error {
		if err != nil || d.IsDir() {
			return err
		}
		rel, _ := filepath.Rel(repoDir, path)
		if !strings.HasPrefix(strings.ReplaceAll(rel, "/", ""), "p") {
			return nil
		}
		info, err := d.Info()
		if err != nil {
			return err
		}
		count++
		return fn(path, info.Size())
	})
	if err != nil || count == 0 {
		t.Fatalf("processed %d pack blobs: %v", count, err)
	}
}

func TestScopeFilter(t *testing.T) {
	for _, tc := range []struct{ in, want SnapshotFilter }{
		{SnapshotFilter{}, SnapshotFilter{Hostname: "me", Username: "u"}},
		{SnapshotFilter{Username: "root"}, SnapshotFilter{Hostname: "me", Username: "root"}},
		{SnapshotFilter{Hostname: "other"}, SnapshotFilter{Hostname: "other"}},
	} {
		if got := tc.in.scopeToClient(repo.ClientOptions{Hostname: "me", Username: "u"}); got != tc.want {
			t.Errorf("%+v: got %+v, want %+v", tc.in, got, tc.want)
		}
	}
}

func TestLastAutomatedBackups(t *testing.T) {
	km, _ := newTestManager(t)
	day := func(d int) time.Time { return time.Date(2026, 10, d, 0, 0, 0, 0, time.UTC) }
	here := snapshot.SourceInfo{Host: "host1", UserName: "user1", Path: "/data"}
	there := snapshot.SourceInfo{Host: "host2", UserName: "user1", Path: "/data"}
	addSnapshot(t, km, here, "downloads", day(1))
	addSnapshot(t, km, here, "downloads", day(2))
	addSnapshot(t, km, there, "downloads", day(3))

	last, err := km.LastAutomatedBackups()
	if err != nil {
		t.Fatal(err)
	}
	if len(last) != 1 || !last["downloads"].Equal(day(2)) {
		t.Fatalf("got %v", last)
	}
}

func TestDiffAndEstimate(t *testing.T) {
	km, _ := newTestManager(t)
	source := t.TempDir()
	write := func(name, content string) {
		t.Helper()
		file := filepath.Join(source, name)
		if err := os.MkdirAll(filepath.Dir(file), 0755); err != nil {
			t.Fatal(err)
		}
		if err := os.WriteFile(file, []byte(content), 0644); err != nil {
			t.Fatal(err)
		}
	}

	write("same", "same")
	write("dir/changed", "old")
	write("gone/file", "x")
	if err := km.CreateBackup([]string{source}, "first"); err != nil {
		t.Fatal(err)
	}
	write("dir/changed", "newer")
	write("added", "1234")
	if err := os.Chmod(filepath.Join(source, "same"), 0600); err != nil {
		t.Fatal(err)
	}
	if err := os.RemoveAll(filepath.Join(source, "gone")); err != nil {
		t.Fatal(err)
	}
	if err := km.CreateBackup([]string{source}, "second"); err != nil {
		t.Fatal(err)
	}

	ids := map[string]string{}
	for _, snap := range list(t, km) {
		ids[ExtractBackupName(snap)] = snap.ID
	}
	diff, err := km.DiffSnapshots(ids["first"], ids["second"])
	if err != nil {
		t.Fatal(err)
	}
	diff = ansi.Strip(diff)
	for _, want := range []string{
		"+ added (4 B)\n", "- gone/\n", "- gone/file (1 B)\n", "~ dir/changed (3 B → 5 B)\n", "m same (",
		"1 added, 2 removed, 1 modified, 1 permission changes, size +5 B\n",
	} {
		if !strings.Contains(diff, want) {
			t.Errorf("diff lacks %q:\n%s", want, diff)
		}
	}

	diff, err = km.DiffSnapshots(ids["first"], ids["first"])
	if err != nil {
		t.Fatal(err)
	}
	if !strings.Contains(diff, "No differences.") {
		t.Errorf("snapshot differs from itself:\n%s", diff)
	}

	writeSession(t, km, func(ctx context.Context, w repo.RepositoryWriter) error {
		return policy.SetPolicy(ctx, w, snapshot.SourceInfo{Host: "host1", UserName: "user1", Path: source}, &policy.Policy{
			FilesPolicy: policy.FilesPolicy{IgnoreRules: []string{"added"}},
		})
	})
	ctx := context.Background()
	r, err := km.openRepository(ctx)
	if err != nil {
		t.Fatal(err)
	}
	defer r.Close(ctx)
	for _, tc := range []struct {
		r           repo.Repository
		size, files int64
	}{{r, 9, 2}, {nil, 13, 3}} {
		size, files, err := km.Estimator().calculatePathSize(ctx, tc.r, source)
		if err != nil {
			t.Fatal(err)
		}
		if size != tc.size || files != tc.files {
			t.Errorf("estimated %d bytes in %d files, want %d in %d", size, files, tc.size, tc.files)
		}
	}
}

func TestPartialSnapshotID(t *testing.T) {
	for id, want := range map[string]bool{
		"abb506b5":                         true,
		"abb506b53ea82f4fb239456e81326a8e": false,
		"all":                              false,
		"k0123abcd":                        false,
		"abb506b5/dir":                     false,
	} {
		if got := partialSnapshotID.MatchString(id); got != want {
			t.Errorf("%s: got %v, want %v", id, got, want)
		}
	}
}

func TestBackupReportsUnreadableFiles(t *testing.T) {
	if os.Getuid() == 0 {
		t.Skip("root can read everything")
	}
	km, _ := newTestManager(t)
	good, bad := t.TempDir(), t.TempDir()
	if err := os.WriteFile(filepath.Join(bad, "unreadable"), []byte("x"), 0000); err != nil {
		t.Fatal(err)
	}

	if err := km.CreateBackup([]string{bad, good}, "test"); err == nil {
		t.Fatal("backup with an unreadable file reported success")
	}
	if got := len(list(t, km)); got != 2 {
		t.Fatalf("got %d snapshots, want both sources saved", got)
	}
}

func TestPlanGroupRestoreKeepsSourcesApart(t *testing.T) {
	now := time.Now()
	snap := func(host, path string, age time.Duration) *snapshot.Manifest {
		return &snapshot.Manifest{
			Source:    snapshot.SourceInfo{Host: host, UserName: "u", Path: path},
			StartTime: fs.UTCTimestampFromTime(now.Add(-age)),
		}
	}
	newest := snap("h1", "/a/docs", time.Minute)
	interrupted, onlyInterrupted := snap("h1", "/a/docs", 0), snap("h1", "/photos", 0)
	interrupted.IncompleteReason = "canceled"
	onlyInterrupted.IncompleteReason = "canceled"
	items := planGroupRestore([]*snapshot.Manifest{
		snap("h1", "/a/docs", time.Hour), newest, interrupted, onlyInterrupted,
		snap("h1", "/b/docs", 0), snap("h2", "/a/docs", 0), snap("h1", "/music", 0),
	}, "/t")

	want := []string{"/t/music", "/t/u@h1/a/docs", "/t/u@h1/b/docs", "/t/u@h2/a/docs"}
	if len(items) != len(want) {
		t.Fatalf("got %d items, want %d", len(items), len(want))
	}
	for i, item := range items {
		if item.target != want[i] {
			t.Errorf("target %d is %s, want %s", i, item.target, want[i])
		}
	}
	if items[1].snapshot != newest {
		t.Error("did not pick the latest snapshot")
	}
}

func TestParseKopiaMounts(t *testing.T) {
	mounts := parseKopiaMounts(`systemd-1 /mnt/kopia autofs rw 0 0
nas:/mnt/tank/kopia /mnt/kopia nfs4 rw 0 0
kopia /home/u/my\040mount fuse.kopia ro 0 0
`)
	if len(mounts) != 1 || mounts[0].MountPoint != "/home/u/my mount" {
		t.Fatalf("got %v", mounts)
	}
}

func TestStatusIcon(t *testing.T) {
	for line, want := range map[string]string{
		"Active: active (exited) since": "✅",
		"Active: activating (start)":    "⏳",
		"Active: inactive (dead)":       "⏸️",
		"Active: failed (Result: x)":    "❌",
		"active":                        "✅",
		"inactive":                      "⏸️",
	} {
		if got := statusIcon(line); got != want {
			t.Errorf("%q: got %s, want %s", line, got, want)
		}
	}
}
