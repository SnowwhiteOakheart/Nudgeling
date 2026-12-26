#!/bin/sh
# Puts Nudgeling into the program menu of your account, pointing at this folder; with --remove takes it out again.
# Needs no administrator rights and changes nothing else.
set -eu
here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
data=${XDG_DATA_HOME:-$HOME/.local/share}
entry=$data/applications/nudgeling.desktop
icon=$data/icons/hicolor/512x512/apps/nudgeling.png

if [ "${1:-}" = --remove ]; then
    rm -f -- "$entry" "$icon"
    echo "Removed from the menu."
    exit 0
fi
# Characters that mean something in such an entry, however they are written.
case $here in
    *[\"\`\$\\%]*) echo "The path of this folder holds a character that a menu entry cannot: $here" >&2; exit 1 ;;
esac
mkdir -p -- "$(dirname -- "$entry")" "$(dirname -- "$icon")"
cp -- "$here/nudgeling.png" "$icon"
while IFS= read -r line; do
    case $line in
        Exec=*) printf 'Exec="%s/nudgeling"\n' "$here" ;;
        *) printf '%s\n' "$line" ;;
    esac
done < "$here/nudgeling.desktop" > "$entry"
echo "Added to the menu: $entry"
