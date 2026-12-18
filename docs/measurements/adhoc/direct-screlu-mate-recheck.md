# 詰み探索の版と訪問数の上限を替えて自己対局の終盤を調べ直す

## 目的

負けた側が途中で詰みを逃していたかどうかを調べるとき、詰み探索で判定できず、詰みかどうかが不明な手番が残る。
[詰みを確認できた手番での表示手順の比較](direct-screlu-mate-lines.md)では、このような手番は扱っていない。
そこで、同じ棋譜を[長い手順に対応した版](../../plans/archived/mate-search-long-mates.md)に[応手の表示に関する修正](../../plans/archived/mate-search-any-upper-bound-line.md)を加えた詰み探索で調べ直した。
対局後に使う詰み探索の違いと、探索に使える訪問数を増やした効果を分けて調べる。

## コマンドライン

次の測定の出力ディレクトリを表のシェル変数に指定し、対局の棋譜が`data/matches`にあるリポジトリ本体のルートで実行する。
`compute`は測定に使った作業機でメモリ使用量を制限するコマンドである。

| 変数 | 出力ディレクトリを用意する測定 | 使うデータ |
| --- | --- | --- |
| `mate` | [評価関数を比べた自己対局の検証](direct-screlu-checking-wins.md) | 2種類の規則での結果と再生用のプログラム |
| `limits` | [手数の上限と探索係数の調査](direct-screlu-move-limit.md) | 探索係数を比べた短時間と長時間の対局での結果 |
| `unresolved` | [判定がつかなかった242手番の再検証](direct-screlu-uncertain-endings.md) | 旧版で判定がつかなかった手番の一覧と調査用の実行ファイル |
| `lines` | [手順の表示を修正した版の検証](direct-screlu-mate-lines.md) | 修正版のソースと実行ファイル |
| `public` | [公開版v3.5.0との対局の検証](direct-screlu-combined-endings.md) | 2種類の規則と2通りの持ち時間での結果 |

