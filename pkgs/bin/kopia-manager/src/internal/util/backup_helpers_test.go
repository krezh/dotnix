package util

import (
	"testing"
	"time"
)

func TestParseDateTime(t *testing.T) {
	old := time.Local
	time.Local = time.FixedZone("test", 2*60*60)
	t.Cleanup(func() { time.Local = old })

	for value, want := range map[string]time.Time{
		"2024-01-31":           time.Date(2024, 1, 31, 0, 0, 0, 0, time.Local),
		"2024-01-31T10:00:00":  time.Date(2024, 1, 31, 10, 0, 0, 0, time.Local),
		"2024-01-31T10:00:00Z": time.Date(2024, 1, 31, 10, 0, 0, 0, time.UTC),
	} {
		got, err := ParseDateTime(value)
		if err != nil {
			t.Fatal(err)
		}
		if !got.Equal(want) {
			t.Errorf("%s: got %v, want %v", value, got, want)
		}
	}

	if _, err := ParseDateTime("yesterday"); err == nil {
		t.Error("expected an error for an invalid date")
	}
}
