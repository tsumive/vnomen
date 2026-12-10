#!/bin/sh
# Adds vNomen to your application menu (no root needed):
# the programs to ~/.local/bin, the icon and the menu entry to ~/.local/share.
set -e
here=$(cd "$(dirname "$0")" && pwd)
bin="$HOME/.local/bin"
share="${XDG_DATA_HOME:-$HOME/.local/share}"
mkdir -p "$bin" "$share/applications" "$share/icons/hicolor/256x256/apps"
install -m 755 "$here/vnomen" "$here/vnomen-cli" "$bin/"
install -m 644 "$here/vnomen.png" "$share/icons/hicolor/256x256/apps/vnomen.png"
sed "s|^Exec=vnomen|Exec=$bin/vnomen|" "$here/vnomen.desktop" > "$share/applications/vnomen.desktop"
command -v update-desktop-database >/dev/null && update-desktop-database "$share/applications" || true
echo "vNomen installed: find it in your application menu, or run $bin/vnomen"
