# 相手の次の手を予想できた割合と的中率

## 目的

minaseには相手の次の手を予想し、相手の手番中にその先を読む機能（先読み）がある。
[予想手の選び方を決めたときの試験](../../adr/take-ponder-move-from-the-pv.md)では、探索で選んだ手順（読み筋）の2手目から、指し手の97.1%で予想手を返すことができた。
今回は[直近の評価関数の比較](../../plans/archived/direct-screlu-evaluation.md)で、予想手をどれだけ返せたか、相手の着手とどの程度一致したかを調べた。
先読みを有効にしたときの勝敗と、予想の外れで無駄になる処理時間はこの集計からは分からない。

## コマンドライン

先読みを切って指した7通りの対局を使った。
この条件でも、minaseは対局用の通信規約であるUniversal Shogi Interface（USI）の`bestmove`応答に予想手を含めることがある。
先読みが可能だった回数と的中数を求めるため、[対局実行器と同じ集計関数](../../../crates/minase/src/harness/ponder_stats.rs)に先読みを使う条件を指定し、[保存した着手と予想手を再生した](direct-screlu-predictions/recount.rs)。
1ペアは同じ開始手順で先後を入れ替えた2局である。
各測定の最終集計に入ったペアから、どちらかが手数の上限に達したペアを除いた。

```bash
set -euo pipefail
work=$PWD/data/worktrees/direct-screlu-evaluation
src=$PWD/data/worktrees/direct-screlu-search-coefficients/docs/measurements/adhoc/direct-screlu-predictions
d=$(mktemp -d)
cp "$src/recount.rs" "$work/Cargo.lock" "$d"
cat > "$d/Cargo.toml" <<EOF
[package]
name = "recount"
version = "0.1.0"
edition = "2024"
[[bin]]
name = "recount"
path = "recount.rs"
[dependencies]
minase-core = { path = "$work/crates/minase-core" }
minase = { path = "$work/crates/minase" }
serde_json = "1"
[workspace]
EOF
runs=(
    data/matches/direct-screlu-evaluation-placement-control
    data/matches/direct-screlu-evaluation-placement-corrected
    data/matches/direct-screlu-evaluation-placement-v260
    data/matches/direct-screlu-evaluation-corrected-vs-v260-stc
    data/matches/direct-screlu-evaluation-corrected-stc
    data/matches/direct-screlu-evaluation-corrected-ltc
    data/matches/direct-screlu-corrected-vs-gen3-nodes20000
)
CARGO_BUILD_JOBS=1 taskset -c 18 cargo build --offline --release --manifest-path "$d/Cargo.toml"
taskset -c 18 "$d/target/release/recount" "${runs[@]}" > "$d/counts.txt"
taskset -c 18 python3 -I "$src/predict.py" "$d/counts.txt" > "$d/predictions.json"
sha256sum "$d/counts.txt" "$d/predictions.json"
```

## エンジン

いずれもコミット`e057548780ba86738fd1c25bcd67ab24b49b7430`のminaseを使った。
第3世代は比較開始時の標準の重みであり、v2.6.0は当時の公開版に組み込まれた重みを指す。
補正版はv2.6.0の後で別に学び直した重みを[対局の結果に合わせて補正したもの](direct-screlu-correction-and-piece-removal.md)である。
表では各測定で評価の対象となった側を候補、その相手を基準と呼ぶ。
対照では、両者が同じ第3世代の重みを使う。

| 条件 | 候補の重み | 基準の重み | 有効ペア数 |
| --- | --- | --- | ---: |
| [対照](../direct-screlu-evaluation/direct-screlu-evaluation-placement-control.md) | 第3世代 | 第3世代 | 199 |
| [短時間](../direct-screlu-evaluation/direct-screlu-evaluation-placement-corrected.md) | 補正版 | 第3世代 | 200 |
| [v2.6.0対第3世代](../direct-screlu-evaluation/direct-screlu-evaluation-placement-v260.md) | v2.6.0 | 第3世代 | 200 |
| [補正版対v2.6.0](../direct-screlu-evaluation/direct-screlu-evaluation-corrected-vs-v260-stc.md) | 補正版 | v2.6.0 | 599 |
| [短時間の選別](../direct-screlu-evaluation/direct-screlu-evaluation-corrected-stc.md) | 補正版 | 第3世代 | 154 |
| [長時間の検定](../direct-screlu-evaluation/direct-screlu-evaluation-corrected-ltc.md) | 補正版 | 第3世代 | 164 |
| [2万局面](direct-screlu-corrected-vs-gen3-nodes20000.md) | 補正版 | 第3世代 | 200 |

## 環境

2026年12月14日にIntel Core Ultra 7 265KF（物理20コア、論理20コア）の18番のコアで集計した。
対局の規則はすべて`lishogi`で、両者とも探索は1スレッド、置換表は256 MiBだった。
7条件のうち5条件では持ち時間10秒に1手0.1秒を加算した。
長時間の検定では持ち時間60秒に1手0.2秒を加算し、2万局面の条件では1手に読む局面数の上限を2万とした。
対照、短時間、v2.6.0対第3世代、2万局面の4条件では、同じ200通りの開始手順を使った。
条件間で重なる開始手順があるので、7条件の有効ペア数を合計した延べ1,716ペアを独立した標本とは見なさない。

## 結果

### 予想手を返せた割合と的中率

