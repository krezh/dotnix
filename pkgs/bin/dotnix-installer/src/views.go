package main

import (
	"fmt"
	"strings"
)

type hint struct{ key, label string }

var steps = []string{"Network", "Host", "YubiKey", "Drives", "Review", "Install"}

var stageNames = [stageCount]string{
	"Read host config",
	"Erase and partition drives",
	"Download and build system",
	"Install bootloader",
}

var stageFailures = [stageCount]string{
	"Failed while reading the host config.",
	"Failed while erasing and partitioning the drives.",
	"Failed while downloading and building the system.",
	"Failed while installing the bootloader.",
}

func (s screen) step() int {
	switch s {
	case scrNet, scrWifi:
		return 0
	case scrHost:
		return 1
	case scrInsert, scrPIN, scrTouch, scrUpdated, scrWrongKey:
		return 2
	case scrDrives, scrFew:
		return 3
	case scrReview:
		return 4
	}
	return 5
}

func window(sel, total, size int) (from, to int) {
	if total <= size {
		return 0, total
	}
	from = min(max(0, sel-size/2), total-size)
	return from, from + size
}

func pick(on bool, a, b style) style {
	if on {
		return a
	}
	return b
}

func pointer(on bool) string {
	if on {
		return "► "
	}
	return "  "
}

func plural(n int, word string) string {
	if n == 1 {
		return fmt.Sprintf("%d %s", n, word)
	}
	return fmt.Sprintf("%d %ss", n, word)
}

func (m *model) draw() *grid {
	g := newGrid()
	switch m.screen {
	case scrNet:
		m.drawNet(g)
	case scrWifi:
		m.drawWifi(g)
	case scrHost:
		m.drawHosts(g)
	case scrInsert, scrPIN, scrTouch, scrUpdated, scrWrongKey:
		m.drawYubikey(g)
	case scrDrives:
		m.drawDrives(g)
	case scrFew:
		m.drawFew(g)
	case scrReview:
		m.drawReview(g)
	case scrInstall:
		m.drawInstall(g)
	case scrFail:
		m.drawFail(g)
	case scrDone:
		m.drawDone(g)
	}

	g.put(2, 0, "dotnix installer", bold)
	x := 30
	for i, s := range steps {
		g.put(x, 0, s, pick(i == m.screen.step(), blueB, dim))
		x += len(s) + 2
	}
	rule := strings.Repeat("─", gridWidth)
	g.put(0, 1, rule, dim)
	g.put(0, 22, rule, dim)
	x = 2
	for _, h := range m.hints() {
		g.put(x, 23, h.key, bold)
		x += len([]rune(h.key)) + 1
		if h.label != "" {
			g.put(x, 23, h.label, dim)
			x += len(h.label) + 3
		}
	}
	return g
}

func (m *model) hints() []hint {
	move := []hint{{"↑", ""}, {"↓", "choose"}}
	switch m.screen {
	case scrNet:
		if m.busy != "" {
			return []hint{{"q", "quit"}}
		}
		if !m.online {
			return []hint{{"r", "try again"}, {"q", "quit"}}
		}
		return []hint{{"Enter", "continue"}, {"q", "quit"}}
	case scrWifi:
		if m.busy != "" {
			return nil
		}
		if m.passwordOpen {
			return []hint{{"Enter", "connect"}, {"Esc", "cancel"}}
		}
		return append(move, hint{"Enter", "connect"}, hint{"r", "scan again"}, hint{"q", "quit"})
	case scrHost:
		return append(move, hint{"Enter", "select"}, hint{"Esc", "back"}, hint{"q", "quit"})
	case scrInsert:
		return []hint{{"Esc", "back"}, {"q", "quit"}}
	case scrPIN:
		return []hint{{"Enter", "unlock"}, {"Esc", "back"}}
	case scrTouch:
		return []hint{{"Esc", "back"}}
	case scrUpdated:
		return []hint{{"Enter", "choose drives"}, {"Esc", "back"}, {"q", "quit"}}
	case scrWrongKey:
		return []hint{{"r", "try again"}, {"Esc", "back"}, {"q", "quit"}}
	case scrDrives:
		return append(move, hint{"Enter", "select"}, hint{"Esc", "back"}, hint{"q", "quit"})
	case scrFew:
		return []hint{{"r", "scan again"}, {"Esc", "back"}, {"q", "quit"}}
	case scrReview:
		return []hint{{"Enter", "erase and install"}, {"Esc", "back"}}
	case scrInstall:
		if m.stage < stageErase {
			return []hint{{"q", "cancel"}}
		}
		return nil
	case scrFail:
		return []hint{{"r", "try again"}, {"Esc", "change drives"}, {"q", "quit"}}
	case scrDone:
		return []hint{{"Enter", "restart"}, {"q", "quit to shell"}}
	}
	return nil
}

