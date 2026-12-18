# 公開版との1,598局で逃した詰みと終局直前の受け

## 目的

[序中盤の駒の点数を補正した直接出力型の評価関数](../../adr/archive/use-the-selected-direct-network-for-play-and-search-comparisons.md)と[v2.6.0の探索係数83項目](../../adr/use-the-v260-search-coefficients-with-the-corrected-direct-network.md)を組み合わせた版を、以下では「改良版」と呼ぶ。
改良版は[公開版v3.5.0との短時間対局](direct-screlu-combined-resignation.md)で、相手が詰みを読んで投了条件に達した後、9手詰みを逃して負けた。
棋力測定では投了を無効にしていたため、この逆転を確認できた。
同じ問題がどのくらい起きていたのかを調べるため、規則と持ち時間をそれぞれ2通りに変えた計1,598局で、負けた側と引き分けた双方の全手番を調べた。
また、最後の手を替えれば負けを防げるか、通常の探索を深くすれば詰みや受けを見つけられるかを調べた。

## コマンドライン

[3手以内の勝ちの調査](direct-screlu-short-wins.md)で実行ファイルを作り、使った作業ディレクトリの絶対パスをシェル変数`short`に設定しておく。
主作業ツリーのルートで実行し、棋譜に記録されたパスに実行ファイルと重みをそろえる。
`compute`はこの作業機でメモリ使用量の上限を設けるコマンドである。

```bash
set -euo pipefail
base=$PWD/data/worktrees/direct-screlu-search-coefficients/docs/measurements/adhoc
src=$base/direct-screlu-combined-endings
m=$base/direct-screlu-checking-wins
mate=$(mktemp -d)
d=$(mktemp -d)
compute /usr/bin/bash "$m/prepare.sh" "$mate"
compute /usr/bin/bash "$m/jcsa.sh" "$mate" "$base/direct-screlu-resignation/replay.py"
for name in \
    direct-screlu-combined-vs-v350-stc \
    direct-screlu-combined-vs-v350-ltc \
    direct-screlu-combined-vs-v350-jcsa-stc \
    direct-screlu-combined-vs-v350-jcsa-ltc; do
    compute /usr/bin/bash "$src/scan.sh" "$base" "$short" "$mate" "$d" "$name"
    g="$d/$name"
    compute python3 -I "$src/join.py" "$base" "$g" >"$g/summary.json"
    compute python3 -I "$src/play.py" "$base" "$mate" "$g" >"$g/outcomes.jsonl"
    compute python3 -I "$src/count.py" "$g" >"$g/results.json"
    module=$base/direct-screlu-resignation/replay.py
    solver=$m/verify.py
    if [[ $(jq -er .rules_source "data/matches/$name/manifest.json") == JCSA ]]; then
        module=$mate/jcsa/replay.py
        solver=$mate/jcsa/verify.py
    fi
    engine=target/match-cache/9275575114332847564f57fbd2fe643dfe6b61b5/minase
    net=data/direct-screlu-evaluation/d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451.bin
    mapfile -t cases < <(jq -r '.cases | group_by(.key[:3]) | .[] | min_by(.key[3]) | .key+[4096] | join(":")' "$g/summary.json")
    compute python3 -I "$m/follow.py" "$module" "$solver" "$engine" "$net" "${cases[@]}" >"$g/follow.jsonl"
    case "$(jq -er .rules_source "data/matches/$name/manifest.json")" in
        lishogi) program=defend ;;
        JCSA) program=jdefend ;;
        *) exit 1 ;;
    esac
    compute "$short/target/release/$program" "$g/three.json" >"$g/defense.jsonl"
    compute python3 -I "$m/defenses.py" "$module" "$solver" "$engine" "$net" "$g/defense.jsonl" 1000000 >"$g/last.jsonl"
    compute python3 -I "$src/last.py" "$module" "$g" >"$g/continuations.jsonl"
    previous="$g/deep.jsonl"
    check="$mate/target/release/checking"
    if [[ "$program" == jdefend ]]; then
        check="$mate/jcsa/target/release/checking"
    fi
    original=target/match-cache/e057548780ba86738fd1c25bcd67ab24b49b7430/minase
    for limit in 8388608 33554432 134217728; do
        out="$g/round-$limit"
        jq -r 'select(.unknown != {}) | "\(.run)=\(.pair)-\(.pair)"' "$previous" | sort -u >"$out.txt"
        mapfile -t ranges <"$out.txt"
        (( ${#ranges[@]} > 0 ))
        compute "$check" "$limit" "${ranges[@]}" >"$out.jsonl"
        compute python3 -I "$solver" "$module" "$original" "$net" "$out.jsonl" "$limit" >"$out-verified.jsonl"
        compute python3 -I "$base/direct-screlu-move-limit/compare.py" "$previous" "$out.jsonl" | tee "$out.json"
        previous="$out.jsonl"
    done
    compute python3 -I "$src/summarize.py" "$base" "$g" >"$g/bounds.json"
    jq . "$g/results.json" "$g/bounds.json"
done
g="$d/direct-screlu-combined-vs-v350-stc"
compute python3 -I "$src/deeper.py" "$base" "$engine" "$net" "$g" 5 2 256 33554432 any 548 550 >"$g/5-2-256-33554432-any-548-550.jsonl"
compute python3 -I "$src/deeper.py" "$base" "$engine" "$net" "$g" 5 2 256 33554432 shortest 546 >"$g/5-2-256-33554432-shortest-546.jsonl"
compute python3 -I "$src/deeper.py" "$base" "$engine" "$net" "$g" 5 2 512 134217728 any 548 550 >"$g/5-2-512-134217728-any-548-550.jsonl"
compute python3 -I "$src/deeper.py" "$base" "$engine" "$net" "$g" 5 2 1024 536870912 any 548 >"$g/5-2-1024-536870912-any-548.jsonl"
compute python3 -I "$src/deeper.py" "$base" "$engine" "$net" "$g" 5 2 1024 536870912 any 550 >"$g/5-2-1024-536870912-any-550.jsonl"
```

