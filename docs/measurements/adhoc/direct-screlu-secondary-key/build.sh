#!/usr/bin/bash
set -euo pipefail
# Run at the repository root. Pass the scratch directory and two directories used in the earlier conversions.
d=$1
quant=$2
archive=$3
convert=$4
test "$(git rev-parse --show-toplevel)" = "$PWD"
test -n "$d" && test "${d:0:1}" = /
commit=$(jq -er .commit "$d/policy.json")
mkdir "$d/source"
git archive "$commit" .cargo Cargo.lock Cargo.toml crates | tar -xf - -C "$d/source"
export CARGO_TARGET_DIR="$d/source/target"
rustc -Vv
cargo -V
for table in u c probe;do
  python3 -I "$d/prepare.py" "$d" "$quant" "$archive" "$convert" "$table"
  (cd "$d/source" && cargo build --locked --offline --release -j 2 -p minase)
  case "$table" in
    u|c) output=order-$table ;;
    probe) output=probe ;;
    *) exit 2 ;;
  esac
  test ! -e "$d/$output"
  cp "$d/source/target/release/minase" "$d/$output"
done
cd "$d"
python3 -I - <<'PY'
import hashlib, json
from pathlib import Path
hashes={n:hashlib.sha256(Path(n).read_bytes()).hexdigest() for n in ("order-u","order-c","probe")}
assert len(set(hashes.values()))==3
with Path("build.json").open("x") as f:
    json.dump(hashes,f,indent=2)
print(hashes)
PY
