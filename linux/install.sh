#!/usr/bin/env bash
# Builds Turku Classes and installs it for the current user (no root needed):
#   ~/.local/bin/todayclasses                 the helper / terminal command
#   ~/.local/share/plasma/plasmoids/fi.todayclasses   the Plasma widget
#   ~/.local/share/icons/hicolor/scalable/apps/todayclasses.svg
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")"

core=../core  # the program itself, shared with the phone app
need=$(sed -n 's/^rust-version = "\(.*\)"/\1/p' $core/Cargo.toml)
command -v cargo >/dev/null || { echo "Rust $need or newer is missing. On Arch: sudo pacman -S rust; elsewhere see https://rustup.rs" >&2; exit 1; }
have=$(rustc --version | cut -d' ' -f2)
[[ "$(printf '%s\n' "$need" "${have%%-*}" | sort -V | head -1)" == "$need" ]] ||
    { echo "Rust $need or newer is needed, and this is $have. Update it, or see https://rustup.rs" >&2; exit 1; }

echo "==> Building"
# --locked: exactly the library versions that were tested, from Cargo.lock.
cargo build --release --locked --manifest-path $core/Cargo.toml ||
    { echo "Building failed, so nothing was installed or changed. The reason is above." >&2; exit 1; }

echo "==> Installing the todayclasses command"
install -Dm755 $core/target/release/todayclasses "$HOME/.local/bin/todayclasses"
install -Dm644 icons/todayclasses.svg "$HOME/.local/share/icons/hicolor/scalable/apps/todayclasses.svg"
install -Dm644 icons/todayclasses.svg plasmoid/contents/icons/todayclasses.svg

echo "==> Installing the Plasma widget"
if kpackagetool6 -t Plasma/Applet -s fi.todayclasses >/dev/null 2>&1; then
    kpackagetool6 -t Plasma/Applet -u plasmoid
else
    kpackagetool6 -t Plasma/Applet -i plasmoid
fi

cat <<'MSG'

Done.

  Tray:     right-click the tray arrow > Configure System Tray > Entries >
            Turku Classes > Always shown. (New widgets show up in the tray after
            the next login, or after: systemctl --user restart plasma-plasmashell)
  Desktop:  right-click the desktop > Add or Manage Widgets > Turku Classes.
  Setup:    right-click the widget > Configure > paste your calendar link,
            or in a terminal: todayclasses set-url (it asks for the link)
  Terminal: todayclasses            (today and tomorrow)
            todayclasses next       (one line, handy in a status bar)

After changing the widget's code, rerun this script and restart plasmashell.
MSG
