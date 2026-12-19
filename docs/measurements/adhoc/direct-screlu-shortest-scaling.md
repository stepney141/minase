# 詰み探索のメモリ使用量を減らした前後で通常探索の結果を照合する

## 目的

[詰み探索の変更](../../plans/archived/mate-search-shortest-scaling.md)では、詰み探索の要求を受けたときに通常探索用の置換表を解放するようになった。
詰み探索の途中で指した手を取り消せるように、通常対局でも使う着手と終局判定の処理も変わった。
そこで、詰み探索を要求する`go mate`を送らずに、共通の処理の変更が通常探索の結果に影響したかどうかを調べた。

[前回の照合](direct-screlu-mate-integration.md)と同じく、公開版v3.5.0と対局した版を対局版、詰み手順の表示の修正を取り込んだ版を統合版と呼ぶ。
この2つに今回の版を加え、実戦の棋譜から1手番ずつ独立に読み直した。
さらに、置換表や手の選択に使う統計を持ち越したときに差が出るかを調べるため、同じ側の手番を続けて読み直した。

## コマンドライン

[前回の照合](direct-screlu-mate-integration.md#コマンドライン)を済ませ、同じ作業ディレクトリで変数を引き継いで実行する。
`base`は測定記録のディレクトリ、`d`は前回の出力先、`mate`は規則セット`JCSA`用の処理を用意した作業ディレクトリである。
`original`は対局版、`current`は統合版の実行ファイルを指す。

`net`に指定した[旧型の補正版](../direct-screlu-evaluation/direct-screlu-evaluation-corrected-ltc.md)に加え、[第3世代の重み](../nnue-generation-iteration/nnue-generation-iteration-gen3-master-stc.md)のファイルのパスを`gen3`に指定する。
測定機では`compute`でメモリ使用量を制限した。

```bash
set -euo pipefail
next=$(mktemp -d)
mkdir "$next/engine"
git archive 5365730e42eac37b27ed04b2e4d7703bc9937237 | tar -xf - -C "$next/engine"
(
    cd "$next/engine"
    compute env CARGO_BUILD_JOBS=2 cargo build --release --offline --locked -p minase --bin minase
)
engine=$next/engine/target/release/minase
sha256sum "$engine" "$current" "$original" "$net" "$gen3"
compute python3 -I "$base/direct-screlu-mate-integration/search.py" "$base" "$mate/jcsa" \
    "$current" "$engine" "$net" > "$next/equal.jsonl"
cmp "$next/equal.jsonl" "$d/equal.jsonl"
for key in c g; do
    if [[ $key == c ]]; then weights=$net; else weights=$gen3; fi
    run=(compute python3 -I "$base/direct-screlu-shortest-scaling/history.py" "$base" "$mate/jcsa")
    "${run[@]}" "$original" "$current" "$weights" > "$next/before-$key.txt"
    "${run[@]}" "$current" "$engine" "$weights" > "$next/after-$key.txt"
    cmp "$next/before-$key.txt" "$next/after-$key.txt"
    awk '{n+=$4} END {print NR,n}' "$next/after-$key.txt"
done
(cd "$next"; sha256sum equal.jsonl after-c.txt after-g.txt)
```

[1手番ずつ独立に読み直す比較](direct-screlu-mate-integration/search.py)と[同じ側の手番を続けて読み直す比較](direct-screlu-shortest-scaling/history.py)の両方で、探索前の局面と終局状態、探索で選んだ指し手を照合した。
深さ1から順に深く読み、読み終えた深さごとに評価値、累計の探索局面数、読み筋も比べた。
同じ側の手番を続けて読み直すときは、プロセスを終了せず、毎回`position`で元の棋譜どおりの手順を指定した。

`cmp`で比べるのは、対局版と統合版の照合記録と、統合版と今回の版の照合記録である。
同じ側の手番を続けて読み直した記録では、ファイル名の`c`が旧型の補正版、`g`が第3世代を表す。
各行には対局の出典、ペア内の第何局か、先後、手番数、照合した結果のSHA-256が並ぶ。
`awk`で行数と4列目の手番数の合計を確かめた。

## エンジン

統合版の作業ブランチに詰み探索の変更を含むコミット`7ca23a13`を取り込んで、今回の版を作った。

| 版 | コミット | 実行ファイルのSHA-256 |
|---|---|---|
| 対局版 | `9275575114332847564f57fbd2fe643dfe6b61b5` | `ec9183f1bffe0bfc872e97caa071c3b171fd58c3be8916cdc26ea649f56e9c5d` |
| 統合版 | `a859cc8b21a3c1d861000e50b049667e4a296e53` | `23dc40b74de616d95e1c47303c76751d90ad76eeab1dbd4e5f26ca8da07b87d4` |
| 今回の版 | `5365730e42eac37b27ed04b2e4d7703bc9937237` | `18444da99c5320e46f93d64c0f8a6cc149c86d3596590ab8536d392ea952b5bf` |

| 重み | 重みファイルのSHA-256 |
|---|---|
| 旧型の補正版 | `d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451` |
| 第3世代 | `415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9` |

## 環境

2026年12月16日にIntel Core Ultra 7 265KFで測定した。
別の処理と並行して実行したため、所要時間を比べていない。
1スレッドで置換表に256 MiBを割り当て、途中で投了させないように投了の閾値は設定できる最大の99,999とした。
[規則セット](../../rules/chu-shogi.md#第10章ローカルルール)は、手順の出典に合わせて`lishogi`か`JCSA`を指定した。

## 結果

### 1手番ずつ独立に読み直した結果

旧型の補正版を指定し、[前回と同じ延べ191手番](direct-screlu-mate-integration.md#通常探索)に2万ノードと40万ノードの上限をそれぞれ指定した。
統合版と今回の版の382件すべてで指し手が一致し、最後まで読み終えた5,773回の反復の結果も一致した。
また、両者の照合記録は、対局版と統合版の照合記録とバイト単位で一致した。

### 同じ側の手番を続けて読み直した結果

公開版v3.5.0との対局3条件から、それぞれ先後を入れ替えた最初の2局を選んだ。
相手の手番で探索した結果を持ち越さないように先手と後手でプロセスを分け、開始手順後のすべての手番を1手2万ノードまで読み直した。
旧型の補正版と第3世代のそれぞれで先後の両方を調べたため、重み1種類につき6局で2,578手番を照合した。
表の第1局と第2局の欄には、それぞれ先後の手番数の合計を示す。

| 出典 | 第1局 | 第2局 | 合計 |
|---|---:|---:|---:|
| [lishogiの短時間](direct-screlu-combined-vs-v350-stc.md) | 434 | 452 | 886 |
| [lishogiの長時間](direct-screlu-combined-vs-v350-ltc.md) | 327 | 455 | 782 |
| [JCSAの短時間](direct-screlu-combined-vs-v350-jcsa-stc.md) | 280 | 630 | 910 |

同じ重みを指定した3つの版の探索結果は、どちらの重みでも全手番で一致した。

### 照合結果のSHA-256

`equal.jsonl`は1手番ずつ独立に読み直した記録である。
同じ側の手番を続けて読み直した記録のうち、`after-c.txt`は`before-c.txt`と、`after-g.txt`は`before-g.txt`と一致した。

```text
9b3f886aed3686d06442b5c5b80d0142a10886313ccf49961fdb6fc0e0cd502d  equal.jsonl
6baf728dc8eb9554a23ff07489c8cf58ea773251e84049cf907bfe20e1c064ba  after-c.txt
3cd4e5dfc7987de86d5f6f2c2402ad092e2ecdfd4100e4d695aa68ac4389f01c  after-g.txt
```

## 結論

2種類の規則で調べた範囲では、詰み探索の変更を取り込んだ後も、探索前の局面と終局状態、選んだ指し手、深さごとの評価値、累計の探索局面数と読み筋は変わらなかった。
途中で詰み探索を要求した場合には、[通常探索用の置換表が解放される](../../guides/usi-extensions.md)ため、この結果をそのまま当てはめることはできない。
今回の照合では探索局面数に上限を設け、探索速度への影響は測っていない。
持ち時間を設けた対局の成績は、実際に使った版の結果として扱う。
