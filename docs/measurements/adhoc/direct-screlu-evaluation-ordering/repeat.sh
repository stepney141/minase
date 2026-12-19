#!/usr/bin/bash
set -euo pipefail
quiet=$1
archive=$2
runner=$3
export CARGO_BUILD_JOBS=1 CARGO_NET_OFFLINE=true
echo "$(jq -er .runner_sha256 "$quiet/policy.json")  $runner" | sha256sum -c
for which in u c; do
    case $which in
        u) ref=rug ;;
        c) ref=gc3 ;;
        *) exit 2 ;;
    esac
    net=$(jq -er --arg k "$which" '.converted_sha256[$k]' "$quiet/policy.json")
    opponent=$(jq -er .converted_sha256.g "$quiet/policy.json")
    test ! -e "$quiet/repeat-$which"
    compute "$runner" match run --run-dir "$quiet/repeat-$which" --seed 6813004000000 \
        --candidate "$quiet/order-$which --protocol usi" \
        --candidate-option EvalFile="$archive/$net.bin" \
        --baseline commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
        --baseline-option EvalFile="$archive/$opponent.bin" \
        --rules lishogi --each nodes=20000 --concurrency 1 elo --pairs 1
    python3 -I - "$quiet" "$which" "$ref" <<'PY'
import json
from pathlib import Path
import sys

d,which,ref=sys.argv[1:]
d=Path(d)
policy=json.loads((d/"policy.json").read_bytes())
new=d/("repeat-"+which)
old=Path("data/matches",policy["folders"][ref])
manifest=json.loads((new/"manifest.json").read_bytes())
a=manifest["candidate"]
assert a["identity"]["kind"]=="command"
assert a["identity"]["program"]==str(d/("order-"+which))
assert a["identity"]["args"]==["--protocol","usi"] and a["identity"]["protocol"]=="usi"
assert a["network_sha256"]==policy["converted_sha256"][which]
assert manifest["baseline"]["identity"]["sha256"]==policy["binary"]
assert manifest["baseline"]["network_sha256"]==policy["converted_sha256"]["g"]
assert manifest["hash_mb"]=={"candidate":256,"baseline":256}
assert manifest["engine_threads"]=={"candidate":1,"baseline":1}
original,actual=[json.loads((path/"pairs"/"00000000000000000001.json").read_bytes()) for path in (old,new)]
for field in ("pair_number","pair_seed","opening","category"):
    assert original[field]==actual[field]
for previous,current in zip(original["games"],actual["games"],strict=True):
    for field in ("candidate_color","candidate_seed","baseline_seed","termination"):
        assert previous[field]==current[field]
    for x,y in zip(previous["turns"],current["turns"],strict=True):
        for field in ("side","response","ponder","evaluation","stop_reason"):
            assert x[field]==y[field]
    print(ref,current["candidate_color"],len(current["turns"]))
PY
done
