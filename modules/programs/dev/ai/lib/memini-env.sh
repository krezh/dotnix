#!/usr/bin/env bash
export MEMINI_BASE_URL=https://memini.plexuz.xyz
export MEMINI_REQUIRE_HTTPS=1
export MEMINI_HOME="personal/krezh"
export INFISICAL_DISABLE_UPDATE_CHECK=true
if ! MEMINI_API_KEY="$(infisical secrets --env default --path /Kubernetes/DexTek/Memini get MEMINI_API_KEY --plain --telemetry false </dev/null)" || [ -z "$MEMINI_API_KEY" ]; then
  echo "memini: failed to fetch MEMINI_API_KEY from Infisical, not starting. Run 'infisical login' and try again." >&2
  exit 1
elif [[ $MEMINI_API_KEY == *[![:graph:]]* ]]; then
  echo "memini: Infisical returned something that is not a valid MEMINI_API_KEY, not starting. Run 'infisical login' and try again." >&2
  exit 1
fi
export MEMINI_API_KEY
