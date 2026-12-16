# 通常対局で1手の勝ちや引き分けを逃した回数

## 目的

[過去の対局での調査](immediate-wins-under-the-bare-king-rule.md)では、1手で勝てる機会を逃した側も後に勝っていた。
一方、[探索係数の比較で手数の上限に達した1局](direct-screlu-move-limit.md)では、勝つ手があったにもかかわらず勝敗がつかなかった。
今回調べたのは、評価関数や探索係数を比較するために、対局数を先に決めて開始手順から最後まで指した27条件の棋譜である。
途中で判定を出す逐次検定や、棋譜から特定の局面を選んで指し継いだ対局は含めない。
勝てる手がありながら選ばなかった側が、その後勝てなかった局を調べた。
また、負けを避ける機会についても調べるため、別の手を指せばその場で引き分けにできた手番も数えた。
元の対局では、同じ開始手順から先後を入れ替えた2局を1ペアとし、1局でも4,096手に達すればそのペアを除いて得点率を求めた。
ここでは、打ち切った局とそのペアのもう1局もすべて調べた。複数の条件で同じ開始手順を使っているため、全局を独立した標本とは扱わない。

## コマンドライン

主作業ツリーのルートで実行する。
`compute`はこの作業機でメモリ使用量の上限を設けるコマンドである。

```bash
set -euo pipefail
src=$PWD/data/worktrees/direct-screlu-search-coefficients/docs/measurements/adhoc/direct-screlu-immediate-results
d=$(mktemp -d)
tools=$PWD/data/worktrees/direct-screlu-search-coefficients/docs/measurements/adhoc/direct-screlu-opening-files
check=$(mktemp -d)
compute env CARGO_BUILD_JOBS=1 /usr/bin/bash "$tools/build.sh" "$check"
compute env CARGO_BUILD_JOBS=1 /usr/bin/bash "$src"/build.sh "$d"
names=(
    direct-screlu-combined-vs-v350-stc
    direct-screlu-combined-vs-v350-ltc
    direct-screlu-combined-vs-v350-jcsa-stc
    direct-screlu-combined-vs-v350-jcsa-ltc
    direct-screlu-combined-vs-v350-nodes20000
    direct-screlu-combined-vs-v350-nodes80000
    direct-screlu-integrated-vs-v351-stc
    direct-screlu-integrated-vs-v351-ltc
    direct-screlu-combined-coefficients-fixed-stc
    direct-screlu-combined-coefficients-gen3-stc
    direct-screlu-combined-nets-fixed-stc
    direct-screlu-baseline-nets-fixed-stc
    direct-screlu-evaluation-vs-v260-stc
    direct-screlu-evaluation-placement-corrected
    direct-screlu-corrected-vs-v340-threads12
    direct-screlu-uncorrected-vs-gen3
    direct-screlu-corrected-vs-uncorrected
    direct-screlu-combined-corrected-vs-uncorrected-fixed-stc
    direct-screlu-except-pawns-vs-corrected
    direct-screlu-combined-except-pawns-fixed-stc
    direct-screlu-correction-150-vs-100-stc
    direct-screlu-correction-050-vs-100-stc
    direct-screlu-mean-horse-vs-corrected-stc
    direct-screlu-mean-horse-vs-gen3-stc
    direct-screlu-mean-horse-repeat-vs-corrected-stc
    direct-screlu-except-pawns-repeat-vs-corrected-stc
    direct-screlu-kirin-second-rank-vs-corrected-stc
)
compute /usr/bin/bash "$src"/scan.sh "$d" "${names[@]}"
compute python3 -I "$src"/count.py "$d" "${names[@]}" > "$d/counts.jsonl"
jq -sc '[.[].totals | to_entries[]] | group_by(.key) | map({key: .[0].key, value: (map(.value) | add)}) | from_entries' "$d/counts.jsonl"
compute python3 -I "$src"/cases.py "$d" "$check/target/release/referee" "${names[@]}"
```

