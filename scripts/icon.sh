#!/bin/sh
# 用 assets/icon.png 生成 macOS 图标（需要 ffmpeg）：sh scripts/icon.sh
set -eu
cd "$(dirname "$0")/.."
work=$(mktemp -d)
set="$work/AppIcon.iconset"
mkdir "$set"
# 裁掉一点留白让主体更大，再按 macOS 的规格切成 824 的圆角方块，四周留透明边
ffmpeg -v error -y -i assets/icon.png -vf "crop=880:880:65:80,scale=1648:1648:flags=lanczos,format=rgba,geq=r='r(X,Y)':g='g(X,Y)':b='b(X,Y)':a='255*lte(hypot(max(abs(X-823.5)-452,0),max(abs(Y-823.5)-452,0)),372)',scale=824:824:flags=area,pad=1024:1024:100:100:color=black@0" -frames:v 1 "$work/full.png"
for size in 16 32 128 256 512; do
	sips -z $size $size "$work/full.png" --out "$set/icon_${size}x${size}.png" >/dev/null
	sips -z $((size * 2)) $((size * 2)) "$work/full.png" --out "$set/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$set" -o assets/AppIcon.icns
cp "$work/full.png" assets/icon-preview.png
rm -r "$work"
echo "完成：assets/AppIcon.icns"
