package main

import (
	"bytes"
	"context"
	"errors"
	"fmt"
	"io"
	"io/fs"
	"os"
	"path/filepath"
	"reflect"
	"regexp"
	"slices"
	"strings"

	"filippo.io/age"
	"filippo.io/age/armor"
	"go.yaml.in/yaml/v3"
)

var errNoMatch = errors.New("no identity can open the secrets")

func child(n *yaml.Node, key string) *yaml.Node {
	if n == nil || n.Kind != yaml.MappingNode {
		return nil
	}
	for i := 0; i+1 < len(n.Content); i += 2 {
		if n.Content[i].Value == key {
			return n.Content[i+1]
		}
	}
	return nil
}

func parseRoot(data []byte) (*yaml.Node, error) {
	var doc yaml.Node
	if err := yaml.Unmarshal(data, &doc); err != nil {
		return nil, err
	}
	if len(doc.Content) != 1 || doc.Content[0].Kind != yaml.MappingNode {
		return nil, errors.New("not a YAML mapping")
	}
	return doc.Content[0], nil
}

type insertion struct {
	after int
	text  string
}

func insertLines(lines []string, ins []insertion) []string {
	slices.SortStableFunc(ins, func(a, b insertion) int { return b.after - a.after })
	for _, i := range ins {
		lines = slices.Insert(lines, i.after, i.text)
	}
	return lines
}

func scalar(n *yaml.Node) string {
	if n.Kind == yaml.AliasNode {
		return n.Alias.Value
	}
	return n.Value
}

func ruleFor(root *yaml.Node, file string) (*yaml.Node, error) {
	rules := child(root, "creation_rules")
	if rules == nil {
		return nil, errors.New(".sops.yaml has no creation_rules")
	}
	for _, rule := range rules.Content {
		pattern := child(rule, "path_regex")
		if pattern == nil {
			return rule, nil
		}
		re, err := regexp.Compile(pattern.Value)
		if err != nil {
			return nil, err
		}
		if re.MatchString(file) {
			return rule, nil
		}
	}
	return nil, fmt.Errorf("no rule in .sops.yaml covers %s", file)
}

func ruleRecipients(rule *yaml.Node) (*yaml.Node, error) {
	groups := child(rule, "key_groups")
	if groups == nil || len(groups.Content) != 1 {
		return nil, errors.New("expected exactly one key group in the .sops.yaml rule")
	}
	list := child(groups.Content[0], "age")
	if list == nil || len(list.Content) == 0 || list.Style&yaml.FlowStyle != 0 {
		return nil, errors.New("expected a list of age keys in the .sops.yaml rule")
	}
	return list, nil
}

func addRecipient(config []byte, host, recipient string, files []string) (out []byte, old string, err error) {
	root, err := parseRoot(config)
	if err != nil {
		return nil, "", fmt.Errorf(".sops.yaml: %w", err)
	}
	keys := child(root, "keys")
	if keys == nil || len(keys.Content) == 0 {
		return nil, "", errors.New(".sops.yaml has no keys list")
	}
	anchor := "system_" + host
	lines := strings.Split(string(config), "\n")
	var ins []insertion

	for _, k := range keys.Content {
		if k.Anchor == anchor {
			old = k.Value
			lines[k.Line-1] = strings.Replace(lines[k.Line-1], old, recipient, 1)
		}
	}
	if old == "" {
		last := keys.Content[len(keys.Content)-1]
		indent := strings.Repeat(" ", keys.Column-1)
		ins = append(ins, insertion{last.Line, fmt.Sprintf("%s- &%s %s", indent, anchor, recipient)})
	}

	done := map[*yaml.Node]bool{}
	for _, file := range files {
		rule, err := ruleFor(root, file)
		if err != nil {
			return nil, "", err
		}
		if done[rule] {
			continue
		}
		done[rule] = true
		list, err := ruleRecipients(rule)
		if err != nil {
			return nil, "", err
		}
		if slices.ContainsFunc(list.Content, func(n *yaml.Node) bool {
			return n.Kind == yaml.AliasNode && n.Value == anchor
		}) {
			continue
		}
		last := list.Content[len(list.Content)-1]
		indent := strings.Repeat(" ", list.Column-1)
		ins = append(ins, insertion{last.Line, indent + "- *" + anchor})
	}

	out = []byte(strings.Join(insertLines(lines, ins), "\n"))
	root, err = parseRoot(out)
	if err != nil {
		return nil, "", fmt.Errorf(".sops.yaml after the change: %w", err)
	}
	for _, file := range files {
		rule, err := ruleFor(root, file)
		if err != nil {
			return nil, "", err
		}
		list, err := ruleRecipients(rule)
		if err != nil {
			return nil, "", err
		}
		if !slices.ContainsFunc(list.Content, func(n *yaml.Node) bool { return scalar(n) == recipient }) {
			return nil, "", fmt.Errorf("could not add the host key for %s", file)
		}
	}
	return out, old, nil
}

