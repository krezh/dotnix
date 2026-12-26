package main

import (
	"bytes"
	"strconv"
	"strings"
	"sync"
	"testing"
	"time"

	tea "charm.land/bubbletea/v2"
	"github.com/charmbracelet/colorprofile"
)

type look struct {
	r      rune
	fg, bg int
}

type linuxConsole struct {
	t      *testing.T
	cells  [gridHeight][gridWidth]look
	x, y   int
	fg, bg int
	bold   bool

	top, bottom int
}

func (c *linuxConsole) newline() {
	c.x = 0
	if c.y == c.bottom-1 {
		c.scrollUp(c.top)
	} else if c.y < gridHeight-1 {
		c.y++
	}
}

func (c *linuxConsole) erase(y, from, to int) {
	for x := max(0, from); x < min(gridWidth, to); x++ {
		c.cells[y][x] = look{' ', 7, c.bg}
	}
}

func (c *linuxConsole) color(params []int) {
	for _, p := range params {
		switch {
		case p == 0:
			c.fg, c.bg, c.bold = 7, 0, false
		case p == 1:
			c.bold = true
		case p == 22:
			c.bold = false
		case p >= 30 && p <= 37:
			c.fg = p - 30
		case p == 39:
			c.fg = 7
		case p >= 40 && p <= 47:
			c.bg = p - 40
		case p == 49:
			c.bg = 0
		case p >= 90 && p <= 97:
			c.fg, c.bold = p-90, true
		default:
			c.t.Errorf("unhandled color %d", p)
		}
	}
}

func (c *linuxConsole) control(final byte, args string) {
	if strings.ContainsAny(args, "?<>=$ ") {
		if final == 'h' && strings.Contains(args, "1049") {
			for y := range c.cells {
				c.erase(y, 0, gridWidth)
			}
		}
		return
	}
	var params []int
	for a := range strings.SplitSeq(args, ";") {
		n, _ := strconv.Atoi(a)
		params = append(params, n)
	}
	n := max(1, params[0])
	switch final {
	case 'm':
		c.color(params)
	case 'H':
		c.y, c.x = n-1, 0
		if len(params) > 1 {
			c.x = max(1, params[1]) - 1
		}
	case 'A':
		c.y -= n
	case 'B':
		c.y += n
	case 'C', 'a':
		c.x += n
	case 'D':
		c.x -= n
	case 'G', '`':
		c.x = n - 1
	case 'd':
		c.y = n - 1
	case 'X':
		c.erase(c.y, c.x, c.x+n)
	case 'K':
		switch params[0] {
		case 0:
			c.erase(c.y, c.x, gridWidth)
		case 1:
			c.erase(c.y, 0, c.x+1)
		default:
			c.erase(c.y, 0, gridWidth)
		}
	case 'J':
		if params[0] == 0 {
			c.erase(c.y, c.x, gridWidth)
		}
		for y := range c.cells {
			if params[0] == 2 || params[0] == 0 && y > c.y {
				c.erase(y, 0, gridWidth)
			}
		}
	case '@':
		row := c.cells[c.y]
		copy(c.cells[c.y][min(gridWidth, c.x+n):], row[c.x:])
		c.erase(c.y, c.x, c.x+n)
	case 'P':
		row := c.cells[c.y]
		copy(c.cells[c.y][c.x:], row[min(gridWidth, c.x+n):])
		c.erase(c.y, gridWidth-n, gridWidth)
	case 'r':
		c.top, c.bottom = n-1, gridHeight
		if len(params) > 1 {
			c.bottom = params[1]
		}
		c.x, c.y = 0, 0
	case 'S', 'M':
		from := c.top
		if final == 'M' {
			from = c.y
		}
		for range n {
			c.scrollUp(from)
		}
	case 'T', 'L':
		from := c.top
		if final == 'L' {
			from = c.y
		}
		for range n {
			c.scrollDown(from)
		}
	default:
		c.t.Errorf("unhandled sequence %q%c", args, final)
	}
}

func (c *linuxConsole) scrollUp(from int) {
	copy(c.cells[from:c.bottom], c.cells[from+1:c.bottom])
	c.erase(c.bottom-1, 0, gridWidth)
}

func (c *linuxConsole) scrollDown(from int) {
	copy(c.cells[from+1:c.bottom], c.cells[from:c.bottom-1])
	c.erase(from, 0, gridWidth)
}

func (c *linuxConsole) Write(p []byte) (int, error) {
	for s := string(consoleColors(p)); s != ""; {
		if rest, ok := strings.CutPrefix(s, "\x1bM"); ok {
			if c.y == c.top {
				c.scrollDown(c.top)
			} else {
				c.y--
			}
			s = rest
			continue
		}
		if rest, ok := strings.CutPrefix(s, "\x1b["); ok {
			end := strings.IndexFunc(rest, func(r rune) bool { return r >= '@' && r <= '~' })
			c.control(rest[end], rest[:end])
			s = rest[end+1:]
			continue
		}
		r := []rune(s[:min(len(s), 4)])[0]
		s = s[len(string(r)):]
		switch r {
		case '\r':
			c.x = 0
		case '\n':
			c.newline()
		case '\b':
			c.x--
		default:
			if r < ' ' {
				c.t.Errorf("unhandled control %q before %.10q", r, s)
				continue
			}
			if c.x >= gridWidth {
				c.newline()
			}
			fg := c.fg
			if c.bold {
				fg += 8
			}
			c.cells[c.y][c.x] = look{r, fg, c.bg}
			c.x++
		}
	}
	return len(p), nil
}

