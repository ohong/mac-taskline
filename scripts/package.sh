#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
app=target/Taskline.app
contents="$app/Contents"
icons=target/Taskline.iconset
mkdir -p "$contents/MacOS" "$contents/Resources" "$icons"
for size in 16 32 128 256 512; do
    sips -z "$size" "$size" resources/Icon.png --out "$icons/icon_${size}x${size}.png" >/dev/null
    sips -z "$((size*2))" "$((size*2))" resources/Icon.png --out "$icons/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$icons" -o "$contents/Resources/Taskline.icns"
cp resources/Info.plist "$contents/"
cp LICENSE "$contents/Resources/"
if command -v uv >/dev/null; then
    uv run --no-project scripts/notices.py "$@" > "$contents/Resources/ThirdPartyNotices.txt"
else
    xcrun python3 scripts/notices.py "$@" > "$contents/Resources/ThirdPartyNotices.txt"
fi
if [[ -n ${2:-} ]]; then
    lipo -create "target/$1/release/mac-taskline" "target/$2/release/mac-taskline" -output "$contents/MacOS/Taskline"
else
    cp "target/$1/release/mac-taskline" "$contents/MacOS/Taskline"
fi
strip -x "$contents/MacOS/Taskline"
codesign --force --options runtime --sign - "$app"
codesign --verify --strict --deep "$app"
ditto -c -k --keepParent "$app" target/Taskline.zip
(cd target && shasum -a 256 Taskline.zip > SHA256SUMS)