func ageEntries(root *yaml.Node) (*yaml.Node, error) {
	list := child(child(root, "sops"), "age")
	if list == nil || list.Kind != yaml.SequenceNode || len(list.Content) == 0 || list.Style&yaml.FlowStyle != 0 {
		return nil, errors.New("no age keys in the file")
	}
	return list, nil
}

func unwrapKey(enc string, ids ...age.Identity) ([]byte, error) {
	r, err := age.Decrypt(armor.NewReader(strings.NewReader(enc)), ids...)
	var noMatch *age.NoIdentityMatchError
	if errors.As(err, &noMatch) {
		return nil, errNoMatch
	}
	if err != nil {
		return nil, err
	}
	return io.ReadAll(r)
}

func wrapKey(key []byte, recipient string) (string, error) {
	to, err := age.ParseX25519Recipient(recipient)
	if err != nil {
		return "", err
	}
	var buf bytes.Buffer
	a := armor.NewWriter(&buf)
	w, err := age.Encrypt(a, to)
	if err != nil {
		return "", err
	}
	if _, err := w.Write(key); err != nil {
		return "", err
	}
	if err := errors.Join(w.Close(), a.Close()); err != nil {
		return "", err
	}
	return buf.String(), nil
}

func hardwareRecipient(r string) bool {
	return strings.HasPrefix(r, "age1yubikey1") || strings.HasPrefix(r, "age1tag1") || strings.HasPrefix(r, "age1tagpq1")
}

func withoutAge(data []byte) (any, error) {
	var v map[string]any
	if err := yaml.Unmarshal(data, &v); err != nil {
		return nil, err
	}
	if s, ok := v["sops"].(map[string]any); ok {
		delete(s, "age")
	}
	return v, nil
}

func rekey(data []byte, old string, key *hostKey, ids []age.Identity) ([]byte, error) {
	root, err := parseRoot(data)
	if err != nil {
		return nil, err
	}
	list, err := ageEntries(root)
	if err != nil {
		return nil, err
	}

	var dataKey []byte
	for _, e := range list.Content {
		enc, recipient := child(e, "enc"), child(e, "recipient")
		if enc == nil || recipient == nil || !hardwareRecipient(recipient.Value) {
			continue
		}
		dataKey, err = unwrapKey(enc.Value, ids...)
		if err == nil {
			break
		}
		if !errors.Is(err, errNoMatch) {
			return nil, err
		}
	}
	if dataKey == nil {
		return nil, errNoMatch
	}

	wrapped, err := wrapKey(dataKey, key.recipient)
	if err != nil {
		return nil, err
	}

	lines := strings.Split(string(data), "\n")
	end := len(lines)
	if lines[end-1] == "" {
		end--
	}
	sops := child(root, "sops")
	for i := 0; i+1 < len(sops.Content); i += 2 {
		if l := sops.Content[i].Line; l > list.Line {
			end = min(end, l-1)
		}
	}
	for i := 0; i+1 < len(root.Content); i += 2 {
		if l := root.Content[i].Line; l > list.Line {
			end = min(end, l-1)
		}
	}

	first := list.Content[0].Line - 1
	out := slices.Clone(lines[:first])
	for i, e := range list.Content {
		stop := end
		if i+1 < len(list.Content) {
			stop = list.Content[i+1].Line - 1
		}
		r := child(e, "recipient")
		if r != nil && (r.Value == old && old != "" || r.Value == key.recipient) {
			continue
		}
		out = append(out, lines[e.Line-1:stop]...)
	}
	pad := strings.Repeat(" ", list.Content[0].Column-1)
	dash := strings.Repeat(" ", list.Column-1) + "-" + strings.Repeat(" ", list.Content[0].Column-list.Column-1)
	encLines := []string{"enc: |"}
	for l := range strings.Lines(wrapped) {
		encLines = append(encLines, pad+"    "+strings.TrimRight(l, "\n"))
	}
	if list.Content[0].Content[0].Value == "recipient" {
		out = append(out, dash+"recipient: "+key.recipient, pad+encLines[0])
		out = append(out, encLines[1:]...)
	} else {
		out = append(out, dash+encLines[0])
		out = append(out, encLines[1:]...)
		out = append(out, pad+"recipient: "+key.recipient)
	}
	out = append(out, lines[end:]...)
	result := []byte(strings.Join(out, "\n"))
	return result, checkRekey(data, result, old, dataKey, key)
}

