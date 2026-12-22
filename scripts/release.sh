#!/bin/bash
# Package only a Developer ID export with an Apple notarization ticket.
set -euo pipefail
if [[ $# != 2 || ! $2 =~ ^[A-Z0-9]{10}$ ]]; then
    echo "Usage: $0 /path/to/notarized/Taskline.app TEAM_ID" >&2
    exit 2
fi
app=$(cd "$1" && pwd)
team=$2
cd "$(dirname "$0")/.."
check_app() {
    local bundle=$1
    local key
    for key in CFBundleIdentifier CFBundleShortVersionString CFBundleVersion; do
        if [[ $(plutil -extract "$key" raw "$bundle/Contents/Info.plist") != "$(plutil -extract "$key" raw resources/Info.plist)" ]]; then
            echo "Unexpected $key in export" >&2
            exit 1
        fi
    done
    lipo "$bundle/Contents/MacOS/Taskline" -verify_arch arm64
    lipo "$bundle/Contents/MacOS/Taskline" -verify_arch x86_64
    # Apple Developer ID Application leaf and Developer ID intermediate.
    codesign --verify --strict --deep --all-architectures --verbose=2 \
        -R="anchor apple generic and certificate 1[field.1.2.840.113635.100.6.2.6] exists and certificate leaf[field.1.2.840.113635.100.6.1.13] exists and certificate leaf[subject.OU] = \"$team\"" "$bundle"
    xcrun stapler validate "$bundle"
    spctl --assess --type execute --verbose=4 "$bundle"
    if command -v syspolicy_check >/dev/null; then
        syspolicy_check distribution "$bundle"
    fi
}
check_app "$app"
out=$(mktemp -d "$PWD/target/release-mac.XXXXXX")
ditto -c -k --keepParent "$app" "$out/Taskline.zip"
ditto -x -k "$out/Taskline.zip" "$out/check"
check_app "$out/check/Taskline.app"

scripts/dmg.sh "$app" "$out/Taskline.dmg"
mkdir "$out/mount" "$out/installed"
hdiutil attach -readonly -nobrowse -mountpoint "$out/mount" "$out/Taskline.dmg"
trap 'hdiutil detach "$out/mount"' EXIT
[[ $(readlink "$out/mount/Applications") == /Applications ]]
ditto "$out/mount/Taskline.app" "$out/installed/Taskline.app"
hdiutil detach "$out/mount"
trap - EXIT
check_app "$out/installed/Taskline.app"
cmp "$app/Contents/MacOS/Taskline" "$out/installed/Taskline.app/Contents/MacOS/Taskline"
(cd "$out" && shasum -a 256 Taskline.dmg Taskline.zip > SHA256SUMS && shasum -a 256 -c SHA256SUMS)
printf 'Verified release files in %s\n' "$out"
