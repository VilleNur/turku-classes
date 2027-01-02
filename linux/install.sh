#!/usr/bin/env bash
# Builds Vartti and installs it for the current user (no root needed):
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
widget="${XDG_DATA_HOME:-$HOME/.local/share}/plasma/plasmoids/fi.todayclasses"
if [[ -f "$widget/metadata.json" ]]; then
    # Not with kpackagetool6 -u: Plasma then takes the widget out of the system tray, with its settings.
    old=$(mktemp -d "${widget%/*}/.todayclasses-XXXXXX")
    cp -R plasmoid "$old/new"
    mv "$widget" "$old/old"
    mv "$old/new" "$widget"
    rm -rf "${old:?}"
    echo "Updated $widget"
else
    kpackagetool6 -t Plasma/Applet -i plasmoid
fi

command -v notify-send >/dev/null || cat <<'MSG'

Note: notify-send is missing, so reminders and notices of timetable changes can't be shown.
      It is in the package libnotify (on Debian and Ubuntu libnotify-bin).
MSG

cat <<'MSG'

Done.

  Panel:    right-click the panel > Add or Manage Widgets > drag Vartti
            to its place. (If it isn't in the list, log out and in, or run:
            systemctl --user restart plasma-plasmashell)
  Tray:     instead of the panel: System Tray Settings > Entries >
            Vartti > Always shown.
  Desktop:  right-click the desktop > Add or Manage Widgets > Vartti.
  Setup:    right-click the widget > Configure > paste your calendar link,
            or in a terminal: todayclasses set-url (it asks for the link)
  Terminal: todayclasses            (today and tomorrow)
            todayclasses next       (one line, handy in a status bar)

After changing the widget's code, rerun this script and restart plasmashell.
MSG
