#!/usr/bin/env bash
# System packages to build and test TiniCut on Ubuntu 24.04 (GStreamer 1.24 with GES, egui's window system).
set -euo pipefail

sudo apt-get update
sudo apt-get install -y --no-install-recommends \
  pkg-config \
  libgstreamer1.0-dev libgstreamer-plugins-base1.0-dev libges-1.0-dev \
  gstreamer1.0-plugins-base gstreamer1.0-plugins-good gstreamer1.0-plugins-bad \
  gstreamer1.0-plugins-ugly gstreamer1.0-libav gstreamer1.0-tools \
  libxkbcommon-dev libwayland-dev libx11-dev libxcursor-dev libxrandr-dev libxi-dev libgl1-mesa-dev \
  libgtk-3-dev \
  ffmpeg xvfb