func (m *model) drawNet(g *grid) {
	g.put(2, 3, "Network", bold)
	switch {
	case m.online:
		g.put(2, 5, "Connected", green)
		how := "by cable"
		if m.wifi {
			how = "by Wi-Fi"
		}
		if m.iface != "" {
			how += " (" + m.iface + ")"
		}
		g.put(12, 5, how, plain)
		g.put(2, 7, "github.com and cache.nixos.org are reachable.", dim)
	case m.busy != "":
		g.put(2, 5, m.busy, plain)
	}
	if m.online && m.busy != "" {
		g.put(2, 9, m.busy, plain)
	}
	for i, l := range wrap(m.message, 74) {
		g.put(2, 11+i, l, yellow)
	}
}

func (m *model) drawWifi(g *grid) {
	g.put(2, 3, "Choose a Wi-Fi network", bold)
	g.put(2, 4, "No cable connection was found.", yellow)
	from, to := window(m.sel, len(m.networks), 6)
	for i := from; i < to; i++ {
		n, y, on := m.networks[i], 6+i-from, i == m.sel
		if on {
			g.bar(y)
		}
		g.put(3, y, pointer(on)+fit(n.ssid, 30), pick(on, selected, plain))
		g.put(36, y, n.strength(), pick(on, selected, dim))
		security := "secured"
		if n.open {
			security = "open"
		}
		g.put(48, y, security, pick(on, selected, dim))
	}
	if len(m.networks) == 0 && m.busy == "" {
		g.put(2, 6, "No networks found.", dim)
	}
	if m.passwordOpen {
		g.box(2, 12, 56, 5, fit("Password for "+m.networks[m.sel].ssid, 50))
		g.put(5, 14, stars(m.typed, 48)+"_", plain)
	}
	switch {
	case m.busy != "":
		g.put(2, 18, m.busy, dim)
	case m.message != "":
		g.put(2, 18, fit(m.message, 74), yellow)
	}
}

func stars(s string, n int) string {
	return strings.Repeat("*", min(n, len([]rune(s))))
}

func (m *model) drawHosts(g *grid) {
	g.put(2, 3, "Which host do you want to install?", bold)
	from, to := window(m.sel, len(m.hosts), 5)
	for i := from; i < to; i++ {
		h, y, on := m.hosts[i], 5+i-from, i == m.sel
		if on {
			g.bar(y)
		}
		unusable := h.loaded && len(h.disks) == 0
		g.put(3, y, pointer(on)+fit(h.name, 14), pick(on, selected, pick(unusable, dim, plain)))
		g.put(20, y, fit(h.kind, 15), pick(on, selected, dim))
		status := plural(len(h.disks), "drive")
		switch {
		case !h.loaded:
			status = "reading..."
		case h.err != "":
			status = "can't be read"
		case unusable:
			status = "no drive layout"
		}
		g.put(36, y, status, pick(on, selected, dim))
	}
	if len(m.hosts) == 0 {
		return
	}
	h := m.hosts[m.sel]
	rows := max(1, len(h.disks))
	if h.err != "" {
		rows = 3
	}
	rows = min(rows, 5)
	g.box(2, 11, 76, rows+4, h.name)
	switch {
	case !h.loaded:
		g.put(5, 13, "Reading its config...", dim)
	case h.err != "":
		for i, l := range wrap(h.err, 70) {
			if i < rows {
				g.put(5, 13+i, l, yellow)
			}
		}
	case len(h.disks) == 0:
		g.put(5, 13, "This host can't be installed from here.", yellow)
	default:
		for i, d := range h.disks[:rows] {
			g.put(5, 13+i, fit(d.name, 11), blue)
			g.put(17, 13+i, fit(d.holds, 59), plain)
		}
	}
	if m.message != "" {
		g.put(2, 20, fit(m.message, 74), yellow)
	}
}

