#!/bin/bash
# Adds rd_bulk_renamer to the app launcher for the current user (no root needed).
#   ./install.sh              install or update; builds it first if needed
#   ./install.sh --uninstall  remove it (your settings are kept)
# A copy installed under the old name (rd_bulkrename) is removed, and its settings are carried over.
set -e
here="$(dirname "$(readlink -f "$0")")"
data="${XDG_DATA_HOME:-$HOME/.local/share}"
app="$HOME/.local/lib/rd_bulk_renamer"
bin="$HOME/.local/bin/rd_bulk_renamer"
desktop="$data/applications/rd_bulk_renamer.desktop"
icons="$data/icons/hicolor"

refresh() {
    update-desktop-database "$data/applications" 2>/dev/null || true
    gtk-update-icon-cache -qtf "$icons" 2>/dev/null || true
}

# What older versions of this script installed, when the program was called rd_bulkrename.
remove_old_name() {
    rm -f "$HOME/.local/lib/rd_bulkrename/rd_bulkrename" "$HOME/.local/bin/rd_bulkrename" \
        "$data/applications/rd_bulkrename.desktop" \
        "$icons/256x256/apps/rd_bulkrename.png" "$icons/scalable/apps/rd_bulkrename.svg"
    rmdir "$HOME/.local/lib/rd_bulkrename" 2>/dev/null || true
}

if [ "$1" = "--uninstall" ]; then
    rm -f "$app/rd_bulk_renamer" "$bin" "$desktop" "$icons/256x256/apps/rd_bulk_renamer.png" "$icons/scalable/apps/rd_bulk_renamer.svg"
    rmdir "$app" 2>/dev/null || true
    remove_old_name
    refresh
    echo "rd_bulk_renamer was removed from the app launcher."
    exit
fi

. "$here/deps.sh"
install_deps
cargo build --release --manifest-path "$here/Cargo.toml"

install -Dm755 "${CARGO_TARGET_DIR:-$here/target}/release/rd_bulk_renamer" "$app/rd_bulk_renamer"
install -Dm644 "$here/assets/rd_bulk_renamer.png" "$icons/256x256/apps/rd_bulk_renamer.png"
install -Dm644 "$here/assets/rd_bulk_renamer.svg" "$icons/scalable/apps/rd_bulk_renamer.svg"

config="${XDG_CONFIG_HOME:-$HOME/.config}"
if [ -d "$config/rd_bulkrename" ] && [ ! -e "$config/rd_bulk_renamer" ]; then
    mv -T "$config/rd_bulkrename" "$config/rd_bulk_renamer"
fi
remove_old_name

# Checks for the libraries it needs at every launch, and installs them if missing.
mkdir -p "$(dirname "$bin")" "$(dirname "$desktop")"
rm -f "$bin"
cat > "$bin" <<EOF
#!/bin/bash
libs="\$(/sbin/ldconfig -p)"
missing=()
need() { [[ "\$libs" == *"\$1"* ]] || missing+=("\$2"); }
if command -v apt-get >/dev/null; then
    need libxkbcommon-x11.so.0 libxkbcommon-x11-0
    need libGL.so.1 libgl1
    need libEGL.so.1 libegl1
    [ \${#missing[@]} = 0 ] || pkexec apt-get install -y "\${missing[@]}"
fi
exec "$app/rd_bulk_renamer" "\$@"
EOF
chmod 755 "$bin"

# The icon has its full path: Plasma can remember that a new icon name was missing.
cat > "$desktop" <<EOF
[Desktop Entry]
Type=Application
Name=rd_bulk_renamer
Comment=Rename many files at once
Exec="$bin" %F
Icon=$icons/256x256/apps/rd_bulk_renamer.png
Terminal=false
Categories=Utility;FileTools;
Keywords=bulk;rename;renamer;files;number;replace;
StartupWMClass=rd_bulk_renamer
EOF
refresh
echo "rd_bulk_renamer is now in the app launcher."
