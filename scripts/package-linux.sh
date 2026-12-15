#!/usr/bin/env bash
# Build Anjarai for Linux and pack it as dist/Anjarai-Linux-<arch>.tar.gz:
# the binary, a desktop entry, the icon and install.sh (per-user install).
#
# Build dependencies (Debian/Ubuntu):
#   sudo apt-get install -y pkg-config libfontconfig1-dev libfreetype-dev \
#     libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libvulkan-dev
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"

arch="$(uname -m)"
name="Anjarai-Linux-$arch"
stage="$root/dist/$name"

cargo build --release --locked --bin anjarai

rm -rf "$stage" "$root/dist/$name.tar.gz"
mkdir -p "$stage"
install -m 755 target/release/anjarai "$stage/anjarai"
install -m 644 assets/linux/app.anjarai.desktop "$stage/"
install -m 644 assets/icon/anjarai-512.png "$stage/app.anjarai.png"
install -m 755 assets/linux/install.sh "$stage/"
tar -C "$root/dist" -czf "$root/dist/$name.tar.gz" "$name"
rm -rf "$stage"
echo "==> dist/$name.tar.gz ($(du -h "$root/dist/$name.tar.gz" | cut -f1))"