func (m *model) drawYubikey(g *grid) {
	h := m.current()
	g.put(2, 3, "Give "+h.name+" access to your secrets", bold)
	g.put(2, 4, "Your YubiKey opens them, so the new host key can be added.", dim)
	found := func() {
		g.put(2, 7, "Found", green)
		label := "YubiKey"
		if m.yubikey.serial != "" {
			label += ", serial " + m.yubikey.serial
		}
		g.put(9, 7, label, plain)
	}
	switch m.screen {
	case scrInsert:
		if m.yubikey.serial != "" {
			found()
			g.put(2, 9, "Reading it...", dim)
			return
		}
		g.put(2, 7, "Plug in your YubiKey.", blue)
		g.put(2, 9, "Waiting for it to appear...", dim)
	case scrPIN:
		found()
		g.box(2, 9, 40, 5, "YubiKey PIN")
		g.put(5, 11, stars(m.typed, 8)+"_", plain)
		if m.message != "" {
			g.put(2, 15, fit(m.message, 74), yellow)
		}
	case scrTouch:
		found()
		g.put(2, 9, "Touch your YubiKey now.", blueB)
		g.put(2, 11, "The light on it is blinking.", dim)
	case scrUpdated:
		added := "as system_" + h.name
		if m.replaced {
			added += ", replacing the old one"
		}
		for i, r := range [][2]string{
			{"New host key created", h.keyPath},
			{"Host key added to .sops.yaml", added},
			{"Secrets updated", h.name + " can now decrypt them by itself"},
		} {
			g.put(2, 7+i*3, "done", green)
			g.put(9, 7+i*3, r[0], plain)
			g.put(9, 8+i*3, r[1], dim)
		}
		g.put(2, 17, "You can unplug the YubiKey. Nothing has been erased or pushed.", plain)
	case scrWrongKey:
		if m.message == "" {
			g.put(2, 7, "This YubiKey can't open your secrets.", yellow)
			g.put(2, 9, "It is not one of the keys listed in .sops.yaml.", plain)
			g.put(2, 11, "Plug in another YubiKey and try again. Nothing has been changed.", plain)
			return
		}
		g.put(2, 7, "Your secrets could not be updated.", yellow)
		lines := wrap(m.message, 74)
		for i, l := range lines[:min(6, len(lines))] {
			g.put(2, 9+i, l, plain)
		}
		g.put(2, 16, "Nothing has been changed.", plain)
	}
}

func (m *model) drawHidden(g *grid, y int) {
	if len(m.hidden) > 0 {
		g.put(2, y, fit("Not shown: "+strings.Join(m.hidden, ", "), 76), dim)
	}
}

func (d drive) has(empty, prefix string) string {
	if d.contents == "" {
		return empty
	}
	return prefix + d.contents
}

func (m *model) drawDrives(g *grid) {
	disks := m.current().disks
	want := disks[len(m.picks)]
	g.put(2, 3, fmt.Sprintf("Which drive should be %q?", want.name), bold)
	g.put(2, 4, fit("It will hold: "+want.holds, 76), dim)
	if len(disks) > 1 {
		g.put(62, 3, fmt.Sprintf("Drive %d of %d", len(m.picks)+1, len(disks)), dim)
	}
	from, to := window(m.sel, len(m.drives), 3)
	for i := from; i < to; i++ {
		d, y, on := m.drives[i], 6+(i-from)*3, i == m.sel
		if on {
			g.bar(y)
			g.bar(y + 1)
		}
		used := m.usedFor(i)
		main := pick(on, selected, pick(used != "", dim, plain))
		g.put(3, y, pointer(on)+fit(d.model, 28), main)
		g.put(34, y, d.size, main)
		tag, st := "", green
		if used != "" {
			tag, st = "used for "+used, yellow
		} else if m.configured(want.device, d) {
			tag = "set in config"
		}
		g.put(77-len(tag), y, tag, pick(on, selected, st))
		g.put(5, y+1, fit(d.serial, 28), pick(on, selected, dim))
		g.put(34, y+1, fit(d.has("empty", "has "), 43), pick(on, selected, dim))
	}
	if len(m.drives) > 3 {
		g.put(2, 15, fmt.Sprintf("Showing %d-%d of %d drives", from+1, to, len(m.drives)), dim)
	}
	m.drawHidden(g, 16)
	if m.message != "" {
		g.put(2, 18, fit(m.message, 74), yellow)
	}
}

func (m *model) drawFew(g *grid) {
	h := m.current()
	g.put(2, 3, "Not enough drives", bold)
	was := "were"
	if len(m.drives) == 1 {
		was = "was"
	}
	found := fmt.Sprintf("only %d %s found.", len(m.drives), was)
	if len(m.drives) == 0 {
		found = "none were found."
	}
	g.put(2, 5, fmt.Sprintf("%s needs %s, but %s", h.name, plural(len(h.disks), "drive"), found), yellow)
	y := 7
	for _, d := range m.drives[:min(6, len(m.drives))] {
		g.put(5, y, fit(d.model, 28), plain)
		g.put(34, y, d.size, plain)
		y++
	}
	if len(m.drives) > 0 {
		y++
	}
	g.put(2, y, "Connect another drive and scan again, or go back and pick another host.", plain)
	m.drawHidden(g, y+2)
}

