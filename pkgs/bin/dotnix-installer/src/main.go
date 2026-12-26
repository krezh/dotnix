package main

import (
	"flag"
	"fmt"
	"os"
	"os/exec"
	"strings"
	"syscall"

	tea "charm.land/bubbletea/v2"
)

func run() error {
	var cfg config
	var check string
	flag.StringVar(&cfg.repoURL, "repo", "https://github.com/krezh/dotnix.git", "git repository with the host configs")
	flag.StringVar(&cfg.user, "user", "krezh", "user whose home gets the repository")
	flag.StringVar(&check, "check", "https://github.com,https://cache.nixos.org", "comma-separated URLs that must be reachable")
	flag.Parse()
	cfg.check = strings.Split(check, ",")

	if os.Geteuid() != 0 {
		sudo, err := exec.LookPath("sudo")
		if err != nil {
			return fmt.Errorf("run this as root")
		}
		self, err := os.Executable()
		if err != nil {
			return err
		}
		return syscall.Exec(sudo, append([]string{"sudo", "PATH=" + os.Getenv("PATH"), self}, os.Args[1:]...), os.Environ())
	}

	work, err := os.MkdirTemp("/run", "dotnix-installer-")
	if err != nil {
		return err
	}
	defer os.RemoveAll(work)
	cfg.work = work

	m := newModel(cfg)
	var options []tea.ProgramOption
	if os.Getenv("TERM") == "linux" {
		options = append(options, tea.WithOutput(console{os.Stdout}))
	}
	p := tea.NewProgram(m, options...)
	m.send = p.Send
	if _, err := p.Run(); err != nil {
		return err
	}
	if m.restart {
		return exec.Command("systemctl", "reboot").Run()
	}
	return nil
}

func main() {
	if err := run(); err != nil {
		fmt.Fprintln(os.Stderr, "error:", err)
		os.Exit(1)
	}
}
