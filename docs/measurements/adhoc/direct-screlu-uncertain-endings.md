# 探索係数を比較した対局で、詰みの判定がつかなかった242手番を再検証する

## 目的

探索係数の変更前と変更後の版で短時間対局と長時間対局を行い、[対局中の詰みを調べた](direct-screlu-move-limit.md)。
同じ開始手順で先後を替えた2局を1ペアとし、4,096手で打ち切った局を含むペアを除いた。
先の調査では、負けた側と引き分けた双方の計135,512手番のうち、1手番で詰みを確認し、242手番で判定がつかなかった。
この242手番の中に、王手と相手の最後の王駒を取る手だけで勝てる局面があったかを調べる。

## コマンドライン

[詰みの一括調査](direct-screlu-checking-wins.md)と[打ち切り局を含む調査](direct-screlu-move-limit.md)の作業ディレクトリを、シェル変数`mate`と`previous`にそれぞれ指定する。
主作業ツリーの`data/matches`に棋譜、`target/match-cache`に実行ファイル、`data/direct-screlu-evaluation`に重みをそろえ、主作業ツリーのルートから実行する。
`compute`はこの作業機でメモリ使用量の上限を設けるコマンドである。

```bash
set -euo pipefail
base=$PWD/data/worktrees/direct-screlu-search-coefficients/docs/measurements/adhoc
src=$base/direct-screlu-uncertain-endings
module=$base/direct-screlu-resignation
d=$(mktemp -d)
net=data/direct-screlu-evaluation/d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451.bin
compute /usr/bin/bash "$src/build.sh" "$mate" "$d"
compute /usr/bin/bash "$src/indices.sh" "$d" "$previous/stc" c1
compute /usr/bin/bash "$src/indices.sh" "$d" "$previous/ltc" c2
for name in c1 c2; do
    compute python3 -I "$src/verify.py" "$module" "$d/$name.jsonl" "$net" 64 8388608 \
        >"$d/$name-64-8388608.jsonl"
    compute python3 -I "$src/continue.py" "$d" "$name" select | tee "$d/$name-first.jsonl"
    compute python3 -I "$src/verify.py" "$module" "$d/$name-open.jsonl" "$net" 256 33554432 \
        >"$d/$name-256-33554432.jsonl"
    compute python3 -I "$src/continue.py" "$d" "$name" finish | tee "$d/$name-last.jsonl"
done
jq -sc 'def total(k): map(.stats[k]|tonumber)|add;
map(select(.stats.verified=="unknown")) |
group_by(.stats.core,.stats.verification,.stats.reason) | map(
  {core:.[0].stats.core,stage:.[0].stats.verification,reason:.[0].stats.reason,
   cases:length,visits:total("visits"),retry:total("research_nodes"),
   proof:total("verifier_positions"),store:total("store_failures"),
   conflict:total("contradictions")})' "$d"/c?-256-33554432.jsonl
```

上のコマンドの`c1`は[短時間対局](../direct-screlu-search-coefficients/direct-screlu-search-coefficients-stc.md)、`c2`は[長時間対局](../direct-screlu-search-coefficients/direct-screlu-search-coefficients-ltc.md)を指す。
前回の集計では判定がつかなかった理由別の件数だけを残し、該当する手番を記録していなかった。
そこで[集計用プログラムに手数と理由の出力を加え](direct-screlu-uncertain-endings/build.sh)、[その出力を除いた全項目が前回と一致することを確かめた](direct-screlu-uncertain-endings/indices.sh)。
再検証の対象は短時間の14局127手番（`c1.jsonl`）と長時間の13局115手番（`c2.jsonl`）である。

