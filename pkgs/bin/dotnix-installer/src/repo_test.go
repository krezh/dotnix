package main

import (
	"encoding/json"
	"fmt"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func nixText(t *testing.T, dir string) string {
	t.Helper()
	var all strings.Builder
	err := filepath.WalkDir(dir, func(path string, d os.DirEntry, err error) error {
		if err != nil || d.IsDir() || !strings.HasSuffix(path, ".nix") {
			return err
		}
		all.WriteString(read(t, path))
		return nil
	})
	if err != nil {
		t.Fatal(err)
	}
	return all.String()
}

func TestRepoHosts(t *testing.T) {
	repo := os.Getenv("DOTNIX_REPO")
	if repo == "" {
		t.Skip("DOTNIX_REPO is not set")
	}
	var hosts map[string]json.RawMessage
	if err := json.Unmarshal([]byte(read(t, repo, "hosts.json")), &hosts); err != nil {
		t.Fatal(err)
	}
	installable := 0
	for name, data := range hosts {
		t.Run(name, func(t *testing.T) {
			h, err := parseHost(name, data)
			if err != nil {
				t.Fatal(err)
			}
			if h.kind == "" {
				t.Error("no description")
			}
			if len(h.disks) == 0 {
				t.Skip("no drives in the config")
			}
			installable++
			if h.home == "" {
				t.Error("no home folder for the user")
			}
			if len(h.secrets) > 0 && (h.keyPath == "" || h.ageKeyFile == "") {
				t.Errorf("secrets without a key: host key %q, age key file %q", h.keyPath, h.ageKeyFile)
			}
			if h.nixSource != "" && !strings.HasPrefix(h.keyPath, "/persist/") {
				t.Errorf("the host key %q would be lost after a restart", h.keyPath)
			}

			dir := t.TempDir()
			if err := os.CopyFS(dir, os.DirFS(filepath.Join(repo, "hosts", name))); err != nil {
				t.Fatal(err)
			}
			devices := map[string]string{}
			for i, d := range h.disks {
				if d.holds == "" || !strings.HasPrefix(d.device, "/dev/") {
					t.Errorf("drive %s: device %q holds %q", d.name, d.device, d.holds)
				}
				devices[d.device] = fmt.Sprintf("/dev/disk/by-id/test-%d", i)
			}
			if len(devices) != len(h.disks) {
				t.Error("two drives use the same device")
			}
			if err := setDevices(dir, devices); err != nil {
				t.Fatal(err)
			}
			text := nixText(t, dir)
			for from, to := range devices {
				if strings.Count(text, `"`+to+`"`) != 1 {
					t.Errorf("could not replace %s in modules/hosts/%s", from, name)
				}
			}
		})
	}
	if installable == 0 {
		t.Error("no host can be installed")
	}
}
