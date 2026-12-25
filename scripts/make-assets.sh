#!/usr/bin/env bash
# Generates sample media (videos, image, music) into assets/ with ffmpeg.
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p assets

ff() { ffmpeg -hide_banner -loglevel error -y "$@"; }

# Two 6s 1280x720 videos with a tone each.
ff -f lavfi -i "testsrc2=size=1280x720:rate=30:duration=6" \
   -f lavfi -i "sine=frequency=440:duration=6" \
   -c:v libx264 -pix_fmt yuv420p -c:a aac -shortest assets/clip1.mp4
ff -f lavfi -i "mandelbrot=size=1280x720:rate=30" -t 6 \
   -f lavfi -i "sine=frequency=660:duration=6" \
   -c:v libx264 -pix_fmt yuv420p -c:a aac -shortest assets/clip2.mp4

# A still image (sticker / logo).
ff -f lavfi -i "smptehdbars=size=320x180" -frames:v 1 assets/logo.png

# 12s background music: a soft chord.
ff -f lavfi -i "aevalsrc=0.2*sin(2*PI*220*t)+0.15*sin(2*PI*277*t)+0.1*sin(2*PI*330*t):s=48000:d=12" \
   assets/music.wav

echo "assets written to $(pwd)/assets"
