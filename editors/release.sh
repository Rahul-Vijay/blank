#!/usr/bin/env bash
# Check a build number or publish a completed editor build to the editors release.
set -euo pipefail

release=editors
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$(dirname "$here")"

fetch_existing() {
  mkdir -p "$1"
  local assets
  if assets="$(gh release view "$release" --json assets --jq '.assets[].name' 2>/dev/null)" &&
    grep -qx editors.json <<<"$assets"; then
    gh release download "$release" --pattern editors.json --dir "$1" --clobber
  fi
}

case "${1:-}" in
  check)
    build="${2:?the build number is required}"
    fetch_existing previous
    if [ -f previous/editors.json ]; then
      python3 "$here/editors_list.py" check "$build" previous/editors.json
    else
      python3 "$here/editors_list.py" check "$build"
    fi
    ;;
  publish)
    build="${2:?the build number is required}"
    fetch_existing previous
    if [ -f previous/editors.json ]; then
      python3 "$here/editors_list.py" write "$build" dist dist/editors.json previous/editors.json
    else
      python3 "$here/editors_list.py" write "$build" dist dist/editors.json
    fi
    if ! gh release view "$release" >/dev/null 2>&1; then
      gh release create "$release" \
        --title "Editors" \
        --latest=false \
        --notes "Editor programs Blank downloads on first use."
    fi
    shopt -s nullglob
    programs=(dist/*.gz)
    if ((${#programs[@]})); then
      gh release upload "$release" "${programs[@]}" --clobber
    fi
    gh release upload "$release" \
      "$here/NOTICE.md" "$here/LICENSE-MIT" "$here/LICENSE-APACHE" --clobber
    gh release upload "$release" dist/editors.json --clobber
    ;;
  *)
    echo "usage: $0 check BUILD | publish BUILD" >&2
    exit 2
    ;;
esac
