package main

import (
	"bufio"
	"context"
	"errors"
	"net/http"
	"os"
	"os/exec"
	"slices"
	"strconv"
	"strings"
	"time"
)

type network struct {
	ssid   string
	signal int
	open   bool
}

func (n network) strength() string {
	switch {
	case n.signal >= 60:
		return "strong"
	case n.signal >= 35:
		return "medium"
	}
	return "weak"
}

func reachable(ctx context.Context, urls []string) bool {
	client := &http.Client{Timeout: 8 * time.Second}
	for _, url := range urls {
		req, err := http.NewRequestWithContext(ctx, http.MethodHead, url, nil)
		if err != nil {
			return false
		}
		resp, err := client.Do(req)
		if err != nil {
			return false
		}
		resp.Body.Close()
	}
	return true
}

func defaultInterface() (name string, wifi bool) {
	f, err := os.Open("/proc/net/route")
	if err != nil {
		return "", false
	}
	defer f.Close()
	for s := bufio.NewScanner(f); s.Scan(); {
		fields := strings.Fields(s.Text())
		if len(fields) > 1 && fields[1] == "00000000" {
			_, err := os.Stat("/sys/class/net/" + fields[0] + "/wireless")
			return fields[0], err == nil
		}
	}
	return "", false
}

func splitTerse(line string) []string {
	var fields []string
	var cur strings.Builder
	for i := 0; i < len(line); i++ {
		switch {
		case line[i] == '\\' && i+1 < len(line):
			i++
			cur.WriteByte(line[i])
		case line[i] == ':':
			fields = append(fields, cur.String())
			cur.Reset()
		default:
			cur.WriteByte(line[i])
		}
	}
	return append(fields, cur.String())
}

func parseNetworks(out string) []network {
	var nets []network
	for line := range strings.Lines(out) {
		f := splitTerse(strings.TrimRight(line, "\n"))
		if len(f) != 3 || f[0] == "" {
			continue
		}
		signal, _ := strconv.Atoi(f[1])
		n := network{f[0], signal, f[2] == "" || f[2] == "--"}
		if i := slices.IndexFunc(nets, func(o network) bool { return o.ssid == n.ssid }); i >= 0 {
			nets[i].signal = max(nets[i].signal, n.signal)
			continue
		}
		nets = append(nets, n)
	}
	slices.SortStableFunc(nets, func(a, b network) int { return b.signal - a.signal })
	return nets
}

func scanNetworks() ([]network, error) {
	_ = exec.Command("systemctl", "start", "NetworkManager").Run()
	out, err := exec.Command("nmcli", "--terse", "--fields", "SSID,SIGNAL,SECURITY", "device", "wifi", "list", "--rescan", "yes").Output()
	if err != nil {
		return nil, errors.New("could not scan for Wi-Fi networks")
	}
	return parseNetworks(string(out)), nil
}

func joinNetwork(ssid, password string) error {
	args := []string{"--wait", "30", "device", "wifi", "connect", ssid}
	if password != "" {
		args = append(args, "password", password)
	}
	out, err := exec.Command("nmcli", args...).CombinedOutput()
	if err == nil {
		return nil
	}
	if strings.Contains(string(out), "ecrets were required") {
		return errors.New("wrong password")
	}
	return errors.New("could not connect")
}