各手番では開始手順からその手番の直前までの着手履歴を与え、[実戦でその側が使った実行ファイルで詰み探索をやり直した](direct-screlu-uncertain-endings/verify.py)。
攻め方が王手と相手に残る王駒をすべて取る手だけで強制的に勝てれば詰み、そうでなければ不詰とする。
したがって、不詰でも王手以外の手を使えば勝てることがある。
詰み探索では、勝ち筋を探す探索核の結果を検証器が対局規則に照らして確かめ、必要に応じて再探索する。
[詰み・不詰の検証](../../guides/usi-extensions.md#go-mate)が完了しなければ、探索核の結果にかかわらず不明とした。
訪問数を増やすたびに[不明の手番だけを調べ直し、その結果で前回の判定を置き換えた](direct-screlu-uncertain-endings/continue.py)。

## エンジン

旧系列の評価関数で序中盤の駒の位置に応じた点数を補正した版を補正版と呼ぶ。
手番の特定には[補正版の評価関数を採用したコミット](../../plans/archived/direct-screlu-evaluation.md)の`2d33c8bf`を使った。
個別の再検証では、探索係数変更前の`c4dda0b3`と変更後の`92755751`を使った。
実行ファイルと重みのSHA-256を対局記録と照合した。
実戦では両者とも補正版の重みを使ったが、詰み探索では局面の評価値を使わない。
詰み探索の目標は`MateGoal=any`とし、詰みか不詰を確認できた時点で止めた。

## 環境

2026年12月15日にIntel Core Ultra 7 265KF（物理20コア、メモリ30.9 GiB）で実行した。
[規則コード](../../rules/chu-shogi.md#第10章ローカルルール)は全局で`L1,L2,P0,P3,R1,E1,E3`を使った。
測定時は短時間と長時間の棋譜にそれぞれ1コアを割り当て、思考時間の制限を設けずに並行して処理した。
上の再現手順では、両者を順に処理する。
手番を特定する段階では置換表4 MiB、訪問数の上限1,048,576回とした。
再検証では1回目を64 MiB、8,388,608回、2回目を256 MiB、33,554,432回とした。
実行ファイルや置換表の大きさも変わるので、判定の違いを訪問数だけでは説明できない。

## 結果

1回目の再検証で不詰を確認できたのは、短時間の35手番と長時間の29手番だった。
不明のまま残った短時間92手番と長時間86手番をもう一度調べた。

2回目には、短時間でさらに22手番、長時間でさらに10手番の不詰を確認した。
どちらの再検証でも新たな詰みは見つからなかった。
不明の手番を含む対局は、短時間で14局から9局、長時間で13局から8局に減った。

次の表の不詰は2回の再検証で新たに確認した手番の合計である。
「上限」は訪問数の上限に達した手番、「裏付けなし」（`no_witness`）は検証中に判定の根拠となる手を得られなかった手番を示す。

| 対局 | 再検証した手番 | 不詰 | 不明（上限） | 不明（裏付けなし） | 不明を含む局数 | 調査全体の手番数 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 短時間 | 127 | 57 | 61 | 9 | 9 | 70,097 |
| 長時間 | 115 | 39 | 74 | 2 | 8 | 65,415 |

最終的に不明だった146手番のうち、145手番では探索核が不詰と判断したが、その結果を対局規則に照らして検証し切れなかった。
このうち11手番で裏付けとなる手が得られず、134手番で訪問数の上限に達した。
残る1手番は探索核が結論を出す前に上限に達し、検証に進めなかった。

検証中に上限に達した134手番の[訪問数の内訳](../../../crates/minase/src/search/mate/mod.rs)を調べた。
総訪問数4,496,293,888回のうち、検証器による訪問は3,585,365,477回、検証中の再探索で探索核が展開した局面は901,256,516局面だった。
この合計を総訪問数で割ると約99.78%になる。
再探索で置換表の結果を使って展開を省いた訪問は分母だけに含まれるため、検証と再探索が占める割合はこれ以上である。

## 結論

不明だった242手番のうち96手番で不詰を確認し、新たな詰みは確認できなかった。
全135,512手番のうち、詰みは先の調査で確認した短時間の第90ペア第1局の1手番で、135,365手番が不詰、146手番が不明である。
不明の大半では探索核の判断を検証する処理が終わらなかった。
今回の詰み探索と検証は対局後の棋譜解析であり、通常対局の思考時間には含まれない。
