#!/bin/sh
# Installs Ferrite for you only (no root needed): the program in ~/.local/bin,
# plus its entry and icon in the app menu. Run it again to update.
# `./install.sh --uninstall` removes it again.
set -eu

here=$(cd "$(dirname "$0")" && pwd)
bin="${XDG_BIN_HOME:-$HOME/.local/bin}"
data="${XDG_DATA_HOME:-$HOME/.local/share}"
icon="$data/icons/hicolor/256x256/apps/ferrite.png"
entry="$data/applications/ferrite.desktop"

if [ "${1:-}" = "--uninstall" ]; then
    rm -f "$bin/ferrite" "$entry" "$icon"
    echo "Ferrite is uninstalled. Your settings and login stay in ~/.config/ferrite,"
    echo "~/.cache/ferrite and your keyring until you delete them."
    exit 0
fi

mkdir -p "$bin" "$(dirname "$icon")" "$(dirname "$entry")"
install -m 755 "$here/ferrite" "$bin/ferrite"
install -m 644 "$here/ferrite.png" "$icon"
sed "s|^Exec=.*|Exec=\"$bin/ferrite\"|" "$here/ferrite.desktop" > "$entry"
chmod 644 "$entry"
command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database -q "$(dirname "$entry")" || true

echo "Ferrite is installed: find it in your app menu, or run $bin/ferrite"