予想手を返した割合は、予想手を返した回数を、開始手順の後にその側が指した全着手数で割った値である。
全着手数には対局を終わらせた手も含む。
的中率は、相手が実際に予想どおりに指した回数を、返した予想手の数で割った値である。
最後の列では、開始手順を除いて先後を合わせた最初の100手で返した予想手を分母とした。

予想手が不合法な場合や予想手で対局が終わる場合は先読みを始められない。
今回の予想手はすべて合法で、先読みを始められる手だった。
記録を[別に集計した結果](direct-screlu-predictions/predict.py)でも、着手数、予想手の数、的中数は対局実行器の関数で再計算した値と一致した。
再生結果の`counts.txt`のSHA-256は`6024256d595728a48b72b985417f336390a66dc2e7f8df673f607bbb80393caf`、集計結果の`predictions.json`は`0d0875a58587d0fcc5bfc59d13ca2ccaa6abbcf34c0c17f616b3ff504af36a13`だった。

| 条件 | 予想する側 | 着手数 | 予想手の数 | 返した割合 | 的中数 | 的中率 | 最初の100手での的中率 |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 対照 | 候補 | 94,922 | 70,660 | 74.44% | 34,952 | 49.47% | 52.86% |
| 対照 | 基準 | 94,921 | 70,595 | 74.37% | 34,897 | 49.43% | 53.59% |
| 短時間 | 候補 | 92,188 | 69,854 | 75.77% | 19,324 | 27.66% | 20.49% |
| 短時間 | 基準 | 92,145 | 66,563 | 72.24% | 18,832 | 28.29% | 22.86% |
| v2.6.0対第3世代 | 候補 | 90,603 | 71,183 | 78.57% | 22,331 | 31.37% | 29.60% |
| v2.6.0対第3世代 | 基準 | 90,572 | 66,134 | 73.02% | 20,899 | 31.60% | 30.25% |
| 補正版対v2.6.0 | 候補 | 270,089 | 203,936 | 75.51% | 70,065 | 34.36% | 14.84% |
| 補正版対v2.6.0 | 基準 | 269,793 | 208,829 | 77.40% | 72,095 | 34.52% | 18.22% |
| 短時間の選別 | 候補 | 73,684 | 56,139 | 76.19% | 15,551 | 27.70% | 20.46% |
| 短時間の選別 | 基準 | 73,634 | 53,485 | 72.64% | 14,877 | 27.82% | 22.56% |
| 長時間の検定 | 候補 | 78,638 | 59,240 | 75.33% | 16,789 | 28.34% | 20.81% |
| 長時間の検定 | 基準 | 78,580 | 57,184 | 72.77% | 16,451 | 28.77% | 23.49% |
| 2万局面 | 候補 | 82,125 | 79,122 | 96.34% | 18,668 | 23.59% | 17.03% |
| 2万局面 | 基準 | 82,081 | 79,398 | 96.73% | 19,245 | 24.24% | 19.09% |

第3世代同士では最初の100手でも半数以上が的中した。
補正版が第3世代の着手を予想したときには、短時間の対局でも長時間の対局でも、最初の100手では約2割、全体でも3割未満にとどまった。
一方、補正版が予想手を返した割合は2万局面の条件で96.34%、短時間で75.77%、長時間の検定で75.33%だった。

### 予想手を返せなかった局面

補正版と第3世代の対局から短時間、長時間の検定、2万局面の3条件を選び、予想手を返せないのは1手しか読めなかったためかを調べた。
予想手を返さなかった手のうち、最後の手を除き、通常の評価値（`score cp`）で深さ2以上の探索を完了していた手を数えた。
表の平均の深さは、これらの手だけから求めた。
最後の列では、深さや評価値を問わず、相手の応手と次の自分の手番が記録された場合に限って思考時間を集計した。
対局実行器が探索開始の指示から応答の受信までに測った経過時間を思考時間とした。
予想手を返さなかった直後に相手が使った時間を、相手が使った合計時間で割った。

| 条件 | 予想する側 | 予想手なし（手） | うち通常の評価値で深さ2以上（手） | 平均の深さ（手） | 相手の思考時間のうち予想手がなかった割合 |
| --- | --- | ---: | ---: | ---: | ---: |
| 短時間 | 補正版 | 22,334 | 21,695 | 16.64 | 25.50% |
| 短時間 | 第3世代 | 25,582 | 25,033 | 16.35 | 29.60% |
| 長時間の検定 | 補正版 | 19,398 | 18,844 | 19.27 | 26.68% |
| 長時間の検定 | 第3世代 | 21,396 | 20,945 | 19.34 | 29.77% |
| 2万局面 | 補正版 | 3,003 | 2,565 | 10.24 | 3.20% |
| 2万局面 | 第3世代 | 2,683 | 2,260 | 10.31 | 2.77% |

短時間の補正版では、予想手を返さなかった22,334手のうち21,695手が通常の評価値で深さ2以上だった。
このうち2,170手は評価値の絶対値が300未満だった。
探索の深さが1にとどまった場合や、詰みを読み切った場合だけでは予想手が少ない理由を説明できない。

## 結論

時間を指定した対局では、探索局面数を2万に制限した対局より、補正版も第3世代も予想手を返す割合が低かった。
また、補正版と第3世代が対局したときは、第3世代同士のときよりも双方の的中率が低かった。
先読みを有効にしたときの効果を調べるには、探索が応手を読み筋に残さなかった原因と、応手を選べても予想が外れる頻度を分けて調べる必要がある。