### 調査方法

同じ開始手順で先後を入れ替えた2局を1ペアとした。
各条件200ペア、計1,600局から、4,096手で打ち切った局を含む`lishogi`長時間の第193ペアを除いた。
開始手順の長さは局によって異なる。以下の手数は開始手順の次を1手目とする。反復の判定には開始手順も含めた。
[2通りの探索](direct-screlu-combined-endings/scan.sh)で勝ちを調べ、[調べた手番と元の棋譜を照合した](direct-screlu-combined-endings/join.py)。

1つ目の探索では、王手以外の手も含め、直ちに勝つ手か、相手のどの応手に対しても3手目で勝てる手を探した。
2つ目の探索では、攻め方が王手と相手の最後の王駒を取る手だけで勝ちを強制できるかを調べた。
以下ではこの制約の下で必ず勝てるときに詰み、そうでないときに不詰と呼ぶ。
訪問数の上限に達するなどして[検証が完了しなかった手番](../../guides/usi-extensions.md#go-mate)は不明とした。
不明が残ったペアは訪問数の上限を増やして両局を調べ直し、前回の結果を置き換えた。
詰みを確認した手番では[別のプロセスでも手順と訪問数を再現できるか](direct-screlu-checking-wins/verify.py)を調べた。

詰みが見つかった局面では、[改良版と公開版でそれぞれ指し直した](direct-screlu-combined-endings/play.py)。
通常の探索で調べる局面数の上限を2万、8万、40万、200万とし、過去の探索結果を引き継がないように毎回新しいプロセスを起動した。
実戦の手と両者が選んだ各手について、[その場で勝つか、すべての応手に対して詰みを維持できるかを調べた](direct-screlu-combined-endings/count.py)。
不詰となる応手があっても、王手以外の手を使って勝てる可能性は残る。

次に、負けた側が最後の手を替えれば、相手の次の1手での負けを防げるかを調べた。
この条件を満たす手から、[受けの手を1手目として4手以内、さらに6手以内の負けを防げる手を絞り込んだ](direct-screlu-short-wins/defend.rs)。
6手以内の負けを避けられる手では、[その手を指した後に相手に詰みがあるか](direct-screlu-checking-wins/defenses.py)を調べた。

通常の探索でも受けを見つけられるかを調べるため、最後の手の直前から両者にそれぞれ2万、8万、40万、200万局面まで読ませた。
6手以内の負けを防げる手については、[その手を指し継ぎの最初の手に指定し、実戦と同じ両者で終局まで対局した](direct-screlu-combined-endings/last.py)。
初期局面からの着手の履歴を与え、指定した手と探索の上限の組み合わせごとに両者を新たに起動した。
上限は両者とも1手2万局面または8万局面とし、終局の状態が両者で一致することを確認した。

[集計](direct-screlu-combined-endings/summarize.py)では、負けた側に詰みがあった局を、詰みを指せる手番がいくつあっても1局と数えた。
不明な手番の影響を見るため、不明な手番の全てに詰みがあると仮定した場合の局数も求めた。
既に詰みが見つかった局に不明な手番もある場合は重複を除いた。

## エンジン

全手番の再生と詰みの一括調査には[評価関数の比較で使ったコミット](../../plans/archived/direct-screlu-evaluation.md)の`2d33c8bf`を、手順と訪問数の照合には`e0575487`を使った。
これらの版では、[詰みの有無を正しく判定しても表示手順が短くなることがある](direct-screlu-mate-lines.md)。
以下で最短手数を示すときは、改良版の詰み探索で最短と確定した値を用いた。
長い詰みに対応したv3.5.0以降では不明と判定する手番が変わりうるため、詰みのある局数の上下限は一括調査に使った版に限る。
指し直しには改良版の`92755751`と公開版の`6ba7768b`を使い、評価関数にはそれぞれ実戦と同じ重みを指定した。
通常の探索は1スレッド、置換表256 MiBとし、相手の手番中の先読みと投了を無効にした。

詰み探索は一括調査では置換表4 MiB、訪問数の上限65,536とし、不明が残ったペアの上限は1,048,576、8,388,608、33,554,432、134,217,728の順に増やした。
個別の指し手の検証には改良版を使い、置換表を64 MiB、訪問数の上限を最短手数の確認では800万、応手の検証では100万とした。
第5ペア第2局でさらに深く調べた手番の条件は結果の節に記す。
実戦の応手の直後が不明だった場合には、その手番に限り、さらに800万まで調べた。
また、各局の最初に詰みを確認した手番から、[実戦の手順をたどり最後に詰みを確認できた手番](direct-screlu-checking-wins/follow.py)を調べた。
この追跡には改良版で置換表4 MiB、訪問数の上限100万を使い、同じ側の手番で初めて不詰を確認した時点か終局で止めた。
最後の手を替えた後の相手の詰みを調べるときも置換表4 MiB、訪問数の上限100万とした。

## 環境

2026年12月15日にIntel Core Ultra 7 265KF（物理20コア、メモリ30.9 GiB）で棋譜を再生し、再探索した。
[規則セット](../../rules/chu-shogi.md#第10章ローカルルール)は`lishogi`と`JCSA`を使った。
`JCSA`は日本中将棋連盟の規則に基づき、千日手の扱いだけは`lishogi`と同じ規則`R1`を使う。
各規則でそれぞれ短時間（持ち時間10秒、1手ごとに0.1秒加算）と長時間（持ち時間60秒、1手ごとに0.2秒加算）の棋譜を使った。
いずれも実戦で相手の手番中の先読みと投了を無効にしている。

## 結果

### 負けた側と引き分けた双方にあった勝ち

1,598局のうち6局は引き分けだった。次の表では、負けた側と引き分けた双方の手番を数えた。
対象の364,286手番では、王手以外の手を含めても3手以内の勝ちは見つからなかった。
詰みを確認したのは4局で延べ6手番だった。
いずれも実戦で負けた側の手番だった。

| 対局 | 対象局数 | 改良版の手番 | 公開版の手番 | 詰みのある手番 | 詰みのある局 |
|---|---:|---:|---:|---:|---:|
| [lishogi短時間](direct-screlu-combined-vs-v350-stc.md) | 400 | 23,441 | 67,561 | 4 | 2 |
| [lishogi長時間](direct-screlu-combined-vs-v350-ltc.md) | 398 | 20,128 | 69,585 | 0 | 0 |
| [JCSA短時間](direct-screlu-combined-vs-v350-jcsa-stc.md) | 400 | 26,224 | 63,585 | 1 | 1 |
| [JCSA長時間](direct-screlu-combined-vs-v350-jcsa-ltc.md) | 400 | 22,768 | 70,994 | 1 | 1 |
| 合計 | 1,598 | 92,561 | 271,725 | 6 | 4 |

詰み探索の訪問数の上限ごとに、不明だった手番の数を次に示す。
同じ局のほかの手番で詰みが見つかった場合も、不明な手番はそのまま数えた。

| 対局 | 65,536回 | 1,048,576回 | 8,388,608回 | 33,554,432回 | 134,217,728回 |
|---|---:|---:|---:|---:|---:|
| [lishogi短時間](direct-screlu-combined-vs-v350-stc.md) | 76 | 35 | 18 | 14 | 13 |
| [lishogi長時間](direct-screlu-combined-vs-v350-ltc.md) | 37 | 20 | 6 | 3 | 3 |
| [JCSA短時間](direct-screlu-combined-vs-v350-jcsa-stc.md) | 73 | 27 | 16 | 11 | 6 |
| [JCSA長時間](direct-screlu-combined-vs-v350-jcsa-ltc.md) | 42 | 24 | 14 | 12 | 6 |

引き分けた6局では不明な手番が残らなかった。勝敗がついた1,592局について、詰みのあった局数の範囲を求めた。
表の下限は詰みを確認した局数、上限は不明が残った局を加えて重複を除いた局数である。
ここでは一括調査の結果だけを使い、以下の個別の調査で判定が付いた場合も不明のまま集計した。

| 対局 | 改良版の敗局数 | 改良版に詰みのあった局数 | 公開版の敗局数 | 公開版に詰みのあった局数 |
|---|---:|---:|---:|---:|
| [lishogi短時間](direct-screlu-combined-vs-v350-stc.md) | 97 | 2〜5 | 301 | 0 |
| [lishogi長時間](direct-screlu-combined-vs-v350-ltc.md) | 85 | 0〜1 | 312 | 0〜2 |
| [JCSA短時間](direct-screlu-combined-vs-v350-jcsa-stc.md) | 113 | 0〜4 | 285 | 1 |
| [JCSA長時間](direct-screlu-combined-vs-v350-jcsa-ltc.md) | 87 | 0〜5 | 312 | 1 |
| 合計 | 382 | 2〜15 | 1,210 | 2〜4 |

探索中に詰みを見つけても、対局全体ではほかの手を読む時間が減る。
この上下限は棋譜に現れた局面についてのもので、詰み探索を加えたときの勝ち数の増加を表すものではない。

### 最短19手の詰みと27手の詰みがあった対局

改良版の敗局で詰みを確認した2局は、いずれも`lishogi`の短時間対局だった。
第5ペア第2局では後手の改良版が負けた。
開始手順を除く544手目の最短の詰みは19手だった。
実戦の`12k11k`には85通りの応手のうち74通りで詰み、10通りで不詰を確認し、1通りで判定がつかなかった。
先手が実戦の545手目に指した`5f5e`はこの74通りのうちの1つで、546手目にも詰みがあった。

546手目からの詰みを[置換表を256 MiB、訪問数の上限を33,554,432に増やして調べる](direct-screlu-combined-endings/deeper.py)と、28,056,988回で最短27手と確定した。
改良版が選んだ手ごとに先手の応手を調べた。いずれの手にも89通りの応手があった。同じ手を選んだ条件は1行にまとめた。

| 探索条件 | 着手 | 詰み | 不詰 | 不明 |
| --- | --- | ---: | ---: | ---: |
| 実戦と上限2万局面 | `8e6g` | 88 | 0 | 1 |
| 上限8万局面 | `1a1b` | 89 | 0 | 0 |
| 上限40万局面と200万局面 | `11k11g` | 72 | 10 | 7 |

この表での各応手の訪問数の上限は100万である。
実戦の547手目に先手が選んだ`8i8j`は、`8e6g`への応手で唯一判定がつかなかった手だった。

548手目と550手目をそれぞれ3条件で再検証した。
置換表と訪問数の上限を256 MiBで33,554,432回、512 MiBで134,217,728回、1,024 MiBで536,870,912回としたが、いずれも判定はつかなかった。
そこで[548手目の12通りの王手に対して先手の応手を個別に検証した](direct-screlu-check-branches.md)ところ、全ての王手に詰みを防ぐ応手があった。
そのうちの1つが実戦の`11k10l 8j9i`であり、550手目も不詰と分かった。
従って、546手目に実戦で指した`8e6g`は、相手のすべての応手に対して詰みを維持できる手ではなかった。

### 9手詰みが続いた対局

第18ペア第2局では、後手の改良版に656手目から最短9手の詰みがあった。
実戦で選んだ`1l3l`に対し、先手が657手目に指した`5j5i`を含む79通りの応手すべてに詰みが残った。
658手目にも最短9手の詰みがあったが、実戦の`2h5k`に対する応手`6i5j`で不詰を確認した。
658手目から通常の探索で指し直すと、両者とも上限2万局面では実戦と同じ手を、8万、40万、200万局面では`3l2l`を選んだ。
`3l2l`には85通りある応手のすべてに詰みがあった。
[過去の手番の探索を引き継いだ調査](direct-screlu-history-on-checking-wins.md)では、直前の4手番を実戦と同じ深さまで読ませると、深さ14手の時点では`2h5k`と`3l2l`に分かれた。

### `JCSA`の対局で公開版が逃した詰み

`JCSA`の短時間の第127ペア第2局では、先手の公開版に363手目から最短9手の詰みがあった。
実戦で選んだ`9g8g`への応手115通りのうち、113通りは詰み、実戦の`8a9a`を含む2通りは不詰だった。
通常の探索で指し直すと、改良版は上限8万局面以上、公開版は上限40万局面以上の各条件で`9g9b`を選んだ。
この手に対する108通りの応手の全てで詰みを確認した。
改良版の上限2万局面では実戦と同じ手を、公開版の上限2万、8万局面ではそれぞれ`9g10g`、`9g8h`を選んだ。いずれにも詰みを防ぐ応手があった。

長時間の第134ペア第1局では、後手の公開版に485手目から最短17手の詰みがあった。
この局では開始手順が11手あり、初期局面から数えると496手目に当たる。
実戦で選んだ`9g9h`への応手73通りのうち60通りは詰み、実戦の`2f11f`を含む13通りは不詰だった。
通常の探索では、公開版で上限を200万局面にしたときだけ`9g5k`を選び、この手への応手90通り全てで詰みを確認した。
2つの版と4通りの上限を組み合わせた8条件のうち、ほかの7条件では実戦と同じ手を選んだ。

### 負ける直前の手を替えた結果

実戦で負けた側が最後の手を替えれば、相手の次の1手での負けを防げた局は18局あった。
全て改良版の手番だった。
表では、受けに回る側の最後の手番を1手目とし、相手がどのように指しても指定の手数以内には負けない手を数えた。

| 対局 | 2手以内の負けを防げる局数と手の数 | 4手以内 | 6手以内 |
|---|---:|---:|---:|
| [lishogi短時間](direct-screlu-combined-vs-v350-stc.md) | 2局、20手 | 0局、0手 | 0局、0手 |
| [lishogi長時間](direct-screlu-combined-vs-v350-ltc.md) | 5局、24手 | 1局、4手 | 0局、0手 |
| [JCSA短時間](direct-screlu-combined-vs-v350-jcsa-stc.md) | 6局、134手 | 6局、129手 | 6局、128手 |
| [JCSA長時間](direct-screlu-combined-vs-v350-jcsa-ltc.md) | 5局、17手 | 5局、16手 | 4局、10手 |
| 合計 | 18局、195手 | 12局、149手 | 10局、138手 |

6手以内の負けを防げる138手をそれぞれ指した後、相手に詰みがあったのは66手、不詰は71手、不明は1手だった。
それぞれの手を指定して2万、8万局面までの探索で指し継いだ延べ276局では、実戦で負けた側が全局で負けた。
最初の手を指した後、終局までにさらに指した手数は、短時間の対局から選んだ局面で中央値15手、最長293手、長時間で中央値12手、最長631手だった。

次に、同じ18局の最後の手番から通常の探索で自由に手を選ばせた。
各欄には、選んだ手が指定の手数以内の負けを防いだ局数を示す。

| 1手の上限 | 改良版の2手以内 | 改良版の4手以内 | 改良版の6手以内 | 公開版の2手以内 | 公開版の4手以内 | 公開版の6手以内 |
|---|---:|---:|---:|---:|---:|---:|
| 2万局面 | 3 | 3 | 2 | 3 | 2 | 1 |
| 8万局面 | 5 | 4 | 4 | 11 | 9 | 8 |
| 40万局面 | 6 | 6 | 6 | 11 | 10 | 9 |
| 200万局面 | 7 | 7 | 7 | 11 | 10 | 9 |

## 結論

改良版の382敗のうち、実戦で詰みがあったと確認できたのは2局である。
一括調査で不明だった手番に全て詰みがあっても、該当するのは今回の棋譜では最大15局だった。
また、終局の直前に6手以内の負けを防げる手を指しても、今回の条件で勝敗が変わった局はなかった。

通常の探索で読む局面数を増やすと、9手詰みがある局面で詰みを保つ手を選ぶ場合があった。
一方、27手詰みの例では、8万局面で選んだ手は全ての応手で詰みを保てたが、40万、200万局面で選んだ手には不詰になる応手があった。
勝率を改善するには、詰みがあった少数の局に加え、終局に至るまでにどこで選択を誤ったかを調べる必要がある。
