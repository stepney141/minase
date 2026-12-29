# 差分指定と規則ファイルが、差分指定を持たない版との対局とXBoardで使えることの実機確認

## 目的

[規則セットの差分指定と規則ファイルによる入力](../../plans/archived/rule-set-input-forms.md)は、対局規則の組（規則セット）の入力に、プリセット名の後ろに変える点だけを続ける差分指定（`lishogi+exhaustion:none`の形）と、1行に1要素を書く規則ファイルを加えた。
本記録は、ビルドしたエンジンで次の4点を確かめた結果である。
第1点は、自己対局を管理する`minase match run`（以下、対局ハーネス）が、差分指定または規則ファイルで規則を受け取ったときに、差分指定を持たない版のエンジンと対局でき、中断した実行を再開できることである。
第2点は、対局ハーネスが両方のエンジンへ送る文字列が、差分指定または規則ファイルを受け取ったときは規則オプションを決まった順に並べた完全指定の文字列（正準文字列）になり、プリセットだけを指定したときは入力の原文のままになることである。
第3点は、デスクトップ対局GUIのXBoard 4.9.1で、差分指定を起動引数`-firstInitString`から渡した対局が進むことである。
第4点は、XBoard 4.9.1の起動引数`-firstOptions`に規則ファイルのオプション`RulesFile`を書いたときに、規則がいつエンジンへ届くかである。
変更の採否を判定する対局の測定ではないので、Eloと逐次検定の値はない。

## コマンドライン

測定日は2026年12月29日である。
確認の対象は、ブランチ`english-rule-options`のコミット`3e9301bd3f5b6f9b5484cd0983545895ed443d41`のソースからビルドした`minase`であり、以下ではこのバイナリを`<新>`と書く。
差分指定を持たない版は、同じブランチのコミット`37a8690e97d9141eedfe0aceef5090d7050a995e`からビルドした`minase`であり、`<旧>`と書く。
`<ネット>`は、リポジトリに同梱する試験用の評価関数の重み`crates/minase/nets/test-layer-stack.bin`の絶対パスである。

エンジンへ届いた文字列は、エンジンの標準入力を起動ごとに別のファイルへ写すスクリプト[tee-in.sh](rule-set-input-forms-engine-and-xboard/tee-in.sh)を、エンジンの起動コマンドの前に置いて観測した。
`<記録>`は、写したファイルを置くディレクトリである。
規則ファイルには、`lishogi+exhaustion:none`と同じ規則セットを書いた[rules.txt](rule-set-input-forms-engine-and-xboard/rules.txt)を使った。

対局ハーネスの確認では、次のコマンドを、`<規則の指定>`を替えて3回実行した。
`<規則の指定>`は、`--rules lishogi+exhaustion:none`、`--rules-file <rules.txtの絶対パス>`、および`--rules JCSA`である。

```console
<新> match run --run-dir <実行ディレクトリ> --seed 77000001 \
  --candidate "tee-in.sh <記録>/candidate <新> --protocol usi" \
  --baseline "tee-in.sh <記録>/baseline <旧> --protocol usi" \
  --candidate-option EvalFile=<ネット> --baseline-option EvalFile=<ネット> \
  <規則の指定> --each depth=2 --concurrency 1 elo --pairs 1
```

続いて、規則ファイルを別の名前に変えて読めなくしたうえで、3つの実行をそれぞれ次のコマンドで再開し、目標を2ペアに増やした。

```console
<新> match run --resume <実行ディレクトリ> --target-pairs 2
```

XBoardの確認では、`<新>`の2つのプロセスを対局させた。
共通の引数は次のとおりであり、`<個別の引数>`を下の表のとおりに替えて5回実行した。

```console
xvfb-run -a xboard -variant chu -tc 0:10 -inc 0 -autoCallFlag true -testLegality false \
  -debugMode true -nameOfDebugFile mm.debug -saveGameFile mm.pgn -xexit -matchPause 100 \
  -fcp "<新> --protocol cecp" -scp "<新> --protocol cecp" <個別の引数> -mg <対局数>
```

