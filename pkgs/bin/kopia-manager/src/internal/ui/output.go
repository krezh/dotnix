package ui

import (
	"fmt"
	"os"

	"charm.land/lipgloss/v2"
	"github.com/charmbracelet/x/ansi"
	"github.com/charmbracelet/x/term"
)

var interactive = term.IsTerminal(os.Stdout.Fd())

// Print writes to stdout, dropping the styling the output does not support
func Print(v ...any) {
	_, _ = lipgloss.Print(v...)
}

func Println(v ...any) {
	_, _ = lipgloss.Println(v...)
}

func Printf(format string, v ...any) {
	_, _ = lipgloss.Printf(format, v...)
}

func hideCursor() {
	if interactive {
		fmt.Print(ansi.HideCursor)
	}
}

// ShowCursor makes the cursor visible again after a spinner or progress bar
func ShowCursor() {
	if interactive {
		fmt.Print(ansi.ShowCursor)
	}
}
