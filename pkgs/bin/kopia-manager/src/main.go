package main

import (
	"os"
	"os/signal"
	"syscall"

	"kopia-manager/cmd"
	"kopia-manager/internal/ui"

	"charm.land/log/v2"
)

func main() {
	signals := make(chan os.Signal, 1)
	signal.Notify(signals, os.Interrupt, syscall.SIGTERM)
	go func() {
		<-signals
		ui.ShowCursor()
		os.Exit(130)
	}()

	if err := cmd.Execute(); err != nil {
		log.Fatal("Command failed", "error", err)
	}
}
