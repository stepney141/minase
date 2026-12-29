# 規則オプションへの移行の前後で探索と乱数対局の結果が変わらないこと、およびXBoardで対局が進むことの確認

## 目的

[規則コードの英語オプション表記への移行](../../plans/archived/english-rule-options.md)は、規則セットの書き方、Rustの型と名前、および保存形式だけを変え、合法手生成、終局の裁定、評価値、および探索の挙動を変えないと定めている。
本記録は、移行の前後で次の3点を確かめた結果である。
第1点は、固定の局面集を探索する診断`bench`の結果が一致することである。
第2点は、乱数のシードを固定して合法手をランダムに指す`random-play`で、全局の結果が一致することである。
第3点は、XBoard 4.9.1で、起動引数`-firstInitString`から渡した295バイトの規則セット（minaseが出力し得る最長の列）が最初の`new`より前にエンジンへ届き、対局が異常終了せずに進むことである。
変更の採否を判定する対局の測定ではないので、Eloと逐次検定の値はない。

## コマンドライン

測定日は2026年12月29日である。
移行前のコミットは`master`の`66ee9ca83d4864d1db58ffe1b9ce28df5c4a2ae5`、移行後のコミットはブランチ`english-rule-options`の`37a8690e97d9141eedfe0aceef5090d7050a995e`である。

`bench`の比較では、移行後のworktreeで次のコマンドを実行した。
このスクリプトは2つのコミットを一時ディレクトリへ取り出してビルドし、αβ探索の深さ16と、PV-MCTS（方策と価値のネットを使うモンテカルロ木探索）の3条件（1ノード、800ノードでバッチ1、800ノードでバッチ256）を比べる。

```console
python3 scripts/bench/check_bench_unchanged.py --direct 66ee9ca8 37a8690e
```

`random-play`の比較では、それぞれのコミットからビルドした`minase`に、規則セットごとに次の入力を与えた。
`<規則>`の部分には同じ規則セットを指定し、移行前のバイナリには規則コードの列を、移行後のバイナリには規則オプションの列またはプリセットを渡した。

```console
printf 'setoption name RuleSet value %s\nrandom-play seed 1 games 300\nquit\n' '<規則>' \
  | target/release/minase --protocol usi
```

XBoardの確認では、移行後のバイナリ2つを対局させた。
`<W>`は移行後のworktree、`<規則>`は下の「結果」節に示す295バイトの規則オプションの列である。
`-firstInitString`と`-secondInitString`の値は、`option RuleSet=<規則>`と`new`のそれぞれの行末に改行を置いた2行の文字列である。

```console
xvfb-run -a xboard -variant chu \
  -fcp "<W>/target/release/minase --protocol cecp --io-log first.log" \
  -firstOptions "EvalFile=<W>/crates/minase/nets/test-layer-stack.bin" \
  -firstInitString $'option RuleSet=<規則>\nnew\n' \
  -scp "<W>/target/release/minase --protocol cecp --io-log second.log" \
  -secondOptions "EvalFile=<W>/crates/minase/nets/test-layer-stack.bin" \
  -secondInitString $'option RuleSet=<規則>\nnew\n' \
  -tc 0:20 -inc 0 -mg 1 -autoCallFlag true -testLegality false \
  -saveGameFile mm.pgn -debugMode true -nameOfDebugFile mm.debug -xexit
```

## エンジン

移行前と移行後のバイナリはどちらも、上のコミットを変更せずにビルドしたリリース版である。
`bench`のαβ探索とXBoardの対局には、リポジトリに含まれる試験用の固定ネット`crates/minase/nets/test-layer-stack.bin`を使った。
PV-MCTSの`bench`は、スクリプトが用意する固定ネットを使う。
`random-play`は評価関数を使わない。

