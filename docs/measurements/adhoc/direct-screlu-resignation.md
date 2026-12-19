# 投了条件に達してから逆転した自己対局で、相手の勝ち筋を検証する

## 目的

minaseは[通常対局では評価値に応じて投了する](../../adr/decide-resignation-in-the-usi-layer.md)が、[棋力測定では投了しない](../../adr/disable-resignation-in-strength-measurements.md)。
[評価関数を替える](../../adr/archive/use-the-selected-direct-network-for-play-and-search-comparisons.md)と、投了せず指し続ければ勝つか引き分けることができた局の数が変わる可能性がある。
[過去の調査](../../audits/usi-resignation-diagnosis-2026-09-23.md)に倣い、今回は投了の閾値を指定する`ResignValue`に既定値の20,000を使った場合を想定し、先に投了する側が実戦で得た勝ちと引き分けを数えた。

## コマンドライン

同じ開始手順で先後を入れ替えた2局を1ペアとする。
[評価関数を比較した対局](../../plans/archived/direct-screlu-evaluation.md)と[探索局面数を2万に制限した対局](direct-screlu-corrected-vs-gen3-nodes20000.md)のうち、両者が同じ実行ファイルを使った9条件を選んだ。
[集計用スクリプト](direct-screlu-resignation/resignation.py)の各引数で、等号の左辺は対局記録のディレクトリ名、右辺は集計する最後のペア番号を示す。
逐次検定で判定が出た後に保存されたペアは含めない。
4,096手の上限に達した局があるペアを破棄ペアとして分けた。

実戦で逆転した局については、投了条件に達した局面と、直後の応手に関わる3局面を[再探索した](direct-screlu-resignation/replay.py)。
対局の記録、当時の実行ファイルと重みをそろえ、主作業ツリーのルートで次を実行する。
`game`は逆転のあったペアの対局記録を指す。

```bash
set -euo pipefail
d=$(mktemp -d)
src=$PWD/data/worktrees/direct-screlu-search-coefficients/docs/measurements/adhoc/direct-screlu-resignation
engine=target/match-cache/e057548780ba86738fd1c25bcd67ab24b49b7430/minase
gen3=/mnt/synology_nas/minase/nnue/nets/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin
direct=data/direct-screlu-evaluation/d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451.bin
game=data/matches/direct-screlu-evaluation-placement-control/pairs/00000000000000000195.json
sha256sum "$engine" "$gen3" "$direct"
taskset -c 17 python3 -I "$src"/resignation.py \
    direct-screlu-evaluation-corrected-ltc=164 \
    direct-screlu-evaluation-placement-corrected=200 \
    direct-screlu-corrected-vs-gen3-nodes20000=200 \
    direct-screlu-evaluation-corrected-vs-v260-stc=600 \
    direct-screlu-evaluation-placement-control=200 \
    direct-screlu-evaluation-placement-v260=200 \
    direct-screlu-evaluation-corrected-stc=154 \
    direct-screlu-evaluation-v260-stc=477 \
    direct-screlu-evaluation-jcsa-stc=200 > "$d"/result.json
taskset -c 17 python3 -I "$src"/replay.py "$game" "$engine" "$gen3" "$direct" > "$d"/replay.json
sha256sum "$d"/{result,replay}.json
jq '.totals,.networks,.adverse' "$d"/result.json
jq '.shortest, (.defenses | length)' "$d"/replay.json
```

## エンジン

実行ファイルはコミット`e057548780ba86738fd1c25bcd67ab24b49b7430`から作った。
SHA-256は`7c96519496e3dcb0e87c269a28eed76d7557aac361a9f237085c9eae6373f24d`である。
重みの識別には[変換後のファイルのSHA-256](../direct-screlu-evaluation/direct-screlu-evaluation-compatibility.md)を用いた。
v2.6.0の重みと、その後に学習し直して駒の位置に対する点数を補正した重み（補正版）は、いずれもこのコミットの探索と組み合わせた。
残る1種は、補正版の採用前に標準だった第3世代の重みである。

[投了の判定](../../../crates/minase/src/protocol/usi.rs)には、手番側から見た最後の完了反復の評価値を使う。
深さ1手以上で評価値が−20,000点以下になれば、詰まされると読んだ場合も含めて投了する。
ただし、[反復負けの見込みを表す−29,743〜−29,487点](../../adr/reserve-a-path-dependent-band-for-repetition-outcomes.md)は投了の対象外である。
完了しなかった反復で得た評価値の下限（下界）は使わない。
調べた全着手について、深さ1手以上の評価値が上界でも下界でもない値（`exact`）として記録されていた。
両者とも[対局実行器が`ResignValue`を99,999に設定する](../../../crates/minase/src/harness/engine/process.rs)ので、投了条件に達した後の経過も確認できる。

