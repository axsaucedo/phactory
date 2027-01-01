# result.sh NAME: puts what a part on GitHub's machines gave into out/, and names what failed on the page of the run.
mkdir -p out; cp tmp/test-part.json out/test-quick.json || exit 1
python3 - "$1" >> "$GITHUB_STEP_SUMMARY" <<'P'
import json, sys
d = json.load(open('out/test-quick.json'))
print(f"{sys.argv[1]}: {d['passed']} passed, {d['failed']} failed in {d['total_ms'] / 1000:.0f} s\n")
for r in d['results']:
    if not r['ok']: print('-', r['name'])
P
for d in tmp/runner/*/; do [ -s "$d/ph.log" ] && { echo "##### $d"; tail -n 40 "$d/ph.log"; }; done > out/ph-logs.txt 2>&1; exit 0
