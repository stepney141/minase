# 序中盤の駒ごとの補正を変えた3候補の選別

## 目的

[旧系列の評価関数の補正版](../direct-screlu-evaluation/direct-screlu-evaluation-corrected-ltc.md)と、[v2.6.0で使われていた探索係数83項目](../direct-screlu-search-coefficients/direct-screlu-search-coefficients-ltc.md)を組み合わせた版を基準とした。
以下では、この重みを「補正版」と呼ぶ。3候補の対戦相手としての補正版は、この83項目を使う基準のエンジンを指す。
補正版で序中盤の駒の位置に応じて加える点数を一部の駒で変え、基準を上回る候補があるかを調べた。
飛車や角行の進路、麒麟が退く頻度、レーティング2,000以上の人間の棋譜との配置の違いは、着手の傾向を把握するために調べた。候補の優劣は対局で決めた。

4,096手までに勝敗が決まらない場合、対局実行器は先後を入れ替えた2局をまとめて集計から除く。
この扱いによって結果がどの程度左右され得るかを調べるため、補正版と探索係数の採用に使った過去の比較についても、打ち切った局の勝敗を仮定し、対数尤度比を再計算した。

## コマンドライン

[候補の選び方と比較の条件](direct-screlu-piece-selection/decisions.json)には、対戦の組み合わせごとに使う乱数の種を記録した。
このファイルの`info`には候補ごとの重みと選別に使う条件を、`prog`には候補同士の比較も含む対局コマンドを載せた。
実際に使ったコマンドは、それぞれの対局の記録にも載せた。
龍馬と歩兵・仲人については、双方の1回目が終わり、2回目を始める前にこのファイルを保存した。
この時点では、麒麟の候補はまだ1回目の対局を始めていなかった。

[打ち切りの影響を調べる処理](direct-screlu-piece-selection/limits.py)は、[検定結果の検算](../direct-screlu-search-coefficients/direct-screlu-search-coefficients-stc/audit.py)で得た各局の結果と同じ計算方法を使う。
各測定の記録に従い、元のリポジトリの`data/matches`に対局の記録と対局実行器のログを置いて実行する。
`compute`は測定機でメモリの使用量を制限するコマンドである。

[龍馬の補正量を求めたとき](direct-screlu-dragon-horse.md)は、配置を観測した延べ126,453回の記録を使った。
この候補を対局させるときは、決定済みの補正量144.875点を使えば、配置の集計をやり直さずに[同じ重みを作れる](direct-screlu-piece-selection/restore.py)。
次のコマンドは、補正前の重みを`6d47da2a`から、補正後の重みを`5ea52649`から読み出す。両コミットを参照できる作業ツリーのルートで実行する。
`restore.py`は、読み出した2つの重みと龍馬の補正を変えて作った重みのSHA-256を検査し、作ったファイルの絶対パスを表示する。
元の測定で使ったファイルと、以下の手順で作ったファイルの全バイトが一致することを確認した。

```bash
set -euo pipefail
mkdir -p data
out=$(mktemp -d "$PWD/data/horse-XXXXXXXX")
compute python3 -I docs/measurements/adhoc/direct-screlu-piece-selection/restore.py "$out"
```

