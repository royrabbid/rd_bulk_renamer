#!/bin/bash
# Writes the double-click shortcut with the right icon and program paths for
# this computer. launcher/rd_bulkrename.desktop links to it.
# run.sh and build-release.sh call this; run it again if you move the project.
set -e
project="$(dirname "$(dirname "$(readlink -f "$0")")")"
mkdir -p "$project/target"
cat > "$project/target/rd_bulkrename.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=RD Bulk Rename
Comment=Rename many files at once
Exec="$project/launcher/rd_bulkrename" %F
Icon=$project/assets/rd_bulkrename.png
Terminal=false
Categories=Utility;FileTools;
StartupWMClass=rd_bulkrename
EOF
chmod +x "$project/target/rd_bulkrename.desktop"
