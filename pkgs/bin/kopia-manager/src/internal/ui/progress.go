package ui

import (
	"fmt"
	"os"
	"strings"
	"sync"
	"time"

	"charm.land/bubbles/v2/progress"
	"charm.land/lipgloss/v2"
	"github.com/charmbracelet/x/ansi"
)

// SimpleProgressBar is a progress bar using bubbles/progress
type SimpleProgressBar struct {
	prog         progress.Model
	current      int64
	total        int64
	title        string
	startTime    time.Time
	titlePrinted bool
	closed       bool
	lastUpdate   time.Time
	lastPercent  float64
}

// FormatSize formats bytes into human-readable size
func FormatSize(bytes int64) string {
	if bytes < 0 {
		return "-" + FormatSize(-bytes)
	}

	const unit = 1024
	if bytes < unit {
		return fmt.Sprintf("%d B", bytes)
	}

	div, exp := int64(unit), 0
	for n := bytes / unit; n >= unit; n /= unit {
		div *= unit
		exp++
	}

	units := []string{"KB", "MB", "GB", "TB", "PB", "EB"}
	return fmt.Sprintf("%.2f %s", float64(bytes)/float64(div), units[exp])
}

// FormatDuration formats a duration into a human-readable string
func FormatDuration(d time.Duration) string {
	d = d.Round(time.Second)
	h := d / time.Hour
	d -= h * time.Hour
	m := d / time.Minute
	d -= m * time.Minute
	s := d / time.Second

	if h > 0 {
		return fmt.Sprintf("%dh%dm%ds", h, m, s)
	}
	if m > 0 {
		return fmt.Sprintf("%dm%ds", m, s)
	}
	return fmt.Sprintf("%ds", s)
}

// ShortenPath shortens a file path by replacing the home directory with ~
func ShortenPath(path string) string {
	homeDir := os.Getenv("HOME")
	if homeDir == "" {
		return path
	}
	if rest, ok := strings.CutPrefix(path, homeDir); ok && (rest == "" || rest[0] == '/') {
		return "~" + rest
	}
	return path
}

// NewSimpleProgressBar creates a simple progress bar with default settings using bubbles/progress
func NewSimpleProgressBar(title string, total int64) *SimpleProgressBar {
	prog := progress.New(
		progress.WithDefaultBlend(), // Use default color blending
		progress.WithWidth(40),
		progress.WithoutPercentage(), // We'll show our own stats
	)

	return &SimpleProgressBar{
		prog:      prog,
		total:     total,
		title:     title,
		startTime: time.Now(),
	}
}

// Update sets the current progress and redraws the bar
func (spb *SimpleProgressBar) Update(current int64) {
	spb.current = min(current, spb.total)
	spb.draw()
}

func (spb *SimpleProgressBar) printTitle() {
	if spb.titlePrinted {
		return
	}
	hideCursor()
	Println(ProgressTitleStyle.Render(spb.title))
	spb.titlePrinted = true
}

func (spb *SimpleProgressBar) draw() {
	if spb.closed {
		return
	}
	spb.printTitle()
	if !interactive {
		return
	}

	// Calculate percentage
	percent := float64(0)
	if spb.total > 0 {
		percent = float64(spb.current) / float64(spb.total)
	}

	// Throttle updates: only update if enough time has passed or enough progress made
	now := time.Now()
	percentChange := percent - spb.lastPercent
	timeSinceLastUpdate := now.Sub(spb.lastUpdate)

	// Update only if: 1% progress change OR 100ms passed OR first update
	if percentChange < 0.01 && timeSinceLastUpdate < 100*time.Millisecond && !spb.lastUpdate.IsZero() {
		return
	}

	spb.lastUpdate = now
	spb.lastPercent = percent

	// Build info string
	info := fmt.Sprintf("%s / %s", FormatSize(spb.current), FormatSize(spb.total))

	// Calculate speed and ETA
	if elapsed := time.Since(spb.startTime).Seconds(); spb.current > 0 && elapsed > 0 {
		speed := float64(spb.current) / elapsed
		info += fmt.Sprintf(" • %s/s", FormatSize(int64(speed)))

		if spb.current < spb.total {
			eta := time.Duration(float64(spb.total-spb.current)/speed) * time.Second
			info += fmt.Sprintf(" • ETA: %s", FormatDuration(eta))
		}
	}

	// Clear entire line and print progress bar with info
	Printf("\r%s%s %s", ansi.EraseLine(0), spb.prog.ViewAs(percent), ProgressInfoStyle.Render(info))
}

