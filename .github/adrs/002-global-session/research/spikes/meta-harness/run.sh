#!/bin/sh
# The sandbox, the stand-ins and the five scenes: run.sh [--no-model] [--play] and what else day.py takes.
set -e
cd "$(dirname "$0")"
root=$(git rev-parse --show-toplevel)
[ -x "$root/target/release/ph" ] || make -C "$root" build
[ -x "$root/target/tools/release/phfake" ] || cargo build --release --manifest-path "$root/tools/runner/Cargo.toml" --target-dir "$root/target/tools"
exec uv run --no-project --python 3.13 python -B day.py "$@"
