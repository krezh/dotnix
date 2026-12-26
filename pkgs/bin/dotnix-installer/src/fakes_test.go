package main

import (
	"crypto/aes"
	"crypto/cipher"
	"crypto/rand"
	"crypto/sha256"
	"crypto/sha512"
	"encoding/base64"
	"errors"
	"flag"
	"fmt"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"filippo.io/age"
	"filippo.io/age/plugin"
	"github.com/Mic92/ssh-to-age/bech32"
)

const (
	fakePIN    = "123456"
	fakeSerial = "12345678"
)

func TestMain(m *testing.M) {
	switch filepath.Base(os.Args[0]) {
	case "age-plugin-yubikey":
		os.Exit(fakeYubikey())
	case "make-fixture":
		config, secrets := fixture("otherhost", map[string]string{os.Args[1]: os.Args[2], "note": "hello from the vm"})
		if err := errors.Join(
			os.WriteFile(".sops.yaml", []byte(config), 0o644),
			os.WriteFile("secrets.sops.yaml", []byte(secrets), 0o644),
		); err != nil {
			panic(err)
		}
		os.Exit(0)
	}
	os.Exit(m.Run())
}

func fixedIdentity(seed string) *age.X25519Identity {
	sum := sha256.Sum256([]byte(seed))
	s, err := bech32.Encode("AGE-SECRET-KEY-", sum[:])
	if err != nil {
		panic(err)
	}
	id, err := age.ParseX25519Identity(strings.ToUpper(s))
	if err != nil {
		panic(err)
	}
	return id
}

func yubikeyName() string {
	if n := os.Getenv("FAKE_YUBIKEY"); n != "" {
		return n
	}
	return "yubikey"
}

func yubikeyRecipient(name string) string {
	sum := sha256.Sum256([]byte("public " + name))
	return plugin.EncodeRecipient("yubikey", sum[:])
}

type pinIdentity struct {
	p  *plugin.Plugin
	id age.Identity
}

func (i pinIdentity) Unwrap(stanzas []*age.Stanza) ([]byte, error) {
	key, err := i.id.Unwrap(stanzas)
	if err != nil {
		return nil, err
	}
	pin, err := i.p.RequestValue("Enter PIN for YubiKey with serial "+fakeSerial, true)
	if err != nil {
		return nil, err
	}
	if pin != fakePIN {
		return nil, errors.New("Error { Invalid PIN (2 tries remaining before it is blocked) }")
	}
	return key, nil
}

func fakeYubikey() int {
	p, err := plugin.New("yubikey")
	if err != nil {
		panic(err)
	}
	p.RegisterFlags(nil)
	identity := flag.Bool("identity", false, "")
	flag.Parse()
	name := yubikeyName()
	if *identity {
		fmt.Printf("#       Serial: %s, Slot: 1\n#    Recipient: %s\n%s\n", fakeSerial, yubikeyRecipient(name), plugin.EncodeIdentity("yubikey", []byte(name)))
		return 0
	}
	p.HandleIdentity(func(data []byte) (age.Identity, error) {
		return pinIdentity{p, fixedIdentity(string(data))}, nil
	})
	return p.Main()
}

func seal(key []byte, value, aad string) string {
	block, err := aes.NewCipher(key)
	if err != nil {
		panic(err)
	}
	gcm, err := cipher.NewGCMWithNonceSize(block, 32)
	if err != nil {
		panic(err)
	}
	iv := make([]byte, 32)
	rand.Read(iv)
	out := gcm.Seal(nil, iv, []byte(value), []byte(aad))
	n := len(out) - 16
	b := base64.StdEncoding.EncodeToString
	return fmt.Sprintf("ENC[AES256_GCM,data:%s,iv:%s,tag:%s,type:str]", b(out[:n]), b(iv), b(out[n:]))
}

func fixture(otherHost string, values map[string]string) (config, secrets string) {
	dataKey := make([]byte, 32)
	rand.Read(dataKey)
	user := fixedIdentity("user").Recipient().String()
	other := fixedIdentity("other host").Recipient().String()
	hardware := yubikeyRecipient("yubikey")

	config = fmt.Sprintf(`---
keys:
  - &user_krezh %s
  - &user_krezh_yubikey %s
  - &system_%s %s

creation_rules:
  - path_regex: private/.*\.sops\.ya?ml$
    key_groups:
      - age:
          - *user_krezh
          - *user_krezh_yubikey
  - path_regex: ^[^.].*\.sops\.ya?ml$
    key_groups:
      - age:
          - *user_krezh
          - *user_krezh_yubikey
          - *system_%s
`, user, hardware, otherHost, other, otherHost)

	const modified = "2026-12-20T10:00:00Z"
	var b strings.Builder
	digest := sha512.New()
	for _, k := range []string{"password", "note"} {
		if v, ok := values[k]; ok {
			fmt.Fprintf(&b, "%s: %s\n", k, seal(dataKey, v, k+":"))
			digest.Write([]byte(v))
		}
	}
	b.WriteString("sops:\n    age:\n")
	for _, e := range [][2]string{{user, user}, {hardware, fixedIdentity("yubikey").Recipient().String()}, {other, other}} {
		enc, err := wrapKey(dataKey, e[1])
		if err != nil {
			panic(err)
		}
		b.WriteString("        - enc: |\n")
		for l := range strings.Lines(enc) {
			b.WriteString("            " + l)
		}
		fmt.Fprintf(&b, "          recipient: %s\n", e[0])
	}
	fmt.Fprintf(&b, "    lastmodified: \"%s\"\n    mac: %s\n    unencrypted_suffix: _unencrypted\n    version: 3.13.3\n",
		modified, seal(dataKey, fmt.Sprintf("%X", digest.Sum(nil)), modified))
	return config, b.String()
}
