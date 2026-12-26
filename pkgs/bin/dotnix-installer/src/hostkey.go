package main

import (
	"crypto/ed25519"
	"crypto/rand"
	"encoding/pem"
	"fmt"

	"filippo.io/age"
	sshage "github.com/Mic92/ssh-to-age"
	"golang.org/x/crypto/ssh"
)

type hostKey struct {
	private   []byte
	public    []byte
	recipient string
	identity  age.Identity
}

func newHostKey(host string) (*hostKey, error) {
	pub, priv, err := ed25519.GenerateKey(rand.Reader)
	if err != nil {
		return nil, err
	}
	comment := "Hostkey for " + host
	block, err := ssh.MarshalPrivateKey(priv, comment)
	if err != nil {
		return nil, err
	}
	sshPub, err := ssh.NewPublicKey(pub)
	if err != nil {
		return nil, err
	}
	key := &hostKey{private: pem.EncodeToMemory(block)}
	line := ssh.MarshalAuthorizedKey(sshPub)
	key.public = fmt.Appendf(nil, "%s %s\n", line[:len(line)-1], comment)

	secret, recipient, err := sshage.SSHPrivateKeyToAge(key.private, nil)
	if err != nil {
		return nil, fmt.Errorf("convert host key: %w", err)
	}
	key.recipient = *recipient
	key.identity, err = age.ParseX25519Identity(*secret)
	return key, err
}
