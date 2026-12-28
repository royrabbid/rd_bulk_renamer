# rd_bulk_renamer

Renames many files at once, with the window and features of Thunar's Bulk Rename. It is a
program of its own: it does not need Thunar, and your file manager stays as it is.

It shows every new name before anything is renamed, never replaces another file, and can
undo what it did. It never connects to the Internet.

## Download and run

    git clone https://github.com/royrabbid/rd_bulk_renamer.git
    cd rd_bulk_renamer
    ./run.sh

If Git is missing, install it first: `sudo apt install git`.

`run.sh` installs everything else by itself, then builds and opens the app. The first run
needs the Internet, may ask for your password, and takes a few minutes. After that it
starts straight away.

The first run also creates a shortcut with the app's icon,
`launcher/rd_bulk_renamer.desktop`. Double-click it to start the app. If you move the
folder, run `./launcher/make-shortcut.sh`.

## Add it to your apps

    ./install.sh

It then appears as **rd_bulk_renamer** in the app launcher. To remove it, run
`./install.sh --uninstall`.

To only build it, with its tests, run `./build-release.sh`.

## Dependencies

**You do not have to install any of these yourself.** The scripts and shortcuts check them
every time, and install only what is missing, on Ubuntu, Debian, Fedora, Arch, openSUSE and
distributions based on them.

| Needed | For | Package on Ubuntu |
|---|---|---|
| OpenGL (GL and EGL) | drawing the window | `libgl1`, `libegl1` |
| libxkbcommon-x11 | the keyboard | `libxkbcommon-x11-0` |
| C compiler, curl | building | `build-essential`, `curl` |
| Rust 1.96 or newer | building | from [rustup.rs](https://rustup.rs) |

## Update

    git pull
    ./run.sh

If you added the app to your launcher, also run `./install.sh`.

## Use

1. Add files with **+**, or drop files and folders on the window. A folder you drop is
   renamed itself; the files in it are not added.
2. Choose what to do, and whether it changes the name, the suffix (`.jpg`) or both.
3. Check the **New Name** column. It is empty for files that keep their name. Names that
   cannot be used are red: point at one to see why.
4. Click **Rename Files**. The arrow above the list undoes it, until you close the window.

| | |
|---|---|
| **Insert / Overwrite** | Puts a text at any position, from the front or the back |
| **Insert Date / Time** | The current date, or when the file was opened or changed, or the picture taken |
| **Numbering** | 1, 01, 001, 0001, 00001 or a, b, c, before or after the name or instead of it |
| **Remove Characters** | Removes what is between two positions |
| **Search & Replace** | Replaces a text, or a regular expression |
| **Uppercase / Lowercase** | Small letters, capitals, Title Case, or only the first letter |

Click **Name** above the list to sort it, or drag files to put them in another order. The
order decides the numbers. The button with the question mark explains each choice.

Keys: `Ctrl+O` add files, `Ctrl+A` select all, `Delete` take off the list, `Ctrl+Z` undo,
`Esc` close.

Files can also be given when starting it: `rd_bulk_renamer *.jpg`.

## Code

`src/rules.rs` makes the new names, and `src/files.rs` finds conflicts, renames and undoes.
`src/app.rs` is the window and `src/look.rs` its colours and icons. The settings are in
`~/.config/rd_bulk_renamer/settings.json`.

## License

Copyright (C) 2026 Rod (royrabbid)

rd_bulk_renamer is free software: you can use, share and change it under the terms of
the [GNU General Public License](LICENSE), version 3 or, at your option, any later
version. If you share a changed version, it must stay free under the same license,
with its source code available. It comes with no warranty.

The icon is Thunar's, by the [Xfce](https://xfce.org) project, under the GNU General
Public License, version 2 or later.
