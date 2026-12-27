package main

import (
	"context"
	"errors"
	"os"
	"os/exec"
	"path/filepath"
	"slices"
	"strings"
	"sync/atomic"
	"time"
	"unicode"

	tea "charm.land/bubbletea/v2"
)

type screen int

const (
	scrNet screen = iota
	scrWifi
	scrHost
	scrInsert
	scrPIN
	scrTouch
	scrUpdated
	scrWrongKey
	scrDrives
	scrFew
	scrReview
	scrInstall
	scrFail
	scrDone
)

type config struct {
	repoURL string
	user    string
	check   []string
	work    string
}

type model struct {
	cfg  config
	send func(tea.Msg)

	width, height int
	screen        screen
	busy, message string
	typed         string
	sel           int

	online, wifi bool
	iface        string
	networks     []network
	passwordOpen bool

	repo, base string
	hosts      []host
	hostIndex  int

	check    *configCheck
	evaluate func(repo, base, host string) func(context.Context, func(string)) error

	attempt  int
	cancel   context.CancelFunc
	pinReply chan string
	yubikey  yubikey
	key      *hostKey
	replaced bool

	drives     []drive
	hidden     []string
	configured func(string, drive) bool
	picks      []int

	stage   int
	log     []string
	started time.Time
	elapsed int
	spin    int
	restart bool
	gate    *atomic.Int32
}

const (
	gateOpen = iota
	gateErasing
	gateCancelled
)

type (
	onlineMsg struct {
		ok, wifi bool
		iface    string
	}
	networksMsg struct {
		list []network
		err  error
	}
	joinedMsg struct{ err error }
	repoMsg   struct {
		repo, base string
		names      []string
		err        error
	}
	hostMsg   host
	drivesMsg struct {
		attempt int
		drives  []drive
		hidden  []string
		err     error
	}
	foundMsg struct {
		attempt int
		yubikey yubikey
	}
	pinMsg struct {
		attempt int
		problem string
		reply   chan string
	}
	touchMsg  struct{ attempt int }
	accessMsg struct {
		attempt  int
		key      *hostKey
		replaced bool
		err      error
	}
	stageMsg struct{ attempt, stage int }
	lineMsg  struct {
		attempt int
		line    string
	}
	finishedMsg struct {
		attempt int
		err     error
	}
	tickMsg struct{ attempt int }
)

func newModel(cfg config) *model {
	return &model{cfg: cfg, configured: configuredFor, evaluate: evalConfig}
}

func (m *model) current() host { return m.hosts[m.hostIndex] }

func (m *model) usedFor(drive int) string {
	if i := slices.Index(m.picks, drive); i >= 0 {
		return m.current().disks[i].name
	}
	return ""
}

func (m *model) goTo(s screen) {
	m.screen, m.message, m.typed, m.busy, m.passwordOpen = s, "", "", "", false
}

func (m *model) Init() tea.Cmd {
	return m.checkNetwork()
}

func (m *model) checkNetwork() tea.Cmd {
	m.goTo(scrNet)
	m.online = false
	m.busy = "Checking the connection..."
	return func() tea.Msg {
		ok := reachable(context.Background(), m.cfg.check)
		iface, wifi := defaultInterface()
		return onlineMsg{ok, wifi, iface}
	}
}

func scan() tea.Msg {
	list, err := scanNetworks()
	return networksMsg{list, err}
}

func (m *model) fetchRepo() tea.Cmd {
	m.dropCheck()
	m.busy, m.message = "Downloading dotnix...", ""
	cfg := m.cfg
	return func() tea.Msg {
		repo := filepath.Join(cfg.work, "dotnix")
		if err := os.RemoveAll(repo); err != nil {
			return repoMsg{err: err}
		}
		if out, err := exec.Command("git", "clone", "--quiet", cfg.repoURL, repo).CombinedOutput(); err != nil {
			return repoMsg{err: errors.New("could not download dotnix: " + lastError(string(out), err))}
		}
		head, err := exec.Command("git", "-C", repo, "rev-parse", "HEAD").Output()
		if err != nil {
			return repoMsg{err: err}
		}
		names, err := hostNames(context.Background(), repo)
		if err != nil {
			return repoMsg{err: errors.New("could not list the hosts: " + err.Error())}
		}
		return repoMsg{repo, strings.TrimSpace(string(head)), names, nil}
	}
}

func (m *model) loadNext() tea.Cmd {
	for i, h := range m.hosts {
		if !h.loaded {
			repo, name, user := m.repo, m.hosts[i].name, m.cfg.user
			return func() tea.Msg { return hostMsg(loadHost(context.Background(), repo, name, user)) }
		}
	}
	return nil
}

