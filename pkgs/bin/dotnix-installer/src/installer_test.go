package main

import (
	"context"
	"errors"
	"io"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"

	tea "charm.land/bubbletea/v2"
	"filippo.io/age"
)

func plugged(t *testing.T, name string) yubikey {
	t.Helper()
	self, err := os.Executable()
	if err != nil {
		t.Fatal(err)
	}
	dir := t.TempDir()
	if err := os.Symlink(self, filepath.Join(dir, "age-plugin-yubikey")); err != nil {
		t.Fatal(err)
	}
	t.Setenv("PATH", dir+":"+os.Getenv("PATH"))
	t.Setenv("FAKE_YUBIKEY", name)
	yk, err := waitForYubikey(t.Context(), func() bool { return true })
	if err != nil {
		t.Fatal(err)
	}
	if yk.serial != fakeSerial {
		t.Fatalf("serial = %q", yk.serial)
	}
	return yk
}

func pins(asked *[]string, answers ...string) *unlocker {
	return &unlocker{
		ask: func(problem string) (string, error) {
			*asked = append(*asked, problem)
			if len(answers) == 0 {
				return "", errors.New("no more answers")
			}
			pin := answers[0]
			answers = answers[1:]
			return pin, nil
		},
		touch: func() {},
	}
}

func writeRepo(t *testing.T, host string) (repo, config, secrets string) {
	t.Helper()
	repo = t.TempDir()
	config, secrets = fixture(host, map[string]string{"password": "x", "note": "y"})
	for name, data := range map[string]string{".sops.yaml": config, "secrets.sops.yaml": secrets} {
		if err := os.WriteFile(filepath.Join(repo, name), []byte(data), 0o644); err != nil {
			t.Fatal(err)
		}
	}
	return repo, config, secrets
}

func read(t *testing.T, parts ...string) string {
	t.Helper()
	data, err := os.ReadFile(filepath.Join(parts...))
	if err != nil {
		t.Fatal(err)
	}
	return string(data)
}

func TestGrantAccess(t *testing.T) {
	for _, name := range []string{"newhost", "thor"} {
		t.Run(name, func(t *testing.T) {
			yk := plugged(t, "yubikey")
			repo, config, secrets := writeRepo(t, "thor")
			key, err := newHostKey(name)
			if err != nil {
				t.Fatal(err)
			}
			var asked []string
			if err := grantAccess(t.Context(), repo, name, []string{"secrets.sops.yaml"}, key, yk.unlock(pins(&asked, "000000", fakePIN))); err != nil {
				t.Fatal(err)
			}
			if want := []string{"", "Wrong PIN. 2 tries left before the YubiKey locks."}; !slices.Equal(asked, want) {
				t.Errorf("asked = %q", asked)
			}

			old := fixedIdentity("other host").Recipient().String()
			gotConfig, gotSecrets := read(t, repo, ".sops.yaml"), read(t, repo, "secrets.sops.yaml")
			if name == "thor" {
				if want := strings.Replace(config, old, key.recipient, 1); gotConfig != want {
					t.Errorf("config:\n%s", gotConfig)
				}
				if strings.Contains(gotSecrets, old) {
					t.Error("the old host key can still open the secrets")
				}
			} else {
				want := strings.Replace(config, old+"\n", old+"\n  - &system_newhost "+key.recipient+"\n", 1) + "          - *system_newhost\n"
				if gotConfig != want {
					t.Errorf("config:\n%s", gotConfig)
				}
				if !strings.Contains(gotSecrets, old) {
					t.Error("another host lost access")
				}
			}
			for line := range strings.Lines(secrets) {
				if strings.Contains(line, "ENC[") && !strings.Contains(gotSecrets, line) {
					t.Errorf("changed: %s", line)
				}
			}
			if !strings.HasSuffix(gotSecrets, "version: 3.13.3\n") {
				t.Error("the end of the file changed")
			}
			root, err := parseRoot([]byte(gotSecrets))
			if err != nil {
				t.Fatal(err)
			}
			list, err := ageEntries(root)
			if err != nil {
				t.Fatal(err)
			}
			userEnc, hostEnc := child(list.Content[0], "enc").Value, child(list.Content[len(list.Content)-1], "enc").Value
			a, err := unwrapKey(userEnc, fixedIdentity("user"))
			if err != nil {
				t.Fatal(err)
			}
			b, err := unwrapKey(hostEnc, key.identity)
			if err != nil {
				t.Fatal(err)
			}
			if string(a) != string(b) {
				t.Error("the host key opens a different data key")
			}
		})
	}
}

