# USIの独自拡張

本書は、minaseを`--protocol usi`で起動したときに使えるUSI（Universal Shogi Interface）の仕様について、USI原典と異なる点とオプションをまとめる。
独自の照会コマンドと診断コマンドの詳細は、[USIの独自コマンドと診断コマンド](usi-commands.md)にある。

minaseは2つの探索方式を持ち、起動引数`--search alphabeta|mcts`で選ぶ。
省略時はNNUE（評価関数のニューラルネット）を使うαβ探索である。
`--search mcts`を指定すると、AlphaZero型探索のMCTS（モンテカルロ木探索）になる。
本書で「MCTSで起動したminase」と書くときは、`--search mcts`で起動した場合を指す。

USI原典のコマンド体系と基本的な使い方は、[USI原典仕様とlishogi系拡張の調査](../research/usi-lishogi.md)とそこに挙げた原典にあるため、本書では説明しない。
エラーの文言、値の境界、および探索中の扱いを含む各コマンドの契約は、`crates/minase/src/protocol/usi.rs`のモジュールと各処理関数のdocコメントが定める。
本書はその要点と詳しい記述の場所を示す。
起動引数は、リポジトリの[README](../../README.md)の「Running the engine」にある。

| したいこと | 読む場所 |
|---|---|
| 升名、2段階移動の指し手、局面（拡張SFEN）の表記を調べる | [中将棋の表記](#中将棋の表記) |
| 対応コマンドの全体像を見る | [コマンドの一覧](#コマンドの一覧) |
| エラーの扱い、標準コマンド（`isready`、`position`、`go`、`bestmove`など）の振る舞いを調べる | [標準コマンドとの違い](#標準コマンドとの違い) |
| 詰み探索（`go mate`）の引数、目標、統計行、余詰検査を調べる | [go mate](#go-mate) |
| `RuleSet`、`EvalFile`、`MultiPV`などのオプションを調べる | [オプション](#オプション) |
| 独自の照会コマンド（`moves`、`state`、`d`、`eval`、`tt`）を調べる | [USIの独自コマンドと診断コマンド](usi-commands.md#独自のコマンド) |
| 診断コマンド（`perft`、`bench`、`nn-eval`、`nn-fixture`、`random-play`）を調べる | [USIの独自コマンドと診断コマンド](usi-commands.md#診断のコマンド) |

## 中将棋の表記

升名、指し手、およびSFEN（局面の文字列表記）は、lishogiの中将棋の表記に従う。
文法と典拠は[調査メモの「lishogi系の中将棋表記」](../research/usi-lishogi.md#lishogi系の中将棋表記)にあり、ここでは標準の将棋のUSIとの違いだけを述べる。

### 升名と指し手

升名は、筋の数字`1`〜`12`と段の英字`a`〜`l`をつなげて書く（例: `6f`、`12a`）。
指し手は升名を2個または3個つなげて書き、駒打ちの形式はない。
指し手の解析規則は、`crates/minase-core/src/notation/usi.rs`の`parse`と`text_generated`のdocコメントにある。

- **2段階移動**：獅子、角鷹、および飛鷲の2段階移動は、移動元、経由升、到達升の順に升名を3個並べる。
- **居喰いとじっと**：どちらも到達升を移動元と同じ升にした3個の形式で書く。移動元と到達升が同じ2個の形式は受け付けない。
- **空の経由升の扱い**：受信時は、経由升に相手の駒がない3個の形式を経由升のない着手と同じに扱う。そのため、じっとの経由升にはどの空升を書いてもよく、2升先への跳びを空の経由升つきで書いても受け付ける。
- **成りと不成**：成りは末尾に`+`を付けて表す。受信時は末尾の`=`と`?`も不成として受け付けるが、minaseが送る不成には接尾辞を付けない。

### 局面（拡張SFEN）

`position startpos`は中将棋の初期局面を表す。
`position sfen`は、`盤面 手番 獅子を取った升 次の手数`の4欄、または末尾に成りを保留している駒の升を加えた5欄の拡張SFENを受け付ける。
各欄の記法、並び順、具体例、および制約の詳細は[拡張SFENの記法](extended-sfen.md)に、解析の契約の正本は`crates/minase-core/src/notation/sfen.rs`の`parse_extended_sfen`のdocコメントにある。

- **第3欄（獅子を取った升）**：標準の将棋の持ち駒欄に代えて、直前の着手で獅子以外の駒が獅子を取った升を書き、該当する捕獲がない場合は`-`を書く。先獅子（[chu-shogi.md](../rules/chu-shogi.md)第15条）の判定に使う。
- **第5欄（成りの保留、minase独自）**：規則`promotion:one-move-recovery`、`promotion:zone-with-entry-delay`、または`deferred-pawn-last-rank-only`の下で成りを保留している駒の升をコンマ区切りで書き、該当する駒がない場合は`-`を書く。4欄の入力では第5欄を`-`とみなす。

拡張SFENは千日手の判定に使う局面の履歴を含まない。
したがって、着手列のない`position sfen`で途中局面から始めた対局では、その局面から履歴を数え始める。

## コマンドの一覧

次の表は、minaseが受け付けるGUIからのコマンドと、minaseでの扱いの要点である。
表で標準どおりとしたコマンドは、USI原典の定めに従って動く。

| コマンド | minaseでの扱い |
|---|---|
| `usi` | 標準どおり。宣言するオプションは「[オプション](#オプション)」の節にある。 |
| `isready` | 規則セットが未設定なら、エラーを1行出してエンジンを終了する（「[規則セットの指定](#規則セットの指定)」の節）。αβ探索では評価関数NNUEのニューラルネット（以下、ネット）を、MCTSではONNXのネットをここで読み込む。失敗した場合も同じくエラーを1行出して終了する（「[isready](#isready)」の節）。 |
| `setoption` | minase独自のオプションを持つ。 |
| `usinewgame` | 省略してよい。 |
| `position` | 中将棋の表記を使い、終局した対局では受け付けない。 |
| `go` | 未知の引数と矛盾する引数を拒否する。詰み探索の`go mate`は王手限定のdf-pn（深さ優先の証明数探索）を実行し、統計の行と`checkmate`を返す。詳細は「[go mate](#go-mate)」の節にある。 |
| `stop` | 標準どおり。探索していないときは応答せずに無視する。 |
| `ponderhit` | 標準どおり。先読み中でなければエラーを返す。 |
| `gameover` | 探索中なら探索の結果を捨て、`bestmove`も`checkmate`も返さない。 |
| `quit` | 探索中なら探索の結果を捨てて終了する。 |
| `debug`、`register` | 応答せずに無視する。 |
| `moves`、`state`、`d`、`eval`、`tt` | minase独自の照会コマンドであり、[USIの独自コマンドと診断コマンド](usi-commands.md#独自のコマンド)にある。 |
| `perft`、`bench`、`nn-eval`、`nn-fixture`、`random-play` | minase独自の診断コマンドであり、[USIの独自コマンドと診断コマンド](usi-commands.md#診断のコマンド)にある。 |
| 上記以外 | `info string error: unknown command <第1語>`を返す。 |

## 標準コマンドとの違い

### エラーの通知

USI原典は解釈できないコマンドを無視するよう定めるが、minaseは受け付けなかったコマンドを`info string error: <内容>`の1行で知らせる。
受け付けなかったコマンドは、対局の局面と設定を変えない。
`go`を拒否した場合も`bestmove`は返らないため、GUIや対局用のプログラムは`info string error:`の行を見て応答待ちを打ち切る必要がある。

探索中に届いた`go`は、`info string error: go is already running`を返して拒否する。
探索中に届いた`go`、`stop`、`ponderhit`、`gameover`、および`quit`以外のコマンドは、`isready`と`setoption`も含めて、探索が終わってから受信順に処理する。
したがって、探索中に送った`setoption`は次の探索から反映される。

### 規則セットの指定

minaseは規則セットの既定値を持たない（[ADR](../adr/require-the-rule-set-through-the-protocol-and-keep-no-default.md)）。
そのため、GUIや対局用のプログラムは、`isready`より前に`setoption name RuleSet value <規則>`か、`setoption name RulesFile value <パス>`を送る必要がある。
規則セットは対局に採用する規則オプションの組であり、`RuleSet`の値の書き方は次の「[規則セットの書き方](#規則セットの書き方)」に、`RulesFile`で渡すファイルの形式は「[規則ファイル](#規則ファイル)」にある。

規則セットの未設定、再指定、および不正な値は、次のとおり扱う。

- **未設定での`isready`**：`info string error: required option RuleSet is not set`を出し、`readyok`を返さずに終了コード1で終わる。
- **未設定での他コマンド**：`isready`を送らないクライアントに備えて、`usinewgame`、`position`、`go`、`gameover`、および独自コマンドの`moves`、`state`、`d`、`eval`、`tt`、`perft`、`random-play`も、同じ文言のエラーで拒否する。この場合はエンジンを終了せず、次のコマンドを待つ。
- **他オプションとの順序**：`USI_Hash`や`Threads`などの他のオプションは規則セットより先に送ってよく、届いた時点で検査して適用する。
- **反映のタイミング**：最初に受け付けた`RuleSet`は直ちに現在の対局の規則になり、以降の対局にも引き継がれる。2回目以降の`RuleSet`は次の対局の規則だけを変え、進行中の対局には影響しない。
- **空値の拒否**：値のない`RuleSet`と、空の文字列を表す`<empty>`の指定は、`info string error: RuleSet requires a value`で拒否する。
- **余分な語の拒否**：`name RuleSet`と`value`の間に語がある指定と、`value`の後に2語以上が続く指定は、`info string error: RuleSet requires exactly one value immediately after 'value'`で拒否し、それまでの規則セットを保つ。規則セットの値は空白を含まない1語である。
- **`RuleSet`と`RulesFile`の併用**：どちらも1回の指定で規則セットの全体を設定するので、先の指定に重ねるのではなく、後から受け付けた指定が次の対局の規則になる。後の指定が拒否された場合は、先の指定を保つ。未設定のエラーの文言は、どちらも受け付けていない場合に出る。

#### 規則セットの書き方

`RuleSet`の値は、次の3通りのどれかで書く。
値はASCIIの大文字と小文字を区別せず、空白を含まない。
規則オプションの一覧と各規則の内容は、[chu-shogi.md](../rules/chu-shogi.md)第29条から第33条にある。

| 書き方 | 例 | 意味 |
|---|---|---|
| プリセット | `lishogi` | 名前のついた規則セットをそのまま使う。プリセットは`JCSA`、`lishogi`、`hachu`の3つである。 |
| 差分指定 | `lishogi+exhaustion:none` | 先頭にプリセットを置き、変える点だけを`+`で続ける。 |
| 完全指定 | `lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard` | プリセットを使わず、4つの群（`lion-counter`、`promotion`、`repetition`、`exhaustion`）から1つずつを選び、必要な修飾規則を加える。 |

差分指定で先頭のプリセットに続ける要素は、次の3種類である。
要素の順序は問わない。

- `exhaustion:none`のような`キー:値`の形の規則オプションは、プリセットにある同じ群（`キー`）の選択を置き換える。
- `royal-capture-only`のようなコロンのない名前は、その修飾規則をプリセットに加える。
- `no-kirin-promotion-recapture`のように`no-`を付けた名前は、その修飾規則をプリセットから外す。

差分指定は変える点だけを指定する書き方なので、プリセットを変えない要素は拒否する。
たとえば`lishogi+royal-capture-only`は、`lishogi`がすでにこの修飾規則を含むので、`rule preset lishogi already includes royal-capture-only`で拒否される。
`JCSA+no-royal-capture-only`は、`JCSA`がこの修飾規則を含まないので、`rule preset JCSA does not include royal-capture-only`で拒否される。
このほか、プリセットを2番目以降に置いた値、同じ規則オプションを2回書いた値、同じ群から2つを選んだ値、および先頭にプリセットを置かずに`no-`を使った値も拒否する。

入力でどの書き方を使った場合でも、`state`などでminaseが出力する規則セットは、規則オプションを決まった順に並べた完全指定の文字列になる。

#### 規則ファイル

規則ファイルは、1つの規則セットを書いたUTF-8のテキストファイルであり、`setoption name RulesFile value <パス>`で渡す。
1行に1つの要素を書き、1行に`+`でつないだ複数の要素を書くことはできない。
要素は、`RuleSet`の値を`+`で区切ったときの各部分と同じであり、ファイルの中でも差分指定が使える。
`#`から行末まではコメントとして読み飛ばし、行の両端の空白とタブ、および空行は無視する。

```text
# lishogiから修飾規則を1つ外し、駒枯れの裁定をやめる
lishogi
no-kirin-promotion-recapture   # 麒麟が成った獅子への取り返しを認めない
exhaustion:none
```

minaseは`setoption`の行を処理するときにファイルを読み込むので、その後にファイルを書き換えても、設定済みの規則は変わらない。
書き換えた内容を使うには、`setoption name RulesFile value <パス>`を送り直す。
ファイルの大きさの上限は65,536バイトである。
先頭にバイト順マーク（BOM）があるファイルは、最初の要素が未知の規則オプションとして拒否されるので、BOMなしで保存する。

パスは、`value`より後の語を半角空白1個でつないだ文字列として読む。
このため、連続する空白やタブを含むパスは指定できない。
相対パスは、`EvalFile`と同じくエンジンの作業ディレクトリから解決する。
エンジンの作業ディレクトリは起動するGUIによって違うので、絶対パスで指定するのが確実である。

`RulesFile`の指定が拒否されたときは、次の文言の`info string error:`の行が出て、それまでの規則セットが保たれる。

| 状況 | エラーの文言 |
|---|---|
| 値がない、または`<empty>` | `RulesFile requires a value` |
| `name RulesFile value`の並びになっていない | `expected 'name RulesFile value <path>'` |
| ファイルを開けない、読めない、またはUTF-8でない | `could not read rules file "<パス>": <原因>` |
| 65,536バイトを超える | `rules file "<パス>" exceeds 65536 bytes` |
| コメントと空行しかない | `rules file "<パス>" has no rule options` |
| 規則セットとして正しくない | `invalid rules file "<パス>": <原因>` |

`RulesFile`は、ファイルシステムを使う通常のビルドのUSIとCECP（Chess Engine Communication Protocol）で使える。
CECPでは`option RulesFile=<パス>`で渡し、最初の`=`より後の文字列を、空白を含めてそのままパスとして読む。
CECPで拒否されたときの応答は、原因によらず`Error (invalid option value): <受信した行>`だけなので、原因を調べるには、同じパスをUSIで渡して上の表のエラーを見る。

### isready

`isready`では、探索方式に応じたニューラルネット（以下、ネット）を読み込んで推論や評価の準備を行う。
読み込みや検査に失敗したときは、`readyok`を返さずにエラーを1行出して終了コード1で終わる。

#### αβ探索での読み込み

αβ探索で起動したminaseは、オプション`EvalFile`のファイルから評価関数NNUEのネットを読み込み、形式を検証する。
将棋向けのNNUE学習器tataraに合わせた形式の場合、minaseはファイルの構造記述を読み、入力がA型ならLayerStack、HalfKP_vmならSimpleを使う（[読み込み時に構造を選ぶADR](../adr/select-the-nnue-head-on-load-and-allow-direct-screlu-for-inference.md)）。
先頭4バイトが`DSA1`ならA型の直接出力を使う。
詳しくは[ネットの構造](evaluation-nnue.md#全体の構成)と[ファイル形式の一覧](file-formats.md)を参照する。
minaseはネットを実行ファイルに埋め込まず、既定のネットも持たない（[ADR](../adr/search-with-an-evalfile-nnue-and-allow-the-embedded-pst-and-fm-only-in-the-browser-session.md)）。

読み込みや検証に失敗したときに、前に読み込んだネットや別のネットへは切り替えない。
また、`isready`で準備するまで、通常の`go`、`go mate`、`bench`、および`eval`はエラーを返して実行しない。

| 失敗の条件 | 出力するエラー行 |
|---|---|
| `EvalFile`が未設定 | `info string error: required option EvalFile is not set` |
| ファイルを読めない | `info string error: failed to read NNUE network file '<パス>': <原因>` |
| 形式の検証に通らない | `info string error: invalid NNUE network file '<パス>': <原因>` |

#### MCTSでの読み込み

MCTSで起動したminaseは、オプション`NnModel`のファイルからネットを読み込み、推論器（ネットを読み込んで局面を評価する部品）を作る。
検査は、`NnModel`の設定、`NnCpPerLogit`の値、ネットの読み込みと推論器の作成の順に行う。
ファイルを読めない場合と推論器を作れない場合も、エラーを1行出して終了し、別のネットや実行プロバイダへは切り替えない。

| 失敗の条件 | 出力するエラー行 |
|---|---|
| `NnModel`が未設定 | `info string error: required option NnModel is not set` |
| 勝率尺度（1ロジットあたりのcp）のオプション`NnCpPerLogit`が未設定 | `info string error: required option NnCpPerLogit is not set` |
| `NnCpPerLogit`が正の有限の実数として読めない | `info string error: NnCpPerLogit must be a positive finite number: '<値>'` |

#### ネット識別子の出力

どちらの探索でも、`isready`でネットの読み込みに成功すると、minaseは`readyok`の直前に`info string network_sha256 <64桁の16進数>`を1行出す。
この値は、読み込んだファイル全体のバイト列のSHA-256であり、対局ハーネスと係数調整がネットの同一性の照合に使う（[識別子のADR](../adr/identify-nnue-networks-by-the-sha256-of-the-whole-file.md)）。
対局ハーネスでの利用方法は、[SPRTの拡張測定条件と運用リファレンス](sprt-reference.md#エンジンの指定方法)にある。
NNUEのネットのファイルはチェックサムを持たないため、取り違えと破損はこの値で見つける。

### position

`usinewgame`は省略してよい。
Lishogi-Botは`usinewgame`を送らないため、minaseは対局の開始を待つ状態で最初に受け付けた`position`で、`RuleSet`で指定した規則をその対局に確定させる（[ADR](../adr/commit-pending-rules-on-first-position.md)）。

最後の着手で対局が終わる`position`は受け付けるが、その対局は終局した状態になる。
終局した対局では、`gameover`か`usinewgame`を受けるまで、次の`position`と`go`をエラーで拒否する。
終局とは別に、`position`を拒否した後は、次の`position`を受け付けるまで`go`も拒否する。
拒否の文言と、前回の着手列との差分だけを適用する仕組みは、`UsiProtocol::handle_position`のdocコメントにある。

### go

`go`の引数は、`depth`、`nodes`、`movetime`、`btime`、`wtime`、`binc`、`winc`、`byoyomi`、`ponder`、および`infinite`を受け付ける。
引数の検査規則は`parse_go_config`のdocコメントにあり、次の指定は拒否する。

- 未知の引数、同じ引数の重複、および`infinite`と他の制限との併用は拒否する。
- 制限のない`go`と、制限のない`go ponder`は拒否する。
- `byoyomi`が0で`movetime`も指定しないときに、手番でない側の`btime`または`wtime`を省略した指定は拒否する（相手の残り時間を目安時間の補正に使うため）。

`go mate`は別枠の引数構文をとり、「[go mate](#go-mate)」の節に従う。

`--search mcts`で起動したMCTSでは、`nodes`の値はシミュレーションの回数を表し、αβ探索の着手の適用回数とは意味が異なる。
MCTSは正常に始まった`go`のたびに、この違いを`info string nodes count MCTS simulations, not alpha-beta move applications`の1行で知らせる。

### go mate

このコマンドは、受け方の王駒が1枚または2枚の局面を対象に、王手限定の詰み探索を行う。
攻め方の候補手は、1手で受け方の残る王駒をすべて取り切る捕獲と、王手（着手後に受け方の残る王駒を次の1手ですべて取り切れる状態にする手）に限る。

探索は2段階で進める。
まず、一部の対局規則を省略または近似して探索するdf-pnの探索部（以下、探索核）で、詰みの証明木または不詰の反証木を得る。
次に、検証器がその木に沿って審判層で手順を再生して規則どおりに成立することを確かめ、置換表に記録のない枝では必要に応じて探索核による再探索を行う。
ここでの審判層は、対局規則の裁定を担う`Game`を使い、同一局面の反復だけを次の節の規則で裁定する。

#### 同一局面の再出現

詰み探索は、同一局面の反復を、通常の対局で使う`RuleSet`の反復規則ではなく、[chu-shogi.md](../rules/chu-shogi.md)第34条の規則で裁定する。
`go mate`を受けた時点の局面を**問題図**、問題図の手番側を**攻め方**、その相手を**受け方**と呼ぶ。
問題図から進めた手順の中で、着手後の局面が、問題図を含むそれまでの局面（以下、**既出局面**）のどれかと同じになったら、どちらの側の着手であっても、その手順は攻め方の失敗、つまり詰まなかったものとして終わる。
2つの局面が同じであるとは、盤上の全駒、手番、獅子を取った升、および成りを保留している駒の升がすべて一致することをいう（`chu-shogi.md`第24条第1項）。

このため、次の2つは詰み探索の結果に影響しない。

- **`RuleSet`の反復規則**：`repetition:fourfold-draw`、`repetition:forbid-any`、および`repetition:forbid-fourth`のどれを指定しても、詰み探索は同じ結果を返す。反復規則以外の規則（獅子、成り、駒枯れ、および王駒が実際に取られるまで対局を続ける`royal-capture-only`）は、指定どおりに使う。
- **問題図より前の履歴**：`position ... moves`で与えた着手列は問題図を決めるためだけに使い、問題図より前に現れた局面は反復に数えない。

ただし、`position ... moves`の着手列そのものは、反復規則も含めて、指定した`RuleSet`に従って再生される。
着手列の途中に`repetition:forbid-any`や`repetition:forbid-fourth`が禁じる着手があれば`position`が拒否され、`repetition:fourfold-draw`のもとで同一局面の4回目の出現によって対局が終わっていれば`go mate`が拒否される。
反復規則や問題図より前の履歴が異なっていても同じ結果になるのは、どの指定でも`position`が受け付けられ、対局が続いている状態で同じ問題図に達した場合である。

minaseが返す手順には、問題図を含めて同じ局面が2回現れない。
この手順をほかのプログラムの審判で確かめるときは、問題図の拡張SFEN（獅子を取った升と成りの保留の欄を含む5欄。独自コマンド`d`で得られる）から、履歴のない状態で再生する。
問題図より前の着手列を付けたまま対局の反復規則で再生すると、`repetition:forbid-any`や`repetition:forbid-fourth`が手順の中の着手を禁じたり、`repetition:fourfold-draw`が問題図より前の出現回数を数えたりして、結果が食い違うことがある。

#### 引数と前提条件

`go mate <ms>`と`go mate infinite`を受け付け、どちらにも総訪問数の上限として`nodes <N>`を付けられる。
`<ms>`と`<N>`は正の整数であり、`<ms>`はミリ秒を表す。
`<N>`は、初回の探索、検証中の再探索、および検証器での確認を含む探索全体で消費する訪問数の上限を表す。
`go`に続く`mate <ms>`または`mate infinite`の組と`nodes <N>`の組は、前後の語順を問わない（例: `go nodes <N> mate <ms>`）。

次のいずれかに該当する指定は`info string error:`で拒否し、`checkmate`も`bestmove`も返さない。

- `<ms>`や`infinite`を欠く`go mate`は拒否する。
- `mate <ms>`や`nodes <N>`の組の途中に別の語を挟んだ指定は拒否する。
- 0以下の値、桁あふれ、または同じ引数の重複は拒否する。
- `nodes`以外の引数（`depth`、`movetime`、`btime`、`ponder`など）との混在は拒否する。

実行には通常の`go`と同じく、`RuleSet`の設定、有効な局面（対局が終局しておらず、直前の`position`も拒否されていない状態）、および`isready`による準備の完了を必須とする。
ブラウザ向けなど標準入出力を介さず単一スレッドでUSIを処理する経路（`LocalUsiSession`）でも同様である。
`--features tuning`のビルドでは、通常の`go`と同じく`go mate`の受信時点で調整係数のオプション（`Tune_<名前>`）の値を固定し、以後の変更を拒否する。

#### メモリ管理と探索中の振る舞い

要求ごとに、詰み探索の置換表、記録表、および下界表の3つを新しく確保し、応答後にすべて解放する。
各表の役割と容量は次のとおりであり、3つの表の合計は最大で`USI_Hash`の16分の21倍になる。
オプション`MateGoal`が`examine`のときは、これに最善手順のグラフ（「[検討（examine）](#検討examine)」の節）が加わり、合計は最大で`USI_Hash`の16分の23倍になる。

- **置換表**：詰み探索で使う置換表。容量は`USI_Hash`の大きさである。
- **記録表**：検証済みの局面の結果を記録する表。容量は置換表の確保バイト数の16分の3を上限とする。
- **下界表**：手数の上限つきの不詰の検証で確かめた局面を記録する表。容量は置換表の確保バイト数の8分の1とする。実際に書き込むのはオプション`MateGoal`が`shortest`または`examine`のときだけであり、既定の`any`では実メモリを使わない。
- **最善手順のグラフ**：`examine`が作る、双方が最善を尽くす手順をすべて合わせたグラフ。保持量は置換表の確保バイト数の8分の1を上限とし、使った分だけ確保する。

`USI_Hash`分の置換表を二重に確保しないように、要求を受理した時点でαβ探索の通常の置換表を解放する。
通常の探索で溜めた置換表の内容はここで失われ、次の通常の`go`、`isready`、または`setoption name USI_Hash`を処理するときに、直近に受理した`USI_Hash`の大きさで確保し直す。
読み込み済みのネットと探索の履歴表（history表）は残るため、続けて送る`go mate`や通常の`go`に再度の`isready`は要らない。
拒否した`go mate`では通常の置換表を解放せず、MCTSで起動したminaseの探索木はどの場合も解放しない。

探索する最大手数は根から8,192手に固定する。
探索中の停止や他コマンドの扱いは次のとおりである。

- **`go mate infinite`の終了**：通常の`go infinite`と異なり、検証を通過するか、棄却や上限到達などの終了理由が確定した時点で、`stop`を待たずに`checkmate`を返す。
- **探索中の`stop`**：探索を打ち切り、統計の行（`info string mate-stats ...`）と`checkmate`を1回だけ返す。
- **探索中の他コマンド**：2つ目の`go`と`ponderhit`は`info string error:`で拒否する。`go`、`stop`、`ponderhit`、`gameover`、および`quit`以外のコマンドは、探索終了後に受信順に処理する。
- **`gameover`、`quit`、および入力ストリーム終了**：探索中に`gameover`か`quit`を受けた場合、または時間制限も訪問数の上限もない`go mate infinite`の実行中に入力ストリームが閉じられて探索を取り消した場合は、`checkmate`も統計の行も出さない。
- **上限つき要求と入力ストリーム終了**：`go mate <ms>`や`go mate infinite nodes <N>`のように時間または訪問数の上限がある要求は、探索中に入力ストリームが閉じられても探索を終えるまで続けて`checkmate`を返す。

#### 探索目標（MateGoal）

探索する目標は、`go mate`を受信した時点のオプション`MateGoal`（`any`、`shortest`、または`examine`、既定は`any`）で選ぶ。
検証を通過した詰みの木で受け方が最も長く粘る枝の手順を、以下では**上界の手順**と呼ぶ。
終局直前の受け方の手番で同じ手数の応手が複数あるときは、どの目標でも、直後の1手で残る王駒をすべて取られない王手回避手を優先する。

- **`any`（既定）**：詰みまたは不詰を1つ検証した時点で探索を終え、詰みのときは上界の手順を返す。早詰の有無は調べないため、返す手順は最短の詰み手順であるとは限らない。

`shortest`では、最初に検証を通過した詰みの木の高さ（根から審判層が攻め方の勝ちを裁定した着手までの双方の着手数）を手数の上界とし、その木における上界の手順を保持する。
続いて、より短い詰みが見つかれば上界とその手順を更新し、上界より1手短い手数では詰まないことを上限つきの探索と検証で示して最短の手数を確定する（上界が1のときは追加探索なしで確定する）。
その後、攻め方が最短で詰め、受け方が最長で逃げる手順（本手順）を復元する。
復元では、攻め方の手番では残り手数以内の詰みを検証して手を選び、受け方の手番では直前の不詰検証で記録した応手を使う。
ただし、その記録が途切れた場合と残り2手の手番では改めて検証した不詰の応手を使い、残り1手の手番では最初の合法手を使う。

`examine`では、`shortest`と同じ処理で最短の手数`N`を確定して本手順を復元した後に、検討を行う。
検討は、本手順と同じ手数で詰む別の手順がどこにどれだけあるかを調べる処理であり、内容は次の節にある。

#### 王手の条件（MateCheck）

攻め方の候補手は、どの目標でも、王手を掛ける着手と、受け方の残る王駒をすべて取る着手に限る（[chu-shogi.md](../rules/chu-shogi.md)第35条）。
王手を掛ける着手の範囲は、`go mate`を受信した時点のオプション`MateCheck`で選ぶ。

- **`all_royals`（既定）**：着手後に、次の1手で受け方の残る王駒をすべて取れる状態にする着手を王手とする。対局の王手（同第8条）と同じである。受け方が王駒を2枚（王将または玉将と太子）持つ間は、獅子などが1手で両方を取れる状態にする着手だけが王手になる。
- **`any_royal`**：受け方が王駒を2枚持つ間、着手後に、次の1手で受け方の王駒のどれか1枚を取れる状態にする着手も王手とする（同第35条第2項）。受け方の王駒が1枚の局面では、`all_royals`と同じ着手が王手になる。

`any_royal`が変えるのは、攻め方の候補手の集合だけである。
受け方の合法手、詰みを含む終局の裁定、逃れになる応手の判定、および同一局面の再出現の裁定は変わらない。
したがって、受け方は、王駒を2枚とも同時に取られる状態にならない限り、王駒への当たり（次の1手で取られる状態）を放置してよい。
王駒2枚のうち片方だけを取る着手は、受け方の残る王駒をすべて取る着手ではないので、取った後に残る1枚の王駒へ当たりがあるときに限って候補手になる。
受け方が王駒を2枚持ち、その一方に既に当たりが掛かっている局面では、当たりを掛けている駒を動かさず、その利きも遮らない攻め方の合法手がすべて王手になるので、候補手の数は全合法手の規模まで増え、探索量が大きくなる。

#### 検討（examine）

以下で、本手順を問題図から`p`手進めた局面を`P_p`と書く。
**最善の手**は、攻め方については残り手数以内に詰む手、受け方については詰みを最も長く引き延ばす応手である。
受け方の応手のうち、指した後に攻め方が次の1手で受け方の残る王駒をすべて取れるものを**逃れにならない応手**、そうでないものを**逃れになる応手**と呼ぶ。
受け方の最後の応手（残り2手の局面の応手）では、逃れになる応手が1つでもあれば、逃れにならない応手を最善の手に含めない。

検討は、`shortest`の方式で復元した手順を**暫定の本手順**として、次の順に進む。

1. 暫定の本手順上の局面を、終局の側から問題図の側へ順に調べる。各局面で、攻め方の手番では王手と残る王駒をすべて取る手のすべてについて、受け方の手番では全合法手について、最善の手かどうかを、手数の上限つきの探索と検証で決める。
2. 本手順以外の最善の手の先の局面を、1と同じ方法で、調べていない最善の手がなくなるまで調べる。1と2で調べた局面を節点、最善の手を辺とするグラフを、**最善手順のグラフ**と呼ぶ。同じ局面（盤上の全駒、手番、獅子を取った升、および成りを保留している駒の升がすべて同じ局面）は、どの手順で届いても1つの節点になる。
3. グラフが完成したら、問題図から詰上がりまでのグラフ上の全経路のうち、詰上がりの図を次の4つの基準で順に比べて、最も優先されるものを本手順に選ぶ。1つ目は盤上の駒の総数が少ないこと、2つ目は駒のある範囲を囲む長方形の升の数が少ないこと、3つ目は攻め方の駒の値の和が大きいこと、4つ目は受け方の駒の値の和が小さいことである。4つとも等しいときは、問題図からの着手列を各局面の合法手の生成順で比べて、先になるものを選ぶ。
4. オプション`MateCookExtraPlies`の延長手数`n`が1以上なら、本手順（グラフが完成しなかったときは暫定の本手順）上の攻め方の手番`P_p`で、最短の手数`N`と同じ手数では詰まない候補手のそれぞれについて、指した後の局面から`N + n - p - 1`手以内に詰むかを調べる。

3の駒の値は、駒の種類の番号の2倍に、成駒なら5を足した値である。
番号は歩兵の1から、仲人、香車、反車、猛豹、銅将、銀将、金将、盲虎、横行、竪行、角行、飛車、龍馬、龍王、麒麟、鳳凰、奔王、獅子、醉象の順に1ずつ増えて、王将と玉将が21である。
成駒は成る前の駒の番号で数える。

3の本手順の選択の結果は、探索の経過と置換表の容量によらない。

グラフが完成しなかったとき（訪問数の上限、時間切れ、`stop`、グラフの保持量の上限、または結論を決められなかった候補手が残ったとき）は、本手順を選ばず、暫定の本手順とそれに対する注記を返す。
調べ終えていない範囲は、集計の行（`mate-notes`）で示す。
調べ終えていない候補手を、別の手順が存在しないと読める形では返さない。

本手順上の局面`P_p`から出る本手順以外の候補手は、次の表のとおりに分類する。
表の上の8種類は、**注記**として1件ずつ報告し、`kind`の値で区別する。
下の3種類は、件数だけを報告する。
**合流**は、本手順と別の手を指した後の最善の手順が、本手順と同じ手数で、本手順上の局面`P_j`（`p < j ≦ N`）と同じ局面になることをいう。
合流する最善の経路が1本でもあれば合流とする。

| 分類（注記は`kind`の値） | 付く候補手 | 報告 |
|---|---|---|
| `variation`（変化） | 受け方の手番の最善の手のうち、本手順の応手でないもの。次の最終手前変化に当たるものを除く。 | 個別。合流の有無を添える。 |
| `final_reply_variation`（最終手前変化） | 手順が攻め方の手で終わるときの、最後の受け方の手番（残り2手）の最善の手のうち、本手順の応手でないもの。 | 個別。合流の有無と、逃れになる応手かどうかを添える。 |
| `cook`（余詰） | 攻め方の手番（残り2手以上）の最善の手のうち、本手順の手でなく、本手順へ合流しないと確定したもの。 | 個別。 |
| `non_limiting`（非限定） | 攻め方の手番（残り2手以上）の最善の手のうち、本手順の手でなく、本手順へ合流する経路が見つかったもの。 | 個別。合流した時点の手数を添える。 |
| `same_length_attack`（同手数の別の手） | 攻め方の手番（残り2手以上）の最善の手のうち、本手順の手でなく、合流の有無が決まっていないもの。 | 個別。 |
| `final_move_cook`（最終手余詰） | 攻め方の最終手の手番（残り1手）で、指した時点で攻め方の勝ちになる、本手順の手でない手。 | 個別。 |
| `longer_cook`（長い余詰） | 攻め方の手番の、同手数では詰まない手のうち、延長した手数以内に詰むと検証されたもの。 | 個別。手数の上界を添える。 |
| `undecided`（結論が不明の候補手） | 最善の手かどうかを決められなかった候補手と、同手数では詰まないと確定した後の、延長した手数の照会で結論を決められなかった候補手。 | 個別。どちらの照会かと、理由を添える。 |
| 同手数では詰まない手 | 攻め方の候補手のうち、同手数では詰まないと確定したもの。 | 件数だけ。 |
| 短い変化 | 受け方の応手のうち、本手順より早く詰むもの。最後の応手より前で王手を放置する応手を含む。 | 件数だけ。 |
| 最後の応手で王手を放置するもの | 受け方の残り2手の手番で、逃れになる応手がほかにあるために最善の手に含めなかった、逃れにならない応手。 | 件数だけ。 |

余詰と非限定の区別は、返した本手順に対するものである。
攻め方の別の手の後で、受け方が別の最善の応手を選ぶと本手順へ戻らない場合があっても、戻る経路が1本でもあれば非限定とする。
成と不成だけが違う手と、獅子などが経由升で駒を取るかどうかだけが違う手も、この定義だけで分類する。
長い余詰は、合流の判定の対象にしない。
作品が完全かどうかの判定は行わない。

#### 進捗と応答の形式

探索の進捗は、65,536訪問ごとに`info time <ms> nodes <V> nps <nps>`の形で経過時間、総訪問数`<V>`、および毎秒訪問数を出し、評価値は出さない。
目標が`any`でないときは、各工程の結論を受理するたびに`info string mate-stage name=<工程> plies=<手数> visits=<V> time_us=<経過マイクロ秒>`の進捗行も出す。

| `<工程>` | 出力のタイミング | `<手数>`に入る値 |
|---|---|---|
| `exists` | 最初の詰みを受理したとき | その時点の上界手数 |
| `upper` | より短い詰みを見つけて上界を更新したとき | その時点の上界手数 |
| `shortest` | 最短の手数を確定したとき（上界1から追加探索なしで確定した場合を含む） | 確定した最短の手数`N` |
| `main_line` | 本手順を復元したとき | 確定した最短の手数`N` |
| `examined` | 検討で、暫定の本手順上の全局面の走査を、途中で止まらずに問題図まで終えたとき（結論が不明の候補手が残っていても出す） | 確定した最短の手数`N` |
| `selected` | 検討で、最善手順のグラフが完成し、本手順を選んだとき | 確定した最短の手数`N` |

`checkmate`を返すときは、その前に探索結果と探索量を表す統計の行`info string mate-stats ...`を1行出す（下の表のとおり、`mate-stats`と`checkmate`の間に、目標が`shortest`の詰みでは`mate-shortest`が、`examine`の詰みでは`mate-shortest`、`mate-note`、および`mate-notes`が入る）。
応答は次の3種類のいずれかであり、`bestmove`は返さない。

| 結果 | 出力 |
|---|---|
| 検証後の詰み | `info string mate-stats ...`を出し、目標が`shortest`または`examine`なら`info string mate-shortest ...`を1行、さらに`examine`なら`info string mate-note ...`を注記の件数だけと`info string mate-notes ...`を1行続けた後に、`checkmate <着手1> <着手2> ...`を出す。手順は審判層が攻め方の勝ちを裁定した着手までを含むため、通常は攻め方の手で終わる奇数長になるが、受け方の着手で駒枯れなどの勝ち裁定が成立する場合は偶数長になる。 |
| 検証後の不詰 | 探索範囲を示す行と`info string mate-stats ...`に続けて`checkmate nomate`を出す。探索範囲の行は、オプション`MateCheck`が`all_royals`（既定）のときは`info string mate search considers checks and captures of the last royal only`、`any_royal`のときは`info string mate search considers checks against any royal and captures of the last royal only`になる。攻め方の候補手を、王手と、1手で受け方の残る王駒をすべて取り切る捕獲に限っているため、王手以外の着手を含めた場合に勝ち手順がないことまでは保証しない。 |
| 検証後の不明、対象外の局面、または置換表の確保失敗 | 探索を実行した場合は`info string mate-stats ...`（`verified=unknown`）を、根の局面が前提を満たさない場合または置換表の確保に失敗した場合は`info string mate-stats error=<理由>`を出し、続けて`checkmate timeout`を出す。探索核で不詰（反証）を得ても、その反証木の検証を通過しなければ`timeout`とする。 |

根の局面が前提を満たさない場合または置換表の確保に失敗した場合は、探索を行わずに`info string mate-stats error=<理由>`と`checkmate timeout`を出す。
`<理由>`には次のいずれかが入る。

- `invalid_defender_royals`：受け方の王駒が1枚でも2枚でもないときに出す。
- `no_legal_moves`：攻め方に合法手がないときに出す。
- `tt_alloc_failed`：3つの表（置換表、記録表、および下界表）のいずれかの確保に失敗したときに出す。

受け方の王駒には上記の制限があるが、攻め方の王駒は盤上になくてもよい。
そのため、受け方だけに王駒を置いた詰め中将棋の図もそのまま解ける。

#### 統計行（mate-stats）

探索を実行した場合の`info string mate-stats`の行は、空白区切りの`キー=値`で次の項目を順に並べる。

```text
info string mate-stats verified=<mate|nomate|unknown> core=<mate|nomate|unknown> verification=<passed|rejected|incomplete|not_started> reason=<理由> visits=<V> nodes=<N> research_nodes=<RN> verifier_positions=<VP> store_failures=<SF> researches=<R> contradictions=<C> reuses=<RE> core_us=<CU> verify_us=<VU> research_us=<RU> total_us=<TU>
```

`verified`は検証後の結果、`core`は探索核の結果、`verification`は検証の状態を表す。
`verification`は次の4種類の値をとる。

- `passed`：検証を通過した場合を表す。
- `rejected`：探索核の結論が審判層の裁定と食い違って棄却された場合を表す。
- `incomplete`：中断や上限への到達などで検証を完了できなかった場合を表す。
- `not_started`：初回の探索で結論が出ないまま中断や上限到達などで終わり、検証に入らなかった場合を表す。

`reason`は`verification`の値ごとに次の値をとる。
同じ状態の中で複数の理由に当てはまった場合は、表の上の行から先に優先し、同じ行では左から記載順に優先する。

| `verification` | `reason`（優先順） | 意味 |
|---|---|---|
| `passed` | `none` | 検証を通過した。 |
| `rejected` | `contradiction` | 規則の省略や近似以外の原因で、探索核の結論が審判層の裁定と食い違った。 |
| `rejected` | `approx_immediate_win` | 探索核が省略または近似した即時の勝ち裁定により食い違った。 |
| `rejected` | `approx_immediate_draw` | 探索核が省略または近似した即時の引き分け裁定により食い違った。 |
| `rejected` | `approx_repetition` | 探索核と審判層で、同一局面の再出現の扱いが食い違った。1つは、探索核が置換表から得た詰みの候補の手順が、検証した経路では既出局面を通る場合である。もう1つは、受け方に既出局面へ戻る応手があるので探索核は詰みとしなかったが、その応手が王駒を取られる状態を放置する手であり、審判層は詰みと裁定した場合である。 |
| `rejected` | `approx_max_ply` | 探索核の最大手数打ち切りにより食い違った。 |
| `incomplete` | `stopped` | 外部からの停止で検証を完了できなかった。 |
| `incomplete` | `timeout` | 時間切れで検証を完了できなかった。 |
| `incomplete` | `node_budget` | 訪問数の上限に達して検証を完了できなかった。 |
| `incomplete` | `max_ply` | 検証中に継続局面で最大手数へ到達した。 |
| `incomplete` | `no_witness` | 1つの手を選べば結論が成り立つ局面で、その根拠となる手を得られなかった。 |
| `not_started` | `stopped`、`timeout`、`node_budget` | 初回の探索で結論が出ないまま中断や上限到達などで終わり、検証に入らなかった。 |

探索量と時間の各欄の意味は次のとおりである。

| 欄 | 意味 |
|---|---|
| `visits` | 探索終了時の総訪問数（進捗行の`nodes`はその出力時点までの総訪問数を表す）。この行の`nodes`とは意味が異なる。 |
| `nodes` | 探索核が候補手を生成して新たに展開した局面数（展開節点数）。 |
| `research_nodes` | 再探索の展開節点数（`nodes`の内数）。 |
| `verifier_positions` | 検証器が訪れた局面数。 |
| `store_failures` | 置換表の4エントリからなる組がすべて別の局面の確定値（現在の世代のもの）で埋まっていて、新しい確定値を保存できなかった回数。 |
| `researches` | 検証中の再探索回数。 |
| `contradictions` | 規則の省略や近似によらない探索核と審判層の食い違い（`contradiction`）が見つかった枝の件数。 |
| `reuses` | 検証済みの局面の結果を記録表または下界表から再利用して再生を省いた回数。 |
| `core_us` | 探索核の探索にかかった所要時間（マイクロ秒、上限つきの内部照会を含む）。 |
| `verify_us` | 検証器の処理にかかった所要時間（マイクロ秒、再探索を除く）。 |
| `research_us` | 再探索にかかった所要時間（マイクロ秒）。 |
| `total_us` | 全体の所要時間（マイクロ秒）。 |

検証器は、着手後の局面が既出局面と同じになった枝を、その先をたどらずに終える（「[同一局面の再出現](#同一局面の再出現)」の節）。
不詰の検証ではその枝を通過とする。
詰みの検証ではその枝を棄却し、攻め方の手番の節点であれば、ほかの候補手を引き続き試す。
既出局面との一致によるこの打ち切りは、記録表や下界表からの再利用ではないため、`reuses`には含めない。

#### 最短手数の報告（mate-shortest）

目標が`shortest`または`examine`で最初の詰みを受理したときは、後の工程が時間切れ、`stop`、または訪問数の上限で止まっても、受理済みの結論を取り消さずに`verified=mate`の統計行と`checkmate <手順>`を返す。
統計行の直後に出す`info string mate-shortest`の形式は、到達した段階に応じて次の3通りのいずれかになる。

- **最短手数を確定し本手順も復元したとき**：`info string mate-shortest status=exact plies=<N> line=restored`。続く`checkmate`の行は本手順である。目標が`examine`のときは、`mate-notes`の行の`selection`が`selected`なら4つの基準で選んだ本手順、`provisional`なら暫定の本手順である。
- **最短手数が未確定で上界`<U>`にとどまったとき**：`info string mate-shortest status=upper_bound plies=<U> line=upper_bound reason=<理由>`。続く`checkmate`の行は長さ`<U>`の検証済み手順である。
- **最短手数`<N>`は確定したが本手順の復元が途中で止まったとき**：`info string mate-shortest status=exact plies=<N> line=upper_bound reason=<理由>`。続く`checkmate`の行は、本手順の復元が途中で止まったので、その時点で得ていた長さ`<N>`の検証済み手順である。

`checkmate`の手順の長さが最短の手数と保証されるのは`status=exact`のときに限り、手順が本手順と保証されるのは`line=restored`のときに限る。
`mate-shortest`の`reason`、下の`mate-note`の`reason`、および`mate-notes`の理由の欄（`selection_reason`、`examined_reason`、`longer_reason`、および検討を始めなかったときの`reason`）に出る値名は、`mate-stats`の`reason`（`timeout`、`stopped`、`node_budget`、`max_ply`、`no_witness`、`contradiction`、および`approx_*`）と同じである。
`mate-notes`には、これに加えて、グラフの保持量の上限に達したことを表す`graph_limit`と、結論が不明の候補手が残ったことを表す`undecided`が出る。

#### 検討の報告（mate-noteとmate-notes）

目標が`examine`で最初の詰みを受理したときは、`info string mate-shortest`の後に、個別に報告する注記ごとの`info string mate-note`の行を0行以上と、集計の`info string mate-notes`の行を1行出す。
注記は、返した本手順（`checkmate`の行の手順）に対するものであり、分岐までの手数`<p>`の小さい順、同じ局面の中では合法手の生成順に並べる。

```text
info string mate-note kind=<種類> ply=<p> move=<分岐の着手> [merge=<j|none|unknown> explored=<true|false>] [escaping=<true|false>] [plies=<上界>] [scope=<same_length|longer> reason=<理由>] [moves <分岐の後の着手列>]
```

- `kind`は、「[検討（examine）](#検討examine)」の節の表の、個別に報告する8種類のいずれかである。
- `ply`は、本手順を問題図から何手進めた局面で分かれるかを表す`<p>`（0始まり）であり、`move`はその局面で本手順の第`p + 1`手に代えて指す手である。
- `merge`と`explored`は、`variation`、`final_reply_variation`、`cook`、`non_limiting`、および`same_length_attack`に付く。`explored`は、分岐の先の局面をすべて調べ終えたかどうかである。`merge=<j>`は、分岐の後の最善の手順が、問題図から`j`手の時点で本手順上の局面`P_j`と同じ局面になることを表す。`explored=true`のとき、`<j>`は最小の値であり、`merge=none`は合流しないことが確定したことを表す。`explored=false`のとき、`<j>`は最小とは限らず、合流が見つかっていなければ`merge=unknown`になる。
- `escaping`は`final_reply_variation`だけに付き、逃れになる応手なら`true`である。
- `plies`は`longer_cook`だけに付き、分岐の手を指した後の局面からの、検証済みの詰み手数の上界である。正確な手数とは限らない。
- `scope`と`reason`は`undecided`だけに付く。`scope=same_length`は、最善の手かどうか（同手数で詰むかどうか）を決められなかったことを表す。`scope=longer`は、同手数では詰まないと確定したが、延長した手数の照会で結論を決められなかったことを表し、この候補手は`not_same_length`の件数にも数える。
- `moves`の後は、分岐の手を指した後の着手列であり、本手順の先頭`<p>`手、分岐の手、この着手列の順に並べると、問題図から攻め方の勝ちで終わる検証済みの手順になる。`variation`、`final_reply_variation`、`cook`、`non_limiting`、および`same_length_attack`では、この手順の長さは`N`である。`explored=true`のときの着手列は、最善手順のグラフから決まり、探索の経過と置換表の容量によらない。合流する場合は最も早い合流点までの経路のうち生成順で先のものをたどって、その後は本手順をたどり、合流しない場合は分岐の先から本手順の選択と同じ基準で選んだ手順をたどる。`explored=false`のときは、攻め方の別の手には検証が返した手順を付け、受け方の別の応手には`moves`を付けない。`longer_cook`の着手列は検証が返した手順であり、長さは`plies`以下である。`final_move_cook`と`undecided`には`moves`を付けない。

```text
info string mate-notes status=<complete|partial> selection=<selected|provisional> selection_reason=<none|理由> examined_from=<p> examined_reason=<none|理由> branches=<complete|partial> longer=<off|complete|partial|skipped> longer_from=<p> longer_reason=<none|理由> variation=<件数> final_reply_variation=<件数> cook=<件数> non_limiting=<件数> same_length_attack=<件数> final_move_cook=<件数> longer_cook=<件数> undecided=<件数> not_same_length=<件数> shorter_variation=<件数> final_unescaping=<件数>
```

- `status`は、検討のすべてが終わったときに限って`complete`になる。条件は、同手数の判定を本手順上の全局面で終え（`examined_from=0`）、すべての分岐の先を調べ終え（`branches=complete`）、本手順を4つの基準で選び（`selection=selected`）、延長手数が1以上なら長い余詰の照会も終えた（`longer=complete`）ことである。検討を始めて、この条件を満たさなかったときは`partial`になる。検討を始めなかったときの`not_started`は、下の段落で述べる。
- `selection`は、返した本手順が4つの基準で選んだものなら`selected`、暫定の本手順なら`provisional`であり、`provisional`のときは`selection_reason`に選べなかった理由が入る。
- `examined_from=<p>`は、本手順上の局面のうち`P_p`から終局の側について、同手数の判定を終えたことを表す。0なら全局面で終えており、`N`なら1局面も終えていない。途中で止まったときは`examined_reason`に理由が入る。
- `branches`は、本手順から外れた先の局面をすべて調べ終えたなら`complete`である。
- `longer`は、延長手数が0なら`off`、長い余詰の照会を全局面で終えて結論が不明の候補手もないなら`complete`、途中で止まったか、`scope=longer`の結論が不明の候補手が残ったなら`partial`、行わなかったなら`skipped`である。`longer_from=<p>`は、`P_p`から終局の側について照会を試み終えたことを表し、`off`と`skipped`では`N`になる。全局面で試み終えたが結論が不明の候補手が残ったときは、`longer=partial longer_from=0 longer_reason=undecided`になる。`N + n`が最大手数8,192を超えるときは、照会を行わずに`longer=skipped longer_reason=max_ply`とする。本手順を選べなかったときは、暫定の本手順に対して照会を行う。
- `variation`から`undecided`までの8つは、同じ`kind`の`mate-note`の行の数である。
- `not_same_length`、`shorter_variation`、および`final_unescaping`は、件数だけを報告する3種類（同手数では詰まない手、短い変化、および最後の応手で王手を放置するもの）の数であり、返した本手順上の、調べ終えた局面についての合計である。

最短手数の確定または本手順の復元が終わらず、検討を始めなかったときは、`mate-note`の行を出さず、`info string mate-notes status=not_started reason=<前の工程が止まった理由>`を出す。

注記と件数は、返した本手順についての結論である。
`status=partial`のときは、注記が0件であっても、調べ終えていない範囲に別の手順がないとは限らない。
`status=complete`であっても、通算`N + n`手を超える余詰はあり得る。

### gameoverとquit

探索中に`gameover`または`quit`を受けると、minaseは探索を止めて結果を捨て、`bestmove`も`checkmate`も返さない。
将棋所は、先読み中に相手が投了すると`stop`を送らずに`gameover`を送るため、minaseはこれを対局待ちへ移る通知として扱う。
`gameover`の引数（`win`、`lose`、`draw`）は使わない。

### bestmoveとinfo

minaseは`bestmove`の直前に必ず`info string stop <理由>`の1行を出す。
理由は、指定深さの完了なら`depth`、ノード数の上限なら`nodes`、時間制限のうち目安時間なら`soft`、上限時間なら`hard`、`stop`などの外部からの停止なら`external`である。
対局用のハーネスは、この行から手ごとの停止理由を記録する。

完了した探索の評価値が`-ResignValue` cp（センチポーン、評価値の単位）以下なら、`bestmove resign`を返す。
予想手は、GUIが先読みを有効にしているかどうかにかかわらず、読み筋の2手目が合法で、その手で対局が終わらない場合だけ`bestmove <着手> ponder <予想手>`の形で付ける（[ADR](../adr/take-ponder-move-from-the-pv.md)）。

`info`の`score cp <値>`は、探索の内部の評価値を換算せずに出す。
`score mate <手数>`は、詰んだ後に続く詰まされた側の1手と王駒を取る1手を除いた、詰みまでの手数を表す。
手数が0の場合も勝敗の符号を付けて`mate +0`、`mate -0`と書く。

完了していない反復の途中結果を指し手に採用したときは、`info string partial`の行に続けて、完了した深さに1を足した値を深さとする`info`の行を出し、評価値に`lowerbound`を付けて下界であることを示す。
評価値の換算と出力の条件は、`score_text`、`write_info`、および`write_final_info_if_deeper`のdocコメントにある。
`MultiPV`を2以上にしたときの`info`の行の形は、「[複数の読み筋](#複数の読み筋)」にある。

## オプション

minaseは`usi`への応答で次のオプションを宣言する。
既定値と範囲は`usi`への応答を正とし、この表と食い違うときは応答に従う。
オプション名は大文字と小文字を区別しないが、`Tune_<名前>`だけは区別する。
宣言していない名前の`setoption`は、`USI_Ponder`を含めて応答せずに無視する。
`USI_Ponder`を宣言しないのは、先読みの有無で時間配分を変えないためである（[ADR](../adr/measure-budget-from-ponderhit-and-add-a-quarter-after-pondering.md)）。

| 名前 | 型と範囲 | 既定値 | 意味 |
|---|---|---|---|
| `RuleSet` | string | `<empty>`（未設定） | 規則セット（`chu-shogi.md`第33条）。プリセット名（`JCSA`、`lishogi`、または`hachu`）、プリセット名に変える点を`+`で続けた差分指定（例：`lishogi+exhaustion:none`）、または規則オプションを`+`で連結した完全指定（例：`lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard`）で指定する。値ではASCIIの大文字と小文字を区別しない。`RuleSet`と`RulesFile`のどちらかの指定が必須であり、最初の指定は直ちに、2回目以降の指定は次の対局から反映される（「[規則セットの指定](#規則セットの指定)」の節）。 |
| `RulesFile` | string | `<empty>`（未設定） | 規則セットを1行に1要素で書いたテキストファイルのパス（「[規則ファイル](#規則ファイル)」の節）。`setoption`を処理する時点でファイルを読み、`RuleSet`と同じく規則を設定する。 |
| `USI_Variant` | string | `chushogi` | 変種名。`chushogi`だけを受け付け、それ以外の値はエラーにする。Lishogi-Botが対局ごとに変種名として送る値を受けるための宣言である。 |
| `USI_Hash` | spin、1〜65,536 | 256 | αβ探索では置換表、MCTSでは探索木、`go mate`では詰み探索用の置換表の大きさ（MiB）。 |
| `Threads` | spin、αβ探索は1〜256、MCTSは1だけ | 1 | 探索スレッドの数。 |
| `ResignValue` | spin、1〜99,999 | 20,000 | 投了の閾値（cp）。完了した深さが1以上で、評価値が`-ResignValue`以下なら投了する。千日手などの同一局面反復による勝敗を表す専用評価値帯は、投了の判定から除く（[ADR](../adr/decide-resignation-in-the-usi-layer.md)）。 |
| `ByoyomiMargin` | spin、0〜60,000 | 30 | 秒読みの締切の前に残す余裕で、単位はmsである（[ADR](../adr/give-the-byoyomi-margin-as-a-millisecond-usi-option.md)）。 |
| `DrawValueBlack` | spin、−28,999〜28,999 | 0 | 探索を始める局面（根）が先手番のときに引き分けへ与える評価値。単位は根の手番側から見たcpである。 |
| `DrawValueWhite` | spin、−28,999〜28,999 | 0 | 探索を始める局面（根）が後手番のときに引き分けへ与える評価値。単位は根の手番側から見たcpである。 |
| `EvalFile` | string | `<empty>`（未設定） | αβ探索だけが宣言する。評価関数NNUEのネットのファイルのパス。指定は必須であり、`isready`で読む。相対パスはエンジンの作業ディレクトリから解決する。 |
| `MultiPV` | spin、1〜35,856 | 1 | 探索を始める局面（根）の上位何手の読み筋を出すか。2以上なら、`info`の行に順位を付けて複数の読み筋を出す（「[複数の読み筋](#複数の読み筋)」の節）。 |
| `MateGoal` | combo、`any`、`shortest`、`examine` | `any` | `go mate`が求める結論の範囲。`any`は最初の詰みまたは不詰の検証、`shortest`は最短の詰み手数の確定と本手順の復元、`examine`は加えて、同手数の変化と余詰の列挙、非限定の分類、および詰上がりの基準による本手順の選択を行う（「[go mate](#go-mate)」の節）。値は大文字と小文字を区別しない。 |
| `MateCookExtraPlies` | spin、0〜255 | 0 | `MateGoal`が`examine`のときに、最短の手数`N`より何手長い余詰まで調べるか（延長手数`n`）を指定する。それ以外の目標では使わない。 |
| `MateCheck` | combo、`all_royals`、`any_royal` | `all_royals` | `go mate`で攻め方の候補手とする王手の範囲。`all_royals`は次の1手で受け方の残る王駒をすべて取れる状態にする着手を、`any_royal`は加えて、受け方が王駒を2枚持つ間、次の1手でそのどれか1枚を取れる状態にする着手を王手とする（「[王手の条件（MateCheck）](#王手の条件matecheck)」の節）。値は大文字と小文字を区別しない。 |
| `NnModel` | string | `<empty>`（未設定） | MCTSだけが宣言する。ネットのONNX形式のファイルのパス。指定は必須であり、相対パスはエンジンの作業ディレクトリから解決する。 |
| `NnCpPerLogit` | string | `<empty>`（未設定） | MCTSだけが宣言する。探索値をセンチポーンで出すときと、引き分けの評価値を勝率へ換算するときに使う勝率尺度（1ロジットあたりのcp）。正の有限の実数で指定する。指定は必須であり、`isready`で検査する。 |
| `NnBackend` | combo、`tensorrt`、`cuda`、`cpu` | `tensorrt` | MCTSだけが宣言する。推論の実行プロバイダ。 |
| `NnCacheDir` | string | `$XDG_CACHE_HOME/minase/tensorrt`（環境変数が空なら空） | MCTSだけが宣言する。TensorRTのキャッシュを置くディレクトリ。空の文字列は`<empty>`と書く。 |
| `NnBatchSize` | spin、1〜1,024 | 256 | MCTSだけが宣言する。1回の推論に送る葉の数の上限。 |
| `PolicyTemperature` | spin、10〜1,000 | 140 | `--features tuning`を付けない通常ビルドのMCTSだけが宣言する。探索木の事前確率を作るときに方策のlogitを割る温度の100倍で、140なら温度1.4を表す。`--features tuning`のビルドはこのオプションを宣言せず、代わりに`Tune_PolicyTemperature`で温度を受け付ける。 |
| `VerboseMoveStats` | check、`true`か`false` | `false` | MCTSだけが宣言する。有効なら、探索が終わるたびに根の候補手ごとの統計を出す（「[根の候補手ごとの統計](#根の候補手ごとの統計)」の節）。値は大文字と小文字を区別しない。 |
| `Tune_<名前>` | spin、係数ごと | 係数ごと | `--features tuning`でビルドしたエンジンだけが宣言し、起動した探索方式の係数だけを受け付ける。宣言する係数は、αβ探索では探索と時間管理の係数であり、MCTSでは、手を選ぶ式（PUCT）の係数、方策の温度、および指す手を価値の信頼下限で選ぶときに候補とする手の訪問回数の、最多訪問の手に対する比の下限である。最初の`go`の後は変更を拒否する（調整の手順は[SPSAの手引き](spsa.md)にある）。 |

オプションの変更に伴う副作用と入力規則は次のとおりである。
各オプションの受理で置換表や探索木を消すかどうかと、拒否の文言は、`UsiProtocol::handle_setoption`のdocコメントにある。

- **引き分けの評価値**：`DrawValueBlack`と`DrawValueWhite`は、規則`repetition:fourfold-draw`の千日手のように探索が引き分けと判定する局面で使う（[ADR](../adr/set-the-draw-value-by-usi-option-signed-from-the-root-side.md)）。
- **MCTSの推論器と探索木**：`NnBackend`、`NnCacheDir`、または`NnBatchSize`を変えると、次の`isready`で推論器を作り直す。`NnCpPerLogit`を変えると、探索木を捨てる。
- **`NnModel`の変更**：別の値へ変えると、読み込み済みのネット、推論器、およびMCTSが対局の間に持ち越す探索木を捨てる。次の`isready`でネットを読み直すまで、通常の`go`、`go mate`、`eval`、および`nn-eval`を拒否する。
- **`EvalFile`の設定**：同じ値であっても、読み込み済みのネット、置換表、および探索の履歴表（history表）を捨て、次の`isready`でネットを読み直すまで通常の`go`、`go mate`、`bench`、および`eval`を拒否する。同じパスのファイルを差し替えた場合に、古いネットのまま進まないようにするためである。
- **文字列オプションの空白**：値は`value`の後の語を1つの空白でつないだものになるため、連続する空白やタブを含むパスは指定できない。

### 根の候補手ごとの統計

`VerboseMoveStats`を有効にしたMCTSは、探索が終わるたびに、探索を始めた局面（根）の要約1行と、根の全候補手の表を出す。
対局でPV-MCTSが選んだ手の理由を、起動引数`--io-log`で記録した送受信のログから後で調べるための出力である（[ADR](../adr/print-pv-mcts-root-move-statistics-once-at-the-end-of-search-through-verbosemovestats.md)）。
無効なら出力は変わらず、有効にしても`bestmove`、`info`の行、および次の探索での探索木の持ち越しは変わらない。

```text
info string movestats root simulations <S> reused <R₀> visits <R> value <V|-> tree-bytes <使用量> capacity-bytes <容量> elapsed-ms <経過> soft-ms <soft|-> hard-ms <hard|-> result <勝敗>
info string movestats move <着手> visits <N> value-sum <W> q <Q|-> prior <P> value <V|-> result <勝敗>
...
```

`movestats root`の各欄の意味は次のとおりである。

| 欄 | 意味 |
|---|---|
| `simulations` | 今回の探索で完了したシミュレーションの数（根の評価の1回を含む）。 |
| `reused` | 前の探索から持ち越した訪問数。`visits − (simulations − 1)`に等しい。 |
| `visits` | 根の辺の訪問回数の和。 |
| `value` | 根の局面をネットが評価した手番側の勝率。 |
| `tree-bytes`、`capacity-bytes` | 探索木の使用量と容量（バイト）。 |
| `elapsed-ms` | 探索の経過時間（ミリ秒）。 |
| `soft-ms`、`hard-ms` | 時間配分の目安時間と上限時間。`go nodes`と`go infinite`のように時間の予算がない探索では`-`になる。先読みでは予算を`ponderhit`の時点から測るため、起点は`elapsed-ms`と異なる。 |
| `result` | 根の勝敗の状態。未確定なら`none`、勝敗が確定していれば`win distance <手数>`か`loss distance <手数>`を出し、その勝敗が同一局面の反復によるものなら後ろに`repetition`を付ける。同一局面の2回目の出現で打ち切る反復の近似は親へ伝播しないため、根には近似の結果は出ない。 |

`movestats move`の行は根の候補手ごとに1行あり、最善手を選ぶ規則と同じ比較の降順に並ぶため、先頭の行は探索が選んだ手である。
勝率を表す`value-sum`、`q`、および`value`は、どれも根の手番側から見た値である。
浮動小数点の値は、往復変換で同じ値に戻る最短の10進表記で出す。

| 欄 | 意味 |
|---|---|
| `visits` | 辺の訪問回数。 |
| `value-sum` | 勝率の和。 |
| `q` | 勝率の和を訪問回数で割った値（未訪問なら`-`）。 |
| `prior` | 方策の温度を適用した事前確率。 |
| `value` | その手の後の局面をネットが評価した勝率を根の手番側へ直した値。ネットで評価していない局面では`-`になる。 |
| `result` | 根の手番側から見た勝敗の状態。未確定なら`none`、近似によらない引き分けなら`draw`、近似によらず勝敗が確定していれば`win distance <手数>`か`loss distance <手数>`を出し、その勝敗が同一局面の反復によるものなら後ろに`repetition`を付ける。その手の直後の局面が、同一局面の2回目の出現による反復の近似で打ち切られたときは、近似の引き分けなら`draw approximate`、近似の勝敗なら手数を付けずに`win repetition approximate`または`loss repetition approximate`を出す。この近似は親へ伝播しないため、2手目以降にだけ近似を含む未確定の手は`none`になる。 |

表の最後には、探索時間の内訳と推論バッチ数を記録した`movestats profile`の行が1行続く。

```text
info string movestats profile stop <停止理由> prepare-us <N> select-us <N> replay-us <N> evaluate-us <N> encode-us <N|-> infer-us <N|-> wait-us <N> backup-us <N> finish-us <N> batches <N> evaluated <N> cache-hits <N> batch-duplicates <N> backed-up <N> empty-batches <N> end-full <N> end-collision <N> end-capacity <N> end-limit <N> time-capped <N> batch-sizes <幅:回数,...|-> dup-batch <N> dup-search <N> dup-game <N>
```

推論は探索とは別のスレッドで、次のバッチを集める間に行う。
各欄の意味は次のとおりであり、詳細な定義は`crates/minase/src/search/mcts/profile.rs`の`SearchProfile`のdocコメントにある。

| 欄 | 意味 |
|---|---|
| `stop` | 探索を終えた理由（`depth`、`nodes`、`soft`、`hard`、または`external`）。 |
| `prepare-us` | 探索木の持ち越しの判定と準備にかかった時間（マイクロ秒）。 |
| `select-us`、`replay-us` | 葉の選択にかかった時間（NNキャッシュの照会を含む）。そのうち根からの局面の再生と合法手の生成にかかった時間が`replay-us`である（マイクロ秒）。 |
| `evaluate-us` | 探索スレッドでの入力の符号化と、推論スレッドでの評価器の呼び出しおよび出力検査を足した時間（マイクロ秒）。 |
| `encode-us` | 探索スレッドでの入力の符号化にかかった時間（マイクロ秒）。 |
| `infer-us` | 推論スレッドで評価器が報告したネットの実行時間（マイクロ秒）。 |
| `wait-us` | 探索のスレッドが推論の結果を待った時間（マイクロ秒）。`infer-us`より小さいほど、推論と葉の収集を重ね合わせられたことを示す。 |
| `backup-us`、`finish-us` | `backup-us`は推論の結果の木への反映、`finish-us`は探索後の評価値と読み筋と最善手の組み立てにかかった時間（マイクロ秒）。 |
| `batches`、`evaluated`、`empty-batches` | `batches`は推論器を呼んだ回数、`evaluated`は推論に送った局面の数、`empty-batches`は推論せずに終わった収集の回数である。 |
| `cache-hits`、`batch-duplicates`、`backed-up` | `cache-hits`はNNキャッシュに当たってその場で木へ反映した葉の数、`batch-duplicates`は同じバッチの中の同じ局面として推論に送らずに反映した葉の数、`backed-up`はネットを使わずに木へ反映した葉の数である。`simulations`は`evaluated`とこれら3つの和に等しい。 |
| `end-full`、`end-collision`、`end-capacity`、`end-limit` | 葉の収集を終えた理由ごとの回数。順に、上限に達した、評価待ちの葉に衝突した、探索木の容量が尽きた、停止やノード数の上限や根の勝敗の確定で抜けた回数である。 |
| `time-capped`、`batch-sizes` | `time-capped`は残り時間のために収集の上限を下げた回数、`batch-sizes`は推論に送った局面の数ごとの推論の回数である。 |
| `dup-batch`、`dup-search`、`dup-game` | 推論に送った局面のうち、同じ局面と合法手の組を既に推論へ送っていた依頼の数。順に、同じバッチの中、同じ探索の前のバッチ、同じ対局の前の探索での重複を表す（対局の区切りは`usinewgame`）。 |

表は最後の`info`の行の後、`info string stop`の行の前に、探索ごとに1回だけ出る。
`go infinite`と先読みの探索が先に終わった場合は終わった時点で出し、後の`stop`や`ponderhit`で結果を返すときには再び出さない。
実行中の探索を`gameover`や`quit`で捨てた場合は出さない。

対局ハーネスは既知の語の`info string`の行だけを読むため、`movestats`の行は対局の記録を変えない。
各欄の定義は`crates/minase/src/search/mcts/move_stats.rs`の`lines`、出力の箇所は`crates/minase/src/protocol/usi.rs`の`write_move_stats`のdocコメントにある。

### 複数の読み筋

`MultiPV`を2以上にすると、minaseは探索を始める局面（根）の上位N手の読み筋を、順位を付けて出す。
検討で最善手に次ぐ手がどれだけ劣るかを見たり、評価関数が候補手をどう順位づけるかを調べたりするための機能であり、対局と棋力測定は既定値1で行う（[ADR](../adr/declare-multipv-in-the-usi-layer-and-rank-info-lines-only-when-it-is-two-or-more.md)）。

Nは、`MultiPV`の値と根の候補手数の小さい方である。
根の候補手は、同一局面の反復に関する規則`repetition:fourfold-draw`で反復勝ちの手があればその手だけ、なければ反復負けに直結する手を除いた手であり、ほかの規則では全合法手である（[chu-shogi.md](../rules/chu-shogi.md)第31条）。

```text
info depth <d> multipv <k> score <評価> nodes <n> nps <nps> time <ms> pv <着手>...
```

出力と探索の規則は、探索方式ごとに次のとおりである。

- **順位と共通の統計**：`<k>`は1始まりの順位で、1本目から順に続けてN行を出す。`nodes`、`nps`、および`time`は、全行で同じ値である。
- **αβ探索**：各深さで根をN回探索し、N本をすべて読み終えるたびにN行を出すため、全行の深さは同じであり、同じ深さに届くまでの時間はNが1のときより長い。Nが2以上では途中結果を使わず、途中で止まった深さは読み終えた読み筋も含めて捨てて、最後に完了した深さのN本を結果にする（[ADR](../adr/search-alphabeta-multipv-by-repeating-the-root-search-and-keep-only-complete-iterations.md)）。
- **αβ探索での初期打ち切り**：最初の深さのN本がそろう前に止まると、`info`の行を出さずに根の候補の先頭の手を返す。
- **PV-MCTS**：探索の終了時に1回だけN行を出し、各行の深さはその読み筋の手数である。2本目以降で一度も読まなかった手の行は、`score`を持たない（[ADR](../adr/rank-pv-mcts-root-edges-by-the-best-move-rule-for-multipv-and-leave-unvisited-edges-unscored.md)）。
- **`multipv`欄の有無**：`MultiPV`が1なら`multipv`を付けず、出力は読み筋が1本だけの場合と同じである。`MultiPV`が2以上なら、根の候補手が1つでNが1になるときでも、そのときにαβ探索が出すことがある途中結果の`lowerbound`の行も含めて、`multipv 1`を付ける。

`bestmove`は1本目の読み筋の1手目、予想手は1本目の読み筋の2手目であり、投了の判定も1本目の評価値で行う。
対局ハーネスは、`multipv`を含まない行と`multipv 1`の行の評価値だけを、その手の評価値として記録する。
CECPの層は`MultiPV`を宣言せず、読み筋を1本だけ使う。
出力の形と経路は、`crates/minase/src/protocol/usi.rs`の`write_pv_lines`と`write_final_info_if_deeper`のdocコメントにある。

## 独自コマンドと診断コマンド

minaseは、標準のUSIコマンドに加えて、独自の照会コマンドと診断コマンドを持つ。
それぞれの引数、出力形式、およびエラー条件の詳細は、[USIの独自コマンドと診断コマンド](usi-commands.md)にある。

- **[独自の照会コマンド](usi-commands.md#独自のコマンド)**（`moves`、`state`、`d`、`eval`、`tt`）：開発用GUIが規則を再実装せずに対局を進めるための照会と、盤面、評価値、および置換表の調査用の表示である。
- **[診断コマンド](usi-commands.md#診断のコマンド)**（`perft`、`bench`、`nn-eval`、`nn-fixture`、`random-play`）：エンジンの実装を検証するために開発者やスクリプトが実行するコマンドである。

### 共通の契約

以下は、5つの診断コマンド（`perft`、`bench`、`nn-eval`、`nn-fixture`、`random-play`）に共通する契約の要点である（独自の照会コマンドには適用されない）。
診断コマンドはすべて、探索していないときに同期で実行され、対局の局面、置換表、探索木、および設定を変えない。
実行中に届いた`stop`と`quit`は診断が終わってから処理する。

出力の各行に`info string`を付け、正常に終わったときだけ末尾に`info string end`を出す。
引数の誤りは`info string error: <内容>`の1行で拒否して終端の行を出さずに次のコマンドを待ち、実行時の失敗は同じくエラーを出して終了コード1で終わる。
スクリプトから実行する場合は、終了コードが0であることと終端の行があることの両方で成功を判定する。
契約の全文とスクリプトからの実行例は、[USIの独自コマンドと診断コマンドの「共通の契約」](usi-commands.md#共通の契約)にある。
