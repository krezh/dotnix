package main

import (
	"context"
	_ "embed"
	"encoding/json"
	"fmt"
	"maps"
	"os/exec"
	"regexp"
	"slices"
	"strings"
)

type partition struct {
	Size       string  `json:"size"`
	Type       string  `json:"type"`
	Mountpoint *string `json:"mountpoint"`
}

type diskSpec struct {
	name, device, holds string
}

type host struct {
	name, kind string
	loaded     bool
	err        string
	disks      []diskSpec
	secrets    []string
	keyPath    string
	ageKeyFile string
	home       string
	uid        int
	nixSource  string
}

//go:embed host.nix
var hostExpr string

var storeSource = regexp.MustCompile(`^/nix/store/[^/]+/`)

func holds(parts map[string]partition) string {
	names := slices.Sorted(maps.Keys(parts))
	rank := func(n string) int {
		p := parts[n]
		switch {
		case p.Type == "EF00" || p.Type == "EF02":
			return 0
		case p.Size == "100%":
			return 2
		}
		return 1
	}
	slices.SortStableFunc(names, func(a, b string) int { return rank(a) - rank(b) })
	if len(names) == 1 && parts[names[0]].Size == "100%" {
		where := names[0]
		if m := parts[names[0]].Mountpoint; m != nil {
			where = *m
		}
		return where + " (whole drive)"
	}
	var out []string
	for _, n := range names {
		switch size := parts[n].Size; size {
		case "100%":
			out = append(out, n+" (rest)")
		case "", "0":
			out = append(out, n)
		default:
			out = append(out, n+" "+size)
		}
	}
	return strings.Join(out, ", ")
}

func parseHost(name string, data []byte) (host, error) {
	var raw struct {
		Kind  string `json:"kind"`
		Disks map[string]struct {
			Device     string               `json:"device"`
			Partitions map[string]partition `json:"partitions"`
		} `json:"disks"`
		Secrets    []string `json:"secrets"`
		KeyPaths   []string `json:"keyPaths"`
		AgeKeyFile string   `json:"ageKeyFile"`
		Home       string   `json:"home"`
		UID        int      `json:"uid"`
		NixSource  string   `json:"nixSource"`
	}
	h := host{name: name, loaded: true}
	if err := json.Unmarshal(data, &raw); err != nil {
		return h, err
	}
	h.kind, h.ageKeyFile, h.home, h.uid, h.nixSource = raw.Kind, raw.AgeKeyFile, raw.Home, raw.UID, raw.NixSource
	for _, n := range slices.Sorted(maps.Keys(raw.Disks)) {
		d := raw.Disks[n]
		h.disks = append(h.disks, diskSpec{n, d.Device, holds(d.Partitions)})
	}
	for _, s := range raw.Secrets {
		h.secrets = append(h.secrets, storeSource.ReplaceAllString(s, ""))
	}
	slices.Sort(h.secrets)
	h.secrets = slices.Compact(h.secrets)
	if len(raw.KeyPaths) > 0 {
		h.keyPath = raw.KeyPaths[0]
		for _, p := range raw.KeyPaths {
			if strings.HasPrefix(p, "/persist/") {
				h.keyPath = p
			}
		}
	}
	return h, nil
}

func nixEval(ctx context.Context, args ...string) ([]byte, error) {
	cmd := exec.CommandContext(ctx, "nix", append([]string{"--extra-experimental-features", "nix-command flakes", "eval", "--json"}, args...)...)
	var stderr strings.Builder
	cmd.Stderr = &stderr
	out, err := cmd.Output()
	if err != nil {
		return nil, fmt.Errorf("%s", lastError(stderr.String(), err))
	}
	return out, nil
}

func lastError(stderr string, err error) string {
	lines := strings.Split(strings.TrimSpace(ansiCodes.ReplaceAllString(stderr, "")), "\n")
	for _, l := range slices.Backward(lines) {
		if strings.Contains(l, "error:") {
			return strings.TrimSpace(l)
		}
	}
	if last := strings.TrimSpace(lines[len(lines)-1]); last != "" {
		return last
	}
	return err.Error()
}

func hostNames(ctx context.Context, repo string) ([]string, error) {
	out, err := nixEval(ctx, "git+file://"+repo+"#nixosConfigurations", "--apply", "builtins.attrNames")
	if err != nil {
		return nil, err
	}
	var names []string
	return names, json.Unmarshal(out, &names)
}

func loadHost(ctx context.Context, repo, name, user string) host {
	out, err := nixEval(ctx, "git+file://"+repo+"#nixosConfigurations."+name, "--apply", fmt.Sprintf("(%s) %q", hostExpr, user))
	if err != nil {
		return host{name: name, loaded: true, err: err.Error()}
	}
	h, err := parseHost(name, out)
	if err != nil {
		h.err = err.Error()
	}
	return h
}
