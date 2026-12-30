# エンジンの使い方

[English](../en/engine-usage.md) | 日本語

## プロトコルと必須オプション

`--protocol`オプションでUniversal Shogi Interface（USI）かChess Engine Communication Protocol（CECP）を指定して起動します。

```bash
./target/release/minase --protocol usi
./target/release/minase --protocol cecp
```

[ビルド済みバイナリ](prebuilt-binaries.md)を使う場合は、上の`./target/release/minase`を展開した`minase`または`minase.exe`に読み替えて実行してください。

既定のαβ探索を動かすには、プロトコルオプションとして規則セット（`RuleSet`または`RulesFile`）と、ローカルの評価ネットワークを指定する`EvalFile`の両方を設定する必要があります。まず、お使いのMinaseに対応する[公開ネットワーク](https://huggingface.co/stepney141/minase-nets)をダウンロードしてください。探索のベンチマークに使っている標準のネットワークについては、[評価関数の手引き](../../guides/evaluation-nnue.md#探索の測定に使う標準のネット)を参照してください。以下の例にある`/path/to/network.nnue`は、実際のファイルへの絶対パスに書き換えてください。Minaseはファイルの中身から形式を自動判別するので、`.nnue`ファイルだけでなく、変換済みの`.bin`ファイルがある場合もそのまま指定できます。

### USI

USIセッションでは、`usi`を送って`usiok`が返ってきたあと、`isready`の前に両方のオプションを設定します。

```text
usi
setoption name RuleSet value JCSA
setoption name EvalFile value /path/to/network.nnue
isready
```

`isready`を受け取ると、MinaseはファイルのSHA-256ダイジェストを`info string network_sha256`行として出力し、続けて`readyok`を返します。

### CECP（XBoard）

CECPクライアントでは、`new`の前に`option RuleSet=JCSA`と`option EvalFile=/path/to/network.nnue`を送ります。XBoardを使う場合は、評価ネットワークを`-firstOptions "EvalFile=/path/to/network.nnue"`で、規則セットを`-firstInitString $'option RuleSet=JCSA\nnew\n'`で渡してください。なお、`RuleSet`は`-firstOptions`やEngine Settingsダイアログからは設定しないでください。XBoard 4.9.1やWinBoard 4.9.1には、文字列オプションの値をバッファ末尾を越えて書き込んでしまう不具合があるためです。また、プロトコル変換アダプタのUCI2WBは行を254バイトで切り詰めてしまうため、UCI2WB経由の接続には対応していません。

どちらのプロトコルでも、必須オプションが足りない場合やネットワークを読み込めない場合は、Minaseはエラーを出して終了します。

## 規則セットの指定（`RuleSet`と`RulesFile`）

`RuleSet`には、プリセット名（`JCSA`、`lishogi`、`hachu`）、プリセットに`+`区切りで差分を付けた形式、または`+`区切りの完全なオプション列を指定できます。テキストファイルから読み込む`RulesFile`にも対応しています。詳しい書き方とすべての規則オプション・修飾規則の一覧は、[規則セット](rule-sets.md)を参照してください。

## 秒読みの持ち時間設定

持ち時間を使い切ったあとの秒読みでは、秒読み時間からUSIオプション`ByoyomiMargin`（ミリ秒単位、既定値は30）を引いた時間を上限として探索します。既定値は、負荷の低いマシンでローカルGUIから対局する用途に向いています。ネットワーク経由で対局する場合やマシンの負荷が高い場合、特に先読み（ponder）を併用する場合は、この値を大きめに設定してください。lishogiのBot運用では3000（3秒）を使っています。

```text
setoption name ByoyomiMargin value 3000
```

## 引き分けの評価値

反復規則に`repetition:fourfold-draw`を選んでいる場合、千日手による引き分けの評価値はUSIオプション`DrawValueBlack`と`DrawValueWhite`（センチポーン単位、既定値は0、範囲は-28999〜28999）で決まります。探索開始時のルート局面の手番に対応するオプション（先手なら`DrawValueBlack`、後手なら`DrawValueWhite`）が選ばれ、やねうら王と同じように、ルート手番側にはそのままの値、相手側には符号を反転した値が適用されます。負の値を設定すると、その値を上回る評価値の指し手を千日手引き分けより優先するようになります。lishogiのBot運用では、互角の局面で引き分けを避けるために-1を使っています。既定値の0のままなら、引き分けを特別に避けたり狙ったりはせず、通常の探索と変わりません。

```text
setoption name DrawValueBlack value -1
setoption name DrawValueWhite value -1
```
