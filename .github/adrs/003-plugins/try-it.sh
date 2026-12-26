#!/bin/sh
set -eu
ph=${1:-$HOME/.ph-dev}
[ "$ph" != "$HOME/.ph" ] || { echo "not into the real ph" >&2; exit 1; }
repo=$(cd "$(dirname "$0")/../../.." && pwd)
mkdir -p "$ph/plugins-data/detached"
for n in worktrees disk models detached; do mkdir -p "$ph/plugins/$n" && cp "$repo/plugins/$n"/* "$ph/plugins/$n/"; done
cp "$repo/plugins/detached/sessions.jsonl" "$ph/plugins-data/detached/"

about = every git worktree of every repository: create, land, clean up
key = W
feed = /usr/bin/env PATH=$path ./feed
END
about = what takes the space in a folder
key = D
feed = /usr/bin/env PATH=$path ./feed
END
about = a 3D model or scene, turned with the arrow keys
opens = gltf glb scene
END
conf detached <<END
about = agent sessions that run without a pane, as rows in ph
feed = /usr/bin/env PATH=$path ./feed
END
about = the orb and the map of your agents
place = tab
END
about = what the agents did over hours and days
key = T
place = tab
END
about = where the space of a folder went, as blocks
key = B
END
# Only a command: a view runs again after a restart of ph, and the build with it.
about = a run of make as it happens
END