```bash
set -euo pipefail
base=$PWD/data/worktrees/direct-screlu-search-coefficients/docs/measurements/adhoc
src=$base/direct-screlu-mate-recheck
d=$(mktemp -d)
net=/mnt/synology_nas/minase/nnue/nets/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin
old=target/match-cache/e057548780ba86738fd1c25bcd67ab24b49b7430/minase
fixed=$lines/engine/target/release/minase
compute /usr/bin/bash "$src/build.sh" "$mate" "$lines/engine" "$d"
scan() {
    compute /usr/bin/bash "$src/measure.sh" "$base" "$mate" "$lines/engine" "$d" "$net" "$1" "$2" "$3"
}
scan lishogi "$mate/all65536.jsonl" prior
scan JCSA "$mate/jcsa/65536.jsonl" jcsa
scan lishogi "$limits/stc/checking.jsonl" c1
scan lishogi "$limits/ltc/checking.jsonl" c2
scan lishogi "$public/direct-screlu-combined-vs-v350-stc/checking.jsonl" d24
scan lishogi "$public/direct-screlu-combined-vs-v350-ltc/checking.jsonl" d25
scan JCSA "$public/direct-screlu-combined-vs-v350-jcsa-stc/checking.jsonl" d26
scan JCSA "$public/direct-screlu-combined-vs-v350-jcsa-ltc/checking.jsonl" d30
compute python3 -I "$src/differences.py" "$base" "$unresolved" "$d" "$old" "$fixed" "$net" >"$d/diff.jsonl"
jq -sc 'group_by(.key) | map([.[0].key,map(.stats.verified),map(.stats.visits)])' "$d/diff.jsonl"
for mode in patched original; do
    if [[ $mode == patched ]]; then exe=$fixed; else exe=$old; fi
    compute /usr/bin/bash "$src/depth.sh" "$unresolved" "$d" \
        "$public/direct-screlu-combined-vs-v350-ltc" d25 "$mode"
    f=$d/d25/$mode-134217728
    compute python3 -I "$base/direct-screlu-checking-wins/verify.py" \
        "$base/direct-screlu-resignation/replay.py" "$exe" "$net" "$f.jsonl" 134217728 >"$f-verified.jsonl"
done
for item in d24:stc d26:jcsa-stc d30:jcsa-ltc; do
    key=${item%:*}
    prior="$public/direct-screlu-combined-vs-v350-${item#*:}"
    compute /usr/bin/bash "$src/depth.sh" "$unresolved" "$d" "$prior" "$key" patched
    f=$d/$key/patched-134217728
    if [[ $key == d24 ]]; then
        solver=$base/direct-screlu-checking-wins/verify.py
        module=$base/direct-screlu-resignation/replay.py
    else
        solver=$mate/jcsa/verify.py
        module=$mate/jcsa/replay.py
    fi
    compute python3 -I "$solver" "$module" "$fixed" "$net" "$f.jsonl" 134217728 >"$f-verified.jsonl"
done
for item in d24:stc d25:ltc d26:jcsa-stc d30:jcsa-ltc; do
    key=${item%:*}
    prior="$public/direct-screlu-combined-vs-v350-${item#*:}"
    compute python3 -I "$src/high.py" "$base" "$prior" "$d/$key" >"$d/$key/high.json"
    jq . "$d/$key"/{summary,high}.json
done
compute python3 -I "$src/additional.py" "$base/direct-screlu-mate-lines/all.tsv" "$d" >"$d/extra.tsv"
v350=target/match-cache/6ba7768bb61be2efd4833bc8707cde1baa047abe/minase
combined=target/match-cache/a859cc8b21a3c1d861000e50b049667e4a296e53/minase
direct=data/direct-screlu-evaluation/d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451.bin
verify_lines() {
    local label=$1 mib=$2 cap=$3 i file weight
    local engines=("$old" "$v350" "$fixed" "$combined")
    for i in 0 1 2 3; do
        if (( i == 3 )); then weight=$direct; else weight=$net; fi
        file=$d/$label-$i-$mib-$cap.jsonl
        compute python3 -I "$base/direct-screlu-mate-lines/lines.py" "$base" "$mate/jcsa" \
            "$d/$label.tsv" "${engines[i]}" "$weight" "$mib" "$cap" >"$file"
    done
    cmp "$d"/"$label"-{2,3}-$mib-$cap.jsonl
    compute python3 -I "$base/direct-screlu-mate-lines/summary.py" "$d"/"$label"-{0,1,2}-$mib-$cap.jsonl
}
verify_lines extra 64 8388608
jq -sr 'map(select(.shortest.status!="mate" or (.shortest.shortest|contains("status=exact")|not))) | map(.key) | unique[] | @tsv' "$d"/extra-{0,1,2}-64-8388608.jsonl >"$d/extra-more.tsv"
verify_lines extra-more 256 33554432
jq -r '. as $g | .open[] | [$g.run,$g.pair,$g.game,.[0]] | @tsv' "$d"/{d24,d25,d26,d30}/patched-134217728.jsonl | LC_ALL=C sort -u >"$d/pending.tsv"
test "$(wc -l <"$d/pending.tsv")" = 22
compute python3 -I "$base/direct-screlu-mate-lines/lines.py" "$base" "$mate/jcsa" "$d/pending.tsv" "$fixed" "$net" 256 8388608 >"$d/pending-256.jsonl"
jq -sc 'group_by([.any.status,.shortest.status]) | map([.[0].any.status, .[0].shortest.status, length])' "$d/pending-256.jsonl"
```

### どの手番を調べたか

同じ開始手順で先後を替えて指した2局を1ペアとする。
[対局を再生する処理](direct-screlu-mate-recheck/build.sh)には、各調査で使った開始手順と棋譜を与えた。
開始手順に続く手番のうち、負けた側と引き分けた双方の全手番を調べた。
4,096手で打ち切った対局を含むペアは、元の調査と同じく両局とも除いた。
手数は開始手順の直後を1手目とした。
詰み探索には初期局面からの着手列をすべて与え、同じ局面が現れたときに反復を判定できるようにした。

### 詰みを判定する条件

王将、玉将、太子を王駒と呼ぶ。
[詰み探索](direct-screlu-mate-recheck/measure.sh)には、詰む手順を1つ見つける設定`any`を使った。
攻め方が王手と相手の最後の王駒を取る手だけを指し、どの応手に対しても勝てるかどうかを調べる。
探索結果を検証できたときだけ詰みまたは不詰と数えた。
不詰の判定は王手を続けて勝つ手順がないことを表す。
王手以外の手で勝つ可能性は残る。
探索と検証で局面を訪れた回数を訪問数と呼ぶ。訪問数が上限に達した場合や、検証が完了しなかった場合は不明とした。

