package main

import (
	"os"
	"regexp"
	"slices"
	"strings"
)

var colorCodes = regexp.MustCompile(`\x1b\[([0-9;]+)m`)

type console struct{ *os.File }

func (c console) Write(p []byte) (int, error) {
	if _, err := c.File.Write(consoleColors(p)); err != nil {
		return 0, err
	}
	return len(p), nil
}

func (c console) WriteString(s string) (int, error) {
	return c.Write([]byte(s))
}

func consoleColors(p []byte) []byte {
	return colorCodes.ReplaceAllFunc(p, func(seq []byte) []byte {
		codes := strings.Split(string(seq[2:len(seq)-1]), ";")
		foreground := slices.ContainsFunc(codes, func(c string) bool { return len(c) == 2 && c[0] == '3' })
		if !foreground && !slices.Contains(codes, "22") {
			return seq
		}
		codes = slices.DeleteFunc(codes, func(c string) bool { return c == "22" })
		return []byte("\x1b[" + strings.Join(append([]string{"22"}, codes...), ";") + "m")
	})
}