[駒の働きの集計](direct-screlu-piece-selection/activity.py)には、[飛車や角行の利きを検算したとき](direct-screlu-piece-mobility.md#コマンドライン)に指定した`work`、`api`、`mob`を使う。
`mob`には、そのときにビルドした実行ファイルが必要である。
`limits.py`は探索係数を検定したときの`audit.py`を使い、対数尤度比と検定を停止したペア番号を照合する。
駒の働きを集計する`activity.py`には、各測定の最終ペア番号を渡す。

```bash
set -euo pipefail
measure=$work/docs/measurements
src=$measure/adhoc/direct-screlu-piece-selection
ref=$measure/direct-screlu-search-coefficients/direct-screlu-search-coefficients-stc
runs=(
  direct-screlu-evaluation-corrected-stc
  direct-screlu-evaluation-corrected-ltc
  direct-screlu-search-coefficients-stc
  direct-screlu-search-coefficients-ltc
  direct-screlu-evaluation-v260-stc
  direct-screlu-mean-horse-vs-corrected-gate-stc
  direct-screlu-mean-horse-vs-corrected-gate-ltc
)
compute python3 -I "$src/limits.py" "$ref/audit.py" "${runs[@]}"
while read -r name pairs; do
    compute env OPENBLAS_NUM_THREADS=1 python3 -I "$src/activity.py" "$api" "$measure/adhoc/direct-screlu-piece-mobility" "$mob/target/release/mobility" "$name" "$pairs"
done <<'END'
direct-screlu-evaluation-corrected-stc 154
direct-screlu-evaluation-corrected-ltc 164
direct-screlu-search-coefficients-stc 151
direct-screlu-search-coefficients-ltc 139
direct-screlu-evaluation-v260-stc 477
direct-screlu-mean-horse-vs-corrected-gate-stc 3000
direct-screlu-mean-horse-vs-corrected-gate-ltc 1691
END
```

[開始手順の照合](direct-screlu-piece-selection/openings.py)では、3候補を選別した5回の対局と、その後の2回の逐次検定を対象に、各ペアに使った乱数の種、開始手順を作る乱数の種、指し手の列、開始手順の直後の盤面と手番を比べた。
以下では、対局記録がある主作業ツリーのルートで、先ほどの `src` と同じディレクトリを指定する。
重みには補正版を使い、対局時と同じ実行ファイルで開始手順を再生した。出力される数は重複のなかったペア数である。

```bash
engine=target/match-cache/9275575114332847564f57fbd2fe643dfe6b61b5/minase
net=data/direct-screlu-evaluation/d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451.bin
compute python3 -I "$src/openings.py" "$engine" "$net"
```

## エンジン

候補は次の3つである。いずれも補正版の重みから作り、新たな学習はしていない。

| 略記 | 補正版から変えた点 |
|---|---|
| 龍馬 | [未成の龍馬に加える点数](direct-screlu-dragon-horse.md)を全升で同じにした。 |
| 麒麟 | [未成の麒麟が自陣の最下段にいるときの点数](direct-screlu-kirin-rank-evidence.md)のうち、補正分を同じ筋の下から2段目とそろえた。 |
| 歩兵・仲人 | [歩兵と仲人に対する補正](direct-screlu-combined-except-pawns-fixed-stc.md)を外した。 |

各候補と補正版は、コミット`92755751`の実行ファイルに別々の重みを読み込ませて対局した。
[比較条件の記録](direct-screlu-piece-selection/decisions.json)の`info`に各重みのSHA-256と保存先を記した。対局実行器はminase 3.4.0を使った。

## 環境

2026年12月15日から2026年12月18日にかけて、Intel Core Ultra 7 265KFで、規則セット`lishogi`、各1スレッド、置換表各256 MiBで測定した。
相手の手番での先読みと投了は無効にした。
短時間は持ち時間10秒で1手ごとに0.1秒、長時間は持ち時間60秒で1手ごとに0.2秒を加える。
1つの開始手順で先後を入れ替えて2局指し、これを1ペアとした。勝ち1点、引き分け0.5点、負け0点とする。

### 比較する順序

各候補は補正版と短時間で直接対局し、200ペアずつの2回の測定で、いずれも次の条件をすべて満たした場合にだけ、短時間の逐次検定へ進める。

1. 打ち切った局を含むペアを除いた棋力差の推定値が+20 Elo以上である。
2. 決着した局の結果はそのままで、打ち切った局をすべて候補の負けとしても、全400局で得点率が50%を超える。
3. エンジンの異常がない。

麒麟については、[麒麟が退く手の代わりに他の手を選ぶ比較](direct-screlu-kirin-back-rank.md)で、1手8万ノードの得点率の差の95%区間の上端が0以上であることも2回目へ進む条件とした。
上端は+7.11パーセントポイントで、この条件を満たした。ただし、1回目の棋力差が−14.2 Eloで+20 Eloに届かなかったため、2回目には進めなかった。
歩兵・仲人については、最初の結果を見てから[2回目の条件](direct-screlu-except-pawns-repeat-vs-corrected-stc/pawns.json)を決めた。
[第3世代の評価関数](../direct-screlu-evaluation/direct-screlu-evaluation-corrected-stc.md)を相手にした対局は、駒の使い方を調べるためのもので、選別には含めない。

[棋力測定の手引き](../../guides/sprt.md)に従い、一般化逐次確率比検定では改善が0 Eloのときを帰無仮説`H0`、+10 Eloのときを対立仮説`H1`とした。
両方向の誤り率の設定値はそれぞれ5%で、対数尤度比の判定境界は±2.944439である。
この5%は選別全体の誤り率を保証する値ではない。
短時間の逐次検定で改善を示す`H1`を採択した候補は通過とする。判定保留でも、上限の3,000ペアで対数尤度比が0以上なら通過とする。

複数の候補が通過した場合は、[補正版を選んだ際の比較](../direct-screlu-evaluation/direct-screlu-evaluation-corrected-vs-v260-stc.md)と同じく、短時間で1組当たり600ペア指して候補を絞る。
2候補なら1組、3候補なら総当たりの3組とし、各相手に対する有効ペアでの得点率を等しい重みで平均して最も高い候補を選ぶ。
丸める前の値で同点の場合に限り、龍馬、麒麟、歩兵・仲人の順で優先する。
短時間の対局で誤って有望な候補を落とす可能性は残る。

長時間の逐次検定は最大1候補で、短時間とは別の開始手順を使う。
長時間で`H1`を採択し、エンジンの異常、時間切れ、着手の拒否がいずれも0件の場合だけ候補を採用する。
`H0`なら補正版を維持し、判定保留なら同じ対局列を延長する。他の候補を繰り上げることはしない。

## 結果

### 補正版に対する200ペアの成績

各候補について、上の条件を満たせばその候補を次の段階に進めた。
表の勝敗、得点率、棋力差は、打ち切った局を含むペアを2局とも除き、有効ペアだけで求めた。
「下限」は、除いたペアも戻し、打ち切った局だけを候補の負けとして全400局で求めた得点率である。棋力差の95%信頼区間は測定ごとに求めた。

| 候補 | 測定 | 有効ペア | 勝敗 | 得点率 | 下限 | 棋力差（Elo） | 95%信頼区間（Elo） | 条件を満たしたか |
|---|---|---:|---|---:|---:|---:|---:|---|
| 龍馬 | [1回目](direct-screlu-mean-horse-vs-corrected-stc.md) | 198 | 210勝167敗19分 | 55.429% | 55.375% | +37.9 | +6.0〜+70.4 | はい |
| 龍馬 | [2回目](direct-screlu-mean-horse-repeat-vs-corrected-stc.md) | 197 | 197勝169敗28分 | 53.553% | 53.500% | +24.7 | −7.0〜+56.9 | はい |
| 麒麟 | [1回目](direct-screlu-kirin-second-rank-vs-corrected-stc.md) | 196 | 172勝188敗32分 | 47.959% | 47.500% | −14.2 | −45.4〜+16.7 | いいえ |
| 歩兵・仲人 | [1回目](direct-screlu-combined-except-pawns-fixed-stc.md) | 198 | 206勝180敗10分 | 53.283% | 53.250% | +22.8 | −6.3〜+52.3 | はい |
| 歩兵・仲人 | [2回目](direct-screlu-except-pawns-repeat-vs-corrected-stc.md) | 200 | 187勝201敗12分 | 48.250% | 48.250% | −12.2 | −42.4〜+17.9 | いいえ |

### 短時間での検定

| 比較 | 有効ペア | 除外ペア | 勝敗 | 得点率 | 対数尤度比と判定 | 結果 |
|---|---:|---:|---|---:|---:|---|
| [龍馬と補正版の短時間](direct-screlu-mean-horse-vs-corrected-gate-stc.md) | 2947 | 53 | 2858勝2690敗346分 | 51.43% | +2.817881（保留） | 通過 |

### 長時間での検定

| 比較 | 有効ペア | 除外ペア | 勝敗 | 得点率 | 対数尤度比と判定 | 結果 |
|---|---:|---:|---|---:|---:|---|
| [龍馬と補正版の長時間](direct-screlu-mean-horse-vs-corrected-gate-ltc.md) | 1665 | 26 | 1600勝1469敗261分 | 51.97% | +2.992738（H1） | 採用 |

選別の5回に各200ペア、短時間の逐次検定に3,000ペア、長時間の逐次検定に1,691ペアを使った。打ち切りで除いた90ペアを含む全5,691ペアで、開始手順も、その直後の盤面と手番の組も重複しなかった。
2回の逐次検定では、エンジンの異常、時間切れ、着手の拒否はいずれも0件だった。
短時間では判定を保留したが、上限に達したときの対数尤度比が正だったため、事前の条件に従って長時間の逐次検定に進んだ。長時間では1,691ペア目に`H1`を採択した。

### 手数上限に達した対局の影響

規定の対局列のうち、停止したペア番号までの対局を使った。
並列に進めていた対局のうち、停止した番号より後のペアは、記録があっても含めなかった。
打ち切った局を含むペアを除いた規定の集計に加え、ペアのうち決着した局はそのままにして、打ち切った局をすべて候補の負け、またはすべて候補の勝ちと仮定した。
各仮定でペア番号順に対数尤度比を計算し、最初にどちらかの判定境界に達したペアを調べた。
表の数値は規定の停止時点での対数尤度比、括弧内は最初に到達した判定とそのときのペア番号である。保留は、対象の対局列では境界に達しなかったことを示す。

| 比較 | 規定での停止ペア | 破棄ペア数 | 規定の集計 | 打ち切りを負けとした場合 | 打ち切りを勝ちとした場合 |
|---|---:|---:|---:|---:|---:|
| [補正版と第3世代の短時間](../direct-screlu-evaluation/direct-screlu-evaluation-corrected-stc.md) | 154 | 0 | +2.946537（H1・154） | +2.946537（H1・154） | +2.946537（H1・154） |
| [補正版と第3世代の長時間](../direct-screlu-evaluation/direct-screlu-evaluation-corrected-ltc.md) | 164 | 0 | +2.952473（H1・164） | +2.952473（H1・164） | +2.952473（H1・164） |
| [探索係数の短時間](../direct-screlu-search-coefficients/direct-screlu-search-coefficients-stc.md) | 151 | 6 | +2.971450（H1・151） | +2.877449（保留） | +3.160120（H1・143） |
| [探索係数の長時間](../direct-screlu-search-coefficients/direct-screlu-search-coefficients-ltc.md) | 139 | 3 | +2.978761（H1・139） | +2.935759（保留） | +3.071137（H1・136） |
| [v2.6.0の重みと第3世代の短時間](../direct-screlu-evaluation/direct-screlu-evaluation-v260-stc.md) | 477 | 2 | +2.950066（H1・477） | +2.960676（H1・477） | +3.062890（H1・475） |
| [未成の龍馬の補正量を一定にした重みの短時間](direct-screlu-mean-horse-vs-corrected-gate-stc.md) | 3000 | 53 | +2.817881（保留） | +0.934210（保留） | +4.520551（H1・2763） |
| [未成の龍馬の補正量を一定にした重みの長時間](direct-screlu-mean-horse-vs-corrected-gate-ltc.md) | 1691 | 26 | +2.992738（H1・1691） | +2.475431（保留） | +4.285008（H1・1401） |

補正版と第3世代の検定には、手数上限に達した対局がなかった。
探索係数の長時間の検定では、139ペアのうち3ペアでそれぞれ1局を打ち切った。この3局をすべて候補の負けと仮定すると、全278局での得点率は68.88%で、対数尤度比は上側の境界に届かない。
龍馬の長時間の検定でも、打ち切った26局をすべて候補の負けと仮定すると、全3,382局での得点率は51.73%で、判定は保留になる。
この仮定のまま対局を延長した場合の最終的な判定は分からない。規定による判定は変更していない。

### 飛車、角行、麒麟の働き

測定ごとに、判定に用いた最後のペアまで、打ち切った局も含めて集計した。
各比較の左に書いた側が候補で、右が基準である。探索係数の比較では、両者が補正版を使い、候補だけが83項目を変更した。
駒の働きとその限界の定義は[序中盤の調査](direct-screlu-piece-mobility.md)と同じである。

21〜100手目に、飛車と角行のそれぞれについて、移動後に敵が利いていない升に動けるか、敵駒に利くか、敵に狙われている味方の駒を守るかを調べた。
「3条件とも欠けた局」は、同じ1枚が自分の20手番以上にわたって連続でこの3条件のどれも満たさなかった局を指す。
駒取りの列は、成ってからの着手も含め、160手目までに一度でも敵駒を取った枚数を初期の枚数で割った。最後の列は、同じ期間に動く前に取られた飛車と角行の合計枚数である。
最初の分数の分母は全局数で、駒取りの2列では各局に2枚ずつある飛車または角行の総数を分母とした。

| 比較 | 側 | 3条件とも欠けた局 | 飛車で取った | 角行で取った | 動く前に取られた枚数 |
|---|---|---:|---:|---:|---:|
| [補正版と第3世代の短時間](../direct-screlu-evaluation/direct-screlu-evaluation-corrected-stc.md) | 候補 | 153/308（49.7%） | 252/616（40.9%） | 169/616（27.4%） | 76 |
| [補正版と第3世代の短時間](../direct-screlu-evaluation/direct-screlu-evaluation-corrected-stc.md) | 基準 | 62/308（20.1%） | 176/616（28.6%） | 342/616（55.5%） | 27 |
| [補正版と第3世代の長時間](../direct-screlu-evaluation/direct-screlu-evaluation-corrected-ltc.md) | 候補 | 155/328（47.3%） | 279/656（42.5%） | 194/656（29.6%） | 78 |
| [補正版と第3世代の長時間](../direct-screlu-evaluation/direct-screlu-evaluation-corrected-ltc.md) | 基準 | 74/328（22.6%） | 200/656（30.5%） | 383/656（58.4%） | 35 |
| [探索係数の短時間](../direct-screlu-search-coefficients/direct-screlu-search-coefficients-stc.md) | 候補 | 189/302（62.6%） | 23/604（3.8%） | 54/604（8.9%） | 4 |
| [探索係数の短時間](../direct-screlu-search-coefficients/direct-screlu-search-coefficients-stc.md) | 基準 | 194/302（64.2%） | 27/604（4.5%） | 42/604（7.0%） | 9 |
| [探索係数の長時間](../direct-screlu-search-coefficients/direct-screlu-search-coefficients-ltc.md) | 候補 | 169/278（60.8%） | 20/556（3.6%） | 48/556（8.6%） | 5 |
| [探索係数の長時間](../direct-screlu-search-coefficients/direct-screlu-search-coefficients-ltc.md) | 基準 | 190/278（68.3%） | 22/556（4.0%） | 35/556（6.3%） | 6 |
| [v2.6.0の重みと第3世代の短時間](../direct-screlu-evaluation/direct-screlu-evaluation-v260-stc.md) | 候補 | 234/954（24.5%） | 827/1908（43.3%） | 761/1908（39.9%） | 217 |
| [v2.6.0の重みと第3世代の短時間](../direct-screlu-evaluation/direct-screlu-evaluation-v260-stc.md) | 基準 | 203/954（21.3%） | 680/1908（35.6%） | 986/1908（51.7%） | 107 |
| [龍馬と補正版の短時間](direct-screlu-mean-horse-vs-corrected-gate-stc.md) | 候補 | 2834/6000（47.2%） | 437/12000（3.6%） | 1271/12000（10.6%） | 176 |
| [龍馬と補正版の短時間](direct-screlu-mean-horse-vs-corrected-gate-stc.md) | 基準 | 3638/6000（60.6%） | 550/12000（4.6%） | 962/12000（8.0%） | 148 |
| [龍馬と補正版の長時間](direct-screlu-mean-horse-vs-corrected-gate-ltc.md) | 候補 | 1582/3382（46.8%） | 235/6764（3.5%） | 702/6764（10.4%） | 73 |
| [龍馬と補正版の長時間](direct-screlu-mean-horse-vs-corrected-gate-ltc.md) | 基準 | 2211/3382（65.4%） | 261/6764（3.9%） | 510/6764（7.5%） | 84 |

未成の麒麟については、20〜96手目の4手ごとに盤上に残っていれば1回と数え、延べ観測回数を分母とした。
升はその麒麟を持つ側から見た。最下段は自陣の一番手前の段、右端の2筋は1筋と2筋の全升である。
最後の列には、初期配置の麒麟が獅子に成った後も含め、160手目までに敵駒を取った局数と全局数を示した。

| 比較 | 側 | 延べ観測回数 | 8筋の最下段 | 右端の2筋 | 麒麟で取った局 |
|---|---|---:|---:|---:|---:|
| [補正版と第3世代の短時間](../direct-screlu-evaluation/direct-screlu-evaluation-corrected-stc.md) | 候補 | 5696 | 1425/5696（25.0%） | 32/5696（0.6%） | 97/308（31.5%） |
| [補正版と第3世代の短時間](../direct-screlu-evaluation/direct-screlu-evaluation-corrected-stc.md) | 基準 | 5858 | 48/5858（0.8%） | 3/5858（0.1%） | 97/308（31.5%） |
| [補正版と第3世代の長時間](../direct-screlu-evaluation/direct-screlu-evaluation-corrected-ltc.md) | 候補 | 6045 | 927/6045（15.3%） | 74/6045（1.2%） | 121/328（36.9%） |
| [補正版と第3世代の長時間](../direct-screlu-evaluation/direct-screlu-evaluation-corrected-ltc.md) | 基準 | 6270 | 9/6270（0.1%） | 2/6270（0.0%） | 106/328（32.3%） |
| [探索係数の短時間](../direct-screlu-search-coefficients/direct-screlu-search-coefficients-stc.md) | 候補 | 6033 | 1863/6033（30.9%） | 23/6033（0.4%） | 35/302（11.6%） |
| [探索係数の短時間](../direct-screlu-search-coefficients/direct-screlu-search-coefficients-stc.md) | 基準 | 6017 | 1186/6017（19.7%） | 33/6017（0.5%） | 38/302（12.6%） |
| [探索係数の長時間](../direct-screlu-search-coefficients/direct-screlu-search-coefficients-ltc.md) | 候補 | 5551 | 1436/5551（25.9%） | 37/5551（0.7%） | 26/278（9.4%） |
| [探索係数の長時間](../direct-screlu-search-coefficients/direct-screlu-search-coefficients-ltc.md) | 基準 | 5543 | 766/5543（13.8%） | 23/5543（0.4%） | 28/278（10.1%） |
| [v2.6.0の重みと第3世代の短時間](../direct-screlu-evaluation/direct-screlu-evaluation-v260-stc.md) | 候補 | 18520 | 142/18520（0.8%） | 3322/18520（17.9%） | 309/954（32.4%） |
| [v2.6.0の重みと第3世代の短時間](../direct-screlu-evaluation/direct-screlu-evaluation-v260-stc.md) | 基準 | 18173 | 143/18173（0.8%） | 8/18173（0.0%） | 291/954（30.5%） |
| [龍馬と補正版の短時間](direct-screlu-mean-horse-vs-corrected-gate-stc.md) | 候補 | 119300 | 36639/119300（30.7%） | 435/119300（0.4%） | 582/6000（9.7%） |
| [龍馬と補正版の短時間](direct-screlu-mean-horse-vs-corrected-gate-stc.md) | 基準 | 119372 | 37444/119372（31.4%） | 955/119372（0.8%） | 536/6000（8.9%） |
| [龍馬と補正版の長時間](direct-screlu-mean-horse-vs-corrected-gate-ltc.md) | 候補 | 67343 | 16993/67343（25.2%） | 267/67343（0.4%） | 294/3382（8.7%） |
| [龍馬と補正版の長時間](direct-screlu-mean-horse-vs-corrected-gate-ltc.md) | 基準 | 67365 | 17022/67365（25.3%） | 475/67365（0.7%） | 296/3382（8.8%） |

飛車で駒を取る頻度には、対戦によって大きな違いがあった。短時間で第3世代を相手にしたとき、補正版の飛車で160手目までに敵駒を取ったのは616枚中252枚だった。
両者が補正版を使い、探索係数だけを変えた短時間の対局では、各604枚のうち、変更した側で23枚、基準側で27枚だった。
相手や開始手順なども異なる。ある対戦で駒を取った割合が、その重みを使った他の対戦にも当てはまるとは限らない。
また、一度も駒を取らなかった駒も、味方を守ったり相手の手を制限したりすることがある。

### 人間の上位者との配置の違い

20〜59手、60〜99手、100〜159手の3区間で、4手ごとに未成の21駒種の配置を調べた。
駒種ごとに各升にいる割合を求め、レーティング2,000以上の人間の棋譜との差の絶対値を全升で足して2で割ると、総変動距離が得られる。3区間と21駒種にわたる平均が大きいほど、人間の上位者と配置が異なる。
打ち切った局も含めた全局で、補正版と龍馬の候補の順に、[短時間](direct-screlu-mean-horse-vs-corrected-gate-stc.md)で0.4391と0.4421、[長時間](direct-screlu-mean-horse-vs-corrected-gate-ltc.md)で0.4414と0.4447だった。

## 結論

長時間の逐次検定で対数尤度比が採択の境界を超えたため、未成の龍馬の補正量を全升で144.875点にした重みを選んだ。
ただし、4,096手で打ち切った26局をすべて候補の負けとする仮定では、同じ時点で得点率が51.73%となり、判定は保留になる。

長時間の全3,382局のうち、飛車か角行が長く3条件とも欠いた局の割合は、補正版の65.4%から候補の46.8%に下がった。
160手目までに敵駒を取った角行は増え、飛車は減った。人間の上位者と比べた駒配置の距離は0.4414から0.4447に広がった。
駒の働きに変化は見られたが、そのどれが勝敗に寄与したかは確定できない。