func TestWrongYubikeyChangesNothing(t *testing.T) {
	yk := plugged(t, "someone else")
	repo, config, secrets := writeRepo(t, "thor")
	key, err := newHostKey("newhost")
	if err != nil {
		t.Fatal(err)
	}
	var asked []string
	err = grantAccess(t.Context(), repo, "newhost", []string{"secrets.sops.yaml"}, key, yk.unlock(pins(&asked)))
	if !errors.Is(err, errNoMatch) {
		t.Fatalf("err = %v", err)
	}
	if len(asked) != 0 {
		t.Error("asked for a PIN that could not help")
	}
	if read(t, repo, ".sops.yaml") != config || read(t, repo, "secrets.sops.yaml") != secrets {
		t.Error("files changed")
	}
}

func TestLockedPIN(t *testing.T) {
	for in, want := range map[string]string{
		"yubikey plugin: Error { Invalid PIN (1 try remaining before it is blocked) }":   "Wrong PIN. 1 try left before the YubiKey locks.",
		"yubikey plugin: Error { Invalid PIN (0 tries remaining before it is blocked) }": "the YubiKey PIN is locked",
		"yubikey plugin: Error { PIN locked }":                                           "the YubiKey PIN is locked",
		"yubikey plugin: something else":                                                 "yubikey plugin: something else",
	} {
		if got := classify(errors.New(in)).Error(); got != want {
			t.Errorf("%q: got %q", in, got)
		}
	}
}

func TestRekeyRecipientFirst(t *testing.T) {
	_, secrets := fixture("thor", map[string]string{"password": "x"})
	var out []string
	var block []string
	for line := range strings.Lines(secrets) {
		switch {
		case strings.HasPrefix(line, "        - enc: |"):
			block = []string{"          enc: |\n"}
		case strings.HasPrefix(line, "          recipient: "):
			out = append(out, "        - "+strings.TrimSpace(line)+"\n")
			out = append(out, block...)
			block = nil
		case block != nil:
			block = append(block, line)
		default:
			out = append(out, line)
		}
	}
	key, err := newHostKey("thor")
	if err != nil {
		t.Fatal(err)
	}
	yk := plugged(t, "yubikey")
	var asked []string
	got, err := rekey([]byte(strings.Join(out, "")), fixedIdentity("other host").Recipient().String(), key, yk.unlock(pins(&asked, fakePIN)))
	if err != nil {
		t.Fatal(err)
	}
	if !strings.Contains(string(got), "        - recipient: "+key.recipient+"\n          enc: |\n") {
		t.Errorf("unexpected layout:\n%s", got)
	}
}

func TestSetDevices(t *testing.T) {
	dir := t.TempDir()
	path := filepath.Join(dir, "disk.nix")
	src := `{ main = { device = "/dev/a"; }; secondary = { device = "/dev/b"; }; }`
	if err := os.WriteFile(path, []byte(src), 0o644); err != nil {
		t.Fatal(err)
	}
	if err := setDevices(dir, map[string]string{"/dev/a": "/dev/b", "/dev/b": "/dev/a", "/dev/c": "/dev/d"}); err != nil {
		t.Fatal(err)
	}
	if want := `{ main = { device = "/dev/b"; }; secondary = { device = "/dev/a"; }; }`; read(t, path) != want {
		t.Errorf("got %s", read(t, path))
	}
}

func TestCheckDevices(t *testing.T) {
	disks := []diskSpec{{name: "main", device: "/dev/a"}, {name: "secondary", device: "/dev/b"}}
	if err := checkDevices(disks, disks, []string{"/dev/a", "/dev/b"}); err != nil {
		t.Error(err)
	}
	for _, picked := range [][]string{{"/dev/b", "/dev/a"}, {"/dev/a", "/dev/c"}, {"/dev/a"}} {
		if checkDevices(disks, disks, picked) == nil {
			t.Errorf("accepted %v", picked)
		}
	}
}

