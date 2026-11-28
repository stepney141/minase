#!/usr/bin/env bash
# 引数のコマンドをユーザのsystemdのサービスで動かし、cgroupのmemory.statのanonの最大を0.2秒ごとに読む。
#   peak.sh <単位名> <コマンド...>   標準出力の最後の行に "peak_anon_bytes <値>" を出す。
set -euo pipefail
unit=$1; shift
systemd-run --user --quiet --collect --unit "$unit" -p MemoryAccounting=yes --working-directory "$PWD" "$@"
cg=/sys/fs/cgroup$(systemctl --user show -p ControlGroup --value "$unit")
peak=0
while systemctl --user is-active --quiet "$unit"; do
  a=$(awk '$1=="anon"{print $2}' "$cg/memory.stat" 2>/dev/null || echo 0)
  [ -n "$a" ] && [ "$a" -gt "$peak" ] && peak=$a
  sleep 0.2
done
result=$(systemctl --user show -p Result --value "$unit" 2>/dev/null || echo unknown)
echo "result $result"
echo "peak_anon_bytes $peak"
