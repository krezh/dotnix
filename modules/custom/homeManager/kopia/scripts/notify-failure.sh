#!/usr/bin/env bash
set -euo pipefail

ICON="$1"
UNIT="$2"

notify-send --app-name="Kopia" --icon="$ICON" --urgency=critical \
  "Kopia" "❌ $UNIT failed. See: journalctl --user -u $UNIT -u kopia-init"
