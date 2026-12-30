#!/usr/bin/env bash
# Builds the Next Class key and installs it into OpenDeck for the current user.
#   ./install.sh            build, copy, and load it into the running OpenDeck
#   ./install.sh --no-load  build and copy only (OpenDeck finds it at its next start)
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")"

id=dev.deckplugins.nextclass.sdPlugin
dest=${XDG_CONFIG_HOME:-$HOME/.config}/opendeck/plugins/$id

command -v cargo >/dev/null || { echo "Rust is missing: sudo pacman -S rust"; exit 1; }
cargo build --release --locked || {
    echo "Building failed, so nothing was installed or changed." >&2
    exit 1
}
rm -rf "${dest:?}"
mkdir -p "$(dirname "$dest")"
cp -r "$id" "$dest"
install -Dm755 target/release/opendeck-nextclass "$dest/x86_64-unknown-linux-gnu/bin/opendeck-nextclass"
echo "Installed $dest"

if [[ ${1:-} != --no-load ]] && pgrep -x opendeck >/dev/null; then
    # Passed on to the running OpenDeck, which restarts only this plugin.
    timeout 6 opendeck --reload-plugin "$id" >/dev/null 2>&1 || true
    echo "Asked OpenDeck to load it."
fi
command -v todayclasses >/dev/null || [[ -x $HOME/.local/bin/todayclasses ]] ||
    echo "Turku Classes itself is not installed yet: run linux/install.sh, or the key shows only its logo."
