#!/bin/bash
# 1問をfmcsで解く。引数: 問題ID。
# 環境変数: B（測定ディレクトリ）、W（fmcs.exe、wineprefix、および問題ファイルのあるディレクトリ）、COND（条件名）、
# OPTS（fmcsへ渡す追加の指定）、PLY（空でなければ問題の手数 #n をこの値に置き換える）、
# SLOT（xargs --process-slot-var が設定する0始まりの番号。同じ番号の性能コアへ固定する）。
# 先の比較測定の run_fmcs.sh との違いは、script に画面出力の時刻の記録（timing.txt）を取らせる点だけである。
set -u
id=$1; d=$B/fmcs-$COND/$id
rm -rf "$d"; mkdir -p "$d"
if [ -n "$PLY" ]; then
  iconv -f cp932 -t utf-8 "$W/problems/$id.fmi" | sed -E "s/#[0-9]+[[:space:]]*\$/#$PLY/" | iconv -f utf-8 -t cp932 > "$d/p.fmi"
else
  cp "$W/problems/$id.fmi" "$d/p.fmi"
fi
cd "$d"
WINEPREFIX=$W/wineprefix WINEDEBUG=-all /usr/bin/time -v -o time.txt timeout 420 taskset -c "$SLOT" \
  script -f -q -e -T timing.txt -m advanced -c "wine $W/bin/fmcs.exe /Ip.fmi /Oout.fmo $OPTS /LT=5M /XV" screen.raw.log < /dev/null > /dev/null 2>&1
echo "exit=$?" > status.txt