func (m *model) stop() {
	m.attempt++
	if m.cancel != nil {
		m.cancel()
		m.cancel = nil
	}
	m.pinReply = nil
}

func (m *model) unlock() tea.Cmd {
	m.stop()
	m.goTo(scrInsert)
	m.key, m.yubikey = nil, yubikey{}
	ctx, cancel := context.WithCancel(context.Background())
	m.cancel = cancel
	id, repo, base, h, send := m.attempt, m.repo, m.base, m.current(), m.send
	return func() tea.Msg {
		fail := func(err error) tea.Msg { return accessMsg{attempt: id, err: err} }
		yk, err := waitForYubikey(ctx, yubikeyPresent)
		if err != nil {
			return fail(err)
		}
		send(foundMsg{id, yk})
		if err := resetRepo(repo, base); err != nil {
			return fail(err)
		}
		key, err := newHostKey(h.name)
		if err != nil {
			return fail(err)
		}
		config, err := os.ReadFile(filepath.Join(repo, ".sops.yaml"))
		if err != nil {
			return fail(err)
		}
		u := &unlocker{
			ask: func(problem string) (string, error) {
				reply := make(chan string, 1)
				send(pinMsg{id, problem, reply})
				select {
				case pin := <-reply:
					return pin, nil
				case <-ctx.Done():
					return "", ctx.Err()
				}
			},
			touch: func() { send(touchMsg{id}) },
		}
		if err := grantAccess(ctx, repo, h.name, h.secrets, key, yk.unlock(u)); err != nil {
			return fail(err)
		}
		replaced := strings.Contains(string(config), "&system_"+h.name+" ")
		return accessMsg{id, key, replaced, nil}
	}
}

func (m *model) findDrives() tea.Cmd {
	id := m.attempt
	return func() tea.Msg {
		drives, hidden, err := listDrives()
		return drivesMsg{id, drives, hidden, err}
	}
}

func (m *model) chooseDrive(picks []int) {
	m.picks = picks
	m.goTo(scrDrives)
	want := m.current().disks[len(picks)]
	m.sel = -1
	for i, d := range m.drives {
		if m.usedFor(i) != "" {
			continue
		}
		if m.configured(want.device, d) {
			m.sel = i
			return
		}
		if m.sel < 0 {
			m.sel = i
		}
	}
}

func (m *model) dropCheck() {
	if m.check != nil {
		m.check.cancel()
		m.check = nil
	}
}

func (m *model) checkConfig() {
	name := m.current().name
	if m.check != nil && m.check.host == name && !m.check.failed() {
		return
	}
	m.dropCheck()
	m.check = newConfigCheck(name, m.evaluate(m.repo, m.base, name))
}

func (m *model) install(resume bool) tea.Cmd {
	m.stop()
	if !resume {
		m.checkConfig()
	}
	m.goTo(scrInstall)
	m.stage, m.log, m.elapsed, m.started = stageRead, nil, 0, time.Now()
	ctx, cancel := context.WithCancel(context.Background())
	m.cancel = cancel
	id, send, base := m.attempt, m.send, m.base
	gate := new(atomic.Int32)
	m.gate = gate
	if resume {
		m.stage = stageBuild
		gate.Store(gateErasing)
	}
	job := &installJob{
		repo: m.repo, work: m.cfg.work, user: m.cfg.user, resume: resume, check: m.check,
		host: m.current(), key: m.key, yubikey: m.yubikey, disks: m.current().disks,
		begin: func() bool { return resume || gate.CompareAndSwap(gateOpen, gateErasing) },
		stage: func(s int) { send(stageMsg{id, s}) },
		log:   func(l string) { send(lineMsg{id, l}) },
	}
	for _, k := range m.picks {
		job.devices = append(job.devices, m.drives[k].path)
	}
	run := func() tea.Msg {
		if !resume {
			for i, d := range job.devices {
				job.devices[i] = byID(d)
			}
			if err := job.commit(base); err != nil {
				job.log("error: " + err.Error())
				return finishedMsg{id, err}
			}
		}
		if err := job.run(ctx); err != nil {
			if ctx.Err() == nil {
				job.log("error: " + err.Error())
			}
			return finishedMsg{id, err}
		}
		return finishedMsg{id, nil}
	}
	return tea.Batch(run, m.tick())
}

func (m *model) tick() tea.Cmd {
	id := m.attempt
	return tea.Tick(125*time.Millisecond, func(time.Time) tea.Msg { return tickMsg{id} })
}

