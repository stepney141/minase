#!/usr/bin/env bash
# 条件に合う安い出品（EPYC 7B13か9654、オンデマンド1時間1.6ドル以下、遅い146109を除く）が出るまで10分ごとに照会し、
# 出たら、まだ誰も取っていない最小の番号から最大40本を取り（claims）、オンデマンドの実行ディレクトリで生成させる。
set -uo pipefail
D=/home/stepney141/board-games/minase/data/sparse-teacher-recording
R=/home/stepney141/board-games/minase
W=$R/data/worktrees/sparse-teacher-recording
name=$1
while true; do
  found=$(timeout 60 vastai search offers 'cpu_cores_effective>=256 rentable=true' -o 'dph' --raw 2>/dev/null |
    jq -r '[.[] | select(.cpu_name|test("7B13|9654")) | select(.cpu_cores==(.cpu_cores_effective|floor))
      | select(.machine_id != 146109 and .machine_id != 17219 and .machine_id != 151960 and .machine_id != 148460) | select(.dph_total <= 1.6)] | length')
  if [[ ${found:-0} -gt 0 ]]; then break; fi
  sleep 600
done
first=""; last=""
for i in $(seq 0 361); do
  if [[ ! -e $D/claims/book-$i ]] && ! ls $D/gen1-*/gen-1/teacher/book-$i.mnsd >/dev/null 2>&1; then
    if [[ -z $first ]]; then first=$i; fi
    if (( i - first >= 40 )); then break; fi
    echo "rented-$name" > $D/claims/book-$i
    last=$i
  elif [[ -n $first ]]; then
    break
  fi
done
if [[ -z $first ]]; then echo "取れる番号がありません"; exit 0; fi
mkdir -p $D/gen1-rented-$name
echo '{"rental_count": 0, "rentals": [], "excluded_machine_ids": [146109, 17219, 151960, 148460], "current": null}' > $D/gen1-rented-$name/state.json
DL=$(date -u -d '+30 hours' +%Y-%m-%dT%H:%M:%SZ)
source $D/rented-launch.sh
launchod "$name" "$first" "$last" 1.6 15
echo "RENTED $name $first-$last"