func TestConfigCheckRunsInBackground(t *testing.T) {
	m := sample()
	started, release := make(chan string, 4), make(chan error)
	m.evaluate = func(_, _, host string) func(context.Context, func(string)) error {
		return func(ctx context.Context, log func(string)) error {
			started <- host
			log("fetching nixpkgs")
			select {
			case err := <-release:
				return err
			case <-ctx.Done():
				return ctx.Err()
			}
		}
	}
	m.hosts[0].secrets, m.hosts[2].secrets = nil, nil
	m.goTo(scrHost)
	m.sel = 0
	press(m, "enter")
	odin := m.check
	if h := <-started; h != "odin" {
		t.Fatalf("checked %s", h)
	}
	m.goTo(scrHost)
	m.sel = 2
	press(m, "enter")
	<-odin.done
	thor := m.check
	if h := <-started; h != "thor" || !odin.failed() {
		t.Fatal("choosing another host did not replace the check")
	}
	m.checkConfig()
	if m.check != thor {
		t.Error("the same host was checked twice")
	}

	ctx, cancel := context.WithCancel(t.Context())
	cancel()
	if err := thor.wait(ctx, func(string) {}); !errors.Is(err, context.Canceled) || thor.finished() {
		t.Errorf("cancelled wait: %v", err)
	}
	release <- errors.New("no space")
	<-thor.done
	if err := thor.wait(t.Context(), func(string) {}); err == nil || !strings.Contains(err.Error(), "no space") {
		t.Errorf("wait = %v", err)
	}
	m.checkConfig()
	if m.check == thor {
		t.Error("a failed check was not started again")
	}
	var lines []string
	go func() { <-started; release <- nil }()
	if err := m.check.wait(t.Context(), func(l string) { lines = append(lines, l) }); err != nil {
		t.Error(err)
	}
	m.check.mu.Lock()
	defer m.check.mu.Unlock()
	if len(lines) == 0 {
		t.Error("nothing was shown while waiting")
	}
}

func TestCommandReportsCause(t *testing.T) {
	script := `echo "error: unable to download"; echo "error (ignored): error: busy"; echo "warning: error: retrying"; echo "error:"; echo "   error: No space left on device"; echo "error: 1 dependencies failed"; exit 1`
	err := runCommand(t.Context(), io.Discard, func(string) {}, "sh", "-c", script)
	if err == nil || err.Error() != "No space left on device" {
		t.Errorf("got %v", err)
	}
}

func TestFailShowsWholeError(t *testing.T) {
	m := sample()
	m.goTo(scrFail)
	m.log = []string{"one", "two", "error: could not read thor's config: creating file '/nix/store/" + strings.Repeat("x", 90) + "': No space left on device"}
	if s := strings.Join(m.draw().text(), "\n"); !strings.Contains(s, "No space left on device") {
		t.Errorf("the error is cut off:\n%s", s)
	}
}

func TestRetryKeepsErasedDrives(t *testing.T) {
	for stage, resume := range map[int]bool{stageRead: false, stageErase: false, stageBuild: true, stageBoot: true} {
		m := sample()
		m.picks = []int{0, 1}
		m.install(false)
		m.Update(stageMsg{m.attempt, stage})
		m.Update(finishedMsg{m.attempt, errNoMatch})
		press(m, "r")
		if m.screen != scrInstall || (m.stage == stageBuild) != resume {
			t.Errorf("failed at %d: screen %d stage %d", stage, m.screen, m.stage)
		}
		press(m, "q")
		if (m.screen == scrInstall) != resume {
			t.Errorf("failed at %d: cancel after retry went to screen %d", stage, m.screen)
		}
		if args := (&installJob{resume: resume}).diskoArgs(); slices.Contains(args, "--yes-wipe-all-disks") == resume {
			t.Errorf("resume %v runs disko %v", resume, args)
		}
	}
}

func TestParseDrives(t *testing.T) {
	data := `{"blockdevices":[
	{"path":"/dev/sda","type":"disk","size":30752636928,"model":"SanDisk Ultra","serial":"U","ro":false,"label":"DOTNIX_INSTALLER","fstype":"iso9660","partlabel":null,"mountpoints":["/iso"]},
	{"path":"/dev/zram0","type":"disk","size":1000,"ro":false,"mountpoints":[null]},
	{"path":"/dev/sr0","type":"rom","size":1000,"ro":false,"mountpoints":[null]},
	{"path":"/dev/sdb","type":"disk","size":1000204886016,"model":"Busy","serial":"B","ro":false,"mountpoints":[null],"children":[
		{"path":"/dev/sdb1","type":"part","size":1,"ro":false,"fstype":"ext4","mountpoints":["/mnt/x"]}]},
	{"path":"/dev/nvme1n1","type":"disk","size":2000398934016,"model":"WD","serial":null,"ro":false,"mountpoints":[null]},
	{"path":"/dev/nvme0n1","type":"disk","size":1000204886016,"model":"Samsung SSD 980 PRO 1TB","serial":"S1","ro":false,"mountpoints":[null],"children":[
		{"path":"/dev/nvme0n1p1","type":"part","size":1,"ro":false,"fstype":"vfat","partlabel":"disk-main-ESP","mountpoints":[null]},
		{"path":"/dev/nvme0n1p2","type":"part","size":1,"ro":false,"fstype":"ext4","partlabel":"disk-main-root","mountpoints":[null]}]}]}`
	drives, hidden, err := parseDrives([]byte(data))
	if err != nil {
		t.Fatal(err)
	}
	want := []drive{
		{"/dev/nvme0n1", "Samsung SSD 980 PRO 1TB", "S1", "931.5G", "ESP, root"},
		{"/dev/nvme1n1", "WD", "no serial", "1863G", ""},
	}
	if !slices.Equal(drives, want) {
		t.Errorf("drives = %+v", drives)
	}
	if !slices.Equal(hidden, []string{"SanDisk Ultra 28.6G (this installer)", "Busy 931.5G (in use)"}) {
		t.Errorf("hidden = %q", hidden)
	}
}

