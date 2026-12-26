#!/bin/sh
# Puts eight plugins into the staging copy of ph (~/.ph-dev), never into the real one (~/.ph), with a copy of the four programs
set -eu
ph=${1:-$HOME/.ph-dev}
[ "$ph" != "$HOME/.ph" ] || { echo "not into the real ph" >&2; exit 1; }
repo=$(cd "$(dirname "$0")/../../.." && pwd)
bin=$ph/plugins-data/bin
mkdir -p "$bin"
    name=$1 from=$own/$2/$3/$1
    if [ -x "$from" ]; then cp "$from" "$bin/$name.new" && mv "$bin/$name.new" "$bin/$name"
    elif [ -x "$bin/$name" ]; then echo "$from is not there, so the copy of before stays"
}
path=$bin:/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin
mkdir -p "$ph/plugins-data/detached"
for n in worktrees disk models detached; do mkdir -p "$ph/plugins/$n" && cp "$repo/plugins/$n"/* "$ph/plugins/$n/"; done
cp "$repo/plugins/detached/sessions.jsonl" "$ph/plugins-data/detached/"

about = every git worktree of every repository: create, land, clean up
run = $bin/wtt
view = $bin/wtt
key = W
feed = /usr/bin/env PATH=$path ./feed
END
about = what takes the space in a folder
run = $bin/disk-usage
view = $bin/disk-usage
key = D
feed = /usr/bin/env PATH=$path ./feed
END
about = a 3D model or scene, turned with the arrow keys
run = $bin/e3d view
view = $bin/e3d view
opens = gltf glb scene
END
conf detached <<END
about = agent sessions that run without a pane, as rows in ph
feed = /usr/bin/env PATH=$path ./feed
END
about = the orb and the map of your agents
run = $bin/e2d $own/engine-2d/apps/home/home.js
view = $bin/e2d $own/engine-2d/apps/home/home.js
place = tab
END
about = what the agents did over hours and days
run = $bin/e2d $own/engine-2d/apps/timeline/timeline.js
view = $bin/e2d $own/engine-2d/apps/timeline/timeline.js
key = T
place = tab
END
about = where the space of a folder went, as blocks
run = $bin/e2d $own/engine-2d/apps/disk/disk.js
view = $bin/e2d $own/engine-2d/apps/disk/disk.js
key = B
END
# Only a command: a view runs again after a restart of ph, and the build with it.
about = a run of make as it happens
run = /usr/bin/env E2D=$bin/e2d PATH=$path python3 $own/engine-2d/apps/monitor/monitor.py
END