`random-play`に使った12の規則セットは次のとおりである。
1から9は、[デバッグの手引き](../../guides/debugging.md#ランダム対局)に載っている代表の9規則セットである。
10から12は、1から9に含まれない獅子規則の3つ目の選択肢、プリセット`hachu`、および残りの修飾規則を通すために加えた。

| 番号 | 移行前に渡した規則コードの列 | 移行後に渡した規則セット |
|---|---|---|
| 1 | `L0,P0,R1,E0` | `lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard` |
| 2 | `L0,P0,R2,E0` | `lion-counter:protected+promotion:standard+repetition:forbid-any+exhaustion:standard` |
| 3 | `L0,P0,R3,E0` | `lion-counter:protected+promotion:standard+repetition:forbid-fourth+exhaustion:standard` |
| 4 | `lishogi` | `lishogi` |
| 5 | `L0,L3,P0,R1,E0` | `lion-counter:protected+per-step-protection+promotion:standard+repetition:fourfold-draw+exhaustion:standard` |
| 6 | `L0,P1,R1,E0` | `lion-counter:protected+promotion:one-move-recovery+repetition:fourfold-draw+exhaustion:standard` |
| 7 | `L0,P2,R1,E0` | `lion-counter:protected+promotion:zone-with-entry-delay+repetition:fourfold-draw+exhaustion:standard` |
| 8 | `L0,P0,P4,R1,E0` | `lion-counter:protected+promotion:standard+go-between-last-rank-rescue+repetition:fourfold-draw+exhaustion:standard` |
| 9 | `L0,P0,R1,E2` | `lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:none` |
| 10 | `L0,L4,P0,R1,E0` | `lion-counter:protected-non-lion+promotion:standard+repetition:fourfold-draw+exhaustion:standard` |
| 11 | `L1,L3,P0,P5,P6,R2,E1,E2` | `hachu` |
| 12 | `L1,L2,P2,P3,P6,R3,E1,E3` | `lion-counter:unconditional-non-lion+kirin-promotion-recapture+promotion:zone-with-entry-delay+lance-last-rank-rescue+forced-last-rank-promotion+repetition:forbid-fourth+exhaustion:immediate-bare-king+royal-capture-only` |

## 環境

作業機のCPUはIntel Core Ultra 7 265KF（20コア20スレッド）、OSはLinux 6.18.68、Rustは1.101.0である。
XBoard 4.9.1は、`xvfb-run`が用意する仮想フレームバッファの上で、実際のプロセスとして動かした。
`bench`と`random-play`は1スレッドで動く。
測定の間、作業機ではほかの対局の測定を動かしていなかった。

## 結果

`bench`の比較では、スクリプトがαβ探索とPV-MCTSの4条件のすべてで「search results match」と報告し、終了コード0で終わった。
スクリプトが比べるのは、局面ごとの探索の深さ、ノード数、最善手、および評価値である。

`random-play`では、12の規則セットのそれぞれで300局、合計3,600局を対局させた。
出力のうち、経過時間の行と、規則セットを表示する行を除いた全行が、12の規則セットのすべてにおいて移行の前後で一致した。
一致した行は、各局の手数、結果、勝者、および終局の理由と、末尾の集計である。
規則セットを表示する行は、移行後は規則オプションを正準順に並べた列になる。
規則セット11では、移行後のバイナリが`hachu`を次の列に展開して表示し、対局の内容は移行前に`L1,L3,P0,P5,P6,R2,E1,E2`を指定した場合と同じになった。

```text
lion-counter:unconditional-non-lion+per-step-protection+promotion:standard+deferred-pawn-last-rank-only+forced-last-rank-promotion+repetition:forbid-any+exhaustion:none+royal-capture-only
```

XBoardに渡した規則セットは、minaseが出力し得る最長の列であり、295バイトである。

```text
lion-counter:unconditional-non-lion+kirin-promotion-recapture+per-step-protection+promotion:zone-with-entry-delay+lance-last-rank-rescue+go-between-last-rank-rescue+deferred-pawn-last-rank-only+forced-last-rank-promotion+repetition:fourfold-draw+exhaustion:immediate-bare-king+royal-capture-only
```

第1エンジンの通信記録`first.log`には、XBoardが`option EvalFile=<パス>`を33行目に、`option RuleSet=<規則>`を38行目に、最初の`new`を39行目に送ったことが記録されている。
規則セットは途中で切れず、295バイトのまま届いた。
対局は419手まで進み、XBoardが先手の時間切れ勝ちを記録して終わった。
この時間切れは、持ち時間が1局20秒で加算がないという短い設定によるものである。
XBoardと2つのエンジンはどれも異常終了せず、XBoardの終了コードは0だった。

## 結論

規則オプションへの移行は、`bench`の4条件の結果と、12の規則セットで合計3,600局を指した`random-play`の結果を変えなかった。
XBoard 4.9.1では、`EvalFile`を`-firstOptions`で、`RuleSet`を`-firstInitString`で渡すと、最長の規則セットでも最初の`new`より前にエンジンへ届き、対局が進む。