func TestParseHost(t *testing.T) {
	h, err := parseHost("thor", []byte(`{"kind":"Desktop","disks":{
	"main":{"device":"/dev/x","partitions":{"ESP":{"size":"1G","type":"EF00"},"home":{"size":"100%","type":"8300"},"root":{"size":"200G","type":"8300"},"swap":{"size":"16G","type":"8200"}}},
	"secondary":{"device":"/dev/y","partitions":{"root":{"size":"100%","type":"8300","mountpoint":"/mnt/secondary"}}}},
	"secrets":["/nix/store/abc-source/modules/s.sops.yaml","/nix/store/abc-source/modules/s.sops.yaml"],
	"keyPaths":["/etc/ssh/k","/persist/etc/ssh/k"],"ageKeyFile":"","home":"/home/krezh","uid":1000,"nixSource":"/persist/nix"}`))
	if err != nil {
		t.Fatal(err)
	}
	if h.disks[0].holds != "ESP 1G, root 200G, swap 16G, home (rest)" || h.disks[1].holds != "/mnt/secondary (whole drive)" {
		t.Errorf("disks = %+v", h.disks)
	}
	if h.nixSource != "/persist/nix" || h.keyPath != "/persist/etc/ssh/k" || !slices.Equal(h.secrets, []string{"modules/s.sops.yaml"}) {
		t.Errorf("host = %+v", h)
	}
}

func TestParseNetworks(t *testing.T) {
	nets := parseNetworks("Home:40:WPA2\nCafe\\: Guest:70:\n:90:WPA2\nHome:80:WPA2\n")
	if want := []network{{"Home", 80, false}, {"Cafe: Guest", 70, true}}; !slices.Equal(nets, want) {
		t.Errorf("nets = %+v", nets)
	}
}

func sample() *model {
	const persist = "/persist/etc/ssh/ssh_host_ed25519_key"
	m := newModel(config{})
	m.send = func(tea.Msg) {}
	m.evaluate = func(string, string, string) func(context.Context, func(string)) error {
		return func(context.Context, func(string)) error { return nil }
	}
	m.width, m.height = gridWidth, gridHeight
	m.online, m.iface = true, "enp10s0"
	m.networks = []network{{"Hemma-5G", 90, false}, {"Hemma", 80, false}, {"Granne", 20, false}, {"Cafe Guest", 10, true}}
	m.hosts = []host{
		{name: "odin", kind: "Laptop", loaded: true, disks: []diskSpec{{"main", "/dev/a", "ESP 1G, root (rest)"}}},
		{name: "steamdeck", kind: "Steam Deck", loaded: true, disks: []diskSpec{{"main", "/dev/a", "ESP 2G, root 80G, home"}}},
		{name: "thor", kind: "Desktop", loaded: true, keyPath: persist, secrets: []string{"s"}, disks: []diskSpec{
			{"main", "/dev/a", "ESP 1G, root 200G, swap 16G, home (rest)"}, {"secondary", "/dev/b", "/mnt/secondary (whole drive)"}}},
		{name: "thor-wsl", kind: "WSL", loaded: true},
	}
	m.hostIndex = 2
	m.drives = []drive{
		{"/dev/a", "Samsung SSD 980 PRO 1TB", "S5GXSAMPLE0001", "931.5G", "ESP, root, swap, home"},
		{"/dev/b", "Samsung SSD 980 PRO 1TB", "S5GXSAMPLE0002", "931.5G", "ext4"},
		{"/dev/c", "WD_BLACK SN850X 2000GB", "WDSAMPLE0003", "1863G", ""},
	}
	m.hidden = []string{"SanDisk Ultra 28.6G (this installer)"}
	m.configured = func(device string, d drive) bool { return device == d.path }
	m.key = &hostKey{}
	m.replaced = true
	return m
}

