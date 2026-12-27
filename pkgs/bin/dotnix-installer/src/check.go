package main

import (
	"context"
	"errors"
	"fmt"
	"io"
	"sync"
)

type configCheck struct {
	host   string
	cancel context.CancelFunc
	done   chan struct{}
	err    error

	mu    sync.Mutex
	lines []string
	log   func(string)
}

func newConfigCheck(host string, run func(ctx context.Context, log func(string)) error) *configCheck {
	ctx, cancel := context.WithCancel(context.Background())
	c := &configCheck{host: host, cancel: cancel, done: make(chan struct{})}
	go func() {
		defer cancel()
		c.err = run(ctx, c.add)
		close(c.done)
	}()
	return c
}

func evalConfig(repo, base, host string) func(context.Context, func(string)) error {
	return func(ctx context.Context, log func(string)) error {
		return runCommand(ctx, io.Discard, log, "nix", "--extra-experimental-features", "nix-command flakes", "eval", "--raw",
			"git+file://"+repo+"?rev="+base+"#nixosConfigurations."+host+".config.system.build.toplevel.drvPath")
	}
}

func (c *configCheck) add(line string) {
	c.mu.Lock()
	defer c.mu.Unlock()
	if c.log != nil {
		c.log(line)
		return
	}
	c.lines = append(c.lines, line)
}

func (c *configCheck) finished() bool {
	select {
	case <-c.done:
		return true
	default:
		return false
	}
}

func (c *configCheck) failed() bool {
	return c.finished() && c.err != nil
}

func (c *configCheck) wait(ctx context.Context, log func(string)) error {
	c.mu.Lock()
	for _, l := range c.lines {
		log(l)
	}
	c.lines, c.log = nil, log
	c.mu.Unlock()
	defer func() {
		c.mu.Lock()
		c.log = nil
		c.mu.Unlock()
	}()
	if !c.finished() {
		log("Checking " + c.host + "'s config. This can take a few minutes...")
	}
	select {
	case <-ctx.Done():
		return ctx.Err()
	case <-c.done:
	}
	if errors.Is(c.err, context.Canceled) {
		return errors.New("the config check was stopped")
	}
	if c.err != nil {
		return fmt.Errorf("could not read %s's config: %w", c.host, c.err)
	}
	return nil
}
