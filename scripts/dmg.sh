#!/bin/bash
set -euo pipefail
if [[ $# != 2 ]]; then
    echo "Usage: $0 /path/to/Taskline.app /path/to/Taskline.dmg" >&2
    exit 2
fi
app=$(cd "$1" && pwd)
output=$(cd "$(dirname "$2")" && pwd)/$(basename "$2")
cd "$(dirname "$0")/.."
if [[ -e "$output" ]]; then
    echo "Output already exists at $output" >&2
    exit 1
fi
art=$(mktemp -d)
trap 'rm -f "$art/Installer.png" "$art/Installer@2x.png"; rmdir "$art"' EXIT
cp resources/Installer@2x.png "$art/"
sips -z 444 680 -s dpiHeight 72 -s dpiWidth 72 "$art/Installer@2x.png" --out "$art/Installer.png" >/dev/null
uvx --from dmgbuild==2.0.0 dmgbuild -s scripts/installer.py \
    -D "app=$app" -D "art=$art/Installer.png" "Taskline" "$output"
hdiutil verify "$output"
