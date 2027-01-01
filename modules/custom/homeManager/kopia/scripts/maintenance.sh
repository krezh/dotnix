#!/usr/bin/env bash
set -euo pipefail

CONFIG_FILE="$1"
PASSWORD_FILE="$2"

KOPIA_PASSWORD="$(cat "$PASSWORD_FILE")"
export KOPIA_PASSWORD

echo "Running full maintenance..."
kopia maintenance run --full --safety=full --config-file="$CONFIG_FILE"
echo "Maintenance completed successfully"
