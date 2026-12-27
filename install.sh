#!/bin/bash
# Adds rd_bulkrename to the app launcher for the current user (no root needed).
#   ./install.sh              install or update; builds it first if needed
#   ./install.sh --uninstall  remove it (your settings are kept)
set -e
here="$(dirname "$(readlink -f "$0")")"
data="${XDG_DATA_HOME:-$HOME/.local/share}"
app="$HOME/.local/lib/rd_bulkrename"
bin="$HOME/.local/bin/rd_bulkrename"
desktop="$data/applications/rd_bulkrename.desktop"
icons="$data/icons/hicolor"

refresh() {
    update-desktop-database "$data/applications" 2>/dev/null || true
    gtk-update-icon-cache -qtf "$icons" 2>/dev/null || true
}

if [ "$1" = "--uninstall" ]; then
    rm -f "$app/rd_bulkrename" "$bin" "$desktop" "$icons/256x256/apps/rd_bulkrename.png" "$icons/scalable/apps/rd_bulkrename.svg"
    rmdir "$app" 2>/dev/null || true
    refresh
    echo "rd_bulkrename was removed from the app launcher."
    exit
fi

. "$here/deps.sh"
install_deps
cargo build --release --manifest-path "$here/Cargo.toml"

install -Dm755 "${CARGO_TARGET_DIR:-$here/target}/release/rd_bulkrename" "$app/rd_bulkrename"
install -Dm644 "$here/assets/rd_bulkrename.png" "$icons/256x256/apps/rd_bulkrename.png"
install -Dm644 "$here/assets/rd_bulkrename.svg" "$icons/scalable/apps/rd_bulkrename.svg"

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
exec "$app/rd_bulkrename" "\$@"
EOF
chmod 755 "$bin"

cat > "$desktop" <<EOF
[Desktop Entry]
Type=Application
Name=RD Bulk Rename
Comment=Rename many files at once
Exec="$bin" %F
Icon=rd_bulkrename
Terminal=false
Categories=Utility;FileTools;
Keywords=bulk;rename;renamer;files;number;replace;
StartupWMClass=rd_bulkrename
EOF
refresh
echo "rd_bulkrename is now in the app launcher."
