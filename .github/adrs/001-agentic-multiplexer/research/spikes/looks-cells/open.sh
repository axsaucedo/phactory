#!/bin/sh
# Open our own Ghostty window on one command, with base.config only. Prints its pid.
# usage: open.sh [-c "key = value"]... <command...>
here=$(cd "$(dirname "$0")" && pwd)
tmp="$here/../../../../../../tmp"; mkdir -p "$tmp"
cfg=$(mktemp "$tmp/ghostty-XXXXXX"); cat "$here/base.config" > "$cfg"
while [ "$1" = -c ]; do echo "$2" >> "$cfg"; shift 2; done
/Applications/Ghostty.app/Contents/MacOS/ghostty --config-default-files=false --config-file="$cfg" -e "$@" >"$cfg.log" 2>&1 &
echo $!