旧版と修正版で1手番の訪問数の上限を65,536とし、[各手番の詰みの有無を照合した](direct-screlu-mate-recheck/compare.py)。
修正版で不明な手番を含むペアを選び、そのペアの全対象手番を上限1,048,576で再び調べた。
上限を増やした後の集計には、選んだペアでは再探索の結果、それ以外のペアでは初回の結果を用いた。
詰みを検証できた手番では表示された手順を再生し、攻め方の勝ちで終わることを確かめた。
一括調査とは別に起動したエンジンでも、同じ手順と訪問数を得られることを確かめた。

[公開版v3.5.0との対局](direct-screlu-combined-endings.md)で旧版が33,554,432回まで調べても不明な手番があったペアは、[両版で訪問数の上限を134,217,728にそろえた](direct-screlu-mate-recheck/depth.sh)。
対象を旧版の結果から選んだので、この範囲で不明が減っても、全体でどちらの版が判定をつけやすいかは分からない。
[両局の対象手番の数を照合](direct-screlu-mate-recheck/high.py)し、詰みの見つかった手番を比較した。
旧版の記録は不明な手番について1局当たりの件数だけを残している。
そこで、`lishogi`の長時間対局では旧版の探索を再度行って手番も記録し、どの手番で判定が変わったかを照合した。

## エンジン

