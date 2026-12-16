# USIの独自拡張

本書は、minaseを`--protocol usi`で起動したときに使えるUSI（Universal Shogi Interface）のコマンドについて、USI原典の仕様と異なる点と、minaseが独自に追加したコマンドだけをまとめる。
minaseは、NNUE（評価関数のニューラルネット）を使うαβ探索と、AlphaZero型探索のMCTS（モンテカルロ木探索）の2つの探索方式を持ち、起動引数`--search alphabeta|mcts`で選ぶ。省略時はαβ探索である。
本書で「MCTSで起動したminase」と書くときは、`--search mcts`で起動した場合を指す。
USI原典のコマンド体系と各コマンドの基本的な使い方は、[USI原典仕様とlishogi系拡張の調査](../research/protocols/usi-lishogi.md)と、そこに挙げた原典にあり、本書では説明しない。
エラーの文言、値の境界、および探索中の扱いを含む各コマンドの契約は、`crates/minase/src/protocol/usi.rs`のモジュールと各処理関数のdocコメントが定める。
本書はその要点と、詳しい記述の場所を示す。
起動引数は、リポジトリの[README](../../README.md)の「Running the engine」にある。

| したいこと | 読む場所 |
|---|---|
| 升名、2段階移動の指し手、局面（拡張SFEN）の表記を調べる | [中将棋の表記](#中将棋の表記) |
| 対応コマンドの全体像を見る | [コマンドの一覧](#コマンドの一覧) |
| エラーの扱い、標準コマンド（`isready`、`position`、`go`、`bestmove`など）の振る舞い、および詰み探索（`go mate`）の仕様を調べる | [標準コマンドとの違い](#標準コマンドとの違い)と[go mate](#go-mate) |
| `RuleSet`、`EvalFile`、`MultiPV`などのオプションを調べる | [オプション](#オプション) |
| 独自の照会コマンド（`moves`、`state`、`d`、`eval`、`tt`）を調べる | [独自のコマンド](#独自のコマンド) |
| 診断コマンド（`perft`、`bench`、`nn-eval`、`nn-fixture`、`random-play`）を調べる | [診断のコマンド](#診断のコマンド) |

## 中将棋の表記

升名、指し手、およびSFEN（局面の文字列表記）は、lishogiの中将棋の表記に従う。
文法と典拠は[調査メモの「lishogi系の中将棋表記」](../research/protocols/usi-lishogi.md#lishogi系の中将棋表記)の節にあり、ここでは標準の将棋のUSIとの違いだけを述べる。

升名は、筋の数字`1`〜`12`と段の英字`a`〜`l`をつなげて書く（例: `6f`、`12a`）。
指し手は升名を2個または3個つなげて書き、駒打ちの形式はない。
3個の形式は、獅子、角鷹、および飛鷲の2段階移動を移動元、経由升、到達升の順に書く。
居喰いとじっとは、どちらも到達升を移動元と同じ升にした3個の形式で書く。
移動元と到達升が同じ2個の形式は受け付けない。
成りは末尾に`+`を付けて表す。
受信時は末尾の`=`と`?`も不成として受け付けるが、minaseが送る不成には接尾辞を付けない。
受信時は、経由升に相手の駒がない3個の形式を経由升のない着手と同じに扱う。
そのため、じっとの経由升にはどの空升を書いてもよく、2升先への跳びを空の経由升つきで書いても受け付ける。
指し手の解析規則は`crates/minase-core/src/notation/usi.rs`の`parse`と`text_generated`のdocコメントにある。

`position startpos`は中将棋の初期局面を表す。
`position sfen`は、`盤面 手番 獅子を取った升 次の手数`の4欄、または末尾に成りを保留している駒の升の欄を加えた5欄の拡張SFENを受け付ける。
第3欄は、標準の将棋の持ち駒欄に代えて、直前の着手で獅子以外の駒が獅子を取った升を書く欄であり、先獅子（chu-shogi.md第15条）の判定に使う。
第5欄はminase独自の欄で、規則P1、P2、またはP5の下で成りを保留している駒の升をコンマ区切りで書き、4欄の入力では`-`とみなす。
欄の文法は`crates/minase-core/src/notation/sfen.rs`の`parse_extended_sfen`のdocコメントにある。
SFENは千日手の判定に使う局面の履歴を含まない。
着手列のない`position sfen`で途中局面から始めた対局では、その局面から履歴を数え始める。

## コマンドの一覧

次の表は、minaseが受け付けるGUIからのコマンドと、minaseでの扱いの要点である。
表で標準どおりとしたコマンドは、USI原典の定めに従って動く。

| コマンド | minaseでの扱い |
|---|---|
| `usi` | 標準どおり。宣言するオプションは「オプション」の節にある。 |
| `isready` | 規則セットが未設定なら、エラーを1行出してエンジンを終了する（「規則セットの指定」の節）。αβ探索では評価関数NNUEのニューラルネット（以下ネット）を、MCTSではONNXのネットをここで読み込み、失敗した場合も同じくエラーを1行出して終了する（「isready」の節）。 |
| `setoption` | minase独自のオプションを持つ。 |
| `usinewgame` | 省略してよい。 |
| `position` | 中将棋の表記を使い、終局した対局では受け付けない。 |
| `go` | 未知の引数と矛盾する引数を拒否する。詰み探索の`go mate`は王手限定のdf-pn（深さ優先の証明数探索）を実行し、統計の行と`checkmate`を返す（「go mate」の節）。 |
| `stop` | 標準どおり。探索していないときは応答せずに無視する。 |
| `ponderhit` | 標準どおり。先読み中でなければエラーを返す。 |
| `gameover` | 探索中なら探索の結果を捨て、`bestmove`も`checkmate`も返さない。 |
| `quit` | 探索中なら探索の結果を捨てて終了する。 |
| `debug`、`register` | 応答せずに無視する。 |
| `moves`、`state`、`d`、`eval`、`tt` | minase独自の照会であり、「独自のコマンド」の節にある。 |
| `perft`、`bench`、`nn-eval`、`nn-fixture`、`random-play` | minase独自の診断であり、「診断のコマンド」の節にある。 |
| 上記以外 | `info string error: unknown command <第1語>`を返す。 |

## 標準コマンドとの違い

### エラーの通知

USI原典は解釈できないコマンドを無視するよう定めるが、minaseは受け付けなかったコマンドを`info string error: <内容>`の1行で知らせる。
受け付けなかったコマンドは、対局の局面と設定を変えない。
`go`を拒否した場合も`bestmove`は返らないので、GUIや対局用のプログラムは`info string error:`の行を見て応答待ちを打ち切る必要がある。

探索中に届いた`go`は、`info string error: go is already running`を返して拒否する。
探索中に届いた`go`、`stop`、`ponderhit`、`gameover`、および`quit`以外のコマンドは、`isready`と`setoption`も含めて、探索が終わってから受信順に処理する。
したがって、探索中に送った`setoption`は次の探索から反映される。

### 規則セットの指定

minaseは規則セットの既定値を持たないので、GUIや対局用のプログラムは、`isready`より前に`setoption name RuleSet value <規則>`を送る必要がある。
規則セットは、対局に採用する規則コードの組であり、値の書き方は「オプション」の節の表にある。
規則セットが未設定のまま`isready`を受けると、minaseは`info string error: required option RuleSet is not set`を出し、`readyok`を返さずに終了コード1で終わる。
`isready`を送らないクライアントに備えて、`usinewgame`、`position`、`go`、`gameover`、および独自のコマンドの`moves`、`state`、`d`、`eval`、`tt`、`perft`、`random-play`も、規則セットが未設定の間は同じ文言のエラーで拒否する。
この場合はエンジンを終了せず、次のコマンドを待つ。
`USI_Hash`や`Threads`などのほかのオプションは、規則セットより先に送ってよく、届いた時点で検査して適用する。

最初に受け付けた`RuleSet`は、直ちに現在の対局の規則になり、以降の対局にも引き継がれる。
2回目以降の`RuleSet`は次の対局の規則だけを変え、進行中の対局には影響しない。
値のない`RuleSet`と、空の文字列を表す`<empty>`の指定は、`info string error: RuleSet requires a value`で拒否する。
既定値を置かない理由は[ADR](../adr/require-the-rule-set-through-the-protocol-and-keep-no-default.md)にある。

### isready

αβ探索で起動したminaseは、`isready`でオプション`EvalFile`のファイルから評価関数NNUEのネットを読み込み、形式を検証する。
将棋向けのNNUE学習器tataraに合わせた形式の場合、minaseはファイルの構造記述を読み、入力がA型ならLayerStack、HalfKP_vmならSimpleを使う（[形式のADR](../adr/select-the-nnue-head-on-load-and-allow-direct-screlu-for-inference.md)）。
先頭4バイトが`DSA1`の場合は、[A型の直接出力](file-formats.md)を使う。
minaseはネットを実行ファイルに埋め込まず、既定のネットも持たない（[ADR](../adr/search-with-an-evalfile-nnue-and-allow-the-embedded-pst-and-fm-only-in-the-browser-session.md)）。
`EvalFile`が未設定なら`info string error: required option EvalFile is not set`を出し、`readyok`を返さずに終了コード1で終わる。
ファイルを読めない場合は`info string error: failed to read NNUE network file '<パス>': <原因>`、形式の検証に通らない場合は`info string error: invalid NNUE network file '<パス>': <原因>`を出して、同じく終了する。
読み込みや検証に失敗したときに、前に読み込んだネットや別のネットへは切り替えない。
`isready`で準備するまで、通常の`go`、`go mate`、`bench`、および`eval`はエラーを返して実行しない。

MCTSで起動したminaseは、`isready`でオプション`NnModel`のファイルからネットを読み込み、推論器（ネットを読み込んで局面を評価する部品）を作る。
`NnModel`が未設定なら`info string error: required option NnModel is not set`を出し、`readyok`を返さずに終了コード1で終わる。
勝率尺度（1ロジットあたりのcp）のオプション`NnCpPerLogit`が未設定なら`info string error: required option NnCpPerLogit is not set`を、正の有限の実数として読めなければ`info string error: NnCpPerLogit must be a positive finite number: '<値>'`を出して、同じく終了する。
検査は、`NnModel`の設定、`NnCpPerLogit`の値、ネットの読み込みと推論器の作成の順に行う。
ファイルを読めない場合と推論器を作れない場合も、エラーを1行出して終了し、別のネットや実行プロバイダへは切り替えない。
どちらの探索でも、`isready`でネットの読み込みに成功すると、minaseは`readyok`の直前に`info string network_sha256 <64桁の16進数>`を1行出す。
この値は、読み込んだファイル全体のバイト列のSHA-256であり、ネットの識別子として、対局ハーネスと係数調整がネットの同一性の照合に使う（[識別子のADR](../adr/identify-nnue-networks-by-the-sha256-of-the-whole-file.md)、[SPRTの手引き](sprt.md)の「エンジンの指定方法」の節）。
NNUEのネットのファイルはチェックサムを持たないので、取り違えと破損はこの値で見つける。

### position

`usinewgame`は省略してよい。
Lishogi-Botは`usinewgame`を送らないので、minaseは対局の開始を待つ状態で最初に受け付けた`position`で、`RuleSet`で指定した規則をその対局に確定させる（[ADR](../adr/commit-pending-rules-on-first-position.md)）。

最後の着手で対局が終わる`position`は受け付けるが、その対局は終局した状態になる。
終局した対局では、`gameover`か`usinewgame`を受けるまで、次の`position`と`go`をエラーで拒否する。
終局とは別に、`position`を拒否した後は、次の`position`を受け付けるまで`go`も拒否する。
拒否の文言と、前回の着手列との差分だけを適用する仕組みは、`UsiProtocol::handle_position`のdocコメントにある。

### go

`go`の引数は`depth`、`nodes`、`movetime`、`btime`、`wtime`、`binc`、`winc`、`byoyomi`、`ponder`、および`infinite`を受け付ける。
未知の引数、同じ引数の重複、および`infinite`と他の制限との併用は拒否する。
制限のない`go`と、制限のない`go ponder`も拒否する。
`byoyomi`が0で`movetime`も指定しない`go`では、相手の残り時間を目安時間の補正に使うので、手番でない側の`btime`または`wtime`を省略すると拒否する。
引数の検査規則は`parse_go_config`のdocコメントにある。

`go mate`は別枠の引数構文をとり、「go mate」の節に従う。

`--search mcts`で起動したMCTSでは、`nodes`の値はシミュレーションの回数を表し、αβ探索の着手の適用回数とは意味が異なる。
MCTSは正常に始まった`go`のたびに、この違いを`info string nodes count MCTS simulations, not alpha-beta move applications`の1行で知らせる。

### go mate

このコマンドは、受け方の王駒が1枚または2枚の局面を対象に、攻め方の候補手を、1手で受け方の残る王駒をすべて取り切る捕獲と、王手（着手後に受け方の残る王駒を次の1手ですべて取り切れる状態にする手）に限って詰み探索を行う。
一部の対局規則を省略または近似して探索するdf-pnの探索部（以下、探索核）で詰みの証明木または不詰の反証木を得る。検証器はその木を対局規則の裁定を担う審判層（`Game`）で再生して規則どおりに成立することを確かめ、置換表に記録のない枝では必要に応じて探索核による再探索を行う。

`go mate <ms>`と`go mate infinite`を受け付け、どちらにも総訪問数の上限として`nodes <N>`を付けられる。
`<ms>`と`<N>`は正の整数であり、`<ms>`はミリ秒、`<N>`は探索全体（初回の探索、検証中の再探索、および検証器での確認）で消費する訪問数の上限を表す。
`go`に続く`mate <ms>`（または`mate infinite`）の組と`nodes <N>`の組は前後の語順を問わない（例: `go nodes <N> mate <ms>`）。
`<ms>`や`infinite`を欠く`go mate`、`mate <ms>`や`nodes <N>`の組の途中に別の語を挟んだ指定、0以下の値、桁あふれ、同じ引数の重複、および`nodes`以外の引数（`depth`、`movetime`、`btime`、`ponder`など）との混在は`info string error:`で拒否し、`checkmate`も`bestmove`も返さない。

`go mate`は通常の`go`と同じく、`RuleSet`の設定、有効な局面（対局が終局しておらず、直前の`position`も拒否されていない状態）、および`isready`による準備の完了を必須とする。
これは、ブラウザ向けなど標準入出力を介さず単一スレッドでUSIを処理する経路（`LocalUsiSession`）でも同様である。
`--features tuning`のビルドでは、通常の`go`と同じく`go mate`の受信時点で調整係数のオプション（`Tune_<名前>`）の値を固定し、以後の変更を拒否する。
要求ごとに、詰み探索の置換表、検証済みの局面の結果を記録する表（以下、記録表）、および手数の上限つきの不詰の検証で確かめた局面を記録する表（以下、下界表）の3つを新しく確保し、いずれも応答した後に解放する。
容量は、置換表が`USI_Hash`の大きさ、記録表が置換表の確保バイト数の16分の1を上限、下界表が置換表の確保バイト数の4分の1であり、3つの表の合計は最大で`USI_Hash`の16分の21倍になる。
下界表へ書き込むのは、後述のオプション`MateGoal`が`shortest`または`shortest_and_cooks`のときに最短の手数を確かめる工程だけであり、既定の`any`では下界表は実メモリを使わない。
同じ容量を二重に確保しないように、要求を受理した時点でαβ探索の通常の置換表を解放する。
通常の探索で溜めた置換表の内容はここで失われ、次の通常の`go`、`isready`、または`setoption name USI_Hash`を処理するときに、直近に受理した`USI_Hash`の大きさで置換表を確保し直す。
読み込み済みのネットと探索の履歴表（history表）は残り、続けて送る`go mate`や通常の`go`に再度の`isready`は要らない。
拒否した`go mate`では通常の置換表を解放せず、MCTSで起動したminaseの探索木はどの場合も解放しない。
探索する最大手数は根から8,192手に固定する。

通常の`go infinite`と異なり、`go mate infinite`は検証を通過するか、棄却や上限到達などの終了理由が確定した時点で、`stop`を待たずに`checkmate`を返す。
探索中に`stop`を受けると探索を打ち切り、統計の行（`info string mate-stats ...`）と`checkmate`を1回だけ返す。探索中の2つ目の`go`と`ponderhit`は`info string error:`で拒否し、`go`、`stop`、`ponderhit`、`gameover`、および`quit`以外のコマンドは探索終了後に受信順に処理する。
探索する目標は、`go mate`を受信した時点のオプション`MateGoal`（`any`、`shortest`、または`shortest_and_cooks`、既定は`any`）で選ぶ。
既定の`any`では、詰みまたは不詰を1つ検証した時点で探索を終える。
詰みのときに返すのは、検証を通過した詰みの木で受け方が最も長く粘る枝の手順（以下、上界の手順）である。
終局直前の受け方の手番で同じ手数の応手が複数あるときは、直後の1手で、残る王駒をすべて取られない王手回避手を優先する。
また、早詰の有無は調べないため、この手順は最短の詰み手順であるとは限らない。
`shortest`では、最初に検証を通過した詰みの木の高さ（根から審判層が攻め方の勝ちを裁定した着手までの双方の着手数）を手数の上界とし、その木における上界の手順を保持する。
続いて、より短い詰みが見つかれば上界とその手順を更新し、上界より1手短い手数では詰まないことを上限つきの探索と検証で示して最短の手数を確定する（上界が1のときは追加探索なしで確定する）。
その後、攻め方が最短で詰め、受け方が最長で逃げる手順（本手順）を復元する。
復元では、攻め方の手番では残り手数以内の詰みを検証して手を選び、受け方の手番では直前の不詰の検証の過程で記録した応手を使う。
ただし、その記録が途切れた場合と残り2手の手番では改めて検証した不詰の応手を使い、残り1手の手番では最初の合法手を使う。
`shortest_and_cooks`では、本手順を復元した後に、本手順に現れる攻め方の手番を終局に近い側から逆順にたどる。各手番で、本手順と異なる攻め方の候補手から根より通算`N + n`手以内（`N`は最短の手数、`n`はオプション`MateCookExtraPlies`で指定する延長手数）に詰む別の手順（余詰）がないかを検査する。
最終手だけが異なる即時の勝ち（最終手の別解）は、オプション`MateCookFinalMove`が`true`のときと、最短の手数`N`が1のときに限って余詰に数え、既定では数えない。

探索の進捗は65,536訪問ごとに`info time <ms> nodes <V> nps <nps>`の形で経過時間、総訪問数`<V>`、および毎秒訪問数を出し、評価値は出さない。
目標が`any`でないときは、各工程の結論を受理するたびに`info string mate-stage name=<工程> plies=<手数> visits=<V> time_us=<経過マイクロ秒>`の進捗行も出す。
`<工程>`は、最初の詰みを受理したときが`exists`、より短い詰みを見つけて上界を更新したときが`upper`、最短の手数を確定したとき（上界1から追加探索なしで確定した場合を含む）が`shortest`、本手順を復元したときが`main_line`、余詰の検査を終えたとき（余詰あり、または範囲内に余詰なしが確定したとき）が`cooks`である。`<手数>`には、`exists`と`upper`ではその時点の上界手数、`shortest`・`main_line`・`cooks`では確定した最短の手数`N`が入る。
`checkmate`を返すときは、その直前に探索結果と探索量を表す統計の行`info string mate-stats ...`を1行出す。
探索中に`gameover`か`quit`を受けた場合、または時間制限も訪問数の上限もない`go mate infinite`の実行中に入力ストリームが閉じられて探索を取り消した場合は、`checkmate`も統計の行も出さない。
`go mate <ms>`や`go mate infinite nodes <N>`のように時間または訪問数の上限がある要求は、探索中に入力ストリームが閉じられても探索を終えるまで続けて`checkmate`を返す。

応答は次の3種類のいずれかであり、`bestmove`は返さない。

| 結果 | 出力 |
|---|---|
| 検証後の詰み | `info string mate-stats ...`を出し、目標が`shortest`なら`info string mate-shortest ...`を1行、`shortest_and_cooks`なら`info string mate-shortest ...`と`info string mate-cook ...`を1行ずつ続けた後に、`checkmate <着手1> <着手2> ...`を出す。手順は審判層が攻め方の勝ちを裁定した着手までを含むため、通常は攻め方の手で終わる奇数長になるが、受け方の着手で駒枯れなどの勝ち裁定が成立する場合は偶数長になる。 |
| 検証後の不詰 | 探索範囲を示す`info string mate search considers checks and captures of the last royal only`と`info string mate-stats ...`に続けて`checkmate nomate`を出す。攻め方の候補手を王手と1手で受け方の残る王駒をすべて取り切る捕獲に限っているため、王手以外の着手を含めた場合に勝ち手順がないことまでは保証しない。 |
| 検証後の不明、対象外の局面、または置換表の確保失敗 | 探索を実行した場合は`info string mate-stats ...`（`verified=unknown`）を、根の局面が前提を満たさない場合または置換表の確保に失敗した場合は`info string mate-stats error=<理由>`を出し、続けて`checkmate timeout`を出す。探索核で不詰（反証）を得ても、その反証木の検証を通過しなければ`timeout`とする。 |

探索を実行した場合の`info string mate-stats`の行は、空白区切りの`キー=値`で次の項目を順に並べる。

```text
info string mate-stats verified=<mate|nomate|unknown> core=<mate|nomate|unknown> verification=<passed|rejected|incomplete|not_started> reason=<理由> visits=<V> nodes=<N> research_nodes=<RN> verifier_positions=<VP> store_failures=<SF> researches=<R> contradictions=<C> reuses=<RE> core_us=<CU> verify_us=<VU> research_us=<RU> total_us=<TU>
```

`verified`は検証後の結果、`core`は探索核の結果、`verification`は検証の状態を表す。
`verification`は、検証を通過した場合が`passed`、探索核の結論が審判層の裁定と食い違って棄却された場合が`rejected`、中断や上限への到達などで検証を完了できなかった場合が`incomplete`、初回の探索で結論が出ないまま中断や上限到達などで終わり検証に入らなかった場合が`not_started`の4種類である。
`reason`は`verification`の値ごとに次の値をとり、同じ状態の中で複数の理由に当てはまった場合は、下の記載順で先のものを優先する。

- `passed`のとき: `none`
- `rejected`のとき: 規則の省略や近似以外の原因で審判層の裁定と食い違ったことを表す`contradiction`、および探索核が省略または近似した規則による食い違いを表す`approx_immediate_win`（即時の勝ち裁定）、`approx_immediate_draw`（即時の引き分け裁定）、`approx_repetition`（同一局面の反復）、`approx_max_ply`（探索核の最大手数打ち切り）。
- `incomplete`のとき: 外部からの停止による`stopped`、時間切れの`timeout`、訪問数の上限による`node_budget`、検証中に継続局面で最大手数へ到達した`max_ply`、および1つの手を選べば結論が成り立つ局面でその根拠となる手を得られなかった`no_witness`。
- `not_started`のとき: `stopped`、`timeout`、または`node_budget`。

進捗行の`nodes`は総訪問数を表すが、この統計の行では総訪問数を`visits`、探索核が候補手を生成して新たに展開した局面数（展開節点数）を`nodes`として分けて出す。
`research_nodes`は再探索の展開節点数（`nodes`の内数）、`verifier_positions`は検証器が訪れた局面数を表す。
`store_failures`は、置換表の4エントリからなる組がすべて別の局面の確定値（現在の世代のもの）で埋まっていて、新しい確定値を保存できなかった回数を表す。`researches`は検証中の再探索回数を表す。
`contradictions`は、上記の規則の省略や近似によらない探索核と審判層の食い違い（`contradiction`）が見つかった枝の件数である。`reuses`は、検証済みの局面の結果を記録表または下界表から再利用して再生を省いた回数を表す。なお、開始局面からの着手履歴を持たない、千日手などの同一局面反復の規則R1のもとでは、不詰の検証（手数の上限の有無を問わない）で現在の経路上の局面へ戻る着手の先をたどらず通過とする処理と、手数の上限を持たない詰みの検証で現在の経路上の局面へ戻る攻め方の既知の候補手を展開せず見送る処理を行う。これらはいずれも記録表からの再利用ではないため`reuses`には含めない。また、後者の見送りによって他に根拠となる手が得られなかった場合も、`contradictions`には含めず`reason=no_witness`とする。
末尾の`core_us`、`verify_us`、`research_us`、`total_us`はそれぞれ探索核の探索（上限つきの内部照会を含む）、検証器の処理（再探索を除く）、再探索、および全体の所要時間（マイクロ秒）を表す。

目標が`shortest`または`shortest_and_cooks`で最初の詰みを受理したときは、後の工程が時間切れ、`stop`、または訪問数の上限で止まっても、受理済みの結論を取り消さずに`verified=mate`の統計行と`checkmate <手順>`を返す。
統計行の直後に出す`info string mate-shortest`の形式は、到達した段階に応じて次の3通りのいずれかになる。

- 最短の手数`<N>`を確定し、本手順も復元したとき: `info string mate-shortest status=exact plies=<N> line=restored`（続く`checkmate`の行は本手順）。
- 最短の手数が未確定で、上界`<U>`にとどまったとき: `info string mate-shortest status=upper_bound plies=<U> line=upper_bound reason=<理由>`（続く`checkmate`の行は長さ`<U>`の検証済み手順）。
- 最短の手数`<N>`は確定したが、本手順の復元が途中で止まったとき: `info string mate-shortest status=exact plies=<N> line=upper_bound reason=<理由>`（続く`checkmate`の行は本手順の復元未完了による長さ`<N>`の検証済み手順）。

`checkmate`の手順の長さが最短の手数と保証されるのは`status=exact`のときに限り、手順が本手順と保証されるのは`line=restored`のときに限る。`mate-shortest`および下の`mate-cook`に出る`reason=<理由>`の値名は、`mate-stats`の`reason`（`timeout`、`stopped`、`node_budget`、`max_ply`、`no_witness`、`contradiction`、および`approx_*`）と同じである。

目標が`shortest_and_cooks`で最初の詰みを受理したときは、`info string mate-shortest`の直後に次のいずれかの`info string mate-cook`を1行出す。

- 余詰が見つかったとき: `info string mate-cook status=found limit=<N+n> final_move=<counted|skipped> ply=<p> move=<別の手> plies=<余詰の手数> plies_status=<exact|upper_bound> line=<restored|upper_bound> [reason=<理由>] moves <余詰の着手列>`。`limit`は`N + n`の合計手数、`<p>`は本手順と共有する先頭の着手数、`<別の手>`はその局面から分岐する攻め方の候補手である。`moves`の後は根から始まる長さ`<余詰の手数>`の検証済み手順であり、`plies_status`または`line`が`upper_bound`のときにだけ`moves`の前に`reason=<理由>`が付く。
- 検査範囲に余詰がなかったとき: `info string mate-cook status=none limit=<N+n> final_move=<counted|skipped>`。
- 本手順を復元した後に余詰の検査結果が不明で終わったとき（`N + n`が最大手数8,192を超えて検査を行わなかった場合の`reason=max_ply`を含む）: `info string mate-cook status=unknown limit=<N+n> final_move=<counted|skipped> reason=<理由>`。
- 最短の手数の確定または本手順の復元が終わらず余詰の検査を始めなかったとき: `info string mate-cook status=unknown reason=<前の工程が止まった理由>`。

`final_move`は、最終手の別解を余詰に数える設定（`MateCookFinalMove`が`true`、または`N`が1）のときに`counted`、数えない設定のときに`skipped`になる。
余詰の有無は返した本手順についての結論であり、`status=none`であっても、通算`N + n`手を超える余詰、受け方の同手数の別の応手を選んだ先の余詰、および`final_move=skipped`で除外した最終手の別解がないことは意味しない。

前表のとおり、根の局面が前提を満たさない場合または置換表の確保に失敗した場合は探索を行わずに`info string mate-stats error=<理由>`と`checkmate timeout`を出す。
`<理由>`は、受け方の王駒が1枚でも2枚でもないときが`invalid_defender_royals`、攻め方に合法手がないときが`no_legal_moves`、3つの表（置換表、記録表、および下界表）のいずれかの確保に失敗したときが`tt_alloc_failed`である。
なお、受け方の王駒には上記の制限があるが、攻め方の王駒は盤上になくてもよいので、受け方だけに王駒を置いた詰め中将棋の図もそのまま解ける。

### gameoverとquit

探索中に`gameover`または`quit`を受けると、minaseは探索を止めて結果を捨て、`bestmove`も`checkmate`も返さない。
将棋所は、先読み中に相手が投了すると`stop`を送らずに`gameover`を送るので、minaseはこれを対局待ちへ移る通知として扱う。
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
`MultiPV`を2以上にしたときの`info`の行の形は、「オプション」の節の「複数の読み筋」にある。

## オプション

minaseは`usi`への応答で次のオプションを宣言する。
既定値と範囲は`usi`への応答を正とし、この表と食い違うときは応答に従う。
オプション名は大文字と小文字を区別しない。
ただし`Tune_<名前>`は区別する。
宣言していない名前の`setoption`は、`USI_Ponder`を含めて応答せずに無視する。
`USI_Ponder`を宣言しないのは、先読みの有無で時間配分を変えないためである（[ADR](../adr/measure-budget-from-ponderhit-and-add-a-quarter-after-pondering.md)）。

| 名前 | 型と範囲 | 既定値 | 意味 |
|---|---|---|---|
| `RuleSet` | string | `<empty>`（未設定） | 規則セット（chu-shogi.md第33条）。規則コードのコンマ区切り、`JCSA`、または`lishogi`で指定する。指定は必須であり、最初の指定は直ちに、2回目以降の指定は次の対局から反映される（「規則セットの指定」の節）。 |
| `USI_Variant` | string | `chushogi` | 変種名。`chushogi`だけを受け付け、それ以外の値はエラーにする。Lishogi-Botが対局ごとに変種名として送る値を受けるための宣言である。 |
| `USI_Hash` | spin、1〜65,536 | 256 | αβ探索では置換表、MCTSでは探索木、`go mate`では詰み探索用の置換表の大きさ（MiB）。 |
| `Threads` | spin、αβ探索は1〜256、MCTSは1だけ | 1 | 探索スレッドの数。 |
| `ResignValue` | spin、1〜99,999 | 20,000 | 投了の閾値（cp）。完了した深さが1以上で、評価値が`-ResignValue`以下なら投了する。千日手などの同一局面の反復による勝敗を表す専用の評価値の帯は投了の判定から除く（[ADR](../adr/decide-resignation-in-the-usi-layer.md)）。 |
| `ByoyomiMargin` | spin、0〜60,000 | 30 | 秒読みの締切の前に残す余裕で、単位はmsである（[ADR](../adr/give-the-byoyomi-margin-as-a-millisecond-usi-option.md)）。 |
| `DrawValueBlack` | spin、−28,999〜28,999 | 0 | 探索を始める局面（根）が先手番のときに引き分けへ与える評価値。単位は根の手番側から見たcpである。 |
| `DrawValueWhite` | spin、−28,999〜28,999 | 0 | 探索を始める局面（根）が後手番のときに引き分けへ与える評価値。単位は根の手番側から見たcpである。 |
| `EvalFile` | string | `<empty>`（未設定） | αβ探索だけが宣言する。評価関数NNUEのネットのファイルのパス。指定は必須であり、`isready`で読む。相対パスはエンジンの作業ディレクトリから解決する。 |
| `MultiPV` | spin、1〜35,856 | 1 | 探索を始める局面（根）の上位何手の読み筋を出すか。2以上なら、`info`の行に順位を付けて複数の読み筋を出す（「複数の読み筋」の節）。 |
| `MateGoal` | combo、`any`、`shortest`、`shortest_and_cooks` | `any` | `go mate`が求める結論の範囲。`any`は最初の詰みまたは不詰の検証、`shortest`は最短の詰み手数の確定と本手順の復元、`shortest_and_cooks`は加えて本手順上の余詰の検査を行う（「go mate」の節）。値は大文字と小文字を区別しない。 |
| `MateCookExtraPlies` | spin、0〜255 | 0 | `MateGoal`が`shortest_and_cooks`のときに、最短の手数`N`より何手長い余詰まで調べるか（延長手数`n`）を指定する。それ以外の目標では使わない。 |
| `MateCookFinalMove` | check、`true`か`false` | `false` | `MateGoal`が`shortest_and_cooks`で最短の手数`N`が2以上のときに、最終手だけが異なる詰みを余詰に数えるかどうかを指定する（`N`が1のときは設定によらず数える）。値は大文字と小文字を区別しない。 |
| `NnModel` | string | `<empty>`（未設定） | MCTSだけが宣言する。ネットのONNX形式のファイルのパス。指定は必須であり、相対パスはエンジンの作業ディレクトリから解決する。 |
| `NnCpPerLogit` | string | `<empty>`（未設定） | MCTSだけが宣言する。探索値をセンチポーンで出すときと、引き分けの評価値を勝率へ換算するときに使う勝率尺度（1ロジットあたりのcp）。正の有限の実数で指定する。指定は必須であり、`isready`で検査する。 |
| `NnBackend` | combo、`tensorrt`、`cuda`、`cpu` | `tensorrt` | MCTSだけが宣言する。推論の実行プロバイダ。 |
| `NnCacheDir` | string | `$XDG_CACHE_HOME/minase/tensorrt`（環境変数が空なら空） | MCTSだけが宣言する。TensorRTのキャッシュを置くディレクトリ。空の文字列は`<empty>`と書く。 |
| `NnBatchSize` | spin、1〜1,024 | 256 | MCTSだけが宣言する。1回の推論に送る葉の数の上限。 |
| `PolicyTemperature` | spin、10〜1,000 | 140 | MCTSだけが宣言する。探索木の事前確率を作るときに方策のlogitを割る温度の100倍で、140なら温度1.4を表す。 |
| `VerboseMoveStats` | check、`true`か`false` | `false` | MCTSだけが宣言する。有効なら、探索が終わるたびに根の候補手ごとの統計を出す（「根の候補手ごとの統計」の節）。値は大文字と小文字を区別しない。 |
| `Tune_<名前>` | spin、係数ごと | 係数ごと | `--features tuning`でビルドしたαβ探索だけが宣言する。探索と時間管理の係数であり、最初の`go`の後は変更を拒否する（[SPSAの手引き](spsa.md)）。 |

引き分けの評価値は、規則R1の千日手のように探索が引き分けと判定する局面で使う（[ADR](../adr/set-the-draw-value-by-usi-option-signed-from-the-root-side.md)）。
`NnBackend`、`NnCacheDir`、または`NnBatchSize`を変えると、次の`isready`で推論器を作り直す。
`NnModel`を別の値へ変えると、読み込み済みのネット、推論器、およびMCTSが対局の間に持ち越す探索木を捨て、次の`isready`でネットを読み直すまで通常の`go`、`go mate`、`eval`、および`nn-eval`を拒否する。
`NnCpPerLogit`を変えると、探索木を捨てる。
`EvalFile`を設定すると、同じ値であっても、読み込み済みのネット、置換表、および探索の履歴表（history表）を捨て、次の`isready`でネットを読み直すまで通常の`go`、`go mate`、`bench`、および`eval`を拒否する。
同じパスのファイルを差し替えた場合に、古いネットのまま進まないようにするためである。
文字列のオプションの値は、`value`の後の語を1つの空白でつないだものなので、連続する空白やタブを含むパスは指定できない。
各オプションの受理で置換表や探索木を消すかどうかと、拒否の文言は、`UsiProtocol::handle_setoption`のdocコメントにある。

### 根の候補手ごとの統計

`VerboseMoveStats`を有効にしたMCTSは、探索が終わるたびに、探索を始めた局面（根）の要約1行と、根の全候補手の表を出す。
対局でPV-MCTSが選んだ手の理由を、起動引数`--io-log`で記録した送受信のログから後で調べるための出力である（[ADR](../adr/print-pv-mcts-root-move-statistics-once-at-the-end-of-search-through-verbosemovestats.md)）。
無効なら出力は変わらず、有効にしても`bestmove`、`info`の行、および次の探索での探索木の持ち越しは変わらない。

```text
info string movestats root simulations <S> reused <R₀> visits <R> value <V|-> tree-bytes <使用量> capacity-bytes <容量> elapsed-ms <経過> soft-ms <soft|-> hard-ms <hard|-> result <勝敗>
info string movestats move <着手> visits <N> value-sum <W> q <Q|-> prior <P> value <V|-> result <勝敗>
...
```

要約の`simulations`は今回の探索で完了したシミュレーションの数で、根の評価の1回を含む。
`visits`は根の辺の訪問回数の和、`reused`は前の探索から持ち越した訪問数であり、`visits − (simulations − 1)`に等しい。
要約の`value`は根の局面をネットが評価した手番側の勝率、`tree-bytes`と`capacity-bytes`は探索木の使用量と容量（バイト）、`elapsed-ms`は探索の経過時間（ミリ秒）である。
`soft-ms`と`hard-ms`は時間配分の目安時間と上限時間で、`go nodes`と`go infinite`のように時間の予算がない探索では`-`になる。
先読みでは予算を`ponderhit`の時点から測るので、`soft-ms`と`hard-ms`の起点は`elapsed-ms`の起点と異なる。

`move`の行は根の候補手ごとに1行あり、最善手を選ぶ規則と同じ比較の降順に並ぶので、先頭の行は探索が選んだ手である。
`visits`は辺の訪問回数、`value-sum`は勝率の和、`q`は勝率の和を訪問回数で割った値（未訪問なら`-`）、`prior`は方策の温度を適用した事前確率である。
`move`の行の`value`は、その手の後の局面をネットが評価した勝率を根の手番側へ直した値で、ネットで評価していない局面では`-`になる。
勝率を表す`value-sum`、`q`、および`value`は、どれも根の手番側から見た値である。
`result`は、未確定なら`none`、引き分けなら`draw`、勝敗が確定していれば`win distance <手数>`か`loss distance <手数>`である。
勝敗が同一局面の反復によるものなら`repetition`を、探索の経路の上で同じ局面が再び現れた時点で反復の規則の裁定を下したとみなす近似に依存する結果なら`approximate`を、後ろに付ける。
浮動小数点の値は、往復変換で同じ値に戻る最短の10進表記で出す。

表の最後には、探索の時間の内訳と推論のバッチを数えた`movestats profile`の行が1行続く。

```text
info string movestats profile stop <停止理由> prepare-us <N> select-us <N> replay-us <N> evaluate-us <N> encode-us <N|-> infer-us <N|-> wait-us <N> backup-us <N> finish-us <N> batches <N> evaluated <N> cache-hits <N> batch-duplicates <N> backed-up <N> empty-batches <N> end-full <N> end-collision <N> end-capacity <N> end-limit <N> time-capped <N> batch-sizes <幅:回数,...|-> dup-batch <N> dup-search <N> dup-game <N>
```

`stop`は探索を終えた理由（`depth`、`nodes`、`soft`、`hard`、または`external`）である。
`-us`で終わる欄はマイクロ秒単位の時間である。
`prepare`は探索木の持ち越しの判定と準備、`select`は葉の選択（NNキャッシュの照会を含み、そのうち根からの局面の再生と合法手の生成が`replay`）、`encode`は探索のスレッドでの入力の符号化、`backup`は推論の結果の木への反映、`finish`は探索の後の評価値と読み筋と最善手の組み立てにかかった時間である。
推論は探索とは別のスレッドで、次のバッチを集める間に行う。
`evaluate`と`infer`は推論のスレッドで測った推論器の呼び出しとネットの実行の時間、`wait`は探索のスレッドが推論の結果を待った時間であり、`wait`が`infer`より小さいほど、推論と葉の収集を重ね合わせられたことを示す。
`batches`は推論器を呼んだ回数、`evaluated`は推論に送った局面の数、`cache-hits`はNNキャッシュに当たってその場で木へ反映した葉の数、`batch-duplicates`は同じバッチの中の同じ局面として推論に送らずに反映した葉の数、`backed-up`はネットを使わずに木へ反映した葉の数であり、`simulations`はこの4つの和に等しい。
`end-`で始まる4つの欄は、葉の収集を終えた理由ごとの回数（上限に達した、評価待ちの葉に衝突した、探索木の容量が尽きた、停止やノード数の上限や根の勝敗の確定で抜けた）で、`time-capped`は残り時間のために収集の上限を下げた回数、`batch-sizes`は推論に送った局面の数ごとの推論の回数である。
`dup-batch`、`dup-search`、および`dup-game`は、推論に送った局面のうち、同じ局面と合法手の組を同じバッチの中、同じ探索の前のバッチ、および同じ対局の前の探索で既に推論に送っていた依頼の数である。
対局の区切りは`usinewgame`で、各欄の定義は`crates/minase/src/search/mcts/profile.rs`の`SearchProfile`のdocコメントにある。

表は最後の`info`の行の後、`info string stop`の行の前に、探索ごとに1回だけ出る。
`go infinite`と先読みの探索が先に終わった場合は、終わった時点で出し、後の`stop`や`ponderhit`で結果を返すときには再び出さない。
実行中の探索を`gameover`や`quit`で捨てた場合は出さない。
対局ハーネスは既知の語の`info string`の行だけを読むので、`movestats`の行は対局の記録を変えない。
各欄の定義は`crates/minase/src/search/mcts/move_stats.rs`の`lines`、出力の箇所は`crates/minase/src/protocol/usi.rs`の`write_move_stats`のdocコメントにある。

### 複数の読み筋

`MultiPV`を2以上にすると、minaseは探索を始める局面（根）の上位N手の読み筋を、順位を付けて出す。
検討で最善手に次ぐ手がどれだけ劣るかを見たり、評価関数が候補手をどう順位づけるかを調べたりするための機能であり、対局と棋力測定は既定値1で行う（[ADR](../adr/declare-multipv-in-the-usi-layer-and-rank-info-lines-only-when-it-is-two-or-more.md)）。
Nは、`MultiPV`の値と根の候補手の数の小さい方である。
根の候補手は、同一局面の反復に関する規則R1で反復勝ちの手があればその手だけ、なければ反復負けに直結する手を除いた手であり（[chu-shogi.md](../rules/chu-shogi.md)第31条）、ほかの規則では全合法手である。

```text
info depth <d> multipv <k> score <評価> nodes <n> nps <nps> time <ms> pv <着手>...
```

`<k>`は1始まりの順位で、1本目から順に続けてN行を出す。
`nodes`、`nps`、および`time`は、全行で同じ値である。
αβ探索は、各深さで根をN回探索し、N本をすべて読み終えるたびにN行を出すので、全行の深さは同じであり、同じ深さに届くまでの時間はNが1のときより長い。
Nが2以上のαβ探索は途中結果を使わず、途中で止まった深さは読み終えた読み筋も含めて捨てて、最後に完了した深さのN本を結果にする（[ADR](../adr/search-alphabeta-multipv-by-repeating-the-root-search-and-keep-only-complete-iterations.md)）。
最初の深さのN本がそろう前に止まると、`info`の行を出さずに根の候補の先頭の手を返す。
PV-MCTSは、探索の終了時に1回だけN行を出し、各行の深さはその読み筋の手数である。
PV-MCTSの2本目以降で一度も読まなかった手の行は、`score`を持たない（[ADR](../adr/rank-pv-mcts-root-edges-by-the-best-move-rule-for-multipv-and-leave-unvisited-edges-unscored.md)）。

`MultiPV`が1なら`multipv`を付けず、出力は読み筋が1本だけの場合と同じである。
`MultiPV`が2以上なら、根の候補手が1つでNが1になるときでも、そのときにαβ探索が出すことがある途中結果の`lowerbound`の行も含めて、`multipv 1`を付ける。

`bestmove`は1本目の読み筋の1手目、予想手は1本目の読み筋の2手目であり、投了の判定も1本目の評価値で行う。
対局ハーネスは、`multipv`を含まない行と`multipv 1`の行の評価値だけを、その手の評価値として記録する。
CECPの層は`MultiPV`を宣言せず、読み筋を1本だけ使う。
出力の形と経路は`crates/minase/src/protocol/usi.rs`の`write_pv_lines`と`write_final_info_if_deeper`のdocコメントにある。

## 独自のコマンド

minaseは、USI原典にもlishogiの実装にもない5つの照会コマンドを持つ。
どれも対局の状態を変えず、探索中に送ると探索が終わってから処理する。
`moves`と`state`は開発用GUIが規則を再実装せずに対局を進めるための照会で、`d`、`eval`、および`tt`は調査用の表示である。
Lishogi-Botとの接続ではこれらを使わない。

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

適用中の規則、盤面、および対局の状態を、1行`state rules <規則> board <盤面> <手番> status <状態>`で返す。
`<規則>`は規則コードの正準のコンマ区切りで、`<盤面> <手番>`はSFENの最初の2欄である。
`<状態>`は`ongoing`、`win <black|white> <理由>`、または`draw <理由>`であり、理由の語は[調査メモの「stateコマンド」](../research/protocols/usi-lishogi.md#stateコマンド)の節にある。
SFENの2欄は先獅子、成りの保留、および千日手の履歴を含まないので、GUIは`board`から対局を復元せず、着手列を保持して`position`を送り直す。
USIにはエンジンから終局の裁定を知らせる標準の手段がないので、minaseを審判として使うGUIはこの照会で終局を確かめる。
対局中と終局後に応答し、対局の開始前にはエラーを返す。
対局の開始前とは、起動直後、および`usinewgame`か`gameover`の後で`position`を受け付けるまでの間である。

### d

```text
d
```

盤面と局面の内部状態を、`info string`を付けない素の行で表示する。
盤面に続けて、5欄の拡張SFEN、手番、次の手数、対局の状態、獅子を取った升、成りを保留している駒の升、および2つのZobristキーを1行ずつ出し、最後の行は`rights-zobrist`で始まる。
表示する拡張SFENは、そのまま`position sfen`や他の道具に渡せる。

### eval

```text
eval
```

αβ探索で起動したminaseでは、`isready`で読み込んだNNUE（評価関数のニューラルネット）による現局面の手番側の評価値と、その内訳を、本体の評価と同じ整数の足し算と割り算の順で表示する。
ネットが準備されていなければ`info string error: eval requires isready`を返す。
各行に`info string`を付け、最後の行を`info string end`とする。
以下のαβ探索の出力例では、行頭の`info string`と末尾の`info string end`を省略する。

A型のLayerStackのネットでは、次の行を出す。
PSQT（駒と升ごとの点数の表）の升ごとの寄与は、その升の駒の手番側の視点の値から相手側の視点の値を引いた整数であり、12行12列の表で示す。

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

A型の直接出力では、駒数で補間した線形の項と、第1層から直接求めた非線形の項を、どちらもセンチポーンで出す。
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

MCTSで起動したminaseでは、現局面を、`isready`で準備した推論器で推論し、ネットの出力を次の形で表示する。

```text
info string value <手番側の勝率>
info string move <着手> logit <logit> prior <事前確率>
...
info string end
```

`move`の行は全合法手について1行ずつあり、事前確率の降順に並ぶ。
logitは方策（着手の確率分布）を正規化する前の値であり、事前確率は、探索が各手を読み始めるときに使う確率で、logitを`PolicyTemperature`の温度で割ってから正規化して求める。
推論器が準備されていなければ`info string error: eval requires isready`を返し、`eval`からネットを読み込むことはしない。

### tt

```text
tt
```

現局面と全合法手の子局面について、αβ探索の置換表に残っている項目を表示する。
項目は、深さ、境界の種類、評価値、最善手、および静的評価である。
`eval`と同じく各行に`info string`を付け、最後の行を`info string end`とする。
MCTSで起動したminaseでは`info string error: tt requires --search alphabeta`を返す。
受理された`go mate`によってαβ探索の通常の置換表が解放された後は、次の通常の`go`、`isready`、または`setoption name USI_Hash`で確保し直されるまで`info string error: tt requires an allocated transposition table`を返す。

`d`、`eval`、および`tt`は対局中と終局後に応答し、対局の開始前にはエラーを返す。
出力の詳しい読み方と、不具合の調査での使い方は[デバッグの手引き](debugging.md)にある。
3つを独自コマンドにした理由は[ADR](../adr/show-position-evaluation-and-tt-as-usi-commands.md)にある。

## 診断のコマンド

minaseは、エンジンの実装を検証する診断を、USIの独自コマンドとして持つ。
以下では、エンジンの起動から終了までの1回のやり取りをセッションと呼ぶ。
対局中に送るものではなく、開発者が手で、またはスクリプトから実行する。
これらをサブコマンドではなくUSIのコマンドにした理由は[ADR](../adr/run-engine-diagnostics-as-usi-commands-on-the-prepared-session.md)にある。

### 共通の契約

診断のコマンドは、次の契約に従う。

- 探索していないときに同期で実行する。探索中に送ると、ほかのコマンドと同じく、探索が終わってから実行する。実行中に届いた`stop`と`quit`は、診断が終わってから処理する。
- 出力の各行に`info string`を付け、正常に終わったときだけ最後に`info string end`を出す。
- 引数の誤り（未知の語、値の欠落、範囲外の値、同じ引数の重複）は、`info string error: <内容>`の1行で拒否し、次のコマンドを待つ。終端の行は出さない。
- 不変条件の違反、推論の失敗、ファイルの書き込みの失敗のような実行時の失敗は、`info string error: <内容>`を出して終了コード1で終わる。
- 対局の局面、置換表、探索木、および設定を変えない。

スクリプトから実行するときは、`minase --protocol usi`を起動して標準入力へコマンドと`quit`を渡し、終了コードが0であることと、終端の行があることの両方で成功を判定する。
引数の誤りではエンジンが終了しないので、終了コードだけでは検出できない。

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
深さ0は受け付け、`divide`との併用だけを引数の誤りとして拒否する。
計数は、千日手や終局の裁定を使わず、合法手生成器と局面の複製で行うので、終局した対局の局面でも数えられる。
規則セットが未設定の場合と、対局の開始前で現局面がない場合は、エラーで拒否する。
perftの件数は合法手生成の正しさの基準にせず（[ADR](../adr/verify-movegen-without-perft-counts.md)）、不具合の絞り込みと速度の計測に使う（[デバッグの手引き](debugging.md)）。

### bench

`bench`は、固定の15局面を、起動した探索の方式で探索する（[ADR](../adr/run-bench-with-the-launched-search-and-detect-pv-mcts-regressions-with-a-hash-evaluator.md)）。
αβ探索で起動したminaseではαβ探索の`bench`、`--search mcts`で起動したminaseではPV-MCTSの`bench`になり、受け付ける引数も異なる。
どちらも規則は規則セット`JCSA`に固定であり、局面と探索の状態はbench専用のものを使うので、セッションの対局、探索木、およびオプションには影響しない。
αβ探索の`bench`は`isready`で読み込んだネットを使うので、`bench`の前に`RuleSet`と`EvalFile`を設定して`isready`を送る。
`RuleSet`の値は`bench`の結果に影響しないが、`isready`が要求する。
ネットが準備されていなければ`info string error: bench requires isready`を返す。
PV-MCTSの`bench`はネットを使わないので、規則の設定も`isready`も要らない。
`--features tuning`でビルドしたminaseでは、`bench`も探索を実行するので、`go`と同じく、引数を受け付けて実行した時点から`Tune_<名前>`の変更を拒否する。
探索の結果を変えない変更の確認と速度の比較での使い方は、[デバッグの手引き](debugging.md)にある。

#### αβ探索のbench

```text
bench [depth <N>] [threads <N>] [repetitions <N>]
```

αβ探索で局面ごとの深さ、ノード数、最善手、評価値と、全体の毎秒ノード数を出す。
省略時の値は、`depth`が3、`threads`が1、`repetitions`が1である。
`repetitions`が2以上なら、計測に入れないウォームアップを1回行い、反復ごとの行と中央値の行を出す。
置換表とhistory表はbench専用のものを使うので、`USI_Hash`と`Threads`には影響しない。
PV-MCTSの`bench`の引数`nodes`と`batch`は、未知の語として拒否する。

#### PV-MCTSのbench

```text
bench [nodes <N>] [batch <N>]
```

各局面で新しい探索木を作り、対局と同じPV-MCTSの探索を、時間の制限なしで`nodes`回のシミュレーションまで行う。
`nodes`は1局面のシミュレーションの上限回数で、省略時は800、範囲は1〜4,294,967,295である。
`batch`は1回の推論に送る葉の数の上限で、省略時は256、範囲は1〜1,024である。
αβ探索の`bench`だけが受け付ける`depth`、`threads`、および`repetitions`は、`info string error: <語> requires --search alphabeta`の1行で拒否する。

評価にはネットを使わず、局面と着手の文字列のハッシュから方策と価値を決める試験用の評価器を使うので、ネットもGPUもない機械で動く。
局面の文字列は拡張SFENから手数の欄を除いた4欄、着手の文字列はUSIの着手の表記である。
探索木の容量とバッチの既定値は`USI_Hash`と`NnBatchSize`の既定値と同じで、引き分けの勝率は0.5、手を選ぶ式PUCTの係数と方策の温度は既定の値であり、セッションの`PolicyTemperature`は使わない。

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
各局面では、最善手、停止理由、および主変化（最善手から続く読み筋、`pv`）の行に続けて、`VerboseMoveStats`と同じ書式の根の要約と表（「根の候補手ごとの統計」の節）を出す。
停止理由は、上限回数に達したときと探索木の容量が尽きたときは`nodes`、根の勝敗が確定して上限より前に止まったときは`depth`である。
最後の行の前に、全局面のシミュレーション数と経過時間の合計、および毎秒のシミュレーション数を出す。
勝率を評価値（cp）へ換算する係数はセッションの設定に依存するので、評価値は出さない。

### nn-eval

```text
nn-eval out <パス>
```

固定の288局面をセッションの推論器で推論し、各局面の価値（手番側の勝率）と合法手ごとのlogitをJSONのファイルへ書き出す。
288局面は、初期局面、固定のシードのランダム対局から採った283局面、および手で組んだ4局面である。
出力は、ネットを学習した側（PyTorch）の出力と突き合わせて、推論の経路を検証するために使う（[ネットの出力の照合の手引き](alphazero-network-check.md)）。
`nn-eval`はMCTSで起動したminaseでだけ使え、`isready`で推論器を準備した後に受け付ける。
ネット、実行プロバイダ、バッチの大きさ、およびキャッシュの場所は、オプション`NnModel`、`NnBackend`、`NnBatchSize`、`NnCacheDir`の値を使い、推論は`NnBatchSize`の局面数ごとにまとめて行う。
αβ探索で起動したminaseでは`info string error: nn-eval requires --search mcts`を、推論器が準備されていなければ`info string error: nn-eval requires isready`を返す。
パスは`out`の後の語を1つの空白でつないだものであり、相対パスはエンジンの作業ディレクトリから解決し、既存のファイルは上書きする。
出力のJSONの形式は`crates/minase/src/diagnostics/nn_eval.rs`のdocコメントにある。

### nn-fixture

```text
nn-fixture out <パス>
```

`nn-eval`が使う288局面について、局面、入力の符号化、および合法手のラベルをJSON Linesのファイルへ書き出す。
出力は、リポジトリにコミットしている`crates/minase/tests/fixtures/nn-positions.jsonl`の再生成に使う。
規則の設定も`isready`も要らず、どちらの探索方式で起動したminaseでも実行できる。
出力の形式は`crates/minase/src/diagnostics/nn_fixture.rs`のdocコメントにある。

### random-play

```text
random-play [games <N>] [seed <S>] [game <K>] [max-ply <N>] [verify-all] [verbose]
```

ランダムな合法手で対局を進め、毎手、局面の不変条件と合法手の適用を検査する。
`games`は対局数（省略時は1）、`seed`は全局の乱数列を作る基本シード（省略時は時刻から作り、どちらの場合も出力に表示する）、`game`は単独で再現する1起算の局番号、`max-ply`は1局を打ち切る手数の上限（省略時は4,096）である。
`games`と`game`は同時に指定できない。
`verify-all`を付けると、毎手の全合法手を対局の複製へ適用して検査し、`verbose`を付けると各局の全手順を表示する。
規則は、最後に受け付けた`RuleSet`を使い、セッションの対局の局面は使わない。
違反を見つけたときは、`info string error: random-play invariant failure: <内容>`に続けて、規則、基本シード、局番号、手数、問題の着手、直前の局面のSFEN、および全手順を`info string`の行で出し、終了コード1で終わる。
使い方は[デバッグの手引き](debugging.md)にある。
