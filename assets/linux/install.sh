#!/usr/bin/env sh
# Install Anjarai for the current user (no root needed):
#   ~/.local/bin/anjarai, a menu entry and the icon.
# Run from the unpacked folder:  ./install.sh      Remove:  ./install.sh --uninstall
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
bin="$HOME/.local/bin"
apps="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
icons="${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor/512x512/apps"

if [ "${1:-}" = "--uninstall" ]; then
  rm -f "$bin/anjarai" "$apps/app.anjarai.desktop" "$icons/app.anjarai.png"
  echo "Anjarai removed. Your connections stay in ~/.config/anjarai."
  exit 0
fi

mkdir -p "$bin" "$apps" "$icons"
install -m 755 "$here/anjarai" "$bin/anjarai"
install -m 644 "$here/app.anjarai.desktop" "$apps/app.anjarai.desktop"
install -m 644 "$here/app.anjarai.png" "$icons/app.anjarai.png"
command -v update-desktop-database >/dev/null && update-desktop-database "$apps" || true
echo "Anjarai installed. Start it from your app menu, or run: anjarai"
case ":$PATH:" in *":$bin:"*) ;; *) echo "(Add $bin to your PATH to run it from a terminal.)" ;; esac
