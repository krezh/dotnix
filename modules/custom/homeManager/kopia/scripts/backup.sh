#!/usr/bin/env bash
set -euo pipefail

BACKUP_NAME="$1"
CONFIG_FILE="$2"
PASSWORD_FILE="$3"
JSON_CONFIG="$4"
REPO_PATH="$5"
REQUIRE_MOUNT="${6:-false}"
ICON="${7:-kopia}"

KOPIA_PASSWORD="$(cat "$PASSWORD_FILE")"
export KOPIA_PASSWORD
KOPIA_PARALLEL=8

policy_value() {
  jq -r "$1 | if . == null then \"inherit\" else . end" "$JSON_CONFIG"
}

mapfile -t BACKUP_PATHS < <(jq -r '.paths[]' "$JSON_CONFIG")
mapfile -t EXCLUDES < <(jq -r '.exclude[]?' "$JSON_CONFIG")

KOPIA_POLICY_ARGS=(
  "--compression=$(policy_value .compression)"
  "--keep-daily=$(policy_value .retentionPolicy.keepDaily)"
  "--keep-weekly=$(policy_value .retentionPolicy.keepWeekly)"
  "--keep-monthly=$(policy_value .retentionPolicy.keepMonthly)"
  "--keep-annual=$(policy_value .retentionPolicy.keepAnnual)"
  "--keep-hourly=$(policy_value .retentionPolicy.keepHourly)"
  "--keep-latest=$(policy_value .retentionPolicy.keepLatest)"
  "--ignore-identical-snapshots=$(policy_value .retentionPolicy.ignoreIdenticalSnapshots)"
)
for pattern in "${EXCLUDES[@]}"; do
  if [[ -n "$pattern" ]]; then
    KOPIA_POLICY_ARGS+=("--add-ignore=$pattern")
  fi
done

if [[ "$REQUIRE_MOUNT" == "true" ]]; then
  if ! mountpoint -q "$REPO_PATH"; then
    echo "ERROR: Repository path '$REPO_PATH' is not a mount point" >&2
    exit 1
  fi
  echo "Mount point check passed: $REPO_PATH"
fi

kopia policy set --clear-ignore --config-file="$CONFIG_FILE" "${BACKUP_PATHS[@]}"
kopia policy set "${KOPIA_POLICY_ARGS[@]}" --config-file="$CONFIG_FILE" "${BACKUP_PATHS[@]}"
kopia snapshot create "${BACKUP_PATHS[@]}" \
  --description="Automated backup: $BACKUP_NAME" \
  --tags="type:automated,name:$BACKUP_NAME" \
  --config-file="$CONFIG_FILE" \
  --parallel="$KOPIA_PARALLEL"

notify-send --app-name="Kopia" --icon="$ICON" --transient -t 5000 \
  "Kopia Backup" "✅ Backup completed successfully: $BACKUP_NAME" \
  || echo "WARNING: Could not send notification" >&2
