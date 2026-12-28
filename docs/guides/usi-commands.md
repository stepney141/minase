# USIの独自コマンドと診断コマンド

本書は、minaseを`--protocol usi`で起動したときに使える、minase独自の照会コマンドと診断コマンドの仕様をまとめる。
中将棋の表記、標準コマンドとの違い、および各コマンドが参照するオプション（`RuleSet`、`USI_Hash`、`PolicyTemperature`、`NnModel`、`NnBatchSize`など）の仕様は、[USIの独自拡張](usi-extensions.md)の[オプション](usi-extensions.md#オプション)にある。
`moves`、`state`、`d`、`eval`、`tt`、`perft`、および`random-play`は、`RuleSet`が未設定の間は`info string error: required option RuleSet is not set`で拒否される（詳細は[規則セットの指定](usi-extensions.md#規則セットの指定)）。

minaseは2つの探索方式を持ち、起動引数`--search alphabeta|mcts`で選ぶ。
省略時はNNUE（評価関数のニューラルネット）を使うαβ探索である。
`--search mcts`を指定すると、AlphaZero型探索のMCTS（モンテカルロ木探索）になる。
本書で「MCTSで起動したminase」と書くときは、`--search mcts`で起動した場合を指す。
エラーの文言や探索中の扱いを含む各コマンドの契約は、`crates/minase/src/protocol/usi.rs`のモジュールと各処理関数のdocコメントが定める。

| したいこと | 読む場所 |
|---|---|
| 現局面の合法手や対局状態を照会する（`moves`、`state`） | [独自のコマンド](#独自のコマンド) |
| 盤面の内部状態、評価値の内訳、置換表を表示する（`d`、`eval`、`tt`） | [d](#d)、[eval](#eval)、[tt](#tt) |
| 診断コマンドに共通する入出力と終了コードの契約を調べる | [共通の契約](#共通の契約) |
| 合法手生成の経路数や速度を測る（`perft`） | [perft](#perft) |
| αβ探索とPV-MCTSの固定局面ベンチマークを回す（`bench`） | [bench](#bench) |
| MCTSの推論結果と固定局面集を書き出す（`nn-eval`、`nn-fixture`） | [nn-eval](#nn-eval)、[nn-fixture](#nn-fixture) |
| ランダム対局で不変条件を検査する（`random-play`） | [random-play](#random-play) |

## 独自のコマンド

minaseは、USI原典にもlishogiの実装にもない5つの照会コマンドを持つ。
どれも対局の状態を変えず、探索中に送ると探索が終わってから処理する。
`moves`と`state`は開発用GUIが規則を再実装せずに対局を進めるための照会であり、`d`、`eval`、および`tt`は調査用の表示である。
Lishogi-Botとの接続ではこれらを使わない。

`d`、`eval`、および`tt`は対局中と終局後に応答し、対局の開始前にはエラーを返す。
これら3つを独自コマンドにした理由は[ADR](../adr/show-position-evaluation-and-tt-as-usi-commands.md)にあり、出力の詳しい読み方と不具合の調査での使い方は[デバッグの手引き](debugging.md)にある。

### moves

```text
moves
```

現局面の全合法手を1行`moves <着手1> <着手2> ...`で返す。
指し手は`position`と同じ表記で、2段階移動、居喰い、じっと、および成りも含む。
着手の順序に意味はない。
対局中でなければ`info string error: moves requires an active game`を返す。

### state

```text
state
```

適用中の規則、盤面、および対局の状態を、`state rules <規則> board <盤面> <手番> status <状態>`の1行で返す。
`<規則>`は規則オプションを正準順に並べて`+`で連結した小文字の文字列（[chu-shogi.md](../rules/chu-shogi.md)第33条第4項）であり、プリセットで指定した場合も規則オプションの列で返す。`<盤面> <手番>`はSFENの最初の2欄である。
`<状態>`は次のいずれかをとり、`black`は先手、`white`は後手を表す。

```text
ongoing
win black royal-capture|repetition|piece-exhaustion|bare-king|stalemate|mate
win white royal-capture|repetition|piece-exhaustion|bare-king|stalemate|mate
draw repetition|piece-exhaustion|bare-king
```

`piece-exhaustion`は[chu-shogi.md](../rules/chu-shogi.md)第22条の駒枯れ、`bare-king`はローカルルール`exhaustion:immediate-bare-king`の裸玉裁定を表し、採用する規則によっていずれか一方だけが現れる。
現行のUSIには対局へ投了や引き分け合意を伝えるコマンドがないため、`resignation`と`agreement`は文法に含めない。
内部状態がこれらの裁定になっていた場合は、`state`行を出さずに`info string error: ...`を返す。

SFENの2欄は先獅子、成りの保留、および千日手の履歴を含まない。
そのため、GUIは`board`から対局を復元せず、着手列を保持して`position`を送り直す。
USIにはエンジンから終局の裁定を知らせる標準の手段がないため、minaseを審判として使うGUIはこの照会で終局を確かめる。

対局中と終局後に応答し、対局の開始前には`info string error: state requires an active or finished game`を返す。
対局の開始前とは、起動直後、および`usinewgame`か`gameover`の後で`position`を受け付けるまでの間である。

### d

```text
d
```

盤面と局面の内部状態を、`info string`を付けない素の行で表示する。
盤面に続けて、5欄の拡張SFEN、手番、次の手数、対局の状態、獅子を取った升、成りを保留している駒の升、および2つのZobristキーを1行ずつ出し、最後の行は`rights-zobrist`で始まる。
表示する拡張SFENは、そのまま`position sfen`や他の道具に渡せる。
対局中と終局後に応答し、対局の開始前にはエラーを返す。

### eval

```text
eval
```

現局面の評価値と内訳を表示する。
各行に`info string`を付け、最後の行を`info string end`とする。
対局中と終局後に応答し、対局の開始前にはエラーを返す。

#### αβ探索での出力

αβ探索で起動したminaseでは、`isready`で読み込んだNNUEによる現局面の手番側の評価値と、その内訳を、本体の評価と同じ整数の足し算と割り算の順で表示する。
ネットが準備されていなければ`info string error: eval requires isready`を返す。
以下のαβ探索の出力例では、行頭の`info string`と末尾の`info string end`を省略する。

A型のLayerStackのネットでは、次の行を出す。
PSQT（駒と升ごとの点数の表）の升ごとの寄与は、その升にある駒について、手番側視点の値から相手側視点の値を引いた整数であり、12行12列の表で示す。

```text
evaluation <評価値cp>
structure LayerStack
feature-set A
<12行12列の升ごとのPSQTの寄与>
lion <先獅子の寄与>
psqt <(手番側のPSQTの和 − 相手側のPSQTの和) / 2>
dense <後段の整数の出力>
fv-scale <除数>
note evaluation = clamp((dense + psqt) / fv-scale, -28999, 28999) with division truncated toward zero; psqt = (sum of square contributions + lion) / 2 truncated toward zero
```

[A型の直接出力](evaluation-nnue.md#全体の構成)では、駒数で補間した線形の項と、第1層から直接求めた非線形の項を、どちらもセンチポーンで出す。
2項を足してから、和を−28,999〜28,999に切り詰めて評価値とする。

```text
evaluation <評価値cp>
structure Direct
feature-set A
linear <線形の項>
nonlinear <非線形の項>
note evaluation = clamp(linear + nonlinear, -28999, 28999)
```

HalfKP_vmのSimpleのネットでは、次の行を出す。
基準の王駒が一意に決まらない局面では、評価できない理由をエラーとして返す。

```text
evaluation <評価値cp>
structure Simple
feature-set HalfKPVm
dense <後段の整数の出力>
fv-scale <除数>
note evaluation = clamp(dense / fv-scale, -28999, 28999) with division truncated toward zero
```

#### MCTSでの出力

MCTSで起動したminaseでは、現局面を`isready`で準備した推論器で推論し、ネットの出力を次の形で表示する。

```text
info string value <手番側の勝率>
info string move <着手> logit <logit> prior <事前確率>
...
info string end
```

`move`の行は全合法手について1行ずつあり、事前確率の降順に並ぶ。
logitは方策（着手の確率分布）を正規化する前の値である。
事前確率は、探索が各手を読み始めるときに使う確率であり、logitを`PolicyTemperature`の温度で割ってから正規化して求める。
推論器が準備されていなければ`info string error: eval requires isready`を返し、`eval`からネットを読み込むことはしない。

### tt

```text
tt
```

現局面と全合法手の子局面について、αβ探索の置換表に残っている項目を表示する。
項目は、深さ、境界の種類、評価値、最善手、および静的評価である。
`eval`と同じく各行に`info string`を付け、最後の行を`info string end`とする。
対局中と終局後に応答し、対局の開始前にはエラーを返す。

次の条件ではエラーを返す。

- **MCTSで起動したminase**：`info string error: tt requires --search alphabeta`を返す。
- **受理された`go mate`で通常の置換表が解放された後**：次の通常の`go`、`isready`、または`setoption name USI_Hash`で確保し直されるまで、`info string error: tt requires an allocated transposition table`を返す（解放の規則は[メモリ管理と探索中の振る舞い](usi-extensions.md#メモリ管理と探索中の振る舞い)にある）。

## 診断のコマンド

minaseは、エンジンの実装を検証する診断を、USIの独自コマンドとして持つ。
以下では、エンジンの起動から終了までの1回のやり取りをセッションと呼ぶ。
対局中に送るものではなく、開発者が手で、またはスクリプトから実行する。
これらをサブコマンドではなくUSIのコマンドにした理由は、[ADR](../adr/run-engine-diagnostics-as-usi-commands-on-the-prepared-session.md)にある。

### 共通の契約

診断のコマンドは、次の契約に従う。

- 探索していないときに同期で実行する。探索中に送ると、ほかのコマンドと同じく探索が終わってから実行し、実行中に届いた`stop`と`quit`は診断が終わってから処理する。
- 出力の各行に`info string`を付け、正常に終わったときだけ最後に`info string end`を出す。
- 引数の誤り（未知の語、値の欠落、範囲外の値、同じ引数の重複）は、`info string error: <内容>`の1行で拒否して次のコマンドを待ち、終端の行は出さない。
- 不変条件の違反、推論の失敗、ファイル書き込み失敗のような実行時の失敗は、`info string error: <内容>`を出して終了コード1で終わる。
- 対局の局面、置換表、探索木、および設定を変えない。

スクリプトから実行するときは、`minase --protocol usi`を起動して標準入力へコマンドと`quit`を渡す。
引数の誤りではエンジンが終了せず終了コードだけでは検出できないため、終了コードが0であることと終端の行があることの両方で成功を判定する。

```console
printf 'setoption name RuleSet value JCSA\nsetoption name EvalFile value %s\nisready\nbench depth 5\nquit\n' <ネット> | target/release/minase --protocol usi
```

### perft

```text
perft <深さ> [divide]
```

現局面から、指定した深さまでの合法手の経路数を、深さごとに数える。
局面は`position`で設定したものを使い、規則は現局に適用中の規則を使う。
`divide`を付けると、根の合法手ごとの内訳も出す。

- **深さ0の扱い**：深さ0は受け付け、`divide`との併用だけを引数の誤りとして拒否する。
- **終局した局面の計数**：計数は千日手や終局の裁定を使わず、合法手生成器と局面の複製で行うため、終局した対局の局面でも数えられる。
- **エラー条件**：規則セットが未設定の場合と、対局の開始前で現局面がない場合はエラーで拒否する。

perftの件数は合法手生成の正しさの基準にはしない（[ADR](../adr/verify-movegen-without-perft-counts.md)）。
不具合の絞り込みと速度の計測に使う（[デバッグの手引き](debugging.md)）。

### bench

`bench`は、固定の15局面を、起動した探索の方式で探索する（[ADR](../adr/run-bench-with-the-launched-search-and-detect-pv-mcts-regressions-with-a-hash-evaluator.md)）。
αβ探索で起動したminaseではαβ探索の`bench`、`--search mcts`で起動したminaseではPV-MCTSの`bench`になり、受け付ける引数も異なる。
どちらも規則は規則セット`JCSA`に固定であり、局面と探索の状態はbench専用のものを使うため、セッションの対局、探索木、およびオプションには影響しない。
探索結果を変えない変更の確認や速度比較での使い方は、[デバッグの手引き](debugging.md)にある。

準備の要件と係数固定の扱いは次のとおりである。

- **αβ探索の`bench`**：`isready`で読み込んだネットを使うため、事前に`RuleSet`と`EvalFile`を設定して`isready`を送る。`RuleSet`の値は`bench`の結果に影響しないが、`isready`が要求する。ネットが準備されていなければ、`bench`は`info string error: bench requires isready`を返す。
- **PV-MCTSの`bench`**：ネットを使わないため、規則の設定も`isready`も要らない。
- **`--features tuning`でのビルド**：`bench`も探索を実行するため、`go`と同じく引数を受け付けて実行した時点から`Tune_<名前>`の変更を拒否する。

#### αβ探索のbench

```text
bench [depth <N>] [threads <N>] [repetitions <N>]
```

αβ探索で局面ごとの深さ、ノード数、最善手、評価値と、全体の毎秒ノード数を出す。
省略時の値は、`depth`が3、`threads`が1、`repetitions`が1である。

- `repetitions`が2以上なら、計測に入れないウォームアップを1回行い、反復ごとの行と中央値の行を出す。
- 置換表とhistory表はbench専用のものを使うため、`USI_Hash`と`Threads`には影響しない。
- PV-MCTSの`bench`の引数`nodes`と`batch`は、未知の語として拒否する。

#### PV-MCTSのbench

```text
bench [nodes <N>] [batch <N>]
```

各局面で新しい探索木を作り、対局と同じPV-MCTSの探索を、時間の制限なしで`nodes`回のシミュレーションまで行う。

- **`nodes`**：1局面のシミュレーションの上限回数。省略時は800、範囲は1〜4,294,967,295である。
- **`batch`**：1回の推論に送る葉の数の上限。省略時は256、範囲は1〜1,024である。
- **拒否する引数**：αβ探索の`bench`だけが受け付ける`depth`、`threads`、および`repetitions`は、`info string error: <語> requires --search alphabeta`の1行で拒否する。

評価にはネットを使わず、局面と着手の文字列のハッシュから方策と価値を決める試験用の評価器を使うため、ネットもGPUもない機械で動く。
局面の文字列は拡張SFENから手数の欄を除いた4欄、着手の文字列はUSIの着手の表記である。
探索木の容量とバッチの既定値は`USI_Hash`と`NnBatchSize`の既定値と同じである。
引き分けの勝率は0.5、手を選ぶ式PUCTの係数と方策の温度は既定の値であり、セッションの`PolicyTemperature`は使わない。

```text
info string bench mcts nodes <N> batch <N> capacity-bytes <容量> policy-temperature <温度> c-init <値> c-base <値> c-fpu <値> c-init-root <値> c-base-root <値> c-fpu-root <値>
info string position <局面名> best <着手> stop <nodes|depth> pv <着手の列>
info string movestats root ...
info string movestats move ...
...
info string summary simulations <合計> elapsed-ms <合計> sps <毎秒のシミュレーション数>
info string end
```

最初の行は探索の条件を記録する。
各局面では、最善手、停止理由、および主変化（最善手から続く読み筋、`pv`）の行に続けて、`VerboseMoveStats`と同じ書式の根の要約と表を出す。
根の要約と表の書式は、[USIの独自拡張の「根の候補手ごとの統計」](usi-extensions.md#根の候補手ごとの統計)にある。

停止理由は、上限回数に達したときと探索木の容量が尽きたときは`nodes`、根の勝敗が確定して上限より前に止まったときは`depth`である。
最後の行の前に、全局面のシミュレーション数と経過時間の合計、および毎秒のシミュレーション数を出す。
勝率を評価値（cp）へ換算する係数はセッションの設定に依存するため、評価値は出さない。

### nn-eval

```text
nn-eval out <パス>
```

固定の288局面をセッションの推論器で推論し、各局面の価値（手番側の勝率）と合法手ごとのlogitをJSONのファイルへ書き出す。
288局面は、初期局面、固定のシードのランダム対局から採った283局面、および手で組んだ4局面である。
出力は、ネットを学習した側（PyTorch）の出力と突き合わせて、推論の経路を検証するために使う。
照合の手順は、[ネットの出力の照合の手引き](alphazero-network-check.md)にある。
出力のJSONの形式は、`crates/minase/src/diagnostics/nn_eval.rs`のdocコメントにある。

実行条件と設定の扱いは次のとおりである。

- **実行の前提**：MCTSで起動したminaseでだけ使え、`isready`で推論器を準備した後に受け付ける。
- **エラー文言**：αβ探索で起動したminaseでは`info string error: nn-eval requires --search mcts`を、推論器が準備されていなければ`info string error: nn-eval requires isready`を返す。
- **使うオプション**：ネット、実行プロバイダ、バッチの大きさ、およびキャッシュの場所は、オプション`NnModel`、`NnBackend`、`NnBatchSize`、および`NnCacheDir`の値を使い、推論は`NnBatchSize`の局面数ごとにまとめて行う。
- **出力パス**：`out`の後の語を1つの空白でつないだものになる。相対パスはエンジンの作業ディレクトリから解決し、既存のファイルは上書きする。

### nn-fixture

```text
nn-fixture out <パス>
```

`nn-eval`が使う288局面について、局面、入力の符号化、および合法手のラベルをJSON Linesのファイルへ書き出す。
出力は、リポジトリにコミットしている`crates/minase/tests/fixtures/nn-positions.jsonl`の再生成に使う。
規則の設定も`isready`も要らず、どちらの探索方式で起動したminaseでも実行できる。
出力の形式は、`crates/minase/src/diagnostics/nn_fixture.rs`のdocコメントにある。

### random-play

```text
random-play [games <N>] [seed <S>] [game <K>] [max-ply <N>] [verify-all] [verbose]
```

ランダムな合法手で対局を進め、毎手、局面の不変条件と合法手の適用を検査する。
使い方は[デバッグの手引き](debugging.md)にある。

| 引数 | 意味 |
|---|---|
| `games <N>` | 対局数（省略時は1）。`game`とは同時に指定できない。 |
| `seed <S>` | 全局の乱数列を作る基本シード。省略時は時刻から作り、どちらの場合も出力に表示する。 |
| `game <K>` | 単独で再現する1起算の局番号。`games`とは同時に指定できない。 |
| `max-ply <N>` | 1局を打ち切る手数の上限（省略時は4,096）。 |
| `verify-all` | 毎手の全合法手を対局の複製へ適用して検査する。 |
| `verbose` | 各局の全手順を表示する。 |

規則は最後に受け付けた`RuleSet`を使い（未設定の場合は`info string error: required option RuleSet is not set`で拒否される。詳細は[規則セットの指定](usi-extensions.md#規則セットの指定)）、セッションの対局の局面は使わない。
違反を見つけたときは、`info string error: random-play invariant failure: <内容>`に続けて、規則、基本シード、局番号、手数、問題の着手、直前の局面のSFEN、および全手順を`info string`の行で出し、終了コード1で終わる。
