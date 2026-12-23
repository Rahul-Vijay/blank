#!/usr/bin/env bash
# Make the Mac downloads, write and sign the updates list, or publish a Blank release.
set -euo pipefail

repo="runblank/blank"
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
fail() {
  printf 'Releasing Blank: %s\n' "$*" >&2
  exit 1
}
usage() {
  printf '%s\n' 'Usage:' '  packaging/release.sh mac <version> --sign "<signing identity>" --notary-key <.p8 file> --notary-key-id <id> --notary-issuer <id>' >&2
}
need_value() {
  [ "$#" -ge 2 ] && [ -n "$2" ] || fail "Missing a value for $1."
}
require_gh() {
  command -v gh >/dev/null 2>&1 || fail "The GitHub program gh is not installed."
}
cleanup_work() {
  local status=$?
  if [ -n "${work:-}" ] && [ -d "$work" ]; then
    rm -rf "$work"
  fi
  return "$status"
}
release_mac() {
  require_gh
  command -v lipo >/dev/null 2>&1 || fail "The lipo program is needed to check the Mac program, and it is not on this computer."
  local tag="v$version" runs run_info run_id status conclusion rest is_draft work binary archs
  local has_arm64=0 has_x86_64=0 arch dmg zip
  local -a arch_list=()
  runs="$(gh run list --repo "$repo" --workflow release.yml --event push --limit 50 --json databaseId,status,conclusion,headBranch,createdAt)" ||
    fail "Could not ask GitHub for the release build of $tag."
  run_info="$(printf '%s' "$runs" | python3 -c '
import json, sys
runs = [run for run in json.load(sys.stdin) if run.get("headBranch") == sys.argv[1]]
runs.sort(key=lambda run: run.get("createdAt") or "", reverse=True)
if runs:
    print("%s\t%s\t%s" % (runs[0].get("databaseId", ""), runs[0].get("status", ""), runs[0].get("conclusion") or ""))
' "$tag")" || fail "Could not read the release build list for $tag."
  [ -n "$run_info" ] || fail "There is no release build for tag $tag."
  run_id="${run_info%%$'\t'*}"
  rest="${run_info#*$'\t'}"
  status="${rest%%$'\t'*}"
  conclusion="${rest#*$'\t'}"
  [ "$status" = "completed" ] || fail "The release build for tag $tag has not finished yet."
  [ "$conclusion" = "success" ] || fail "The release build for tag $tag did not succeed."
  if ! gh release view "$tag" --repo "$repo" --json isDraft >/dev/null 2>&1; then
    fail "There is no draft release for tag $tag."
  fi
  is_draft="$(gh release view "$tag" --repo "$repo" --json isDraft --jq '.isDraft')" ||
    fail "Could not read the release for tag $tag."
  [ "$is_draft" = "true" ] || fail "The release for tag $tag is not a draft."
  work="$(mktemp -d)" || fail "Could not make a work folder."
  trap cleanup_work EXIT
  mkdir -p "$work/run" "$work/out"
  gh run download "$run_id" --repo "$repo" --name blank-mac --dir "$work/run" ||
    fail "The release build for tag $tag has no blank-mac program to fetch."
  binary="$(find "$work/run" -type f -name blank-mac -print -quit)"
  [ -n "$binary" ] && [ -f "$binary" ] || fail "The release build for tag $tag has no blank-mac program to fetch."
  archs="$(lipo -archs "$binary" 2>/dev/null || true)"
  read -r -a arch_list <<<"$archs"
  for arch in "${arch_list[@]}"; do
    case "$arch" in
      arm64 | aarch64) has_arm64=1 ;;
      x86_64) has_x86_64=1 ;;
    esac
  done
  if [ "$has_arm64" -ne 1 ] || [ "$has_x86_64" -ne 1 ]; then
    fail "The fetched program is not for both Mac chips (lipo found: ${archs:-none})."
  fi
  bash "$here/macos/package.sh" --binary "$binary" --version "$version" --out "$work/out" \
    --sign "$identity" --notary-key "$notary_key" --notary-key-id "$notary_key_id" --notary-issuer "$notary_issuer"
  dmg="$work/out/Blank-$version-mac.dmg"
  zip="$work/out/Blank-$version-mac.zip"
  [ -f "$dmg" ] && [ -f "$zip" ] || fail "The Mac packaging did not make the disk image and update zip."
  gh release upload "$tag" "$dmg" "$zip" --repo "$repo" --clobber ||
    fail "Could not put the Mac files on the draft release for tag $tag."
  echo "Put Blank-$version-mac.dmg and Blank-$version-mac.zip on the draft release for tag $tag."
}
command="${1:-}"
version="${2:-}"
[ -n "$command" ] || { usage; exit 2; }
case "$command" in
  mac) ;;
  *) usage; exit 2 ;;
esac
[ -n "$version" ] || fail "Missing the version."
case "$version" in */* | *$'\n'* | *$'\r'*) fail "The version may not contain a slash or a line break." ;; esac
shift 2
case "$command" in
  mac)
    identity="" notary_key="" notary_key_id="" notary_issuer=""
    while [ "$#" -gt 0 ]; do
      case "$1" in
        --sign | --notary-key | --notary-key-id | --notary-issuer)
          need_value "$@"
          case "$1" in
            --sign) identity="$2" ;;
            --notary-key) notary_key="$2" ;;
            --notary-key-id) notary_key_id="$2" ;;
            --notary-issuer) notary_issuer="$2" ;;
          esac
          shift 2
          ;;
        -h | --help) usage; exit 0 ;;
        *) fail "Unknown argument: $1" ;;
      esac
    done
    [ -n "$identity" ] || fail "Missing --sign."
    [ -n "$notary_key" ] || fail "Missing --notary-key."
    [ -n "$notary_key_id" ] || fail "Missing --notary-key-id."
    [ -n "$notary_issuer" ] || fail "Missing --notary-issuer."
    [ -f "$notary_key" ] || fail "The notary key file does not exist: $notary_key"
    [ -r "$notary_key" ] || fail "The notary key file cannot be read: $notary_key"
    release_mac
    ;;
esac