func (m *model) Update(msg tea.Msg) (tea.Model, tea.Cmd) {
	switch msg := msg.(type) {
	case tea.WindowSizeMsg:
		m.width, m.height = msg.Width, msg.Height
	case tea.KeyPressMsg:
		return m, m.press(msg)
	case onlineMsg:
		m.busy, m.online, m.wifi, m.iface = "", msg.ok, msg.wifi, msg.iface
		if msg.ok {
			return m, m.fetchRepo()
		}
		m.busy = "No connection yet. Looking for Wi-Fi networks..."
		return m, scan
	case networksMsg:
		m.goTo(scrWifi)
		m.sel, m.networks = 0, msg.list
		if len(msg.list) == 0 {
			m.goTo(scrNet)
			m.message = "Can't reach github.com and cache.nixos.org, and no Wi-Fi networks were found. Plug in a network cable and try again."
		}
	case joinedMsg:
		m.busy = ""
		if msg.err != nil {
			m.message = "Not connected: " + msg.err.Error() + "."
			return m, nil
		}
		return m, m.checkNetwork()
	case repoMsg:
		m.busy = ""
		if msg.err != nil {
			m.message = msg.err.Error()
			return m, nil
		}
		m.repo, m.base, m.hosts, m.sel = msg.repo, msg.base, nil, 0
		for _, n := range msg.names {
			m.hosts = append(m.hosts, host{name: n})
		}
		m.goTo(scrHost)
		return m, m.loadNext()
	case hostMsg:
		for i, h := range m.hosts {
			if h.name == msg.name {
				m.hosts[i] = host(msg)
			}
		}
		if m.screen == scrHost {
			m.message = ""
		}
		return m, m.loadNext()
	case foundMsg:
		if msg.attempt == m.attempt {
			m.yubikey = msg.yubikey
		}
	case pinMsg:
		if msg.attempt == m.attempt {
			m.goTo(scrPIN)
			m.message, m.pinReply = msg.problem, msg.reply
		}
	case touchMsg:
		if msg.attempt == m.attempt && m.screen != scrUpdated && m.screen != scrWrongKey {
			m.goTo(scrTouch)
		}
	case accessMsg:
		if msg.attempt != m.attempt {
			return m, nil
		}
		if msg.err != nil {
			m.goTo(scrWrongKey)
			if !errors.Is(msg.err, errNoMatch) {
				m.message = msg.err.Error()
			}
			return m, nil
		}
		m.key, m.replaced = msg.key, msg.replaced
		m.goTo(scrUpdated)
	case drivesMsg:
		if msg.attempt != m.attempt {
			return m, nil
		}
		m.drives, m.hidden, m.picks = msg.drives, msg.hidden, nil
		if len(m.drives) < len(m.current().disks) || msg.err != nil {
			m.goTo(scrFew)
			return m, nil
		}
		m.chooseDrive(nil)
	case stageMsg:
		if msg.attempt == m.attempt {
			m.stage = max(m.stage, msg.stage)
		}
	case lineMsg:
		if msg.attempt == m.attempt {
			m.log = append(m.log, msg.line)
			if len(m.log) > 200 {
				m.log = slices.Clone(m.log[len(m.log)-100:])
			}
		}
	case finishedMsg:
		if msg.attempt == m.attempt {
			m.goTo(scrDone)
			if msg.err != nil {
				m.goTo(scrFail)
			}
		}
	case tickMsg:
		if msg.attempt == m.attempt && m.screen == scrInstall {
			m.spin++
			m.elapsed = int(time.Since(m.started).Seconds())
			return m, m.tick()
		}
	}
	return m, nil
}

func (m *model) edit(msg tea.KeyPressMsg, limit int) bool {
	if msg.String() == "backspace" {
		if r := []rune(m.typed); len(r) > 0 {
			m.typed = string(r[:len(r)-1])
		}
		return true
	}
	if msg.Text == "" || strings.ContainsFunc(msg.Text, unicode.IsControl) {
		return false
	}
	if len([]rune(m.typed+msg.Text)) <= limit {
		m.typed += msg.Text
		m.message = ""
	}
	return true
}

func (m *model) quit() tea.Cmd {
	m.stop()
	m.dropCheck()
	return tea.Quit
}