func press(m *model, keys ...string) tea.Cmd {
	var cmd tea.Cmd
	for _, k := range keys {
		var msg tea.KeyPressMsg
		switch k {
		case "enter":
			msg.Code = tea.KeyEnter
		case "esc":
			msg.Code = tea.KeyEscape
		case "up":
			msg.Code = tea.KeyUp
		case "down":
			msg.Code = tea.KeyDown
		case "backspace":
			msg.Code = tea.KeyBackspace
		default:
			for _, r := range k {
				_, cmd = m.Update(tea.KeyPressMsg{Code: r, Text: string(r)})
			}
			continue
		}
		_, cmd = m.Update(msg)
	}
	return cmd
}

func TestDriveFlow(t *testing.T) {
	m := sample()
	m.chooseDrive(nil)
	press(m, "enter")
	if m.sel != 1 {
		t.Errorf("suggested drive = %d", m.sel)
	}
	press(m, "up", "enter")
	if m.screen != scrDrives || m.message == "" {
		t.Error("the same drive was accepted twice")
	}
	press(m, "down", "enter")
	if m.screen != scrReview || !slices.Equal(m.picks, []int{0, 1}) {
		t.Fatalf("screen %d picks %v", m.screen, m.picks)
	}
	if press(m, "odin", "enter") != nil || m.screen != scrReview {
		t.Fatal("the wrong name started the install")
	}
	press(m, "esc", "enter")
	if press(m, "thor", "enter") == nil || m.screen != scrInstall {
		t.Fatal("the right name did not start the install")
	}
}

func TestCancelOnlyBeforeErase(t *testing.T) {
	m := sample()
	m.picks = []int{0, 1}
	m.install(false)
	m.gate.Store(gateErasing)
	press(m, "q")
	if m.screen != scrInstall {
		t.Error("cancelled while erasing was starting")
	}
	m.Update(stageMsg{m.attempt, stageErase})
	m.Update(stageMsg{m.attempt, stageRead})
	press(m, "q")
	if m.screen != scrInstall || m.stage != stageErase {
		t.Error("cancelled after erasing started")
	}
	m.install(false)
	old := m.attempt
	press(m, "q")
	if m.screen != scrHost {
		t.Error("could not cancel before erasing")
	}
	m.Update(finishedMsg{old, nil})
	if m.screen != scrHost {
		t.Error("a cancelled install changed the screen")
	}
}

func TestLateResultsAreIgnored(t *testing.T) {
	m := sample()
	m.goTo(scrUpdated)
	late := drivesMsg{attempt: m.attempt, drives: m.drives}
	press(m, "esc")
	m.Update(late)
	if m.screen != scrHost {
		t.Error("an old drive scan changed the screen")
	}

	yk := plugged(t, "yubikey")
	repo, config, secrets := writeRepo(t, "thor")
	key, err := newHostKey("newhost")
	if err != nil {
		t.Fatal(err)
	}
	ctx, cancel := context.WithCancel(t.Context())
	u := pins(new([]string), fakePIN)
	u.touch = cancel
	err = grantAccess(ctx, repo, "newhost", []string{"secrets.sops.yaml"}, key, yk.unlock(u))
	if !errors.Is(err, context.Canceled) {
		t.Errorf("err = %v", err)
	}
	if read(t, repo, ".sops.yaml") != config || read(t, repo, "secrets.sops.yaml") != secrets {
		t.Error("a cancelled unlock changed the files")
	}
}

func TestPINStaysHidden(t *testing.T) {
	m := sample()
	reply := make(chan string, 1)
	m.Update(pinMsg{m.attempt, "", reply})
	press(m, "12", "enter")
	if m.screen != scrPIN || m.message == "" {
		t.Error("a short PIN was sent")
	}
	press(m, "q456")
	if strings.Contains(strings.Join(m.draw().text(), "\n"), "12q") {
		t.Error("the PIN is visible")
	}
	press(m, "enter")
	if m.screen != scrTouch || <-reply != "12q456" {
		t.Error("the PIN was not sent")
	}
}

func TestHostKeyMatchesAge(t *testing.T) {
	key, err := newHostKey("thor")
	if err != nil {
		t.Fatal(err)
	}
	if id := key.identity.(*age.X25519Identity); id.Recipient().String() != key.recipient {
		t.Error("the private and public halves differ")
	}
	if !strings.HasSuffix(string(key.public), " Hostkey for thor\n") {
		t.Errorf("public = %q", key.public)
	}
}
