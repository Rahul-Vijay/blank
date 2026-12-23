#!/usr/bin/env bash
# Turn a built blank program into a signed Blank.app.

set -euo pipefail

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
repo_root="$(cd "$script_dir/../.." && pwd)"
template="$script_dir/Info.plist.template"
icon_source="$repo_root/crates/blank/assets/brand/icon_512x512.png"

fail() {
	printf 'Packaging the Mac app: %s\n' "$*" >&2
	exit 1
}

usage() {
	echo "Usage: packaging/macos/package.sh --binary <blank> --version <version> --out <folder>" >&2
	echo "    [--sign <signing identity>]" >&2
}

binary=""
version=""
out=""
identity=""

while [ "$#" -gt 0 ]; do
	case "$1" in
		--binary | --version | --out | --sign)
			[ "$#" -ge 2 ] && [ -n "$2" ] || fail "Missing value for $1."
			case "$1" in
				--binary) binary="$2" ;;
				--version) version="$2" ;;
				--out) out="$2" ;;
				--sign) identity="$2" ;;
			esac
			shift 2
			;;
		-h | --help)
			usage
			exit 0
			;;
		*) fail "Unknown argument: $1" ;;
	esac
done

[ -n "$binary" ] || fail "Missing --binary."
[ -n "$version" ] || fail "Missing --version."
[ -n "$out" ] || fail "Missing --out."
case "$version" in
	*/* | *$'\n'*) fail "The version may not contain a slash or a line break." ;;
esac

[ -f "$binary" ] || fail "The program does not exist: $binary"
[ -r "$binary" ] || fail "The program cannot be read: $binary"
description="$(file -b "$binary" 2>/dev/null || true)"
case "$description" in
	*Mach-O*executable*) ;;
	*) fail "The program is not a Mac program: $binary" ;;
esac

[ -f "$template" ] || fail "The Info.plist template is missing: $template"
[ -f "$icon_source" ] || fail "The app icon is missing: $icon_source"

if [ -e "$out" ] && [ ! -d "$out" ]; then
	fail "The output path is not a folder: $out"
fi

out_existed=0
[ -d "$out" ] && out_existed=1
mkdir -p "$out" || fail "Could not make the output folder: $out"
work="$(mktemp -d "$out/.blank-package.XXXXXX")" || fail "Could not make a work folder in $out."

cleanup() {
	local status=$?
	if [ -n "${work:-}" ] && [ -d "$work" ]; then
		rm -rf "$work"
	fi
	if [ "$status" -ne 0 ] && [ "$out_existed" -eq 0 ] && [ -d "${out:-}" ]; then
		rmdir "$out" 2>/dev/null || true
	fi
}
trap cleanup EXIT
trap 'exit 1' INT TERM HUP

app="$work/Blank.app"
dmg_name="Blank-${version}-mac.dmg"
zip_name="Blank-${version}-mac.zip"
dmg="$work/$dmg_name"
zip="$work/$zip_name"

mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
while IFS= read -r line || [ -n "$line" ]; do
	printf '%s\n' "${line//@VERSION@/$version}"
done <"$template" >"$app/Contents/Info.plist" || fail "Could not make Info.plist."
cp -p "$binary" "$app/Contents/MacOS/blank" || fail "Could not copy the program into the app."
if [ ! -x "$app/Contents/MacOS/blank" ]; then
	chmod +x "$app/Contents/MacOS/blank" || fail "Could not make the program runnable."
fi

iconset="$work/Blank.iconset"
mkdir -p "$iconset"
make_icon() {
	sips -z "$1" "$1" "$icon_source" --out "$iconset/$2" >/dev/null 2>&1 || fail "Could not make the icon size $1."
}
make_icon 16 icon_16x16.png
make_icon 32 icon_16x16@2x.png
make_icon 32 icon_32x32.png
make_icon 64 icon_32x32@2x.png
make_icon 128 icon_128x128.png
make_icon 256 icon_128x128@2x.png
make_icon 256 icon_256x256.png
make_icon 512 icon_256x256@2x.png
make_icon 512 icon_512x512.png
iconutil -c icns "$iconset" -o "$app/Contents/Resources/icon.icns" || fail "Could not make the app icon."

if [ -n "$identity" ]; then
	codesign --force --sign "$identity" --options runtime --timestamp "$app" || fail "Could not sign the app."
else
	codesign --force --sign - "$app" || fail "Could not sign the app."
fi

dmg_source="$work/dmg"
mkdir -p "$dmg_source"
ditto "$app" "$dmg_source/Blank.app" || fail "Could not prepare the disk image."
ln -s /Applications "$dmg_source/Applications" || fail "Could not prepare the disk image."
hdiutil create -quiet -volname "Blank" -srcfolder "$dmg_source" -ov -format UDZO "$dmg" || fail "Could not make the disk image."

if [ -n "$identity" ]; then
	codesign --force --sign "$identity" --timestamp "$dmg" || fail "Could not sign the disk image."
else
	codesign --force --sign - "$dmg" || fail "Could not sign the disk image."
fi

ditto -c -k --sequesterRsrc --keepParent "$app" "$zip" || fail "Could not make the update zip."

rm -rf "$out/Blank.app" "$out/$dmg_name" "$out/$zip_name" || fail "Could not clear the old downloads in $out."
mv "$app" "$out/Blank.app" || fail "Could not put the app in $out."
mv "$dmg" "$out/$dmg_name" || fail "Could not put the disk image in $out."
mv "$zip" "$out/$zip_name" || fail "Could not put the update zip in $out."