func (m *model) press(msg tea.KeyPressMsg) tea.Cmd {
	k := msg.String()
	if k == "ctrl+c" {
		if m.screen == scrInstall {
			k = "q"
		} else {
			return m.quit()
		}
	}

	switch m.screen {
	case scrWifi:
		if m.busy != "" {
			return nil
		}
		if m.passwordOpen {
			switch k {
			case "enter":
				if m.typed == "" {
					return nil
				}
				return m.join(m.typed)
			case "esc":
				m.passwordOpen, m.typed, m.message = false, "", ""
			default:
				m.edit(msg, 63)
			}
			return nil
		}
	case scrPIN:
		switch k {
		case "enter":
			if n := len(m.typed); n < 6 || n > 8 {
				m.message = "The PIN is 6 to 8 characters."
				return nil
			}
			reply, pin := m.pinReply, m.typed
			m.goTo(scrTouch)
			if reply != nil {
				m.pinReply = nil
				reply <- pin
			}
		case "esc":
			m.backToHosts()
		default:
			m.edit(msg, 8)
		}
		return nil
	case scrReview:
		switch k {
		case "enter":
			if m.typed == m.current().name {
				return m.install(false)
			}
			m.message = "That doesn't match. Nothing has been erased."
		case "esc":
			m.chooseDrive(m.picks[:len(m.picks)-1])
		default:
			m.edit(msg, 40)
		}
		return nil
	case scrInstall:
		if k == "q" && m.gate.CompareAndSwap(gateOpen, gateCancelled) {
			m.backToHosts()
		}
		return nil
	}

	if k == "q" {
		return m.quit()
	}
	rows := map[screen]int{scrWifi: len(m.networks), scrHost: len(m.hosts), scrDrives: len(m.drives)}[m.screen]
	if rows > 0 && (k == "up" || k == "down") {
		if k == "up" {
			m.sel += rows - 1
		} else {
			m.sel++
		}
		m.sel %= rows
		m.message = ""
		return nil
	}

	switch m.screen {
	case scrNet:
		switch {
		case m.busy != "":
		case !m.online && k == "r":
			return m.checkNetwork()
		case m.online && k == "enter":
			if len(m.hosts) == 0 {
				return m.fetchRepo()
			}
			m.backToHosts()
		}
	case scrWifi:
		switch k {
		case "r":
			m.busy, m.message = "Looking for Wi-Fi networks...", ""
			return scan
		case "enter":
			if len(m.networks) == 0 {
				return nil
			}
			if m.networks[m.sel].open {
				return m.join("")
			}
			m.passwordOpen, m.typed, m.message = true, "", ""
		}
	case scrHost:
		switch k {
		case "esc":
			m.goTo(scrNet)
		case "enter":
			if len(m.hosts) > 0 {
				return m.selectHost()
			}
		}
	case scrInsert, scrTouch:
		if k == "esc" {
			m.backToHosts()
		}
	case scrUpdated:
		switch k {
		case "esc":
			m.backToHosts()
		case "enter":
			return m.findDrives()
		}
	case scrWrongKey:
		switch k {
		case "esc":
			m.backToHosts()
		case "r":
			return m.unlock()
		}
	case scrDrives:
		switch k {
		case "esc":
			if len(m.picks) == 0 {
				m.backToHosts()
			} else {
				m.chooseDrive(m.picks[:len(m.picks)-1])
			}
		case "enter":
			if used := m.usedFor(m.sel); used != "" {
				m.message = "That drive is already used for " + used + "."
				return nil
			}
			picks := append(slices.Clone(m.picks), m.sel)
			if len(picks) < len(m.current().disks) {
				m.chooseDrive(picks)
				return nil
			}
			m.picks = picks
			m.goTo(scrReview)
		}
	case scrFew:
		switch k {
		case "esc":
			m.backToHosts()
		case "r":
			return m.findDrives()
		}
	case scrFail:
		switch k {
		case "r":
			return m.install(m.stage >= stageBuild)
		case "esc":
			return m.findDrives()
		}
	case scrDone:
		if k == "enter" {
			m.restart = true
			return tea.Quit
		}
	}
	return nil
}

func (m *model) backToHosts() {
	m.stop()
	m.goTo(scrHost)
	m.sel = m.hostIndex
}

func (m *model) join(password string) tea.Cmd {
	n := m.networks[m.sel]
	m.goTo(scrWifi)
	m.busy = "Connecting to " + fit(n.ssid, 40) + "..."
	return func() tea.Msg { return joinedMsg{joinNetwork(n.ssid, password)} }
}

func (m *model) selectHost() tea.Cmd {
	h := m.hosts[m.sel]
	switch {
	case !h.loaded:
		m.message = "Still reading " + h.name + ". Try again in a moment."
		return nil
	case h.err != "" || len(h.disks) == 0:
		return nil
	}
	m.hostIndex, m.picks = m.sel, nil
	m.checkConfig()
	if len(h.secrets) == 0 || h.keyPath == "" {
		m.stop()
		m.key, m.yubikey = nil, yubikey{}
		return m.findDrives()
	}
	return m.unlock()
}

func (m *model) View() tea.View {
	var v tea.View
	v.AltScreen = true
	if m.width < gridWidth || m.height < gridHeight {
		v.SetContent("The installer needs a terminal of at least 80x24.")
		return v
	}
	v.SetContent(m.draw().render(m.width, m.height))
	return v
}
