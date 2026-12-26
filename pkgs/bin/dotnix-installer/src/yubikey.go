package main

import (
	"context"
	"errors"
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"regexp"
	"strings"
	"time"

	"filippo.io/age"
	"filippo.io/age/plugin"
)

const yubicoVendor = "1050"

var (
	serialLine = regexp.MustCompile(`Serial:\s*(\d+)`)
	wrongPIN   = regexp.MustCompile(`Invalid PIN \((\d+) (?:try|tries) remaining`)
	lockedPIN  = regexp.MustCompile(`PIN locked`)
)

type yubikey struct {
	serial     string
	file       []byte
	identities []string
}

func yubikeyPresent() bool {
	paths, _ := filepath.Glob("/sys/bus/usb/devices/*/idVendor")
	for _, p := range paths {
		if v, err := os.ReadFile(p); err == nil && strings.TrimSpace(string(v)) == yubicoVendor {
			return true
		}
	}
	return false
}

func parseYubikey(out []byte) yubikey {
	yk := yubikey{file: out}
	if m := serialLine.FindSubmatch(out); m != nil {
		yk.serial = string(m[1])
	}
	for line := range strings.Lines(string(out)) {
		if line = strings.TrimSpace(line); strings.HasPrefix(line, "AGE-PLUGIN-") {
			yk.identities = append(yk.identities, line)
		}
	}
	return yk
}

func waitForYubikey(ctx context.Context, present func() bool) (yubikey, error) {
	for !present() {
		select {
		case <-ctx.Done():
			return yubikey{}, ctx.Err()
		case <-time.After(500 * time.Millisecond):
		}
	}
	ctx, cancel := context.WithTimeout(ctx, 30*time.Second)
	defer cancel()
	cmd := exec.CommandContext(ctx, "age-plugin-yubikey", "--identity")
	var stderr strings.Builder
	cmd.Stderr = &stderr
	out, err := cmd.Output()
	yk := parseYubikey(out)
	if len(yk.identities) == 0 {
		if err != nil {
			return yk, fmt.Errorf("could not read the YubiKey: %s", lastError(stderr.String(), err))
		}
		return yk, errNoMatch
	}
	return yk, nil
}

type pinError struct{ message string }

func (e pinError) Error() string { return e.message }

type unlocker struct {
	ask   func(problem string) (string, error)
	touch func()

	pin     string
	tried   bool
	problem string
}

func (u *unlocker) ui() *plugin.ClientUI {
	return &plugin.ClientUI{
		DisplayMessage: func(string, string) error { return nil },
		RequestValue: func(_, _ string, _ bool) (string, error) {
			if u.pin == "" {
				pin, err := u.ask(u.problem)
				if err != nil {
					return "", err
				}
				u.pin, u.problem = pin, ""
			}
			u.tried = true
			u.touch()
			return u.pin, nil
		},
		WaitTimer: func(string) { u.touch() },
	}
}

func classify(err error) error {
	if err == nil {
		return nil
	}
	s := err.Error()
	if m := wrongPIN.FindStringSubmatch(s); m != nil {
		if m[1] == "0" {
			return errors.New("the YubiKey PIN is locked")
		}
		plural := "tries"
		if m[1] == "1" {
			plural = "try"
		}
		return pinError{fmt.Sprintf("Wrong PIN. %s %s left before the YubiKey locks.", m[1], plural)}
	}
	if lockedPIN.MatchString(s) {
		return errors.New("the YubiKey PIN is locked")
	}
	return err
}

type retryIdentity struct {
	encoding string
	u        *unlocker
}

func (r *retryIdentity) Unwrap(stanzas []*age.Stanza) ([]byte, error) {
	for {
		r.u.tried = false
		id, err := plugin.NewIdentity(r.encoding, r.u.ui())
		if err != nil {
			return nil, err
		}
		key, err := id.Unwrap(stanzas)
		if errors.Is(err, age.ErrIncorrectIdentity) {
			return nil, age.ErrIncorrectIdentity
		}
		err = classify(err)
		var wrong pinError
		if r.u.tried && errors.As(err, &wrong) {
			r.u.pin, r.u.problem = "", wrong.message
			continue
		}
		return key, err
	}
}

func (yk yubikey) unlock(u *unlocker) []age.Identity {
	var ids []age.Identity
	for _, enc := range yk.identities {
		ids = append(ids, &retryIdentity{enc, u})
	}
	return ids
}
