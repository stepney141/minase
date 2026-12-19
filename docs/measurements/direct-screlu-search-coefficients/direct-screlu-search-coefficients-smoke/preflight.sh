#!/usr/bin/bash
set -euo pipefail
base=c4dda0b3881d2a7209dc012a8327ee20cb7dd662
candidate=9275575114332847564f57fbd2fe643dfe6b61b5
params=crates/minase/src/search/params.rs
test "$(git rev-parse "$candidate^")" = "$base"
test "$(git diff --name-only "$base" "$candidate")" = "$params"
python3 -I - "$base" "$candidate" "$params" <<'PY'
from subprocess import check_output
import re
import sys

a, b, path = sys.argv[1:]
def read(ref, file):
    return check_output(["git", "show", f"{ref}:{file}"], text=True)

def parse(text):
    return [(k, f, int(x), int(lo), int(hi))
            for k, f, x, lo, hi in re.findall(
                r"(?m)^    (\w+)\((\w+)\): ([\d_-]+), ([\d_-]+), ([\d_-]+);$", text)]

past = parse(read("bac8e2c9367107d47d8cb3c71ae6757044d0ddc8", path.replace("params.rs", "alphabeta/params.rs")))
expected = read(a, path)
current = parse(expected)
assert len(current) == len(past) == 104
assert current[84][0] == "QsearchMoveLimit" and current[85][0] == "ExpectedPlies"
changed = 0
for (k, f, x, lo, hi), (name, func, y, low, high) in zip(current[:85], past[:85], strict=True):
    assert (k, f, lo, hi) == (name, func, low, high) and lo <= y <= hi
    pattern = f"    {k}({f}): {x},"
    assert expected.count(pattern) == 1
    expected = expected.replace(pattern, f"    {k}({f}): {y},")
    changed += x != y
assert changed == 83 and read(b, path) == expected
PY
root=$PWD
here=$(dirname "$(realpath "$0")")
d=$(realpath "$1")
src=$root/data/worktrees/direct-screlu-search-coefficients/docs/measurements
git archive "$base" .cargo Cargo.toml Cargo.lock crates | tar -xC "$d"
(cd "$d" && CARGO_BUILD_JOBS=1 cargo build --release --locked --offline -p minase --bin minase --features tuning)
python3 -I "$here/verify.py" "$src/adhoc/direct-screlu-search-activation/activation.py" \
  "$d/target/release/minase" "target/match-cache/$candidate/minase" \
  data/direct-screlu-evaluation/d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451.bin >"$d/cases.txt"
test "$(wc -l < "$d/cases.txt")" = 12
sha256sum "$d/cases.txt"
python3 -I "$src/adhoc/direct-screlu-corrected-vs-v340-threads12/clockrecompute.py" direct-screlu-search-coefficients-smoke 20 >"$d/clocks.json"
sha256sum "$d/clocks.json"

for engine in "$base" "$candidate"; do
    for moves in 0 4; do
        dir="$d/$engine-$moves"
        "$root/target/match-cache/$engine/minase" data selfplay generate \
            --eval-file "$root/crates/minase/nets/test-layer-stack.bin" --output-dir "$dir" \
            --chunk-games 1 --games 3 --seed 7 --nodes 32 --random-moves "$moves" --max-ply 650 --hash-mb 1 \
            >"$dir.log" 2>&1 || { tail -20 "$dir.log"; exit 1; }
    done
done

python3 -I - "$d" "$base" "$candidate" <<'PY'
from hashlib import sha256
from pathlib import Path
import sys

for moves in (0, 4):
    data = []
    for commit in sys.argv[2:]:
        blob = (Path(sys.argv[1]) / f"{commit}-{moves}" / "teacher.mnsd").read_bytes()
        comparable = blob[:40] + blob[80:]
        print(commit, moves, len(blob), sha256(comparable).hexdigest())
        data.append(comparable)
    print(moves, sum(x != y for x, y in zip(*data, strict=True)))
PY