[`minase-core`の審判を使うプログラム](immediate-wins-under-the-bare-king-rule/endings.rs)を[`lishogi`と`JCSA`の規則ごとにビルドし](direct-screlu-immediate-results/build.sh)、[すべての対局を再生した](direct-screlu-immediate-results/scan.sh)。
開始手順が終わった後の各手番について、千日手などを正しく判定できるように直前までの着手の履歴を保ち、実戦の手の代わりにほかの合法手を1つずつ試した。
実戦の手でその場で勝った場合は、ほかにも勝つ手があったとしても見逃しには数えない。
選ばなかった手で勝てた場合には、何通りの勝ち方があってもその手番を1回と数えた。
[対局記録との照合と集計](direct-screlu-immediate-results/count.py)では、ある局で最初に1手の勝ちを逃した側がその後どうなったかも調べた。
同じ局面にすぐ勝てる手が複数あれば、最初に見つかった手を1つ保存した。引き分けにできる手も同様に記録した。
さらに、[保存した手に差し替えた手順](direct-screlu-immediate-results/cases.py)を[初期局面から再生して裁定を照合した](direct-screlu-opening-files/referee.rs)。
この照合では、実戦で直ちに勝った手番を除外し、勝つ手と引き分ける手の両方があれば、それぞれを試した。
勝つ手3,776件と引き分ける手15件の計3,791件で、予想した終局の判定と再生結果が一致した。開始手順を含めて延べ4,532,806手を再生した。

## エンジン

