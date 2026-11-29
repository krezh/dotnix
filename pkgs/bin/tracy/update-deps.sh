#!/usr/bin/env bash
set -euo pipefail

src=$1
out=$2

declare -A seen=()
entries=()

add() {
  local name=$1 owner=$2 repo=$3 rev=$4
  [[ -n ${seen[$name]:-} ]] && return
  seen[$name]=1

  local fetched path hash
  fetched=$(nix flake prefetch --json "github:$owner/$repo/$rev")
  path=$(jq -r .storePath <<<"$fetched")
  hash=$(jq -r .hash <<<"$fetched")
  entries+=("$(jq -n --arg name "$name" --arg owner "$owner" --arg repo "$repo" --arg rev "$rev" --arg hash "$hash" \
    '{name: $name, owner: $owner, repo: $repo, rev: $rev, hash: $hash}')")

  [[ -f $path/CMakeLists.txt ]] || return 0
  local spec
  while read -r spec; do
    local slug=${spec%%[@#]*} tag
    if [[ $spec == *"#"* ]]; then
      tag=${spec##*#}
    else
      tag=v${spec##*@}
    fi
    add "${slug##*/}" "${slug%%/*}" "${slug##*/}" "$tag"
  done < <(grep -oP 'CPMAddPackage\(\s*"gh:\K[^"]+' "$path/CMakeLists.txt" || true)
}

while read -r name slug tag; do
  add "$name" "${slug%%/*}" "${slug##*/}" "$tag"
done < <(awk '
  /CPMAddPackage\(/ { block = 1; name = repo = tag = version = ""; next }
  block && $1 == "NAME" { name = $2 }
  block && $1 == "GITHUB_REPOSITORY" { repo = $2 }
  block && $1 == "GIT_TAG" { tag = $2 }
  block && $1 == "VERSION" { version = $2 }
  block && $1 == ")" { print name, repo, (tag != "" ? tag : "v" version); block = 0 }
' "$src/cmake/vendor.cmake")

printf '%s\n' "${entries[@]}" | jq -s 'sort_by(.name)' >"$out"