## 環境

2026年12月14日にIntel Core Ultra 7 265KF（物理20コア、論理20コア、メモリ30.9 GiB）の1コアを使い、Python 3.14.10で集計と再探索を行った。
元の対局は9条件のうち[日本中将棋連盟の規則で指した1条件（400局）](../direct-screlu-evaluation/direct-screlu-evaluation-jcsa-stc.md)を除く8条件が`lishogi`の規則だった。
再探索には`lishogi`の規則を使った。
元の対局と再探索はともに1ワーカーで、相手の手番の先読みは使っていない。
再探索では他の対局による負荷があったため、時間で打ち切らず、通常の探索で1回に読む局面数を200万に制限した。
置換表は256 MiBとし、調べる局面ごとに新しいプロセスで初手からの指し手を再現した。

## 結果

### 投了で失う得点

有効2,391ペアの4,782局で、どちらか一方が先に投了条件に達したのは4,575局だった。
その側は実戦で4,574局を落とし、1局で勝った。引き分けはなかった。
残る207局では双方とも投了条件に達しなかった。
以下の「詰み」は詰まされると読んだ場合、「通常の評価値」はそれ以外の評価値で条件に達した場合を表す。
先に条件に達した側だけを1局につき1回数えた。

| 重み | 調べた着手数 | 詰みで投了する局数 | 通常の評価値で投了する局数 | 投了した側が実際には勝った局数 |
| --- | ---: | ---: | ---: | ---: |
| 補正版 | 690,013 | 911 | 4 | 0 |
| 第3世代 | 913,654 | 2,220 | 0 | 1 |
| v2.6.0 | 574,025 | 1,435 | 5 | 0 |

全2,177,692手のうち220手では反復負けの見込みが報告されたため、投了の対象から外した。

破棄した4ペアの8局では、4,096手の上限に達した4局のほかに3局で勝敗がつき、1局は引き分けた。
このうち投了条件に達したのは勝敗がついた3局で、いずれも負けた側だった。

### 逆転した局の検証

該当したのは[第3世代同士の第195ペア第1局](../direct-screlu-evaluation/direct-screlu-evaluation-placement-control.md)だった。
開始手順12手に続く311手目（通算323手目）で、先手は深さ20手まで読んで`score mate -16`を返した。
この記号は[最後の王駒を取られるまでの手数から2手を引いて示す](../../../crates/minase/src/protocol/usi.rs)。
投了を無効にしていた先手は`6k8k`と指し、後手の応手として`10l8l`を予想したが、後手の実際の応手は`10j11i11j`だった。
実戦では通算371手目に先手が最後の王駒を取って勝った。

通常の探索とは別に、[攻め方を王手と最後の王駒の捕獲に限る詰み探索](../../guides/usi-extensions.md#go-mate)を使った。
先手の合法手78手のそれぞれを指した後、後手に勝ち筋があるかを調べた。
置換表4 MiB、訪問数上限100万で、78手すべてに対して後手の勝ちを示す証明が規則に照らした検証を通過した。
`6k8k`の後は置換表を256 MiBにして最短手数も調べた。
後手には`10l8l`から始まる最短17手の勝ち筋があった。
先手が最も長く粘る手順を再生すると、17手目に後手が最後の王駒を取って勝った。

同じ2局面を通常の探索で読み直すと、補正版と第3世代のいずれも、先手番では`ResignValue`が20,000なら投了し、99,999なら`6k8k`を返した。
投了の設定を替えても各深さでの評価値、探索局面数と読み筋は変わらなかった。
後手番で初めて詰みを報告して`10l8l`を選んだのは、補正版が深さ19手で851,753局面、第3世代が深さ22手で1,534,115局面を読んだときだった。
実戦での後手の完了深さは18手だったが、それまでの探索結果を引き継いでいるため、読み直した深さ18手の探索とは条件が違う。

### 出力ファイルの照合

上のコマンドで生成した集計結果`result.json`のSHA-256は`dfee6e6c207f3bb7ab28505999e6b8d1e42ff6ed1c28c2ae0149bca32214325e`、再探索結果`replay.json`は`a910b9b29d48daa3c8974ff70f7f802b496caba8937590186d9d65bcbfe19656`である。

## 結論

第3世代同士の1局では、投了していれば実戦で得られた1勝を失っていた。
先手の負けの読みは正しく、後手が勝ち筋を逃したため逆転の余地が生じた。
補正版が先に投了条件に達した計915局（詰み911局、通常の評価値4局）では同じ例は見つからなかった。
対戦相手や持ち時間が異なる場合の逆転の頻度は分からないので、投了の既定値は変更しない。
