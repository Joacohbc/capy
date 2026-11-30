#!/usr/bin/env bash
set -euo pipefail

sudo -n apt-get update
sudo -n DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
  libwebkit2gtk-4.1-dev \
  libgtk-3-dev \
  libayatana-appindicator3-dev \
  librsvg2-dev \
  librsvg2-bin \
  libxdo-dev \
  libssl-dev \
  pkg-config \
  build-essential \
  file \
  xvfb \
  xauth \
  x11-utils \
  x11-apps \
  netpbm \
  xdotool \
  procps \
  fonts-dejavu-core \
  fonts-noto-cjk
sudo -n rm -rf /var/lib/apt/lists/*
