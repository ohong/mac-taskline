#!/bin/bash
# Give Xcode Organizer a universal archive for Developer ID distribution.
set -euo pipefail
cd "$(dirname "$0")/.."
scripts/build.sh universal
app=target/Taskline.app
version=$(plutil -extract CFBundleShortVersionString raw "$app/Contents/Info.plist")
build=$(plutil -extract CFBundleVersion raw "$app/Contents/Info.plist")
identifier=$(plutil -extract CFBundleIdentifier raw "$app/Contents/Info.plist")
archive=$(mktemp -d "$PWD/target/archive.XXXXXX")/Taskline.xcarchive
mkdir -p "$archive/Products/Applications"
ditto "$app" "$archive/Products/Applications/Taskline.app"
cat > "$archive/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>ArchiveVersion</key><integer>2</integer>
<key>CreationDate</key><date>$(date -u +%Y-%m-%dT%H:%M:%SZ)</date>
<key>Name</key><string>Taskline</string>
<key>SchemeName</key><string>Taskline</string>
<key>ApplicationProperties</key><dict>
<key>ApplicationPath</key><string>Applications/Taskline.app</string>
<key>Architectures</key><array><string>arm64</string><string>x86_64</string></array>
<key>CFBundleIdentifier</key><string>$identifier</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>CFBundleVersion</key><string>$build</string>
<key>SigningIdentity</key><string>Sign to Run Locally</string>
</dict></dict></plist>
PLIST
plutil -lint "$archive/Info.plist"
printf '%s\n' "$archive"