type sharedConsole struct {
	sync.Mutex
	*linuxConsole
}

func (s *sharedConsole) Write(p []byte) (int, error) {
	s.Lock()
	defer s.Unlock()
	return s.linuxConsole.Write(p)
}

type player struct{ *model }

type change func(*model)

func (p player) Init() tea.Cmd { return nil }

func (p player) Update(msg tea.Msg) (tea.Model, tea.Cmd) {
	if f, ok := msg.(change); ok {
		f(p.model)
	}
	return p, nil
}

func expected(s style) (fg, bg int) {
	fg, bg = 7, 0
	for code := range strings.SplitSeq(string(s), ";") {
		n, _ := strconv.Atoi(code)
		switch {
		case n == 90:
			fg = 8
		case n >= 40:
			bg = n - 40
		case n >= 30:
			fg = n - 30
		}
	}
	return fg, bg
}

func TestLinuxConsoleColors(t *testing.T) {
	m := sample()
	m.goTo(scrNet)
	screenOut := &sharedConsole{linuxConsole: &linuxConsole{t: t, fg: 7, bottom: gridHeight}}
	p := tea.NewProgram(player{m},
		tea.WithOutput(screenOut), tea.WithInput(bytes.NewReader(nil)), tea.WithoutSignals(),
		tea.WithEnvironment([]string{"TERM=linux"}), tea.WithColorProfile(colorprofile.ANSI),
		tea.WithWindowSize(gridWidth, gridHeight))
	done := make(chan error, 1)
	go func() {
		_, err := p.Run()
		done <- err
	}()

	differences := func(g *grid) (diffs []string) {
		screenOut.Lock()
		defer screenOut.Unlock()
		for y := range g {
			for x, want := range g[y] {
				got := screenOut.cells[y][x]
				fg, bg := expected(want.s)
				same := got.r == want.r && got.bg == bg
				if want.r != ' ' {
					same = same && (got.fg == fg || fg%8 != 0 && got.fg%8 == fg%8)
				}
				if !same {
					diffs = append(diffs, strconv.Itoa(y)+","+strconv.Itoa(x)+" "+strconv.QuoteRune(want.r)+" shown as "+strconv.QuoteRune(got.r)+
						" color "+strconv.Itoa(got.fg)+" on "+strconv.Itoa(got.bg))
				}
			}
		}
		return diffs
	}

	for i, f := range []change{
		func(m *model) {},
		func(m *model) { m.goTo(scrWifi); m.sel = 0 },
		func(m *model) { m.sel = 2 },
		func(m *model) { m.passwordOpen, m.typed = true, "abc" },
		func(m *model) { m.goTo(scrHost); m.sel = 0 },
		func(m *model) { m.sel = 2 },
		func(m *model) { m.sel = 3 },
		func(m *model) { m.goTo(scrInsert) },
		func(m *model) { m.goTo(scrPIN); m.yubikey.serial = fakeSerial; m.typed = "123" },
		func(m *model) { m.goTo(scrTouch) },
		func(m *model) { m.goTo(scrUpdated) },
		func(m *model) { m.goTo(scrWrongKey) },
		func(m *model) { m.chooseDrive(nil) },
		func(m *model) { m.sel = 1 },
		func(m *model) { m.chooseDrive([]int{1}) },
		func(m *model) { m.goTo(scrReview); m.picks = []int{0, 1}; m.typed = "tho" },
		func(m *model) { m.typed = "thor" },
		func(m *model) { m.goTo(scrInstall); m.log = []string{"one", "two"} },
		func(m *model) { m.stage, m.spin = stageErase, 1 },
		func(m *model) { m.stage, m.spin = stageBoot, 2 },
		func(m *model) { m.goTo(scrFail); m.log = append(m.log, "error: three") },
		func(m *model) { m.goTo(scrDone) },
		func(m *model) { m.goTo(scrFew); m.drives = m.drives[:1] },
	} {
		want := make(chan *grid, 1)
		p.Send(change(func(m *model) { f(m); want <- m.draw() }))
		var g *grid
		select {
		case g = <-want:
		case err := <-done:
			t.Fatalf("step %d: the program stopped: %v", i, err)
		}
		var diffs []string
		for range 100 {
			time.Sleep(20 * time.Millisecond)
			if diffs = differences(g); len(diffs) == 0 {
				break
			}
		}
		if len(diffs) > 0 {
			t.Errorf("step %d: %d cells look wrong, first: %s", i, len(diffs), diffs[0])
		}
	}
	p.Quit()
	if err := <-done; err != nil {
		t.Fatal(err)
	}
}
