#!/bin/sh
# 制作宣传片。需要 ffmpeg，以及一个你有权使用的音频文件：
#   sh scripts/film.sh 歌曲.mp3 [从第几秒开始] [每分钟拍数]
# 默认值按《Hann er ekki þú》设定：从 30.357 秒开始，140 拍/分钟，副歌落在第 46 拍（50.07 秒）
# 结果在 dist/Tuns 宣传片.mp4，另有一份无声版 dist/film-silent.mp4
set -eu
song="${1:?请给出音频文件：sh scripts/film.sh 歌曲.mp3}"
start="${2:-30.357}"
bpm="${3:-140}"
[ -f "$song" ] || { echo "找不到音频文件：$song"; exit 1; }
song="$(cd "$(dirname "$song")" && pwd)/$(basename "$song")"
cd "$(dirname "$0")/.."
. "$HOME/.cargo/env"
mkdir -p dist target/film
[ -f target/film/library.json ] || osascript -l JavaScript scripts/film-library.js > target/film/library.json
cargo build --release --features film
film=target/release/tuns
# 分三段同时渲染，再首尾相接
"$film" --film --bpm "$bpm" --from 0 --to 48 --out target/film/1.mp4 > target/film/1.log 2>&1 & a=$!
"$film" --film --bpm "$bpm" --from 48 --to 96 --out target/film/2.mp4 > target/film/2.log 2>&1 & b=$!
"$film" --film --bpm "$bpm" --from 96 --to 142 --out target/film/3.mp4 > target/film/3.log 2>&1 & c=$!
wait $a; wait $b; wait $c
printf "file '1.mp4'\nfile '2.mp4'\nfile '3.mp4'\n" > target/film/parts.txt
ffmpeg -v error -y -f concat -safe 0 -i target/film/parts.txt -c copy -movflags +faststart dist/film-silent.mp4
length=$(ffprobe -v error -show_entries format=duration -of csv=p=0 dist/film-silent.mp4)
ffmpeg -v error -y -i dist/film-silent.mp4 -i "$song" -map 0:v -map 1:a -c:v copy -c:a aac -b:a 256k \
	-af "atrim=start=$start,asetpts=PTS-STARTPTS,afade=t=in:d=0.3,afade=t=out:st=$(echo "$length - 3.4" | bc):d=3.4" \
	-t "$length" -movflags +faststart "dist/Tuns 宣传片.mp4"
echo "完成：dist/Tuns 宣传片.mp4（$length 秒）"
