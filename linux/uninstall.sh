#!/usr/bin/env bash
# Removes Turku Classes. Add --purge to also delete your link, cache and hidden courses.
set -uo pipefail
kpackagetool6 -t Plasma/Applet -r fi.todayclasses 2>/dev/null && echo "Widget removed."
rm -f "$HOME/.local/bin/todayclasses" "$HOME/.local/share/icons/hicolor/scalable/apps/todayclasses.svg"
echo "Command removed."
if [[ "${1:-}" == "--purge" ]]; then
    rm -rf "${XDG_CONFIG_HOME:-$HOME/.config}/todayclasses" \
           "${XDG_DATA_HOME:-$HOME/.local/share}/todayclasses" \
           "${XDG_CACHE_HOME:-$HOME/.cache}/todayclasses"
    echo "Settings and cache deleted."
fi
