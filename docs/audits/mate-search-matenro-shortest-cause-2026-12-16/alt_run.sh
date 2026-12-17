#!/usr/bin/bash
set -euo pipefail
EV=/mnt/synology_nas/minase/nnue/nets/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin
A=/home/stepney141/board-games/minase/data/audits/matenro-2026-12-12
common=(--engine /tmp/mss2/diag/target/release/minase --core 16 --hash 256 --nodes 20000000 --puzzle $A/puzzle.txt --lower-csv $A/lower.csv --matenro-json /tmp/mss/data/matenro.json --eval-file $EV)
python3 /tmp/mss2/alt_probe.py "${common[@]}" --plies 1079,1151,551,575,753,145,1657,1195,1239,1283 --only-unresolved --out-json /tmp/mss2/out/alt-hard.json
python3 /tmp/mss2/alt_probe.py "${common[@]}" --plies 129,2081,2001 --out-json /tmp/mss2/out/alt-easy.json
