#!/usr/bin/bash
set -euo pipefail
src=$(dirname "$(realpath "$0")")
d=$(realpath "$1")
short=$(realpath "$2")
module=$(realpath "$3")
bin=target/match-cache/e057548780ba86738fd1c25bcd67ab24b49b7430/minase
net=data/direct-screlu-evaluation/d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451.bin
sed 's/trial, "any", budget/trial, "shortest", budget/' "$src"/defenses.py >"$d"/shortest.py
test "$(diff -U0 "$src"/defenses.py "$d"/shortest.py | grep -c '^@@')" = 1
python3 -I "$d"/shortest.py "$module" "$src"/verify.py "$bin" "$net" "$short"/defense.jsonl 1000000 >"$d"/resist.jsonl
python3 -I "$d"/shortest.py "$d"/jreplay.py "$d"/jverify.py "$bin" "$net" "$short"/jcsa/defense.jsonl 1000000 >"$d"/jresist.jsonl
python3 -I - "$d" <<'PY'
from collections import Counter
from pathlib import Path
import json
import sys

def read(stem):
    return map(json.loads, (Path(sys.argv[1]) / (stem + ".jsonl")).read_text().splitlines())

for first, second in (("defenses","resist"), ("jcsa","jresist")):
    changes = Counter()
    lengths = Counter()
    for a,b in zip(read(first),read(second),strict=True):
        assert all(a[k]==b[k] for k in ("run","pair","game","hand","move"))
        changes[a["status"],b["status"]] += 1
        if b["status"]=="mate":
            fields=dict(x.split("=") for x in b["shortest"].split()[3:])
            n=int(fields["plies"])
            assert n >= 6
            lengths[fields["status"],n] += 1
    print(first, changes, lengths)
PY
sha256sum "$d"/{resist,jresist}.jsonl
