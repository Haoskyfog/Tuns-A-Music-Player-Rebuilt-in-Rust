#!/bin/sh
# 打包成可以双击打开的应用：sh scripts/bundle.sh
# 结果在 dist/Tuns.app
set -eu
cd "$(dirname "$0")/.."
. "$HOME/.cargo/env"
# 编译器会把源码路径写进程序里；去掉其中的个人文件夹，免得公开用户名
export RUSTFLAGS="--remap-path-prefix=$HOME=/build"
cargo build --release --target-dir target/public

app="dist/Tuns.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp target/public/release/tuns "$app/Contents/MacOS/tuns"
cp assets/AppIcon.icns "$app/Contents/Resources/AppIcon.icns"
cat > "$app/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>CFBundleName</key><string>Tuns</string>
	<key>CFBundleDisplayName</key><string>Tuns</string>
	<key>CFBundleIdentifier</key><string>local.tuns</string>
	<key>CFBundleExecutable</key><string>tuns</string>
	<key>CFBundleIconFile</key><string>AppIcon</string>
	<key>CFBundlePackageType</key><string>APPL</string>
	<key>CFBundleShortVersionString</key><string>0.1.0</string>
	<key>CFBundleVersion</key><string>1</string>
	<key>LSMinimumSystemVersion</key><string>12.0</string>
	<key>LSApplicationCategoryType</key><string>public.app-category.music</string>
	<key>NSHighResolutionCapable</key><true/>
	<key>NSAppleEventsUsageDescription</key><string>用来读取 Apple Music 的歌单和封面，并控制播放。</string>
</dict>
</plist>
PLIST
plutil -lint "$app/Contents/Info.plist"
codesign --force --sign - "$app"
if grep -q "$HOME" "$app/Contents/MacOS/tuns"; then echo "程序里还有个人路径，先别公开"; exit 1; fi
[ -d site ] && rm -f site/Tuns.zip && ditto -c -k --keepParent "$app" site/Tuns.zip
echo "完成：$app"