[以前の調査](direct-screlu-checking-wins.md#エンジン)に使った`2d33c8bf`の詰み探索を旧版、`f0558ed9`の詰み探索を修正版とした。
手順の上限は旧版が256手、修正版が8,192手である。
修正版には4つの候補を持つ置換表や探索経路の照合方法の変更も含まれる。
両版の差を個々の変更の効果に分解してはいない。

別プロセスでの検証には[手順を照合した測定と同じ実行ファイル](direct-screlu-mate-lines.md#エンジン)を使った。
旧版は`e0575487`、修正版は`f0558ed9`を使い、どちらも第3世代の重みで起動した。
旧版で一括調査に使った`2d33c8bf`と個別の手順の検証に使った`e0575487`で、詰み探索のソースに違いはない。
[先に検証した47手番に含まれない手番](direct-screlu-mate-recheck/additional.py)では、v3.5.0と、通常対局の改良を取り込んだ`a859cc8b`でも手順を照合した。
前者には第3世代、後者には[通常対局用に選んだ補正版](../../adr/archive/use-the-selected-direct-network-for-play-and-search-comparisons.md)の重みを指定した。
重みはエンジンを起動するときに読み込むが、詰み探索では評価関数を使わない。
以下では、補正版の重みを使い、探索係数83項目をv2.6.0の値に戻した`92755751`を改良版と呼ぶ。

## 環境

2026年12月15日にIntel Core Ultra 7 265KFで測定した。
1つの処理に1コアを割り当て、同時に実行した自己対局とは使用するコアを分けた。
[規則セット](../../rules/chu-shogi.md#第10章ローカルルール)は棋譜に記録された`lishogi`か`JCSA`を使った。
`JCSA`は日本中将棋連盟の規則に基づき、千日手の扱いだけは`lishogi`と同じ規則`R1`を使う。
置換表は、容量を変えたと明記した場合を除いて4 MiBとし、経過時間は制限しなかった。

## 結果

### 全手番で同じ上限を使った場合

対象は7,142局、延べ1,643,586手番だった。
訪問数の上限を65,536にそろえると、旧版も修正版も同じ47手番で詰みを確認した。
修正版で不明な手番は2,296手番で、旧版より4手番少なかった。
規則と持ち時間によっては修正版のほうが不明な手番が多かった。

表の再探索後の列は、修正版で不明な手番があったペアだけを、同じ修正版で上限を1,048,576に増やして調べ直した後の件数である。
評価関数の欄には評価関数の採否に使った対局と、その前後に条件を調べた対局が含まれる。
探索係数の欄は補正版同士の対局、対公開版の欄は改良版とv3.5.0との対局を指す。

| 対局 | 局数 | 手番数 | 両版で詰み | 旧版で不明 | 修正版で不明 | 再探索後に詰み | 再探索後に不明 |
|---|---:|---:|---:|---:|---:|---:|---:|
| 評価関数、`lishogi` | 4,582 | 1,050,636 | 39 | 1,632 | 1,633 | 43 | 911 |
| 評価関数、`JCSA` | 400 | 93,152 | 2 | 58 | 58 | 2 | 26 |
| 探索係数、短時間 | 290 | 70,097 | 1 | 184 | 184 | 1 | 127 |
| 探索係数、長時間 | 272 | 65,415 | 0 | 198 | 199 | 0 | 118 |
| 対公開版、`lishogi`短時間 | 400 | 91,002 | 3 | 76 | 76 | 4 | 35 |
| 対公開版、`lishogi`長時間 | 398 | 89,713 | 0 | 37 | 36 | 0 | 20 |
| 対公開版、`JCSA`短時間 | 400 | 89,809 | 1 | 73 | 69 | 1 | 26 |
| 対公開版、`JCSA`長時間 | 400 | 93,762 | 1 | 42 | 41 | 1 | 25 |
| 合計 | 7,142 | 1,643,586 | 47 | 2,300 | 2,296 | 52 | 1,288 |

再探索後は、詰みが見つかった局が29局から32局に、手番数が47から52に増えた。
増えた5手番のうち、2手番は既に別の手番で詰みが見つかっていた対局だった。
同じ対局では、ある手番で詰みを逃しても、相手の応手によって再び詰むことがある。

### 探索係数を比べた対局で一方だけが判定できた手番

探索係数の判定に使った対局では、[旧版で上限を1,048,576に増やした調査](direct-screlu-move-limit.md)と比べた。
不明が残った手番は短時間でどちらも127手番、長時間で旧版115手番、修正版118手番だった。
手番を一つずつ比べると、短時間2手番と長時間5手番で、一方だけが不明だった。

[その7手番を別のプロセスで検証した](direct-screlu-mate-recheck/differences.py)。
置換表4 MiB、訪問数1,048,576では、7手番のうち5手番で旧版だけが、残る2手番で修正版だけが不詰を確認した。
置換表を64 MiB、訪問数を8,388,608に増やすと、5手番は両版が不詰を確認した。
残る2手番は、長時間の第6ペア第1局の1,006手目と1,008手目だった。
どちらも小さな上限で旧版が不詰を確認していたが、大きな上限では両版とも不明になった。
置換表の容量と訪問数の両方を変えているため、いずれが判定の差を生んだかは区別できない。

### 公開版との対局をさらに調べた結果

旧版が33,554,432回まで調べても不明な手番が残った23ペア46局について、訪問数の上限を134,217,728にそろえた。
次の表の右端2列では、不明な手番がいくつあっても1局と数えた。詰みを確認できた別の手番がある局も含む。

| 対局 | 局数 | 手番数 | 両版で詰み | 旧版で不明 | 修正版で不明 | 旧版で不明が残った局 | 修正版で不明が残った局 |
|---|---:|---:|---:|---:|---:|---:|---:|
| `lishogi`短時間 | 12 | 2,978 | 4 | 13 | 10 | 5 | 4 |
| `lishogi`長時間 | 6 | 1,366 | 0 | 3 | 2 | 3 | 2 |
| `JCSA`短時間 | 14 | 3,501 | 0 | 6 | 6 | 4 | 4 |
| `JCSA`長時間 | 14 | 3,762 | 0 | 6 | 4 | 5 | 3 |
| 合計 | 46 | 11,607 | 4 | 28 | 22 | 17 | 13 |

両版で詰みを確認した4手番は、[第5ペアと第18ペア](direct-screlu-combined-endings.md)の各第2局の同じ手番だった。
`lishogi`長時間で判定が異なったのは第4ペア第1局の414手目だけで、旧版では不明、修正版では不詰だった。
`JCSA`短時間では、不明な手番数が両版とも6手番だったが、第110ペア第1局では旧版だけに不明な手番が残った。
逆に第161ペア第2局では、旧版は全手番を判定できたが、修正版では388手目だけが不明だった。

[一括調査](direct-screlu-combined-endings.md)で訪問数の上限が33,554,432までの結果をそのまま使い、最後の段階の46局だけを修正版で置き換えると、改良版が負けた382局のうち詰みがあった局数は2〜12局となる。
不明な手番が残った13局のうち、12局は改良版の敗局で、この中には詰みが見つかった2局がどちらも含まれる。
公開版の1,210敗では2〜3局だった。
この範囲は、全ての局面を修正版だけで深く調べたときの値とは限らない。

修正版で不明だった22手番では、置換表を4 MiBから256 MiBに増やし、訪問数の上限を8,388,608に下げて、詰みの有無と最短手数を別々に調べた。
22手番とも、どちらの探索も訪問数の上限に達し、不明のままだった。
この条件では、置換表を大きくしても少ない訪問数で判定できた例はなかった。

### 以前の表示手順の比較に含まれなかった5手番

[先の調査で手順を比べた47手番](direct-screlu-mate-lines.md)と、今回の上限65,536で詰みを確認した47手番には、1手番の違いがある。
先の調査に含まれていた`lishogi`短時間の第5ペア第2局の546手目は、今回は上限を1,048,576にして初めて詰みを確認した。
一方、`JCSA`長時間の第134ペア第1局の485手目は先の調査に含まれず、今回は上限65,536で詰みを確認した。
以下では、再探索を含む52手番のうち、先の調査に含まれなかった5手番を扱う。

[先の調査](direct-screlu-mate-lines.md)と同じく、詰む手順を1つ求める場合と、最短手数を求める場合とで、表示された手順の長さを比べた。
最初に置換表を64 MiB、訪問数の上限を8,388,608とし、最短手数が確定しなかった3手番は256 MiB、33,554,432に増やして調べた。
手数の照合ができるように、次の表では開始手順の長さも示す。手番を表す手数には開始手順を含めていない。

| 対局 | ペア | 局 | 開始手順の手数 | 手番 | 実戦の手 | 詰みの初手 | 修正版が最初に示した手数 | 最短手数または上限 |
|---|---:|---:|---:|---:|---|---|---:|---:|
| [補正版と第3世代、2万ノード](direct-screlu-corrected-vs-gen3-nodes20000.md) | 167 | 2 | 12 | 360 | `4h3i` | `5b5j+` | 45 | 29以下 |
| [第3世代同士](../direct-screlu-evaluation/direct-screlu-evaluation-placement-control.md) | 18 | 2 | 8 | 500 | `7a7b` | `3c1e` | 57 | 31 |
| [補正版と第3世代、短時間](../direct-screlu-evaluation/direct-screlu-evaluation-placement-corrected.md) | 80 | 1 | 10 | 721 | `2c1b` | `2i2d` | 61 | 35以下 |
| [v2.6.0の重みと第3世代](../direct-screlu-evaluation/direct-screlu-evaluation-placement-v260.md) | 34 | 1 | 9 | 454 | `12b12a` | `3k7g` | 49 | 27 |
| [改良版とv3.5.0、`JCSA`長時間](direct-screlu-combined-vs-v350-jcsa-ltc.md) | 134 | 1 | 11 | 485 | `9g9h` | `9g5k` | 19 | 17 |

5手番とも、旧版とv3.5.0が最初に表示した手順は3手だった。
v3.5.0と修正版の間では、最初の探索の訪問数と初手は一致したが、修正版が表示した手順は19〜61手に延びた。
修正版と`a859cc8b`では、最短手数を調べた結果も含めて記録がすべて一致した。
5手番のうち3手番で最短手数が確定し、残る2手番では、より短い詰みを否定するまでの検証が終わらなかった。

どの手番でも実戦では表の詰みの初手を選ばなかった。
別の初手で詰む可能性もあり、表だけから、この1手で勝ちを逃したとは判断できない。

## 結論

訪問数の上限を65,536にそろえたとき、7,142局で詰みを確認した47手番は旧版と修正版で一致した。
修正版では、訪問数の上限を増やして調べ直すことで、さらに5手番で詰みを確認できた。
一方、どちらか一方でしか不詰を確認できない手番も残った。
不明な手番には、さらに詰みが隠れている可能性がある。

修正版では表示する応手が変わり、初めて手順を比べた5手番でも3手で終わる表示は解消した。
詰む手順を1つ求める探索で表示した手数は、最短手数が分かるときも、それより長い場合がある。
通常対局でこれらの局面から勝てるかを評価する際には、詰みの有無、手順の長さ、実戦での着手を区別する必要がある。