判定に使った`minase-core`はコミット`5365730e`のものである。
`minase-core`をコミット`a859cc8b`と同じ版にしたときの再生結果とも照合し、手番ごとの記録を含む出力がバイト単位で一致した。
各対局に使ったエンジン、重み、探索条件は結果の表からたどれる測定記録に示した。
v3.5.0とv3.5.1は第3世代の評価関数を使う。旧型の評価関数で序中盤の駒種と位置ごとの点数を対局結果に合わせて補正したものを[補正版](direct-screlu-correction-by-piece.md)と呼ぶ。
表の「係数変更」は[探索係数83項目をv2.6.0の値に戻した変更](../../adr/use-the-v260-search-coefficients-with-the-corrected-direct-network.md)を、「2種を除く」は補正版の補正対象から未成の歩兵と仲人を外したことを指す。
表の最初の6行では係数変更後の補正版とv3.5.0を比べた。続く2行では、さらに詰み手順に関する修正を取り込んだ補正版とv3.5.1を比べた。
表の「連盟」は[規則セット](../../rules/chu-shogi.md#第10章ローカルルール)の`JCSA`を指し、それ以外の対局は`lishogi`を使った。
短時間は持ち時間10秒に1手当たり0.1秒加算、長時間は持ち時間60秒に1手当たり0.2秒加算とした。

## 環境

2026年12月15日と2026年12月16日に棋譜を再生した。測定にはIntel Core Ultra 7 265KFを使い、1つの処理を1コアで実行した。
再生では新たに探索を行わず、盤上の合法手と審判の裁定を調べた。

## 結果

計10,400局で開始手順の後に実際に指された4,947,820手番を対象とし、実戦の手以外の合法手を延べ446,456,879手調べた。
26局は4,096手で打ち切られた。
表の見逃しは1手で勝てる機会を逃した手番の数で、候補と基準は各対局の測定記録に従う。
該当局数は見逃しが少なくとも1回あった局の数である。

| 対局 | 局数 | 手番数 | 見逃し（候補） | 見逃し（基準） | 該当局数 | 打ち切り局数 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| [v3.5.0、短時間](direct-screlu-combined-vs-v350-stc.md) | 400 | 182,214 | 3 | 11 | 8 | 0 |
| [v3.5.0、長時間](direct-screlu-combined-vs-v350-ltc.md) | 400 | 184,079 | 3 | 29 | 14 | 1 |
| [v3.5.0、連盟、短時間](direct-screlu-combined-vs-v350-jcsa-stc.md) | 400 | 179,816 | 0 | 0 | 0 | 0 |
| [v3.5.0、連盟、長時間](direct-screlu-combined-vs-v350-jcsa-ltc.md) | 400 | 187,730 | 0 | 0 | 0 | 0 |
| [v3.5.0、2万局面](direct-screlu-combined-vs-v350-nodes20000.md) | 400 | 167,656 | 2 | 5 | 6 | 0 |
| [v3.5.0、8万局面](direct-screlu-combined-vs-v350-nodes80000.md) | 400 | 176,187 | 2 | 14 | 10 | 0 |
| [v3.5.1、短時間](direct-screlu-integrated-vs-v351-stc.md) | 400 | 180,608 | 7 | 16 | 9 | 0 |
| [v3.5.1、長時間](direct-screlu-integrated-vs-v351-ltc.md) | 400 | 181,098 | 2 | 197 | 8 | 0 |
| [係数の変更、補正版](direct-screlu-combined-coefficients-fixed-stc.md) | 400 | 195,414 | 38 | 281 | 41 | 2 |
| [係数の変更、第3世代](direct-screlu-combined-coefficients-gen3-stc.md) | 400 | 208,453 | 166 | 53 | 48 | 3 |
| [重みの変更、係数変更後](direct-screlu-combined-nets-fixed-stc.md) | 400 | 182,287 | 5 | 17 | 9 | 0 |
| [重みの変更、係数変更前](direct-screlu-baseline-nets-fixed-stc.md) | 400 | 184,538 | 3 | 16 | 15 | 0 |
| [係数変更前とv2.6.0](../direct-screlu-evaluation/direct-screlu-evaluation-vs-v260-stc.md) | 200 | 93,039 | 12 | 7 | 9 | 0 |
| [補正版と第3世代](../direct-screlu-evaluation/direct-screlu-evaluation-placement-corrected.md) | 400 | 184,333 | 0 | 31 | 17 | 0 |
| [補正版と第3世代、12スレッド](direct-screlu-corrected-vs-v340-threads12.md) | 200 | 93,036 | 0 | 16 | 8 | 0 |
| [補正前と第3世代](direct-screlu-uncorrected-vs-gen3.md) | 400 | 184,810 | 16 | 26 | 19 | 0 |
| [補正の有無、係数変更前](direct-screlu-corrected-vs-uncorrected.md) | 400 | 196,657 | 45 | 27 | 22 | 1 |
| [補正の有無、係数変更後](direct-screlu-combined-corrected-vs-uncorrected-fixed-stc.md) | 400 | 193,395 | 15 | 113 | 28 | 1 |
| [2種を除く、係数変更前](direct-screlu-except-pawns-vs-corrected.md) | 400 | 227,964 | 426 | 288 | 41 | 5 |
| [2種を除く、係数変更後](direct-screlu-combined-except-pawns-fixed-stc.md) | 400 | 205,978 | 103 | 346 | 45 | 2 |
| [補正量1.5倍](direct-screlu-correction-150-vs-100-stc.md) | 400 | 190,012 | 99 | 65 | 50 | 1 |
| [補正量0.5倍](direct-screlu-correction-050-vs-100-stc.md) | 400 | 190,014 | 66 | 71 | 38 | 1 |
| [龍馬の補正を一定にした版と補正版](direct-screlu-mean-horse-vs-corrected-stc.md) | 400 | 198,725 | 72 | 102 | 48 | 2 |
| [龍馬の補正を一定にした版と第3世代](direct-screlu-mean-horse-vs-gen3-stc.md) | 400 | 179,168 | 7 | 15 | 11 | 0 |
| [龍馬の補正の再測定](direct-screlu-mean-horse-repeat-vs-corrected-stc.md) | 400 | 198,452 | 258 | 152 | 42 | 3 |
| [2種を除く、再測定](direct-screlu-except-pawns-repeat-vs-corrected-stc.md) | 400 | 195,557 | 46 | 70 | 38 | 0 |
| [麒麟の補正を変更](direct-screlu-kirin-second-rank-vs-corrected-stc.md) | 400 | 206,600 | 217 | 195 | 53 | 4 |
| 合計 | 10,400 | 4,947,820 | 1,613 | 2,163 | 637 | 26 |

### すぐ勝てた手番

勝敗が決まったのは10,137局で、237局が引き分け、残る26局が手数の上限による打ち切りだった。
勝ちを逃した手番は3,776件あった。保存した勝ち手を指すと、すべて[裸玉の規則](../../rules/chu-shogi.md#第32条終局に関するローカルルール)で勝ちになる。
全合法手を調べたところ、この3,776件に相手の最後の王駒を取れる局面はなかった。

該当する637局のうち、最初に機会を逃した側がその後勝ったのは633局、打ち切りが4局だった。
同じ局の2度目以降の見逃しも数えると、勝った側で3,215件、打ち切り局で561件あった。
負けた側にも、引き分けた局の双方にも見逃しはなかった。打ち切り4局でも、1局ごとに機会を逃したのは片側だけだった。
例えば、次の表の第119ペア第1局では、同じ側が315回逃していた。

初めて勝てる手を逃した次の手から終局までに両者が指した手数は、633局で計23,281手だった。
打ち切り4局では手数の上限までに計12,401手を指した。

表では、打ち切った局で初めて1手の勝ちを逃した手番を示す。手数は開始手順を含む。表の着手は、移動元と移動先の順に、筋を1〜12、段を上からa〜lで示した。
候補または基準はそのとき手番だった側を指す。最後の列では、その後の手番も含めて1局で何度逃したかを示す。

| 対局 | ペア | 局 | 手番側 | 手数 | 実戦の手 | 勝てた手 | 回数 |
|---|---:|---:|---|---:|---|---|---:|
| 2種を除く、係数変更前 | 33 | 2 | 基準 | 753 | `8d9c` | `8d8k` | 178 |
| 2種を除く、係数変更後 | 119 | 1 | 基準 | 934 | `3j4i` | `3j3b` | 315 |
| 麒麟の補正を変更 | 135 | 2 | 候補 | 942 | `7l7k` | `7l8l` | 61 |
| 麒麟の補正を変更 | 180 | 2 | 候補 | 1,354 | `10d10h` | `10d10b` | 7 |

ペアの除外が勝ち越しか負け越しかを左右したか確かめるため、この4局だけを勝てた側の勝ちに置き換え、同じペアのもう1局を含めて候補の得点率を計算した。
残りの打ち切り局を含むペアは引き続き除き、元の測定の判定は変えなかった。
得点は勝ち1、引き分け0.5、負け0とした。

| 対局 | 元の得点と局数 | 元の得点率 | 置き換え後の得点と局数 | 置き換え後の得点率 |
|---|---:|---:|---:|---:|
| 2種を除く、係数変更前 | 188.5 / 390 | 48.33% | 189.5 / 392 | 48.34% |
| 2種を除く、係数変更後 | 211 / 396 | 53.28% | 212 / 398 | 53.27% |
| 麒麟の補正を変更 | 188 / 392 | 47.96% | 191 / 396 | 48.23% |

### 引き分けにできた手番

実戦で直ちに勝った手番を除き、別の手ならその場で引き分けにできた手番は15件あった。
その手番を迎えた側の最終結果は、勝ちが5件、引き分けが6件、負けが3件、打ち切りが1件だった。
負けた3件と打ち切った1件について、引き分けにできた手を示す。どれも千日手による引き分けだった。
最終列は手番側が実戦の手を選んだ際に返した評価値で、単位はセンチポーンである。

| 対局 | ペア | 局 | 手数 | 手番側 | 実戦の結果 | 実戦の手 | 千日手になる手 | 評価値 |
|---|---:|---:|---:|---|---|---|---|---:|
| 2種を除く、係数変更前 | 16 | 2 | 3,848 | 候補 | 打ち切り | `2e4c` | `2d4d` | +46 |
| 2種を除く、再測定 | 34 | 2 | 484 | 候補 | 負け | `8h9i` | `8h8i` | 0 |
| 麒麟の補正を変更 | 37 | 2 | 218 | 候補 | 負け | `7e8d` | `5e5f` | +129 |
| 麒麟の補正を変更 | 200 | 1 | 143 | 候補 | 負け | `6g7h` | `6g7g` | +59 |

4件とも手番側は自分を不利とは評価していなかった。
その後に負けたか手数上限に達したという結果だけでは、当時の局面で勝ちを目指して千日手を避けたのが悪手だったかどうかは分からない。

## 結論

1手で勝てる機会を逃した637局のうち、勝てないまま4,096手に達したのは4局で、残りの633局はその後に勝った。
打ち切り4局をその場で勝てた側の勝ちと仮定しても、該当する3条件とも勝ち越しか負け越しかは変わらなかった。
今回調べた局面では、裸玉による勝ちを選べばその場で対局が終わっていた。一方、この変更が実際の対局で得点率を上げるかを調べるには、判定にかかる時間も含めて対局し直す必要がある。