表の`<初期化A>`は、`option RuleSet=lishogi+exhaustion:none`と`new`の2行であり、`<初期化B>`は、`option RulesFile=<rules.txtの絶対パス>`、`option EvalFile=<ネット>`、および`new`の3行である。
どちらも各行の末尾に改行を置く。
後手側のエンジンには、`-secondOptions`と`-secondInitString`で同じ値を与えた。
`-xreuse`と`-xreuse2`は、それぞれ先手側と後手側のエンジンを、局ごとに再起動する設定である。
`-mg`は、続けて行う対局の数を指定する引数である。

| 記号 | `<個別の引数>`（先手側） | `<対局数>` |
|---|---|---|
| A | `-firstOptions "EvalFile=<ネット>,RulesFile=<rules.txtの絶対パス>"` | 2 |
| B | Aに`-xreuse -xreuse2`を加える | 2 |
| C | `-firstOptions "EvalFile=<ネット>" -firstInitString <初期化A>` | 1 |
| D | Cに`-xreuse -xreuse2`を加える | 2 |
| E | `-firstInitString <初期化B> -xreuse -xreuse2` | 2 |

XBoardがエンジンへ送った行と、エンジンが返した行は、`-debugMode true`が書き出す`mm.debug`で読んだ。

## エンジン

`<新>`のSHA-256は`11309e3545c5fd6d82779972d8bf1ecd98312c6487b87d1b4bea79f64338960d`、`<旧>`のSHA-256は`528062fa1c6081a37c3bd59552261618ad28e21c774a8cfe5c94466c6aedfb02`である。
どちらも`cargo build --release -p minase --bin minase`でビルドした。
`<ネット>`のSHA-256は`1aae95c631a25800cd277b185be1f4a9547aea48511105ffd886c56ae74916b3`である。
このネットは接続の確認に使う小さな重みであり、指し手の強さを測るためのものではない。
対局ハーネスでは両方のエンジンに深さ2の探索を、XBoardでは持ち時間10秒で加算なしの対局を指定した。

## 環境

作業機のCPUはIntel Core Ultra 7 265KF（20コア20スレッド）、OSはLinux 6.18.68、Rustは1.101.0である。
XBoard 4.9.1は、模擬のプログラムで代用せず、`xvfb-run`が用意する仮想フレームバッファ上で実際のプロセスとして動かした。
対局ハーネスの3回の再開のうち最後の1回と、XBoardの確認は、同じ時間帯に動かした。
どの確認も、届いた文字列と対局の成立だけを見ており、速度の値は使っていない。

## 結果

対局ハーネスの3つの実行は、どれも最初の1ペアと再開後の1ペアを終え、不合法手、異常終了、時間切れ、および着手の拒否はなかった。
次の表に、各実行ディレクトリの`manifest.json`に記録された`rules_source`の値と、両方のエンジン（候補の`<新>`と基準の`<旧>`）の標準入力に届いた`setoption name RuleSet value`の値をまとめる。
表の「正準文字列」は`lion-counter:unconditional-non-lion+kirin-promotion-recapture+promotion:standard+lance-last-rank-rescue+repetition:fourfold-draw+exhaustion:none+royal-capture-only`を指す。

| 規則の指定 | `rules_source` | 候補と基準へ届いた値 | 各局の手数（1ペア目、2ペア目） |
|---|---|---|---|
| `--rules lishogi+exhaustion:none` | `lishogi+exhaustion:none` | 正準文字列 | 727と727、527と527 |
| `--rules-file`（rules.txt） | `lishogi+exhaustion:none` | 正準文字列 | 727と727、527と527 |
| `--rules JCSA` | `JCSA` | `JCSA` | 725と725、402と402 |

どの実行でも、エンジンは候補と基準のそれぞれについて6回起動され（最初の実行と再開のそれぞれで、オプションの確認のために1回、対局のために2回）、6回とも同じ値が届いた。
設計書は`manifest.json`の形式の版を変えないと定めており、`format_version`は3つの実行とも、変更前と同じ9だった。
規則ファイルで始めた実行は、ファイルを読めなくした後でも再開できた。
差分指定と規則ファイルの実行は、開始局面と各局の手数が一致した。
2つの実行は同じシードと同じ規則セットを使うので、この一致は、規則ファイルが`--rules`の値と同じに扱われたことを示す。

