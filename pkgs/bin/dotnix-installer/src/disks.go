package main

import (
	"encoding/json"
	"errors"
	"fmt"
	"io/fs"
	"os"
	"os/exec"
	"path/filepath"
	"regexp"
	"slices"
	"strconv"
	"strings"
)

const installerLabel = "DOTNIX_INSTALLER"

type drive struct {
	path, model, serial, size, contents string
}

type blockDevice struct {
	Path        string        `json:"path"`
	Type        string        `json:"type"`
	Size        int64         `json:"size"`
	Model       *string       `json:"model"`
	Serial      *string       `json:"serial"`
	ReadOnly    bool          `json:"ro"`
	Label       *string       `json:"label"`
	FSType      *string       `json:"fstype"`
	PartLabel   *string       `json:"partlabel"`
	Mountpoints []*string     `json:"mountpoints"`
	Children    []blockDevice `json:"children"`
}

func (b blockDevice) walk(visit func(blockDevice)) {
	visit(b)
	for _, c := range b.Children {
		c.walk(visit)
	}
}

var (
	virtualDevice = regexp.MustCompile(`^/dev/(zram|ram|fd|nbd|loop)`)
	partPrefix    = regexp.MustCompile(`^disk-[^-]+-`)
)

func text(s *string, fallback string) string {
	if s == nil || strings.TrimSpace(*s) == "" {
		return fallback
	}
	return strings.TrimSpace(*s)
}

func formatSize(bytes int64) string {
	return strings.TrimSuffix(strconv.FormatFloat(float64(bytes)/(1<<30), 'f', 1, 64), ".0") + "G"
}

func parseDrives(data []byte) (drives []drive, hidden []string, err error) {
	var out struct {
		Devices []blockDevice `json:"blockdevices"`
	}
	if err := json.Unmarshal(data, &out); err != nil {
		return nil, nil, err
	}
	for _, d := range out.Devices {
		if d.Type != "disk" || d.Size == 0 || virtualDevice.MatchString(d.Path) {
			continue
		}
		var parts []string
		mounted, installer := false, false
		d.walk(func(b blockDevice) {
			for _, m := range b.Mountpoints {
				if m != nil {
					mounted = true
					installer = installer || *m == "/iso"
				}
			}
			installer = installer || text(b.Label, "") == installerLabel
			name := partPrefix.ReplaceAllString(text(b.PartLabel, text(b.FSType, "")), "")
			if name != "" && !slices.Contains(parts, name) {
				parts = append(parts, name)
			}
		})
		model, size := text(d.Model, "Unknown model"), formatSize(d.Size)
		switch {
		case installer:
			hidden = append(hidden, fmt.Sprintf("%s %s (this installer)", model, size))
		case mounted:
			hidden = append(hidden, fmt.Sprintf("%s %s (in use)", model, size))
		case d.ReadOnly:
			hidden = append(hidden, fmt.Sprintf("%s %s (read-only)", model, size))
		default:
			drives = append(drives, drive{d.Path, model, text(d.Serial, "no serial"), size, strings.Join(parts, ", ")})
		}
	}
	slices.SortStableFunc(drives, func(a, b drive) int { return strings.Compare(a.path, b.path) })
	return drives, hidden, nil
}

func listDrives() ([]drive, []string, error) {
	_ = exec.Command("udevadm", "settle", "--timeout=10").Run()
	out, err := exec.Command("lsblk", "--json", "--bytes", "-o",
		"PATH,TYPE,SIZE,MODEL,SERIAL,RO,LABEL,FSTYPE,PARTLABEL,MOUNTPOINTS").Output()
	if err != nil {
		return nil, nil, fmt.Errorf("lsblk: %w", err)
	}
	return parseDrives(out)
}

var secondaryID = regexp.MustCompile(`^(wwn-|nvme-eui\.|nvme-nvme\.)|_[0-9]$`)

func byID(path string) string {
	links, _ := filepath.Glob("/dev/disk/by-id/*")
	fallback := ""
	for _, link := range links {
		target, err := filepath.EvalSymlinks(link)
		if err != nil || target != path {
			continue
		}
		if !secondaryID.MatchString(filepath.Base(link)) {
			return link
		}
		if fallback == "" {
			fallback = link
		}
	}
	if fallback == "" {
		return path
	}
	return fallback
}

func configuredFor(device string, d drive) bool {
	if !strings.HasPrefix(device, "/dev/disk/by-") {
		return false
	}
	target, err := filepath.EvalSymlinks(device)
	return err == nil && target == d.path
}

func checkDevices(configured, disks []diskSpec, devices []string) error {
	if len(configured) != len(disks) || len(devices) != len(disks) {
		return errors.New("the config has a different number of drives than you picked")
	}
	for i, d := range disks {
		if configured[i].name != d.name || configured[i].device != devices[i] {
			return fmt.Errorf("the config still sets drive %q to %s, not %s", configured[i].name, configured[i].device, devices[i])
		}
	}
	return nil
}

func setDevices(dir string, devices map[string]string) error {
	type edit struct {
		start, end int
		value      string
	}
	contents := map[string][]byte{}
	edits := map[string][]edit{}
	err := filepath.WalkDir(dir, func(path string, d fs.DirEntry, err error) error {
		if err != nil || d.IsDir() || !strings.HasSuffix(path, ".nix") {
			return err
		}
		contents[path], err = os.ReadFile(path)
		return err
	})
	if err != nil {
		return err
	}
	for from, to := range devices {
		if from == to {
			continue
		}
		re := regexp.MustCompile(`\bdevice\s*=\s*"(` + regexp.QuoteMeta(from) + `)"\s*;`)
		found, file, at := 0, "", edit{}
		for path, data := range contents {
			for _, m := range re.FindAllSubmatchIndex(data, -1) {
				found++
				file, at = path, edit{m[2], m[3], to}
			}
		}
		if found == 1 {
			edits[file] = append(edits[file], at)
		}
	}
	for path, list := range edits {
		slices.SortFunc(list, func(a, b edit) int { return b.start - a.start })
		data := string(contents[path])
		for _, e := range list {
			data = data[:e.start] + e.value + data[e.end:]
		}
		if err := os.WriteFile(path, []byte(data), 0o644); err != nil {
			return err
		}
	}
	return nil
}
