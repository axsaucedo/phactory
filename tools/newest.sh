#!/bin/sh
# make newest: the pins of md-editor and its engines, in the Makefile of this folder, go to the newest md-editor if that was tested. Tested is a green
# whole run on exactly that commit, with md-editor's jobs lint and test-all. Runs are started on branches, so they are looked for by commit. The engines are those that md-editor pins itself
# there: each at its own main is a mix that nobody has tested.
set -e
pin() { sed -n "s/^$1 *[:?]*= *//p" "$2"; }
from=${EDITOR_FROM:-$(pin EDITOR_FROM Makefile)}
at=$(git ls-remote "$from" refs/heads/main | cut -f1)
[ -n "$at" ] || { echo "make newest: $from names no main"; exit 1; }
[ "$at" != "$(pin EDITOR_AT Makefile)" ] || { echo "md-editor $at is the newest"; exit 0; }
runs=repos/$(pin EDITOR_FROM Makefile | sed 's|.*github.com/||; s|\.git$||')/actions/runs
tested=
for run in $(gh api "$runs?head_sha=$at&status=success" --jq '.workflow_runs[].id'); do
	jobs=$(gh api "$runs/$run/jobs" --jq '.jobs[] | select(.conclusion == "success").name')
	case $jobs in *"make (lint)"*) case $jobs in *"make (test-all)"*) tested=1 ;; esac ;; esac
done
[ -n "$tested" ] || { echo "make newest: md-editor's main $at has no green whole run, so the pins stay. Have its lint and test-all played on that commit first, then run this again"; exit 1; }
mkdir -p tmp
new=$(mktemp -d tmp/newest.XXXXXX)
trap 'rm -rf "$new"' EXIT
git init -q "$new"
git -C "$new" fetch -q --depth 1 "$from" "$at"
git -C "$new" show FETCH_HEAD:Makefile > "$new/its"
vim=$(pin VIM_AT "$new/its")
mermaid=$(pin MERMAID_AT "$new/its")
[ -n "$vim" ] && [ -n "$mermaid" ] || { echo "make newest: md-editor $at does not say from which engines it is built, so the pins stay"; exit 1; }
sed "s/^\(EDITOR_AT *:= *\).*/\1$at/; s/^\(VIM_AT *:= *\).*/\1$vim/; s/^\(MERMAID_AT *:= *\).*/\1$mermaid/" Makefile > "$new/ours"
cat "$new/ours" > Makefile
echo "md-editor goes to $at, as tested. Commit the Makefile by itself, before the whole run"
