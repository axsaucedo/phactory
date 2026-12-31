"""The names of the workflows of one part, with commas, as ONLY and the runner's --only take them: parts.py 2/8, or parts.py alone.
parts.py rest FOLDER: every workflow that is not green in the results of a run elsewhere, so what still has to be played here. FOLDER has
run.json, with the branch_commit that was played, and the results of each part in */test-quick.json.
All parts and alone together are every workflow once. What is left out is said on stderr. tests/parts.txt has the seconds."""
import json
import pathlib
import subprocess
import sys

root = pathlib.Path(__file__).resolve().parent.parent
part, linux = sys.argv[1], sys.platform.startswith("linux")
lines = [x.split() for x in (root / "tests/parts.txt").read_text().splitlines() if x and x[0] != "#"]
listed = {x[0]: x for x in lines}
names = sorted(f.stem for f in (root / "tests/workflows").glob("*.wf"))


def seconds(name):
    said = listed[name][2 if linux else 1] if name in listed else "-"
    return 3.0 if said == "-" else float(said)


def word(name):
    return "".join(listed.get(name, [])[3:])


def say(what, those):
    if those:
        print(f"parts: {what}: {' '.join(those)}", file=sys.stderr)


say("not played, only a Mac can check them", [n for n in names if linux and word(n) == "mac"])
say("no line in tests/parts.txt, counted as 3 s", [n for n in names if n not in listed])
say("a line without a workflow", [n for n in listed if n not in names])
names = [n for n in names if not (linux and word(n) == "mac")]
alone = [n for n in names if word(n) == "alone"]
if part == "alone":
    mine = alone
elif part == "rest":
    if len(sys.argv) != 3:
        sys.exit("parts: rest needs the folder with the results of the run elsewhere")
    run = pathlib.Path(sys.argv[2])

    def git(*words):
        return subprocess.run(["git", "-C", root, *words], capture_output=True, text=True, check=True).stdout.strip()

    # Green there says something about these files only if they are the same.
    played = json.loads((run / "run.json").read_text())["branch_commit"]
    if played != git("rev-parse", "HEAD"):
        sys.exit(f"parts: that run played {played}, and this folder is at another commit")
    if git("status", "--porcelain"):
        sys.exit("parts: this folder has changes that no commit has, so that run says nothing about it")
    results = [r for f in sorted(run.glob("*/test-quick.json")) for r in json.loads(f.read_text())["results"]]
    # One that was red anywhere is not green, whatever another part says of it.
    red = {r["name"] for r in results if not r["ok"]}
    mine = [n for n in names if n in red or n not in {r["name"] for r in results}]
    if not mine:
        sys.exit("parts: nothing is left to play here")
else:
    k, of = map(int, part.split("/"))
    if not 1 <= k <= of:
        sys.exit(f"parts: {part}: the first is 1/{of}")
    say("not in this part, play them with nothing beside: alone", alone)
    parts = [[0.0, []] for _ in range(of)]
    # The longest first, each to the part that has least so far.
    for n in sorted(set(names) - set(alone), key=lambda n: (-seconds(n), n)):
        least = min(parts, key=lambda p: p[0])
        least[0] += seconds(n)
        least[1].append(n)
    mine = parts[k - 1][1]
    if not mine:
        sys.exit(f"parts: {part} is empty")
print(f"parts: {part}: {len(mine)} workflows, {sum(map(seconds, mine)):.0f} s added up", file=sys.stderr)
print(",".join(mine))
