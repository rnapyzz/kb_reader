#!/bin/sh
# Mac 用の「KB Reader.app」を作る。できたものは target/release/ に入る
set -eu
cd "$(dirname "$0")/.."
cargo build --release --locked

app="target/release/KB Reader.app"
# 前の名前のファイルなどが残らないように、作り直す
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp target/release/kb_reader "$app/Contents/MacOS/kb_reader"
cp assets/icon.icns "$app/Contents/Resources/icon.icns"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>io.github.rnapyzz.kb-reader</string>
<key>CFBundleName</key><string>KB Reader</string>
<key>CFBundleDisplayName</key><string>KB Reader</string>
<key>CFBundleExecutable</key><string>kb_reader</string>
<key>CFBundleIconFile</key><string>icon</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>0.1.0</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
# 中身を差し替えたので、自分のMacで開けるように署名し直す
codesign --force --sign - "$app"
echo "できました：$app"