func (m *model) drawReview(g *grid) {
	g.put(2, 3, " EVERYTHING ON THESE DRIVES WILL BE ERASED ", danger)
	gap := 3
	if len(m.picks) == 3 {
		gap = 2
	} else if len(m.picks) > 3 {
		gap = 1
	}
	disks := m.current().disks
	for i, k := range m.picks {
		d, y := m.drives[k], 5+i*gap
		if y > 11 {
			g.put(2, 11, fmt.Sprintf("and %d more", len(m.picks)-i+1), red)
			break
		}
		g.put(2, y, fit(disks[i].name, 11), blue)
		g.put(14, y, fit(d.model, 30), plain)
		g.put(45, y, d.size, plain)
		if gap > 1 {
			g.put(14, y+1, fit(d.serial, 30), dim)
			g.put(45, y+1, fit(d.has("empty", "erases "), 33), pick(d.contents == "", dim, red))
		}
	}
	if left := len(m.drives) - len(m.picks); left > 0 {
		g.put(2, 12, plural(left, "other drive")+" won't be touched.", green)
	}
	name := m.current().name
	g.box(2, 14, 50, 5, "Type '"+name+"' to continue")
	g.put(5, 16, m.typed+"_", pick(m.typed == name, green, plain))
	if m.message != "" {
		g.put(2, 20, fit(m.message, 74), yellow)
	}
}

func (m *model) drawLog(g *grid, y, rows int, errors bool) {
	g.box(2, y, 76, rows+2, "Log")
	type row struct {
		text string
		st   style
	}
	var shown []row
	failed := false
	for _, l := range m.log[max(0, len(m.log)-rows):] {
		failed = failed || strings.Contains(l, "error:")
		if !errors {
			shown = append(shown, row{fit(l, 72), dim})
			continue
		}
		for _, part := range wrap(l, 72) {
			shown = append(shown, row{part, pick(failed, red, dim)})
		}
	}
	for i, r := range shown[max(0, len(shown)-rows):] {
		g.put(4, y+1+i, r.text, r.st)
	}
}

func (m *model) drawInstall(g *grid) {
	g.put(2, 3, "Installing "+m.current().name, bold)
	g.put(64, 3, fmt.Sprintf("Time %02d:%02d", m.elapsed/60, m.elapsed%60), dim)
	for i, s := range stageNames {
		switch {
		case i < m.stage:
			g.put(3, 5+i, "done", green)
			g.put(11, 5+i, s, plain)
		case i == m.stage:
			g.put(3, 5+i, "now  "+string(`|/-\`[m.spin%4]), blue)
			g.put(11, 5+i, s, bold)
		default:
			g.put(3, 5+i, "-", dim)
			g.put(11, 5+i, s, dim)
		}
	}
	if m.stage < stageErase {
		g.put(2, 11, "Nothing has been erased yet. You can still cancel.", green)
	} else {
		g.put(2, 11, "Writing to the drives. Don't turn the computer off.", yellow)
	}
	m.drawLog(g, 13, 6, false)
}

func (m *model) drawFail(g *grid) {
	g.put(2, 3, "Install stopped", redB)
	g.put(2, 5, stageFailures[min(m.stage, stageCount-1)], plain)
	if m.stage < stageErase {
		g.put(2, 6, "Nothing was erased.", green)
	} else {
		g.put(2, 6, "The drives you picked have been erased.", red)
	}
	m.drawLog(g, 8, 5, true)
	g.put(2, 16, "Full log: "+logPath, dim)
	kept := "Your host and drive choices are kept if you try again."
	if m.stage >= stageBuild {
		kept = "Your choices and everything already downloaded are kept if you try again."
	}
	g.put(2, 18, kept, plain)
}

func (m *model) drawDone(g *grid) {
	name := m.current().name
	g.put(2, 3, name+" is installed", greenB)
	g.put(2, 5, "One commit is waiting in ~/dotnix on the new system:", plain)
	rows := [][2]string{{"disk.nix", "the drives you picked"}}
	if m.key != nil {
		rows = [][2]string{
			{".sops.yaml", "the new host key"},
			{"secrets files", "now open with the new host key"},
			rows[0],
		}
	}
	for i, r := range rows {
		g.put(4, 7+i, r[0], blue)
		g.put(20, 7+i, r[1], plain)
	}
	g.put(2, 11, "Push it after you log in.", yellowB)
	if m.key == nil {
		g.put(2, 16, "Remove the installer drive, then restart.", plain)
		return
	}
	for i, l := range wrap("Until then, don't update "+name+" from GitHub: the secrets there don't include its new key yet.", 62) {
		g.put(2, 12+i, l, plain)
	}
	g.put(2, 16, "Remove the installer drive, then restart.", plain)
}