func checkRekey(before, after []byte, old string, dataKey []byte, key *hostKey) error {
	a, err := withoutAge(before)
	if err != nil {
		return err
	}
	b, err := withoutAge(after)
	if err != nil {
		return fmt.Errorf("after the change: %w", err)
	}
	if !reflect.DeepEqual(a, b) {
		return errors.New("the change would have altered more than the keys")
	}
	beforeRoot, err := parseRoot(before)
	if err != nil {
		return err
	}
	afterRoot, err := parseRoot(after)
	if err != nil {
		return err
	}
	was, err := ageEntries(beforeRoot)
	if err != nil {
		return err
	}
	now, err := ageEntries(afterRoot)
	if err != nil {
		return err
	}
	kept := map[string]string{}
	for _, e := range now.Content {
		kept[child(e, "recipient").Value] = child(e, "enc").Value
	}
	for _, e := range was.Content {
		r := child(e, "recipient").Value
		if r != old && r != key.recipient && kept[r] != child(e, "enc").Value {
			return errors.New("the change would have altered another key")
		}
	}
	got, err := unwrapKey(kept[key.recipient], key.identity)
	if err != nil {
		return fmt.Errorf("the new host key cannot open the file: %w", err)
	}
	if !bytes.Equal(got, dataKey) {
		return errors.New("the new host key opens the wrong data key")
	}
	return nil
}

func filesWithRecipient(repo, recipient string) ([]string, error) {
	var files []string
	if recipient == "" {
		return nil, nil
	}
	err := filepath.WalkDir(repo, func(path string, d fs.DirEntry, err error) error {
		if err != nil {
			return err
		}
		if d.IsDir() {
			if d.Name() == ".git" {
				return filepath.SkipDir
			}
			return nil
		}
		name := d.Name()
		if name == ".sops.yaml" || !strings.HasSuffix(name, ".sops.yaml") && !strings.HasSuffix(name, ".sops.yml") {
			return nil
		}
		data, err := os.ReadFile(path)
		if err != nil {
			return err
		}
		if bytes.Contains(data, []byte(recipient)) {
			rel, err := filepath.Rel(repo, path)
			if err != nil {
				return err
			}
			files = append(files, rel)
		}
		return nil
	})
	return files, err
}

func grantAccess(ctx context.Context, repo, host string, files []string, key *hostKey, ids []age.Identity) error {
	configPath := filepath.Join(repo, ".sops.yaml")
	config, err := os.ReadFile(configPath)
	if err != nil {
		return err
	}
	updated, old, err := addRecipient(config, host, key.recipient, files)
	if err != nil {
		return err
	}
	previous, err := filesWithRecipient(repo, old)
	if err != nil {
		return err
	}
	all := slices.Concat(files, previous)
	slices.Sort(all)
	all = slices.Compact(all)

	results := map[string][]byte{}
	for _, file := range all {
		data, err := os.ReadFile(filepath.Join(repo, file))
		if err != nil {
			return err
		}
		if results[file], err = rekey(data, old, key, ids); err != nil {
			return fmt.Errorf("%s: %w", file, err)
		}
	}
	if ctx.Err() != nil {
		return ctx.Err()
	}
	for file, data := range results {
		if err := os.WriteFile(filepath.Join(repo, file), data, 0o644); err != nil {
			return err
		}
	}
	return os.WriteFile(configPath, updated, 0o644)
}