// Finish completes the progress bar and adds a newline
func (spb *SimpleProgressBar) Finish() {
	if spb.closed {
		return
	}
	spb.printTitle()
	spb.closed = true

	info := fmt.Sprintf("%s / %s", FormatSize(spb.total), FormatSize(spb.total))
	if interactive {
		Printf("\r%s%s %s\n", ansi.EraseLine(0), spb.prog.ViewAs(1.0), ProgressInfoStyle.Render(info))
	} else {
		Println(info)
	}
	ShowCursor()
}

// Close ends an unfinished progress bar. It does nothing after Finish.
func (spb *SimpleProgressBar) Close() {
	if spb.closed {
		return
	}
	spb.closed = true
	if interactive && spb.titlePrinted {
		Println()
	}
	ShowCursor()
}

// Spinner represents a simple spinner for indeterminate operations
type Spinner struct {
	message   string
	done      chan struct{}
	running   bool
	mu        sync.Mutex
	startTime time.Time
	frame     int
}

// Spinner frames - simple animated dots
var spinnerFrames = []string{"⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"}

// NewSpinner creates a new spinner with the given message
func NewSpinner(message string) *Spinner {
	return &Spinner{
		message: message,
		done:    make(chan struct{}),
	}
}

// Start begins the spinner animation
func (s *Spinner) Start() {
	s.mu.Lock()
	defer s.mu.Unlock()

	s.startTime = time.Now()
	if s.running || !interactive {
		return
	}
	s.running = true

	hideCursor()
	go s.spin()
}

// spin is the internal goroutine that animates the spinner
func (s *Spinner) spin() {
	ticker := time.NewTicker(100 * time.Millisecond)
	defer ticker.Stop()

	for {
		select {
		case <-s.done:
			return
		case <-ticker.C:
			s.mu.Lock()
			s.frame = (s.frame + 1) % len(spinnerFrames)
			Printf("\r%s%s %s %s", ansi.EraseLine(0),
				SpinnerStyle.Render(spinnerFrames[s.frame]),
				ProgressTitleStyle.Render(s.message),
				ProgressInfoStyle.Render(fmt.Sprintf("(%s)", FormatDuration(time.Since(s.startTime)))))
			s.mu.Unlock()
		}
	}
}

// UpdateMessage updates the spinner message
func (s *Spinner) UpdateMessage(message string) {
	s.mu.Lock()
	s.message = message
	s.mu.Unlock()
}

// Stop stops the spinner
func (s *Spinner) Stop() {
	s.mu.Lock()
	if !s.running {
		s.mu.Unlock()
		return
	}
	s.running = false
	s.mu.Unlock()

	s.done <- struct{}{}
	Print("\r" + ansi.EraseLine(2))
	ShowCursor()
}

// printCompletionMessage formats and prints a completion message with elapsed time
func (s *Spinner) printCompletionMessage(icon, message string, style lipgloss.Style) {
	elapsed := time.Since(s.startTime)
	msg := fmt.Sprintf("%s (%s)", message, FormatDuration(elapsed))
	Printf("%s %s\n", style.Render(icon), ProgressInfoStyle.Render(msg))
}

// Success stops the spinner and prints a success message
func (s *Spinner) Success(message string) {
	s.Stop()
	s.printCompletionMessage("✓", message, SuccessStyle)
}

// Fail stops the spinner and prints an error message
func (s *Spinner) Fail(message string) {
	s.Stop()
	s.printCompletionMessage("✗", message, ErrorStyle)
}
