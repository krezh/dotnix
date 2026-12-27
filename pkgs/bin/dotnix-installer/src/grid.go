package main

import (
	"strings"
)

const (
	gridWidth  = 80
	gridHeight = 24
)

type style string

const (
	plain    style = ""
	dim      style = "90"
	blue     style = "34"
	green    style = "32"
	red      style = "31"
	yellow   style = "33"
	bold     style = "1"
	blueB    style = "1;34"
	greenB   style = "1;32"
	redB     style = "1;31"
	yellowB  style = "1;33"
	selected style = "30;44"
	danger   style = "30;41"
)

type cell struct {
	r rune
	s style
}

type grid [gridHeight][gridWidth]cell

func newGrid() *grid {
	g := &grid{}
	for y := range g {
		for x := range g[y] {
			g[y][x].r = ' '
		}
	}
	return g
}

func (g *grid) put(x, y int, s string, st style) {
	for _, r := range s {
		if y < 0 || y >= gridHeight || x >= gridWidth {
			return
		}
		if r < ' ' {
			r = ' '
		}
		if x >= 0 {
			g[y][x] = cell{r, st}
		}
		x++
	}
}

func (g *grid) bar(y int) {
	g.put(2, y, strings.Repeat(" ", gridWidth-4), selected)
}

func (g *grid) box(x, y, w, h int, title string) {
	line := strings.Repeat("─", w-2)
	g.put(x, y, "┌"+line+"┐", dim)
	for i := 1; i < h-1; i++ {
		g.put(x, y+i, "│", dim)
		g.put(x+w-1, y+i, "│", dim)
	}
	g.put(x, y+h-1, "└"+line+"┘", dim)
	if title != "" {
		g.put(x+2, y, " "+title+" ", bold)
	}
}

func (g *grid) text() []string {
	lines := make([]string, gridHeight)
	for y := range g {
		var b strings.Builder
		for _, c := range g[y] {
			b.WriteRune(c.r)
		}
		lines[y] = b.String()
	}
	return lines
}

func (g *grid) render(width, height int) string {
	left := strings.Repeat(" ", max(0, (width-gridWidth)/2))
	var b strings.Builder
	b.WriteString(strings.Repeat("\n", max(0, (height-gridHeight)/2)))
	for y := range g {
		if y > 0 {
			b.WriteByte('\n')
		}
		b.WriteString(left)
		current := plain
		for _, c := range g[y] {
			if c.s != current {
				b.WriteString("\x1b[0m")
				if c.s != plain {
					b.WriteString("\x1b[" + string(c.s) + "m")
				}
				current = c.s
			}
			b.WriteRune(c.r)
		}
		if current != plain {
			b.WriteString("\x1b[0m")
		}
	}
	return b.String()
}

func fit(s string, n int) string {
	r := []rune(strings.ReplaceAll(s, "\t", "  "))
	if len(r) <= n {
		return string(r)
	}
	return string(r[:n-3]) + "..."
}

func wrap(s string, n int) []string {
	var lines []string
	cur := ""
	for _, w := range strings.Fields(s) {
		for r := []rune(w); len(r) > n; r = []rune(w) {
			if cur != "" {
				lines = append(lines, cur)
				cur = ""
			}
			lines = append(lines, string(r[:n]))
			w = string(r[n:])
		}
		if cur != "" && len([]rune(cur))+1+len([]rune(w)) > n {
			lines = append(lines, cur)
			cur = ""
		}
		if cur != "" {
			cur += " "
		}
		cur += w
	}
	if cur != "" {
		lines = append(lines, fit(cur, n))
	}
	return lines
}
