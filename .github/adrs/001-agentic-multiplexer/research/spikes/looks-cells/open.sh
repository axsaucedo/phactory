#!/bin/sh
# Open our own Ghostty window on one command, with base.config only. Prints its pid.
# usage: open.sh [-c "key = value"]... <command...>
# Every new Ghostty window takes the focus (Ghostty 1.4 activates itself, and `open -g` makes no
# window at all), so this refuses to run unless a person started it from a terminal.
[ -t 0 ] || { echo "open.sh takes the focus: run it yourself, from a terminal" >&2; exit 1; }
here=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$here/../../../../../../tmp"; tmp=$(cd "$here/../../../../../../tmp" && pwd)
cfg=$(mktemp "$tmp/ghostty-XXXXXX"); cat "$here/base.config" > "$cfg"
while [ "$1" = -c ]; do echo "$2" >> "$cfg"; shift 2; done
/Applications/Ghostty.app/Contents/MacOS/ghostty --config-default-files=false --config-file="$cfg" -e "$@" >"$cfg.log" 2>&1 </dev/null &
echo $!