XBoardの5回の結果は、次の表のとおりである。

| 記号 | 設定がエンジンへ届いた状況 | 対局 |
|---|---|---|
| A | XBoardと同時に起動したエンジンへ、最初の`new`より前に`option RulesFile=<パス>`が届いた。2局目は、同じプロセスへ`new`だけが届き、規則は1局目のまま引き継がれた。 | 2局とも終局した |
| B | 最初に起動したエンジンへは、Aと同様に届いた。XBoardは1局目の前にこのエンジンを終了させて起動し直し、再起動したエンジンには、`option RuleSet=`、`option EvalFile=`、および`option RulesFile=`が値のないまま届いた。`RulesFile`のパスは届かなかった。 | 再起動したエンジンが`new`で`required option RuleSet is not set`を出して終了し、1局目から対局が始まらなかった |
| C | 最初の`new`より前に`option RuleSet=lishogi+exhaustion:none`が届いた。 | 35手で、エンジンが同一局面の反復による引き分けを宣言して終局した |
| D | 最初に起動したエンジンへは、Cと同様に届いた。1局目の前に再起動したエンジンには、値のない3つの`option`の後に`option RuleSet=lishogi+exhaustion:none`が届いたが、`EvalFile`のパスは届かなかった。 | 再起動したエンジンが`required option EvalFile is not set`を出して終了し、1局目から対局が始まらなかった |
| E | 最初に起動したエンジンへは、`option RulesFile=<パス>`と`option EvalFile=<パス>`が届いた。1局目の前と2局目の前にそれぞれ再起動したエンジンには、どちらも、値のない3つの`option`の後に、`option RulesFile=<パス>`と`option EvalFile=<パス>`が届いた。 | 2局とも終局した |

続けて対局させる設定（`-mg`）に`-xreuse`を付けると、XBoardは、最初に起動したエンジンを1局目の前にも起動し直した。
B、D、およびEで、再起動したエンジンに値のない`option`が届くのは、XBoardが、再起動したエンジンに対して`-firstOptions`を解釈し直さず、保存してあるオプションの値を送り直すからである（[調査メモ](../../research/xboard-4-9-1.md)）。
`RulesFile`や`EvalFile`のようなファイル名型のオプションでは、`-firstOptions`で指定した値は保存されないので、送り直される値は、エンジンが宣言した既定値（空）になる。
minaseは、値のない`RuleSet`と`RulesFile`を`Error (invalid option value)`で拒否しても終了せず、規則が未設定の状態をそのまま保つので、Eでは、続いて`-firstInitString`から届いた指定が有効になった。

## 結論

対局ハーネスは、差分指定と規則ファイルのどちらで規則を受け取っても、両方のエンジンへ正準文字列を送り、差分指定を持たない版を相手に、1ペアを終えた実行を再開して2ペアまで対局できた。
プリセットだけを指定したときは、入力の原文が両方のエンジンへ届いた。
XBoard 4.9.1では、差分指定を`-firstInitString`から渡して対局を進められた。
`-firstOptions`に書いた`RulesFile`は、最初に起動したエンジンへは最初の対局の開始より前に届き、同じプロセスを使い続ける2局目にも1局目の規則が引き継がれた。しかし、局ごとにエンジンを再起動する設定では、1局目の前にもエンジンが起動し直され、再起動したエンジンには届かなかった。
設計書では、手引きに経路を加える条件を、最初の対局、同じプロセスの2局目、および再起動後の対局の3つの場合のすべてで規則が届くことと定めている。
再起動後には届かないので、`-firstOptions`に`RulesFile`を書く経路は手引きに加えず、規則は`-firstInitString`で渡す案内を保つ。
あわせて、局ごとにエンジンを再起動する設定では、`-firstOptions`に書いた`EvalFile`も起動し直したエンジンへ届かないことが分かったので、この設定を使うときは`EvalFile`も`-firstInitString`で渡すよう、[デバッグの手引き](../../guides/debugging.md)に書き加える。
