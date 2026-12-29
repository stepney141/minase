# XBoardでの人間対局に向けたCECP機能追加と文書整備の設計書

## 先に読む要約

本マイルストーンでは、対局画面ソフト（GUI）であるXBoardおよびWindows版のWinBoard（以下、両者を合わせてXBoard系GUIと呼ぶ）からエンジンの利用者がマウス操作で中将棋対局プログラムminaseと対局できるように、XBoard系GUIとエンジンが標準入出力で1行ずつ文字列をやり取りする通信規約CECP（Chess Engine Communication Protocol、XBoardプロトコルとも呼ぶ）の未実装機能を追加し、操作の手引きと既存の関連文書を整備する。
中将棋では獅子、角鷹、および飛鷲の3種の駒が1手の中で2回続けて動く2段階移動を持ち、隣接する相手駒を1歩目で取って2歩目で元の升へ戻る居喰いや、空の隣接升へ出て元の升へ戻るじっと（[chu-shogi.md](../rules/chu-shogi.md)第3条第13項、第14項）も1手として指せる。
しかし現在のminaseには、人間が盤上で駒をつかんだ（`lift`）ときに着手できる升や2段階移動の中間升を色分けしてGUIへ返し（`highlight`）、GUIに2歩目のクリック入力を促す仕組み（`feature highlight=1`）がないため、XBoard系GUI上でこれらの2段階移動をマウスだけで入力できない。
さらに、人間の誤操作を取り消したり思考中断後に遅れて届いたエンジンの手を打ち消したりする手戻し（1手戻す`undo`と2手戻す`remove`）や、思考中の深さ・評価値・読み筋を画面に出す思考出力（有効化する`post`と停止する`nopost`）にも対応していない。
加えて、エンジンが指した2段階移動を2行の`move`コマンドに分けて送る現在の送信形式では、XBoardが一時停止（Pause）中に1行分しか着手を保持しないために1歩目の捕獲が上書きされて消え、思考中断後には1行ごとに`undo`を返して直前の人間の手まで巻き戻してしまう。
そこで本マイルストーンでは、次の5つの変更を行う。第1にCECPの通信処理を別スレッドや実時間の待機なしに単体で検査できる状態機械と入出力の駆動部に分離し、第2にエンジンが送出する2段階移動を1行の`move`にまとめて送るように改める。第3に`lift`と`put`（駒を置いた通知）に応じて移動先・捕獲の中間升・成りの選択升・じっとを表す元の升の色を返すハイライト機能と、GUIからの指し手通知`usermove`における同一升の移動表記（例：`usermove e6e6`）によるじっとの受理を加える。第4にCECP側で保持した対局開始局面と指し手履歴を始めから適用し直す方式で`undo`と`remove`を実装し、第5に`post`と`nopost`で切り替わる思考出力を追加する。
あわせて、起動時に必須となる採用ルールの指定（`RuleSet`）と評価関数の重みファイル指定（`EvalFile`）およびエンジンの色分け表示を有効にするGUI側の3つの起動設定（GUI内蔵の合法手検査を切る`-testLegality false`、移動先の印を描く`-showTargetSquares true`、駒選択中の強調を有効にする`-highlightDragging true`）を解説する手引き`docs/guides/cecp-xboard.md`を新設し、`README.md`、デバッグの手引き、リリースの手引き、およびソースコード内の公開ドキュメント（英語rustdoc）を更新する。
完了条件は、追加した全コマンドと境界条件を検証するユニットテストを含むマージ前の全自動検査およびMarkdownリンク検査が通り、Linux上のXBoard 4.9.1実機で行う手動確認10項目（先後双方の特殊手入力、1行2段階着手の反映、一時停止、思考中断・強制着手・思考中終了、手戻し、思考出力と`nopost`切り替え、思考中の駒選択、エンジン間自動対局、棋譜ファイルの保存と再読み込み、および3通りのオプション指定）がすべて成立することである。

## 状態

状態は起案であり、2026年12月10日に起案した。
着手は利用者の指示を待つ。
起案時の先行実装調査とXBoard 4.9.1実機による予備確認は[XBoard 4.9.1の人間対局入力とCECP先行実装の調査](../research/xboard-4-9-1.md)にある。
いま詰まっている点はない。
次の一手は、利用者の着手指示を受けて作業用ブランチとworktreeを作成し、フェーズ1から実装を始めることである。

## 目的

[外部対局接続](archived/engine-connectivity.md)が完了した時点のCECPアダプター（`crates/minase/src/protocol/cecp.rs`）は、エンジン同士の自動対局と先行する中将棋エンジンHaChu（H. G. Muller作）との接続確認を目的として設計されており、人間がXBoard系GUIの盤面をクリックして対局するための機能を持っていなかった。
実際にXBoard 4.9.1で`minase --protocol cecp`を起動して確認すると、人間対エンジンの対局には次の4つの障壁がある（根拠のコード箇所と実機ログは[調査メモ](../research/xboard-4-9-1.md)の第1章から第3章にある）。

1. **マウス操作による2段階移動と特殊手の入力不能**：XBoardが内蔵する中将棋の規則は、獅子以外の駒で相手獅子を取った直後の1手だけ相手の獅子を取り返せない**先獅子**や成りの細則を知らないため、XBoard自身の合法手検査を有効にしたままだと合法な手をGUIに弾かれたり反則手を通されたりする。そのためGUI側の合法手検査を切る（`-testLegality false`）運用が必要になるが、エンジンが`feature highlight=1`を宣言して中間升をシアン色に指定しない状態では、人間が盤上で駒を動かした1歩目で即座に1回移動の手（1段階手）として確定してしまい、2回続けて動く手（2段階手）を入力できない。仮にGUI側の合法手検査を有効のまま残しても、XBoard内蔵の手生成が居喰い、じっと、角鷹、および飛鷲の2段階移動を中間升として扱わないため、やはり1歩目で確定して入力できない。
2. **手戻しの欠如と盤面同期ずれ**：現在のminaseは`undo`（1手戻し）と`remove`（人間の手番で直近のエンジン手と人間手の2手を戻す操作）に`Error (command not supported)`を返す。人間が誤クリックを取り消せないだけでなく、人間がエンジンの思考中に棋譜編集モード（Edit Game）へ入って思考を中断した際、入れ違いに届いたエンジンの着手をXBoardが`undo`で打ち消そうとしてもminaseが拒否し、XBoard側はそのエラーを無視して盤面を再送しないため、GUIとエンジンの内部盤面が食い違う。
3. **2行送信による一時停止と中断時の破綻**：現在のminaseは経由升で駒を取る2段階移動を`move e6d6,`と`move d6c6`の2行に分けて出力する。XBoard 4.9.1は一時停止（Pause）中にエンジンから届いた`move`行を単一の文字列バッファに1行分しか退避しないため、2行目が1行目を上書きして第1段階の捕獲が消える。また上記の思考中断後の遅着処理では、XBoardが2行を1手に結合するより前の段階で`move`行1行ごとに`undo`を送り返すため、2行形式の1手に対して`undo`が2回送られ、直前の人間の手まで余分に巻き戻される。
4. **思考出力と利用者向け手引きの不足**：`post`を受けても深さ、評価値、および最善の応手列である読み筋（principal variation、以下**PV**）を出さないため、XBoardのEngine Outputウィンドウが空のままになる。また、minase 3.0.0で評価関数NNUE（Efficiently Updatable Neural Network、差分更新可能な小型ニューラルネットワーク）の外部ファイル指定`EvalFile`が必須になった後、`README.md`と[デバッグの手引き](../guides/debugging.md)のXBoard起動例に`EvalFile`が含まれておらず、ハイライト有効化の必須設定を案内する文書もない。

本マイルストーンの目的は、探索部や評価関数、およびプロトコル非依存の対局状態機械`Engine`の契約を壊さずに上記のCECP機能と手引きを揃え、エンジンの利用者がXBoard系GUI上で支障なくminaseと中将棋を指せるようにすることである。

### 前提となる規則と用語

本書を読む上で前提となる中将棋の規則、CECPとXBoard系GUIの仕組み、およびminaseの内部構造の用語は次のとおりである。

#### 中将棋の規則と規則オプション

- **王駒、先獅子、および1段階手と2段階手**：王将、玉将、および醉象が成った太子を王駒と呼び、相手の王駒をすべて取るか詰ますと勝ちになる。将棋の慣習に従い、先手または後手のどちらか一方が1回駒を動かす最小単位を「1手」（チェス系用語では**1半手**、ply）と呼び、これと区別してチェスの思考出力が使う「先手と後手が1回ずつ指す往復1組」を指すときだけ**1全手**（1 full move＝2半手）と明記する。獅子（初期配置の麒麟が成った獅子を含む）、角鷹（龍馬の成駒）、および飛鷲（龍王の成駒）は、通常の1回だけの移動（**1段階手**）に加えて、1手（1半手）の中で2回続けて動く移動（**2段階手**）を行える。2段階手で1歩目に通る升を**中間升**（**経由升**とも呼ぶ）といい、(a)空の隣接升を経由して2歩先の升へ進む非捕獲の2歩移動（この手は経由升で盤面を変えないため、ハイライトでは2歩先の到達升だけを後述の移動色`Y`や捕獲色`R`に塗って直接1回の移動先クリックで入力させる）、(b)第1段階で隣接する相手駒を取って第2段階で別の升へ進む経由捕獲、(c)第1段階で隣接する相手駒を取ってから第2段階で元の升へ戻る**居喰い**、および(d)空の隣接升へ出て元の升へ戻る非捕獲手である**じっと**の4種類がある。これら2段階移動を持つ駒はいずれもそれ以上成らない。また、獅子以外の駒が相手の獅子を取った直後の1手に限り相手側による獅子の捕獲を禁じる規則（標準規則`lion-counter:protected`では取られる獅子に味方の利きすなわち「足」があるか価値ある駒の付け喰いでない場合に禁じ、`lion-counter:unconditional-non-lion`では足の有無を問わず禁じる。[chu-shogi.md](../rules/chu-shogi.md)第15条および第29条）を**先獅子**と呼ぶ。
- **任意成りと強制成り**：相手側の最奥4段を敵陣と呼ぶ。標準規則（`promotion:standard`、同第18条および第19条）では成れる着手はすべて成るか成らないかを選べる任意成りであり、最奥段へ進む歩兵も不成を選べる（不成を選んだ歩兵や香車は以後移動不能となって盤上に残るだけで、反則ではない）。一方、後述のローカルルール`deferred-pawn-last-rank-only`（敵陣突入時に不成を選んだ歩兵が最奥段へ進む成れる手）または`forced-last-rank-promotion`（歩兵や香車が最奥段へ進む成れる手）を有効にした場合に限り、成る手だけが合法で不成が規則違反（反則、すなわち不合法手）となる強制成りが生じる（同第30条）。
- **規則オプションとプリセット**：[chu-shogi.md](../rules/chu-shogi.md)第33条は、文献や対局場所によるルールの違いを、先獅子（キー`lion-counter`）、成り（`promotion`）、同一局面の反復すなわち千日手（`repetition`）、および駒枯れ（`exhaustion`）の4群それぞれから選ぶ選択肢と、追加の修飾規則からなる英語の規則オプションで表す。本書に関わる主な規則オプションは、可逆手が12手以上続いた下での4回目の同一局面で原則引き分けとしつつ一方の側がすべての手で王駒や他の駒を狙い続けていた場合（連続攻撃判定）はその攻撃側を負けとする`repetition:fourfold-draw`、過去の同一局面の2回目の出現自体を不合法手として禁じる`repetition:forbid-any`、4回目の出現となる着手を不合法手として禁じる`repetition:forbid-fourth`、詰みではなく最後の王駒を実際に取るまで終局しない`royal-capture-only`、ならびにHaChu由来の歩兵・香車の最奥段強制成りを定める`deferred-pawn-last-rank-only`および`forced-last-rank-promotion`（第30条）である。`RuleSet`オプションには、4群から1つずつ選んだ規則オプションと修飾規則を`+`で連結した列（例：`lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard`）または単独のプリセット名である`JCSA`（日本中将棋連盟、Japan Chu Shogi Associationの標準規則のうち先後どちらが手を変えるかを対局者の合議等に委ねる人間対局向けの千日手規定を、エンジンが単独で判定できる`repetition:fourfold-draw`に置き換えた`lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard`）か`lishogi`（オンライン対局サイトlishogiの規則`lion-counter:unconditional-non-lion+kirin-promotion-recapture+promotion:standard+lance-last-rank-rescue+repetition:fourfold-draw+exhaustion:immediate-bare-king+royal-capture-only`）を指定する。プリセットの後に、変える点だけを`+`で続ける差分指定（例：`lishogi+exhaustion:none`）も使える（[USIの独自拡張](../guides/usi-extensions.md#規則セットの書き方)）。

#### CECPとXBoard系GUIの用語

- **先手と後手の色対応**：中将棋の先手（先に指す側）はminase内部と将棋用の局面表記SFEN（Shogi Forsyth-Edwards Notation、チェスの1行局面表記FENを将棋向けに拡張した形式）では`Color::Black`（`b`）で表すが、チェスに由来するCECPでは先に指す側をWhite（`w`）、後に指す側をBlack（`b`）で表す。終局結果の通知も`1-0`が先手勝ち、`0-1`が後手勝ち、`1/2-1/2`が引き分けである。
- **升名、レグ、および指し手の接尾辞**：12×12盤のCECP升名は、先手から見て左端の12筋から右端の1筋へ英小文字`a`から`l`を、先手側の最下段（十二段目）から後手側の最奥段（一段目）へ10進数`1`から`12`を対応させて`e6`や`d10`のように書く。始点升と終点升をつないだ1区間（例：`e6d6`）を**レグ**（leg）と呼び、2段階移動は`e6d6,d6c6`のようにコンマで2レグをつなぐ。末尾の`+`は成り、`=`または接尾辞なしは不成を表す。また`@@@@`はCECPのパス（null move）表記であり、HaChuとminaseはエンジンが指すじっとの表記にこれを用い、XBoardでも手番中に相手側の時計をクリックすると`usermove @@@@`が送られる。
- **CECPの主な対話コマンド**：起動直後にGUIが送る`xboard`とプロトコル版数通知`protover 2`に対し、エンジンは対応機能を`feature 名前=値`の列で宣言して`feature done=1`で終え、GUIは各機能に`accepted`または`rejected`を返す。`option 名前=値`はエンジン固有設定、`memory`は探索中に一度調べた局面の結果を記憶する置換表のメモリ上限（MiB）、`cores`は探索スレッド数、`new`は初期局面からの新規対局開始、`variant chu`は中将棋の選択、`setboard <FEN>`は任意局面の設定である。`force`はエンジンが自動で応手せず双方の指し手を受け取るだけのモード（棋譜編集モードであるEdit Gameなどで使われ、XBoardは`undo`を送る前に必ず`force`を送る）、`go`は現在の手番をエンジンの担当にして思考を始めさせるコマンド、`usermove <指し手>`は人間または相手エンジンの指し手の通知、`?`は思考を即座に打ち切って着手を返させる指示、`ping <番号>`は先行コマンドの処理完了後に`pong <番号>`を返させる同期コマンド、`result <結果>`はGUIからの終局通知、`quit`はプロセス終了である。時間制御には持ち時間と加算を設定する`level`、1手固定秒数の`st`、最大探索深さの`sd`、および毎手のエンジン残り時間`time`と相手残り時間`otim`（いずれも1/100秒単位）がある。このほか、相手の手番中の先読み（ponder）の許可・禁止を伝える`hard`と`easy`、ヒント要求`hint`、引き分け提案`draw`、思考へのランダム性付与`random`、相手がコンピュータである通知`computer`と対局者名`name`がある。
- **COLORFENとハイライトの対話**：`feature highlight=1`を宣言したエンジンには、人間が駒を選択したときに`lift <升>`（XBoardは`lift`を送った瞬間、エンジンからの応答が届くまでの初期状態として一旦すべての升を着手可能マークで初期化＝仮の合法化を行い、選択解除時はエンジンへ何も通知しない）、移動先へ置いたときに`put <升>`（XBoardでは人間がCtrlキーを押しながら置いたとき「この升を中間升にして次のレグを続ける」指定として末尾にコンマを付けた`put <升>,`を送る）、選択中に赤色またはマゼンタ色の升へマウスカーソルが入ったときに`hover <升>`が届く。エンジンが`lift`に対して返す`highlight <COLORFEN>`の**COLORFEN**は、FENの盤面部と同じく段12から段1へ`/`で区切り、印のない連続升を10進数の数字、着手可能な升を大文字1文字の色コード（黄`Y`＝通常移動、赤`R`＝捕獲、シアン`C`＝次レグの入力が続く中間升、マゼンタ`M`＝成りと不成の選択ダイアログまたはマウスを動かすスイープ選択`-sweepPromotions`を出す升、青`B`＝エンジンが後から送る`choice`コマンドの文字で自動成りにさせる升）で表す文字列であり、エンジンが`Illegal move`を返したときはXBoardが直前の人間の着手を盤上で自動的に元の位置へ巻き戻す。
- **XBoard系GUIの画面操作、詰みスコア表示、および起動引数**：エンジンが先手（CECPのWhite）を受け持ち人間が後手を持つモードを`MachineWhite`、エンジンが後手（CECPのBlack）を受け持ち人間が先手を持つモードを`MachineBlack`、2つのエンジンを戦わせるモードを`TwoMachines`と呼ぶ。GUIメニューの`Pause`は対局時計と盤面更新を一時停止する操作、`Move Now`は思考中のエンジンへ`?`を送って即座に着手させる操作、`Retract Move`は人間の手番（着手する番）で直近2半手を戻す`remove`を送る操作、`Edit Game`はエンジンを`force`モードにして棋譜を前後にたどったり編集したりするモード（1半手戻るボタン`Backward`で`undo`を送る）、`Engine Output`はエンジンの読み筋を表示するサブウィンドウである。CECPの事実上の標準では`N`全手詰みを`100000 + N`、`N`全手詰まされを`-(100000 + N)`の評価値で送るとGUIが`#N`および`#-N`と表示する（なおXBoard 4.9.1は、`Engine Output`が開いている間または既定の`-hideThinkingFromHuman false`の間は常に`post`状態を維持し、`-hideThinkingFromHuman true`かつ`Engine Output`を閉じた状態のときだけメニューの`Show Thinking`と`Hide Thinking`で`post`と`nopost`を送る）。また成り選択のポップアップ画面では、XBoardが`Promote`（成る、`+`）と`Defer`（成らない、`=`）のボタンを、WinBoardが`YES`（成る、`+`）と`NO`（成らない、接尾辞なし）のボタンを出す。起動引数の`-firstOptions`は握手時に送る`option`のコンマ区切り一覧（XBoard 4.9.1には文字列型オプションの値を確保した領域を越えて書き込む不具合があるため、`RuleSet`には使わない。根拠は[調査メモ](../research/xboard-4-9-1.md)第3章にある）、`-firstInitString`は毎局の開始時に`new`の位置で送る初期化コマンド列、`-lpf`（load position file）と`-spf`（save position file）は開始局面のFEN読み込みと終局局面のFEN保存、`-lgf`（load game file）はチェス系標準の棋譜保存形式であるPGN（Portable Game Notation）ファイルの読み込み、`-debugMode true -nameOfDebugFile <パス>`（短縮形`-debug`）はGUI側の通信ログ保存である。

#### minaseの内部構造と開発規約の用語

- **2つのクレートとプロトコル境界**：`minase-core`は盤面`Position`、正準指し手`Move`、合法手生成、指し手と局面の文字列表記（`notation::sfen`、`notation::usi`、`notation::cecp`）、および規則適用と終局裁定を担う審判層`Game`を提供するライブラリクレートである。`minase`クレートは探索器`Searcher`、プロトコル非依存の対局状態機械`Engine`（対局開始待ち`AwaitingStart`、対局中`InGame`、終局済み`Finished`の3状態と、現局に適用中のactive規則および次局から適用するpending規則を管理し、`EngineCommand`を受けて`EngineReply`を返す）、将棋の標準通信規約であるUSI（Universal Shogi Interface）のアダプター`UsiProtocol`、CECPアダプター`CecpProtocol`、および自己対局による棋力測定ハーネス（`crates/minase/src/harness/`）を持つ。
- **正準`Move`表現**：`Move`（`{ from, mid, to, promote }`）では、経由升で相手駒を取る2段階移動だけが`mid: Some(経由升)`を持ち、空升を経由する2歩移動や元の升へ戻る非捕獲手であるじっとは`mid: None`に正規化される（設計判断の記録であるArchitecture Decision Record、以下**ADR**：[正準形のADR](../adr/represent-moves-in-canonical-form.md)）。正準じっとは`from == to`、`mid: None`、`promote: false`で表され、居喰いは`from == to`、`mid: Some(捕獲升)`、`promote: false`で表される。
- **探索イベントと評価値の帯**：`Searcher`は置換表とhistory表（探索中の手の順序付けに使う統計表）および`EvalFile`から読み込んだNNUEを保持し、探索の開始時に局面と反復履歴の複製である`SearchSnapshot`と停止条件`SearchLimits`を受け取ってバックグラウンドまたは呼び出し元で探索を走らせる。反復深化で各深さが完了するたびに進捗通知`SearchEvent::Progress`（経過時間、訪問ノード数、および候補手の読み筋`PvLine`）を、終了時に完了通知`SearchEvent::Finished`（最善手、評価値、完了深さ、および強制打ち切りの時間上限で途中打ち切りした際の下界評価値`partial_score`）を返す。評価値は根の手番側から見たセンチポーン（cp）整数であり、絶対値が`MATE_THRESHOLD`（最大探索深さ256半手ぶん確保した`MATE - 256 = 29,744`、`MATE = 30,000`）以上の範囲を強制勝敗までの半手数を表す**詰み帯**、そのすぐ内側の範囲を経路依存の反復勝敗を表す**反復勝敗帯**と呼ぶ。中将棋では王手放置が反則でないため、minaseの探索器は最後の王駒を実際に捕獲した局面で`MATE - d`（`d`は根からの半手数）を付ける（たとえば次の1半手で詰ます手でも「詰ます1半手＋相手の最後の1半手＋王駒捕獲の1半手」で`d = 3`となるため、USIの`score_text`でも捕獲までの余分な2半手を引いた`d - 2`を詰み手数としている）。
- **駆動経路と開発規約**：実バイナリは標準入力を専用スレッドで読み、`CecpProtocol::run_channel`がチャネル経由で入力と探索完了を並行処理する一方、あらかじめ用意した入力行の列を順に与えて検査する逐次テスト用の`Protocol::run`は1行ずつ逐次処理する。`--io-log <パス>`はエンジン側が送受信した全行を経過ミリ秒つきで記録する起動引数である。本リポジトリのコミット件名はConventional Commits形式の種別（挙動を変えない構造整理`refactor`、機能追加`feat`、文書変更`docs`など）で始め、探索結果を変えない種別のコミットでは固定局面集を一定条件で探索する診断コマンド`bench`の出力が変わらないことを検査する。また、テストの決定性を損なう時計読み取りや待機関数（`recv_timeout`など）が許可一覧`scripts/ci/clock_exceptions.tsv`の外に増えないこと（`check_clock_exceptions.py`）、最小対応Rust版（MSRV）でビルドできること（`check_msrv.sh`）、本番コードに`#[cfg(test)]`が混入しないこと（`check_cfg_test.py`）、Python製のAlphaZero学習器の厳格テスト（`tests.strict_run`）とMarkdownリンク検査（`check_doc_links.py`）が通ること、およびMarkdown文書をGeminiによる推敲に通すことを規約としている。さらにコーディングポリシーとして、不正入力や未設定状態を暗黙の既定値や別解釈でごまかさず即座に明確なエラーを返すこと（フォールバック禁止）を原則とする。

## 適用範囲

本マイルストーンでは、次の作業を行う。

- `crates/minase-core/src/notation/cecp.rs`から、既存のCECP升名解析ロジックを後方互換性を保ったまま公開関数`parse_square`として新たに公開し、単体テストにある「じっとに単一レグの綴りはない」という事実誤認のコメントを正す。`cecp::parse`および`cecp::legs`の既存のシグネチャと入出力契約は変更しない。
- `crates/minase/src/protocol/cecp.rs`（必要に応じて`crates/minase/src/protocol/cecp/`配下の子モジュールへ分割）を、スレッドを起動しない状態機械メソッド（待機中の行処理、探索中の行処理、探索イベント処理、探索破棄）とチャネル駆動部（`run_channel`および逐次テスト用の`Protocol::run`）に分離する。`recv_timeout`の所属関数が変わる場合は、`scripts/ci/clock_exceptions.tsv`を同じコミットで更新する。
- エンジンが指す2段階移動の送信形式を、2行の`move`から1行のコンマ区切り形式`move <第1レグ>,<第2レグ>[+]`へ変更する。対局ハーネスのCECP受信処理（`crates/minase/src/harness/engine/cecp.rs`）が1行形式と2行形式の双方を受理することをユニットテストで固定する。
- `protover`の応答に`feature highlight=1`を加え、`lift <升>`、`put <升>`（Ctrl押下時の末尾コンマつきを含む）、および`hover <升>`を実装する。あわせて、CECPアダプターの`usermove`入口で接尾辞のない同一升1レグ`<升><升>`をその升の駒による正準じっととして受理する。
- `CecpProtocol`内に開始局面（`new`の初期局面または最後に受理した`setboard`の開始局面情報`SetupPosition`）と受理済み着手列を保持し、`undo`（`Force`モードでの1手戻し）と`remove`（2手一括戻し）を実装する。
- `post`と`nopost`による思考出力の切り替えを実装し、`SearchEvent::Progress`およびより深い完了結果に対してCECP標準の5欄形式`<深さ> <評価値> <センチ秒> <ノード数> <PV>`を出力する。
- 新規手引き`docs/guides/cecp-xboard.md`を作成して`docs/guides/README.md`へ登録し、`README.md`、`docs/guides/debugging.md`、`docs/guides/release.md`、ならびに`crates/minase-core/src/notation/cecp.rs`と`crates/minase/src/protocol/cecp.rs`の英語rustdocを更新する。完了時には設計判断をADRとして記録する。

次の項目は対象外とする。

- **検討モード（`analyze`、`exit`、`.`）**：人間が自由に局面を動かしながらエンジンに時間無制限で読み筋を出させ続けるCECPの検討モードは実装せず、`feature analyze=0`と`Error (command not supported): analyze`を維持する。人間の対局成立には不要であり、状態機械の分離を終えておけば、需要が生じた時点で既存の遷移表を書き直さずに別計画で追加できる。
- **評価値による任意投了（`ResignValue`と`resign`）**：USIアダプターが持つ投了閾値オプション`ResignValue`（既定20,000 cp）は詰まされる読みが出た局面でしか発火せず（[投了のADR](../adr/decide-resignation-in-the-usi-layer.md)）、CECPでは審判層による終局まで数手で到達するうえ、[棋力測定での投了無効化のADR](../adr/disable-resignation-in-strength-measurements.md)がCECPエンジンへ閾値を送らない前提を置いているため公開しない。
- **`DrawValueBlack`、`DrawValueWhite`、および`ByoyomiMargin`のCECP公開**：USIにある先後別の千日手引き分け評価値`DrawValueBlack`・`DrawValueWhite`は、内部の`Black`と`White`がCECPの`White`と`Black`と逆であり、そのまま公開するとGUIの表示色と名前が逆転する。また秒読みの安全余裕を設定する`ByoyomiMargin`は、CECPの時間制御が秒読みを持たないため作用しない。
- **先読み（`hard`と`easy`によるponder）、ヒント（`hint`）、引き分け提案（`draw`）、およびMultiPV（複数候補手の同時表示）**：現行どおり`hard`、`easy`、`hint`、`draw`は無応答で無視し、`feature draw=0`を維持し、`MultiPV`オプションも宣言しない。
- **`RuleSet`オプションの型変更や文法の変更**：`feature option="RuleSet -string "`と、規則オプションを`+`で連結する文法（`FromStr for Rules`）を維持する。XBoard 4.9.1には、`-firstOptions`やEngine Settingsダイアログから受け取った文字列型オプションの値を保持する際に、確保した領域を越えて書き込む不具合があるため、`RuleSet`は`-firstInitString`で渡すよう手引きで案内して対応する。
- **時計の制限検査の変更**：minaseの探索制限検査（`SearchLimits::new`）は、持ち時間制で秒読みも1手固定時間（`st`）もない探索では時間配分の補正のために相手の残り時間（`otim`）を必須としており、`time`だけが届いて`otim`が一度も届いていない場合はエラーにする。先行するチェス変種対局管理ツールcutechessやXBoardは通常対局で必ず`time`と`otim`を対で送るため（[調査メモ](../research/xboard-4-9-1.md)第3章）、`otim`が未着のときに`level`の初期持ち時間で補う変更はフォールバック禁止方針に反するので行わない。
- **CECPからのPolicy-Value型モンテカルロ木探索（PV-MCTS）利用と詰み探索**：`--search mcts`のUSI限定は変更しない。

## 依存関係

盤面、合法手生成、正準`Move`、拡張SFEN、CECP指し手表記、および審判層`Game`は`minase-core`の公開APIと[chu-shogi.md](../rules/chu-shogi.md)第17版が定める。
プロトコル非依存の対局状態機械`Engine`のライフサイクル（`AwaitingStart`、`InGame`、`Finished`）と規則の遅延確定（active規則とpending規則）は、`crates/minase/src/protocol/engine.rs`、[初回局面設定での規則確定のADR](../adr/commit-pending-rules-on-first-position.md)、および[探索をプロトコルモジュールから直接呼ぶADR](../adr/call-search-from-protocol-modules.md)が定める。
テストの層、実時間待機の禁止、および本番コードからの`#[cfg(test)]`排除は、[テストの手引き](../guides/testing-minase-rules.md)、[規範文書から期待値を導くADR](../adr/derive-test-expectations-from-normative-documents.md)、および[試験専用コード分離の検査のADR](../adr/enforce-the-test-only-code-rule-with-a-source-check.md)に従う。
公開クレートの英語rustdocは[英語rustdocのADR](../adr/write-public-rustdoc-in-english-and-hide-internal-modules.md)に従う。
従う教訓は、[外部入力でパニックしない](../lessons/no-panic-on-external-input.md)、[エラーを文字列へ失わない](../lessons/typed-errors-over-strings.md)、[テストは判断のある段で、その段の入力で検査する](../lessons/test-each-decision-at-the-stage-that-makes-it.md)、[探索のテストは学習済みの埋め込みネットに依存させない](../lessons/search-tests-use-a-fixed-net.md)、[回帰テストは修正を外して失敗を確認する](../lessons/confirm-regression-test-fails-without-fix.md)、[xboardの-autoflagは値を取らない](../lessons/xboard-autoflag-argtrue.md)、[参照実装の手元の複製は未コミットの改変を確認してから引用する](../lessons/verify-reference-checkout-is-pristine.md)、および[文書の引用には版を固定した出所と元のライセンスを書く](../lessons/cite-quotes-with-pinned-source-and-license.md)である。

過去の[外部対局接続](archived/engine-connectivity.md)では人間との対局をブラウザGUIに任せる理由でCECPの`highlight`と`undo`・`remove`を対象外としたが、デスクトップの標準対局GUIであるXBoard系GUIでも人間がminaseと対局できるようにする利用者の決定（2026年12月10日の本計画起案指示）に基づき、本マイルストーンでこれらを実装する。

## 設計判断

| 項目 | 採る方式と理由 | 棄却した代案と理由 |
|---|---|---|
| XBoard系GUIでの人間対局対応（利用者の決定、2026年12月10日） | [外部対局接続](archived/engine-connectivity.md)で対象外としていた`feature highlight=1`、`undo`・`remove`、`post`・`nopost`、およびXBoard向け手引きを実装・整備し、デスクトップのXBoard系GUI単体で人間がminaseと対局できるようにする。 | 自作Webアプリ（`minase-gui`および`minase-chushogi-wasm`）だけに人間対局を限定してCECPをエンジン間対局専用にとどめる従来の案は、既存のXBoard系GUI環境で対局したいエンジンの利用者の需要を満たせないため採らない。 |
| 状態機械とスレッド駆動・資源準備の分離 | `CecpProtocol`を`UsiProtocol`と同様に、スレッドを起動せず出力を書き込んで次の動作指示を返す状態機械と、`Searcher::prepare`・`Searcher::start`およびチャネル受信を回す駆動部に分離する。探索開始時および`new`受信時のネット・置換表・history表の準備（`prepare_network`）は、`new`の規則確定や探索制限検査と切り分けて駆動部側（または準備完了済みを前提に呼べる内部遷移）へ分離する。これにより、`new`と`setboard`→`go`でネットを準備する既存の外部契約（[history表確保時期のADR](../adr/archive/carry-histories-within-a-game-and-allocate-them-when-the-native-searcher-is-prepared.md)）を一切変えずに、状態機械のユニットテストからNNUE読み込みも探索スレッドもなしで探索中状態・`new`後の手戻し・合成進捗イベントを即座に検査できる。 | 現行構造のままコマンドを追加する案は、待機時の行処理（`handle_idle_line`）と`new`処理（`handle_new`）が内部でネットワーク準備（`prepare_network`）と探索スレッド起動を直結させ逐次実行の`Protocol::run`が進捗を読み飛ばすため、[テストの手引き](../guides/testing-minase-rules.md)の「判断のある段で検査する」に反し不要な探索資源をテストへ要求するので採らない。 |
| エンジンが送出する2段階移動の1行送信とCECP仕様との差 | エンジンが指した2段階移動（`mid: Some(_)`）の出力を、CECP仕様書が定める2行形式（`move <第1レグ>,`＋`move <第2レグ>`）から、XBoard 4.9.1（および同じ`backend.c`を共有するWinBoard 4.9.1）の1行複合手受信分岐（GUI内蔵定跡やエンジンから1行でコンマ区切りの複数レグ手を受けたときに内部で各レグへ分解して適用する処理）に合わせた1行形式`move <第1レグ>,<第2レグ>[+]`へ意図的に変更する。じっとの`move @@@@`と公開関数`cecp::legs`の戻り値は変えない。XBoard 4.9.1では2行形式だと一時停止中に第1レグが上書きで消え、思考中断後の遅着では二重の`undo`が生じる一方、1行形式なら両経路とも2行形式と同一の内部表現で1手として処理され、minaseの対局ハーネスも末尾コンマ時のみ次行を連結する実装のため1行形式をそのまま読める（[調査メモ](../research/xboard-4-9-1.md)第2章）。この仕様書との意図的な差異と検証済みクライアント（XBoard/WinBoard 4.9.1およびminase対局ハーネス）はrustdocと手引きに明記し、未検証の他CECPクライアントでの2段階移動受信は保証対象外とする。 | 2行形式を残して制限を手引きに書く案は、XBoardで人間が一時停止ボタンを押すだけで競合なしに棋譜が壊れるため採らない。オプションで1行と2行を切り替える案も、中将棋を扱う主要なCECPクライアントがXBoard系GUIとminaseハーネスに限られ使われない分岐を増やすため採らない。 |
| ハイライトの色優先順位と空升経由の扱い | 1回目の`lift <升>`では`Engine::game().legal_moves()`（`repetition:forbid-any`および`repetition:forbid-fourth`の反復禁止手を除いた合法手集合）のうち`from == 升`の手から、対象升ごとに`C`（経由捕獲の中間升）＞`M`（成る手がある到達升）＞`R`（相手駒を取る到達升）＞`Y`（空升への到達升またはじっとの自升）の優先順位で塗る。XBoardはシアン`C`の中間升を1回クリックした後にその中間升自身をもう一度クリックすると1段階手として送信するため、「取って止まる1段階手」と「取ってさらに進む2段階手」が重なる升を`C`1色で兼ねられる。また`Move.mid`は相手駒がある経由升だけで`Some`になるため空升は`C`にならない。 | 空升を経由する2歩移動やじっとでも空升を`C`に塗る案は、XBoardの2段階移動送信関数がチェス変種（チェス960）で王を味方ルークの升へ重ねて入城（キャスリング）させる処理と同じ条件式を流用しており、後手番の駒が空升を中間升にするとその入城用の座標変換へ誤って入って壊れた文字列を送る不具合がある（[調査メモ](../research/xboard-4-9-1.md)第1章）ため採らない。 |
| じっとのマウス入力と表記層の境界 | じっとが合法な駒の1回目の`lift`でその駒自身の升を`Y`に塗り、2回目の同升クリックでXBoardが送る接尾辞なしの同一升1レグ`usermove <升><升>`を、CECPアダプターの`usermove`入口でその升の駒による正準じっとへ変換する（移動元の升自身が`Y`の間は同じ升の再クリックが選択解除ではなくじっと確定になるため、選択を取り消すときは別の自駒をクリックして持ち替える旨を手引きに明記する）。時計クリックによる`usermove @@@@`と往復2レグ`usermove e6f6,f6e6`も引き続き受理し、エンジンが送出する出力は`move @@@@`を維持する（XBoardはエンジンが送出する`move e6e6`を拒否するため）。単一升名の解析は既存の`parse_square_prefix`をラップする形で`minase_core::notation::cecp::parse_square`として新たに公開する。 | `minase_core::notation::cecp::parse`自体で同一升1レグを受理する案は、破壊的変更になるうえ、対局ハーネスの審判が外部エンジンの非標準な`move e6e6`出力まで合法と認めてしまうため採らない。じっとの入力を時計クリックの`@@@@`に限る案も、盤上にじっと可能な駒が複数あるときに動かす駒を選べず、`repetition:fourfold-draw`の連続攻撃判定（動かした駒が相手駒を狙っているかの判定）で意図した駒を指定できないため採らない。 |
| 強制成りの扱い | 成れる合法手が存在する到達升は任意成り（`promotion:standard`など）と強制成り（`deferred-pawn-last-rank-only`・`forced-last-rank-promotion`の最奥段など）の区別なくすべて`M`で塗り（XBoardには強制成り専用の通常色コードがなく、`Y`や`R`を塗ると成り選択を出さず常に接尾辞なしの不成手として確定・送信してしまうため）、強制成りの升に対してダイアログ等で人間が不成（`=`または接尾辞なし）や不正な接尾辞（WinBoardの成りダイアログに出る「King」ボタンの`k`など）を選んだ場合は`Illegal move: <表記>`で拒否してXBoard側（対局中および`Edit Game`中の双方）で指し手を巻き戻させる。 | HaChuのように接尾辞なしの強制成りをエンジン内部だけで黙って成りに読み替える案は、フォールバック禁止方針に反するうえ、GUI側の盤面が成らない駒のまま残ってエンジン内部の盤面と食い違うため採らない。青`B`と`choice +`を使う案も、CECP仕様外の用法で1回の選択につき1文字しか指定できず盤操作が止まる危険があるため採らない。 |
| 探索中および非手番時の`lift` | 合法手がない駒、空升、手番でない側の駒、対局中（`InGame`）でない状態、およびエンジンの探索中に届いた正当な升名の`lift`には、探索を止めずに即座に全升空の`highlight 12/12/12/12/12/12/12/12/12/12/12/12`を返し、保持していた選択状態を消去する。XBoardは`lift`送信時に全升を仮に合法化するため、全升空の`highlight`を返すことで無印升への誤着手をGUI側で抑止させる。 | 無応答にする案は仮の合法化が残って任意の升へのクリックが通るため採らない。探索完了後まで応答を遅延する案は、XBoardが選択解除をエンジンへ通知しないため、すでに選択を外した駒の古い印が後から盤面に描かれてしまうので採らない。 |
| 手戻し（`undo`と`remove`）の実装場所と`setboard`再同期・`result`後の境界 | `Engine`および`EngineCommand`は変更せず、`CecpProtocol`が最後に受理した開始局面（`SetupPosition`）と受理済み正準`Move`列を保持する。手戻し時は現局のactive規則（`engine.active_rules()`）で新しい`Engine`を作って残す着手列まで`SetPosition`で再生し、元のpending規則（`engine.pending_rules()`）を`SetRules`で戻してから交換する。置換表とhistory表はそのまま保持する。なお、XBoardがエンジンから送出された`@@@@`（じっと）をまたいで`Backward`を行う際は`undo`ではなく途中の`setboard`と以後の着手再送を送るため、その経路では`setboard`時点からの履歴に置き換わりそれ以前の反復履歴・先獅子・成り保留が失われる制約を手引きに明記する。また`result`による終局通知後は1手以上`undo`して未決着局面へ戻してから指し継ぐ運用とし、0手戻しのまま終局局面から指し継ぐ操作は対象外として手引きに明記する。 | `EngineCommand::Undo`を追加する案は、全着手列を毎手受け取るUSI側に不要な履歴維持と公開列挙型の破壊的変更を持ち込むため採らない。毎手`Game`全体の複製を積む案も反復履歴ごとのコピーが生じるため採らない。 |
| 思考出力の評価値と詰み換算・途中結果の扱い | `post`で思考出力を有効、`nopost`で無効（初期値は無効）とし、探索中の切り替えも即時反映する。出力行は`<深さ> <評価値> <センチ秒> <ノード数> <PV>`の5欄とし、評価値はエンジン視点（根の手番側有利が正）とする。詰み帯（`|score| >= MATE_THRESHOLD`、王駒捕獲および合法手なしによる強制勝敗を表す帯）では、上記のとおり王駒捕獲までの余分な2半手を引いたUSIの`score_text`と同じ`plies = max(d - 2, 0)`（`d = MATE - |score|`）を表示上の詰み半手数とし、CECPの`#N`表示が求める先後1組の全手数へ切り上げた`N = max(1, (plies + 1) / 2)`を用いて勝ちを`100000 + N`、負けを`-(100000 + N)`に変換する。強制打ち切りの時間上限での途中結果を採用した完了イベント（`partial_score.is_some()`）では、`lines[0].moves`が途中反復のPVに差し替わって完了深さの評価値と対応しなくなるため、最終思考行は出力せず`move`のみを出力する。PV内の2段階移動表記は`move`と同じコンマ区切り`cecp::legs(mv).concat()`とする。 | `plies == 0`を`±100000`にする案は進行中局面で`#0`表示になり不自然なため採らず、規則`royal-capture-only`の有無で換算式を分岐する案もUSIと手数が食い違うため採らない。`partial_score.is_some()`で最終思考行を出す案は完了反復の評価値と途中反復のPVが混ざるため採らない。またPVだけ`e6d6-c6`のようなハイフン区切りに変える案は、CECPの座標表記とXBoardのSAN（Standard Algebraic Notation、標準代数式棋譜表記）／座標混在パーサへの依存を増やす割に対局成立に影響しないため採らない。 |
| 実機完了条件の対象GUI | 自動テストに加えて、手元のLinux環境にあるXBoard 4.9.1実機での手動確認10項目の全通過を完了条件とする。WinBoardはXBoardと同じ`backend.c`の共通処理を共有していることをソースで確認済みであり、WinBoard固有の差分（`/`始まりの引数、Show Target Squaresのメニュー項目不在、成りダイアログのNOボタンが接尾辞なしを送る点とKingボタンの存在）はユニットテストの入力事例と手引きの記述でカバーし、Windows実機での手動実行自体は完了条件に含めない。 | WinBoard実機での手動確認も完了条件に入れる案は、手元のLinux開発環境に公式WinBoard配布物がなく、途中で緩められない完了条件に未整備の外部環境依存を持ち込むことになるため採らない。 |

## 各論

### 状態機械の分離と探索中のコマンド分類

`CecpProtocol`のコマンド処理を、スレッドやチャネルに依存しない状態機械メソッド群と、実際に`Searcher::start`で探索スレッドを起動してチャネルからイベントを受け取る駆動部（`run_channel`および`Protocol::run`）へ分離する。外部への公開メソッドは既存の`CecpProtocol::new`、`Default`、`run_channel`、および`Protocol::run`を保ちつつ、ユニットテストから状態機械メソッドへ合成した`SearchEvent`とコマンド行を直接投入できる構成とする。

1. 待機中の行処理：探索が走っていない状態で1行を受け取り、`output`へ応答を書き出して次の動作（継続、ネット準備＋初期局面設定要求、ネット準備＋探索開始要求、終了）を返す。探索開始要求には`SearchSnapshot`、`SearchLimits`、および`search_id`を含める（PVの文字列化に使う`cecp::legs`は局面を必要としないため`Position`の複製は持たない）。状態機械自身は`Searcher::prepare`もスレッド起動も呼ばず駆動部に委ねることで、探索資源なしのユニットテストが準備済みの仮状態または`setboard`経由で全分岐を直接検査できるようにする（駆動部が`prepare`に失敗したときの`tellusererror`出力とエラー終了契約は現行と同一に保つ）。
2. 探索中の行処理：探索実行中に届いた1行を次の4種類に振り分ける。
   - **即時処理（探索を継続）**：`lift`（引数検査のうえ、正当な升名なら選択状態を消して全升空の`highlight`を即答、不正なら`Error (invalid command): lift`）、`put`（引数検査のうえ選択状態を消去、不正なら`Error (invalid command): put`）、`hover`（無視）、`post`（思考出力フラグを真）、`nopost`（思考出力フラグを偽）、および既存の無視コマンド（`easy`、`hard`、`hint`、`draw`、`random`、`computer`、`name`、`accepted`、`xboard`）。
   - **停止して着手（`?`）**：実行中の探索へ停止を要求し、完了イベントで返る最善手を通常どおり適用して`move`を出力する。
   - **破棄して保留行列へ追加（`force`、`result`、`new`、`quit`）**：これら4コマンドはいずれも進行中の思考の着手を不要にするため、当該コマンド行を保留待ち行列の**末尾**へ追加（`push_back`）したうえで直ちに実行中の探索へ停止・結果破棄を要求する。`Searcher`を回収した後は保留待ち行列を先頭から到着順（FIFO）に処理するため、たとえば探索中に`option RuleSet=lishogi`に続けて`new`が届いた場合も、現行どおり先に`option`が処理されてから`new`が新しい規則で始まる。
   - **待ち行列への保留（上記以外のすべてのコマンド）**：`ping`、`usermove`、`go`、`undo`、`remove`、`setboard`、`time`、`otim`、`level`、`st`、`sd`、`option`、`memory`、`cores`、`protover`、`variant`、`rejected`、`analyze`、および未知コマンドはすべて保留待ち行列の末尾へ積み、探索が完了して`move`（および終局なら結果行）を出力した後に到着順で処理する。これにより「着手の送出より後に`pong`を返す」というCECPの`ping`同期規約を保つ。
3. 探索イベント処理：`SearchEvent::Progress`と`SearchEvent::Finished`（駆動部がスレッド終了後に回収した`Searcher`を伴う）を処理する。`search_id`が現在の探索と一致しないイベントは無視する。

### ハイライトとじっと入力の仕様

#### 升名の解析（`minase_core::notation::cecp::parse_square`）

`crates/minase-core/src/notation/cecp.rs`に`pub fn parse_square(input: &str) -> Option<Square>`を追加する。実装は既存の`parse_square_prefix`を呼び出し、残り文字列が空のときだけ`Some(square)`を返す薄いラッパーとすることで、`parse_leg`における`InvalidSquare`と`MalformedLeg`のエラー分類をそのまま維持する。

#### `lift`、`put`、`hover`の状態遷移と応答

`CecpProtocol`はハイライト用の選択状態として、`lifted: Option<Square>`（1回目の`lift`で選択された自駒の升）と`intermediate: Option<(Square, Square)>`（`(元の升, putされた中間升)`）を保持する。この2つの状態は、`usermove`の受理、エンジン着手の適用、`new`、`setboard`の受理、`undo`、`remove`、`result`、および探索開始時に消去する。

XBoardは、人間がシアン`C`の中間升でマウスボタンを離すと、第1段階の配置通知`put <中間升>`に続けて第2段階の移動先を問い合わせるための`lift <中間升>`を自動的に連続送信する実装になっている（[調査メモ](../research/xboard-4-9-1.md)第1章）。また第2段階の`highlight`で中間升自身が無印になっていても、人間がその中間升をもう一度クリックしたときだけはXBoard自身の特別分岐が合法手検査を免除して第2段階を取り消し、1段階手`usermove <移動元><中間升>`を送信する。たとえば6段目の`e6`に先手の獅子、`d6`に後手の歩兵があり、同段の他の升が空升で敵駒の利きもない局面に注目すると、6段目の左から`a6`・`b6`の2升が無印、`c6`が2歩移動の黄`Y`、`d6`が経由捕獲の中間升シアン`C`、`e6`がじっとの黄`Y`、`f6`・`g6`が1歩・2歩移動の黄`Y`、`h6`〜`l6`の5升が無印（`2YCYYY5`、計12升）となり、人間が`d6`へ進める往復は次のとおりになる。

```text
GUI  -> エンジン : lift e6             （人間がe6の獅子をつかむ → lifted = Some(e6)）
エンジン -> GUI  : highlight .../2YCYYY5/... （c6を黄Y、d6をシアンC、じっとのe6と空升f6・g6を黄Yで返す。2+1+1+3+5=12升）
GUI  -> エンジン : put d6              （人間がシアン升d6で離す → intermediate = Some((e6, d6))、応答なし）
GUI  -> エンジン : lift d6             （XBoardが第2段階の候補問い合わせとして直後に連続送信 → 第2レグの色を返す）
エンジン -> GUI  : highlight .../2Y1RY6/... （c6を黄Y、d6自身は無印の1空升、居喰いの元升e6を赤R、隣接空升f6を黄Y、残り6空升。2+1+1+1+1+6=12升）
GUI  -> エンジン : put c6              （c6クリックならusermove e6d6,d6c6。e6なら居喰いe6d6,d6e6。無印のd6再クリックでもXBoard特例でusermove e6d6が送られ受理される）
GUI  -> エンジン : usermove e6d6,d6c6
```

各コマンドの厳密な規則は次のとおりとする。

- `hover`：引数の有無を問わず何も出力せず、状態も変えない。
- `put`：空白区切りの第2語を取り、末尾に`,`が1つ付いていれば取り除いたうえで升名として解析する（Ctrlキー押下時の`put d6,`に対応）。第2語がない場合または升名として不正な場合は選択状態を消去して`Error (invalid command): put`を返す。正当な升名`sq`であれば応答は出さず、現在が待機中・`InGame`であり、かつ`lifted == Some(from)`で`Engine::game().legal_moves()`に`mv.from == from && mv.mid == Some(sq)`を満たす手が存在するときだけ`intermediate = Some((from, sq))`を記録し、それ以外では`lifted`と`intermediate`をともに`None`にする。
- `lift`：空白区切りの第2語を升名として解析し、欠落または不正なら選択状態を消去して`Error (invalid command): lift`を返す。正当な升名`sq`に対しては、以下の条件で`highlight <COLORFEN>`を1行返す。
  1. 探索中、`self.engine`が未設定（`RuleSet`未設定）、または`Engine::lifecycle() != EngineLifecycle::InGame`のとき：`lifted`と`intermediate`を`None`にし、全升空の`highlight 12/12/12/12/12/12/12/12/12/12/12/12`を返す。`RuleSet`未設定時でも`Error (required option RuleSet is not set)`ではなく全升空の`highlight`を返す（GUIのマウス操作に対する描画応答であり対局状態を変更しないため）。
  2. 第2レグのハイライト：`intermediate == Some((from, mid))`かつ`sq == mid`のとき、`intermediate`と`lifted`を消費して`None`にし、`Engine::game().legal_moves()`のうち`mv.from == from && mv.mid == Some(mid)`を満たす手について到達升`mv.to`を塗る。`mv.to == from`（居喰い）または現局面で`mv.to`に駒がある場合は`R`、空升は`Y`とし、`mid`自身は無印のままCOLORFENを出力する。
  3. 第1レグのハイライト：上記以外では`intermediate = None`とし、現局面の`sq`に手番側の駒があり、`Engine::game().legal_moves()`に`mv.from == sq`の手が1つ以上あるかを調べる。該当する手がなければ`lifted = None`として全升空のCOLORFENを返す。1つ以上あれば`lifted = Some(sq)`を記録し、`mv.from == sq`の全合法手から各升の色を次の優先順位で決定してCOLORFENを出力する。
     - `mv.mid == Some(x)`がある升`x`は`C`。
     - 上記以外で、`mv.mid.is_none()`かつ`mv.to == x`かつ`mv.promote`である手がある升`x`は`M`。
     - 上記以外で、`mv.mid.is_none()`かつ`mv.to == x`であり、現局面で`x`に相手駒がある升`x`は`R`。
     - 上記以外で、`mv.mid.is_none()`かつ`mv.to == x`である升`x`（空升への移動、および`x == sq`である正準じっと）は`Y`。

COLORFENの生成は、内部`rank`を`11`（段12）から`0`（段1）へ降順に、各段の内部`file`を`0`（筋`a`）から`11`（筋`l`）へ昇順に走査し、無印の連続升数を10進数（1〜12）で圧縮し、段の間を`/`でつなぐ。

#### `usermove`におけるじっとと2段階移動の受理

`handle_usermove`は次の順で指し手文字列`move_text`を`Move`へ変換し、`EngineCommand::ApplyMove`へ渡す。

1. `move_text == "@@@@"`：現行どおり`representative_jitto`で合法な正準じっとのうち移動元の内部升番号（0〜143の通し番号）が最小の手を選ぶ。
2. 同一升1レグのじっと：`move_text`が`+`、`=`、`?`、`,`、`@`を含まず、先頭から升名`sq1`と残りの升名`sq2`に過不足なく分解でき、かつ`sq1 == sq2`である場合、`Move { from: sq1, mid: None, to: sq1, promote: false }`を作る。その升の駒にじっとが合法かどうか（駒種、隣接空升の有無、および反復禁止規則）は続く`EngineCommand::ApplyMove`が審判層で判定し、不合法なら通常どおり`Illegal move`または`Illegal move (repetition)`を返す。
3. その他：既存の`cecp::parse(position, move_text)`で解析する。

### エンジンが送出する2段階移動の1行送信

`apply_engine_move`で`EngineReply::Accepted`を受けた際、現行の`for leg in cecp::legs(best_move) { writeln!(output, "move {leg}")?; }`を`writeln!(output, "move {}", cecp::legs(best_move).concat())?`に置き換える。
これにより、1段階手は`move e4e5`や`move h6c11+`、経由捕獲を伴う2段階手は`move g6h6,h6i6`、居喰いは`move g7h8,h8g7`、じっとは`move @@@@`といずれも1手1行で送出される。

### `undo`と`remove`の履歴再生

`CecpProtocol`に履歴構造体`GameHistory { setup: SetupPosition, moves: Vec<Move> }`を`Option<GameHistory>`として持たせる。

- `new`の受理時：`SetupPosition::new(Position::initial(), None, 1)`と空の`moves`で初期化する。
- `setboard`の受理時：解析した`setup`と空の`moves`で置き換える。`setboard`が拒否されたときは既存の履歴を変更しない。
- `usermove`および`apply_engine_move`の受理時：適用した正準`Move`を`moves`へ追加する。
- `result`の受理時：`EngineCommand::EndGame`でライフサイクルは`AwaitingStart`へ移る（`self.play_mode`自体は`result`単体では変えない）が、終局直後に利用者がXBoardのEdit Gameへ入って手を戻し対局を指し継ぐ操作では、XBoardが`result`の直後に`force`を送って`self.play_mode`を`PlayMode::Force`に切り替えたうえで`undo`を送るため、その`undo`を受けられるよう`GameHistory`は消去せずに保持する。

手戻しコマンドの受理条件と動作は次のとおりとする。

- `RuleSet`未設定時（`self.engine.is_none()`）：`new`、`go`、`setboard`、`usermove`と同様に`Error (required option RuleSet is not set): undo`（または`remove`）を返す。
- `undo`：CECP仕様どおり`self.play_mode == PlayMode::Force`（XBoardがEdit Gameへ入った際や思考中断時に`force`を送った後の状態）であり、かつ`GameHistory`が存在して`moves.len() >= 1`のときだけ受理し、末尾の1手を除いた着手列で`Engine`を再構築する。`PlayMode::Playing`のとき、開始局面がまだないとき、または`moves.is_empty()`のときは状態を変えずに`Error (command not legal now): undo`を返す。
- `remove`：`PlayMode`が`Playing`か`Force`かを問わず、`GameHistory`が存在して`moves.len() >= 2`のときだけ受理し、末尾の2手を一括で除いた着手列で`Engine`を再構築する（XBoardのRetract Moveは`force`を送らず`PlayMode::Playing`のまま人間の手番で`remove`を送るため）。`self.play_mode`（担当手番を含む）は変更せず、人間の手番で2手戻した後も人間の手番となるため自動探索は始まらない。開始局面がないとき、または`moves.len() < 2`のときは1手だけ戻すような切り詰めをせず、状態を変えずに`Error (command not legal now): remove`を返す。
- `Engine`の再構築手順：現局のactive規則（`engine.active_rules()`、`Rules`型）と次局用のpending規則（`engine.pending_rules()`）を取り出し、`Engine::new(active_rules)`に続けて`EngineCommand::SetPosition { setup: history.setup.clone(), moves: truncated_moves }`と`EngineCommand::SetRules(pending_rules)`を適用する。すべて`EngineReply::Accepted`であることを確認してから`self.engine`と`history.moves`を更新する。`SetPosition`は残した着手列の終端が未決着である限り`Engine`のライフサイクルを`InGame`にするため、盤上終局後の`Finished`や`result`後の`AwaitingStart`から1手以上戻した場合も自動的に対局継続可能な`InGame`へ復帰し、そのまま次の`usermove`や`go`で指し継げる。置換表とhistory表は消去しない。

### 思考出力（`post`と`nopost`）

`CecpProtocol`に`post_thinking: bool`（初期値`false`）を持たせ、実行中の探索文脈に`last_info_depth: Option<u32>`を持たせる。

- `post`で`self.post_thinking = true`、`nopost`で`self.post_thinking = false`とする。
- `SearchEvent::Progress { lines, nodes, elapsed, .. }`を受けたとき、その探索が破棄対象でなく、`self.post_thinking`が真であれば、先頭要素`lines.first()`を取り出し（CECPはαβ探索専用であるため`lines`が空または`score`が`None`であることは探索器との契約違反であり、USIと同様に`io::Error::other`を返す）、1行出力して`last_info_depth`をその深さで更新する。
- `SearchEvent::Finished { partial_score, depth, nodes, elapsed, lines, .. }`を受けたとき、探索が破棄対象でなく、`self.post_thinking`が真であり、`partial_score.is_none()`であり、かつ`depth > last_info_depth.unwrap_or(0)`であれば、`move`行を出す直前に`lines.first()`を同じ書式で1行出力する。強制打ち切りの時間上限で`partial_score.is_some()`となったときは評価値と`lines[0].moves`の世代が異なるため最終思考行を出さず、`move`行だけを通常どおり出力する。
  - 深さ欄（`depth`）：直後は半角空白1文字とする（XBoardの思考行パーサが深さ直後の文字を見ており、ピリオド等が付く旧GNU Chess書式だと時間欄をセンチ秒ではなく秒単位と解釈して100倍するため）。
  - 時間欄（`centiseconds`）：`elapsed.as_millis() / 10`（`u128`で計算）とする。
  - 評価値欄（`cecp_score`）：`|score| < search::MATE_THRESHOLD`の範囲（通常の評価値および反復勝敗帯の評価値の両方がここに含まれる）では換算を行わず、内部の評価値`score`をそのまま10進整数で出力する。`|score| >= search::MATE_THRESHOLD`の詰み帯では、勝ち側（`score >= search::MATE_THRESHOLD`）で`d = search::MATE - score`、`plies = (d - 2).max(0)`、`full_moves = ((plies + 1) / 2).max(1)`として`100_000 + full_moves`を出力し、負け側（`score <= -search::MATE_THRESHOLD`）で`d = search::MATE + score`、`plies = (d - 2).max(0)`から同じ`full_moves`を求めて`-(100_000 + full_moves)`を出力する。この式による対応は、`d`が`1`〜`4`（`plies`が`0`〜`2`）のとき`full_moves = 1`（`±100001`）、`d`が`5`と`6`（`plies`が`3`と`4`）のとき`full_moves = 2`（`±100002`）となる。
  - 読み筋欄（`pv_suffix`）：`line.moves`を順に`cecp::legs(mv).concat()`で文字列化し、各手の前に半角空白1文字を付けて連結する（例：` e4e5 h9h8 g6h6,h6i6 @@@@`）。

### 文書の構成と役割分担

`docs/README.md`と`CONTRIBUTING.md`の分類に従い、仕様の正と利用者向け手順を重複なく配置する。

1. **コードの英語rustdoc（仕様の正）**：`crates/minase-core/src/notation/cecp.rs`に`parse_square`の契約を記述するとともに、じっと表記のエラー列挙子である`InvalidJittoForm`や`parse`・`legs`の英語rustdocおよび単体テストコメントを「表記層単体では同一升1レグと`@@@@`を拒否し、CECPアダプターの`usermove`入口が合法手文脈と合わせて解決する」「エンジンが送出する`move`は`legs(mv).concat()`の1行で送出する」実態に合わせて更新する。`crates/minase/src/protocol/cecp.rs`のモジュール先頭にあるコマンド一覧表と説明を更新し、`feature highlight=1`、`lift`・`put`・`hover`の色決定規則、同一升1レグのじっと受理、XBoard 4.9.1向けの1行2レグ`move`送出（CECP原典の複数行規定との意図的な差）、`undo`・`remove`の履歴範囲、および`post`・`nopost`の思考出力書式を英語で明記する。
2. **手引き`docs/guides/cecp-xboard.md`（手順の正）**：XBoardおよびWinBoardでminaseを動かす人間と開発者に向けて、次の節を順に書く。
   - 前提条件：エンジンのビルドと評価ネット（`.nnue`）および規則セット`RuleSet`の必要性、ならびに検証済みGUI版数（XBoard 4.9.1）と1行2レグ`move`送信の前提。
   - XBoard（Linux）とWinBoard（Windows）の起動コマンド：`-variant chu -testLegality false -showTargetSquares true -highlightDragging true`（WinBoardは`/`記法も併記）と、`-firstOptions "EvalFile=<パス>"`で評価ネットを指定し、`-firstInitString`で`new`の前に`option RuleSet=JCSA`を送る標準例、ならびに3フラグのいずれかが欠けたときに起きる症状の対応表。
   - 規則セットと重みファイルの指定方法：`EvalFile`は`-firstOptions`で、`RuleSet`はプリセットか規則オプションの列かを問わず`-firstInitString`で指定する。XBoard 4.9.1とWinBoard 4.9.1では`RuleSet`に`-firstOptions`やEngine Settingsダイアログを使わないよう明記し、あわせてその理由（文字列型オプションの値を確保した領域を越えて書き込む不具合）と、USIエンジンをCECPへ仲介するアダプターUCI2WBを経由した利用が対象外であることも記す。
   - 盤上操作（移動・成り・2段階移動・じっと）：通常の移動、成り選択（XBoardのDefer/Promoteと`-sweepPromotions false`、WinBoardのYES/NO、`deferred-pawn-last-rank-only`・`forced-last-rank-promotion`の強制成りでの不成拒否）、2段階捕獲と居喰い、ならびに同一升再クリックと相手時計クリックによるじっと（移動元の升自身が`Y`の駒は同升再クリックで選択解除にならずじっとが確定するため、選択解除は別の自駒クリックで行う注意点を含む）。
   - 手戻しと思考表示：手戻し（Retract MoveとEdit GameでのBackward、終局後に1手以上戻してから指し継ぐ手順と0手戻し非対応、およびエンジンが送出した`@@@@`をまたぐBackwardが`setboard`再同期になってそれ以前の反復・先獅子・成り保留履歴を失う制約）、ならびにEngine Outputウィンドウでの思考表示（`nopost`が送られるXBoard側の条件と、2段階移動を含むPVの右クリック盤面再生が第1レグ適用後に停止する既知の挙動を含む）。
   - 未対応機能と切り分け：`analyze`、先読み、任意投了が対象外であることと、`--io-log`およびXBoardの`-debugMode true -nameOfDebugFile`による通信ログの採取手順。
3. **既存文書の更新**：
   - `docs/guides/README.md`：「開発全般」の表で`usi-extensions.md`の直下に`cecp-xboard.md`を追加する。
   - `README.md`：「Running the engine」節のCECPおよびXBoardの説明に`EvalFile`の必須指定と`-testLegality false -showTargetSquares true -highlightDragging true`を含む最小起動例、ならびに手引き`docs/guides/cecp-xboard.md`への案内と、`RuleSet`を`-firstInitString`で渡す旨の注記を加える。
   - `docs/guides/debugging.md`：「プロトコルと外部接続」節のxboard自動対局コマンド例に`EvalFile=<パス>`を補い、人間対局の手順として`cecp-xboard.md`へリンクする。
   - `docs/guides/release.md`：「リリース前の手動確認一覧」に、CECPの通信処理、表記、またはオプションを変更したリリースでは`cecp-xboard.md`に従ってXBoardでの対局開始と2段階移動の入力を確認する項目を追加する。
4. **完了時の設計判断記録（ADR）**：マイルストーン完了時に設計書から恒久文書へ移す記録として、(1) CECPの`highlight`色優先順位と移動元升ハイライト・同一升1レグによるじっと入力、(2) エンジンが送出する2段階移動の1行`move`送信、(3) CECPアダプター内での開始局面と着手履歴の再生による`undo`・`remove`実装、の設計判断を`docs/adr/`へ記録して同ディレクトリの索引へ追加する。

## 実装フェーズ

1設計書1ブランチの規約に従い、`master`から`cecp-xboard-human-play`ブランチを切って`data/worktrees/cecp-xboard-human-play/`で作業する。探索木、評価、および時間管理の式は一切変更しないため、`bench`の出力は全フェーズを通じて不変である。

### フェーズ1：状態機械とチャネル駆動部の分離

- 内容：`crates/minase/src/protocol/cecp.rs`（必要に応じて子モジュールへ分割）で、探索スレッドを起動しない状態機械メソッドと、`Searcher::start`・`join`・チャネル受信を担う駆動部を分離する。`scripts/ci/clock_exceptions.tsv`の関数名を更新する。コミットのtypeは`refactor(cecp)`とする。
- 完了条件：既存のCECPユニットテストおよび統合テストが期待値を変えずにすべて通り、探索資源（NNUEファイルと置換表）を用意せずに合成`SearchEvent`を状態機械へ投入するユニットテストが動作し、`~/.cache/minase-clock-lint/bin/python scripts/ci/check_clock_exceptions.py`が通ること。

### フェーズ2：エンジンが送出する2段階移動の1行送信

- 内容：`apply_engine_move`の`move`出力を`cecp::legs(best_move).concat()`による1行送信へ変更し、既存のCECPテストのうち2行出力を期待していた箇所を1行形式へ更新する。`crates/minase/src/harness/engine/cecp.rs`に1行形式と2行形式の双方を受理するユニットテストを置く。コミットのtypeは`feat(cecp)`とする。
- 完了条件：経由捕獲および居喰いのエンジン着手が`move e6d6,d6c6`や`move g7h8,h8g7`の1行で出力され、じっとが`move @@@@`のままであり、対局ハーネスのテストが両形式で通ること。

### フェーズ3：`feature highlight=1`と同一升1レグによるじっと入力

- 内容：`crates/minase-core/src/notation/cecp.rs`に`parse_square`を公開してコメントを正し、`crates/minase/src/protocol/cecp.rs`に`feature highlight=1`、`lift`、`put`、`hover`、および`usermove <升><升>`のじっと受理を実装する。コミットのtypeは`feat(notation)`および`feat(cecp)`とする。
- 完了条件：探索資源を準備しないユニットテストで、(1)「取って止まる手」と「取って進む手」と「居喰い」が共存する局面での1回目・2回目のCOLORFENと3通りの`usermove`受理、(2)先手・後手双方のじっとに対する自升`Y`出力と`usermove <升><升>`および`@@@@`の受理、(3)標準規則`JCSA`での最奥段歩兵の`M`出力・不成受理と、`lion-counter:protected+promotion:standard+forced-last-rank-promotion+repetition:fourfold-draw+exhaustion:standard`（第30条`forced-last-rank-promotion`）での最奥段香車・歩兵の`M`出力・不成拒否の対比、(4)`repetition:forbid-any`・`repetition:forbid-fourth`の反復禁止手がハイライトから除外されること、(5)合法手なし・空升・手番違い・対局外・探索中の`lift`が全升空のCOLORFENを返すこと、(6)Ctrlつき`put <升>,`、駒の持ち替え、および不正升名のエラー応答、がすべて検証されていること。

### フェーズ4：`undo`と`remove`の実装

- 内容：`CecpProtocol`に`GameHistory`を持たせ、`undo`と`remove`を実装する。コミットのtypeは`feat(cecp)`とする。
- 完了条件：探索資源を準備しない状態機械のユニットテストで、初期局面開始と`setboard`開始の双方について、`InGame`、盤上終局後の`Finished`、および`result`受信後の`AwaitingStart`からの巻き戻しが動作し、巻き戻し後の`Game`が最初から残りの手だけを再生した`Game`と`Game::same_state`で一致し、対局中に送られた次局用`option RuleSet=`や探索中の`option RuleSet=`→`new`到着順が正しく守られ、履歴不足・対局開始前・`Playing`中の`undo`・拒否された`setboard`後の履歴保持、および`remove`前後で既存の置換表エントリが消去されずに残ることが検証されていること。あわせて、固定ネット1 MiB置換表を用いた`Protocol::run`経由の`new`→着手→`remove`配線確認1件が通ること。

### フェーズ5：思考出力（`post`と`nopost`）の実装

- 内容：`post`と`nopost`の状態切り替え、および合成`SearchEvent`に対する5欄思考出力を実装する。コミットのtypeは`feat(cecp)`とする。
- 完了条件：合成`SearchEvent`を用いた探索資源なしのユニットテストで、既定の無出力、`post`と`nopost`の待機中および探索中の即時切り替え、正負の通常評価値と反復勝敗帯（`MATE_THRESHOLD - 1`である`29,743`が換算されないことを含む）、詰み帯の境界値（`MATE_THRESHOLD`である`29,744`が`100127`、`MATE - 1`から`MATE - 4`までが`100001`、`MATE - 5`と`MATE - 6`が`100002`、負側も対称）、2段階移動とじっとと成りを含むPV表記、完了深さが最後の進捗深さを上回りかつ`partial_score.is_none()`のときだけの最終行出力（`partial_score.is_some()`では最終思考行を出さないこと）、および`force`・`result`・`new`・`quit`による探索破棄時の無出力が検証されていること。あわせて、固定ネットを用いた`run_channel`経由の短い探索（`sd 2`）で実際の探索器から思考行と`move`が順に出る配線確認1件が通ること。

### フェーズ6：手引き・関連文書・rustdoc・実機確認・ADRと凍結

- 内容：`docs/guides/cecp-xboard.md`の新設、`docs/guides/README.md`・`README.md`・`docs/guides/debugging.md`・`docs/guides/release.md`・英語rustdocの更新、「検証」節のXBoard 4.9.1手動確認とマージ前全検査の実施、ADRの作成、および本設計書の完了凍結を行う。文書コミットのtypeは`docs`とする。
- 完了条件：「検証」節の自動検査と手動確認がすべて通り、新規・改訂した全Markdown文書に対してGeminiによる推敲を実施して採否を報告に記録し、`python3 scripts/ci/check_doc_links.py`がエラー0件で通ること。

## 検証

### 自動テストと検証の層

[テストの手引き](../guides/testing-minase-rules.md)に従い、各判断をそれを担う最小の層と段で検査する。

- **層1（ユニットテスト、探索資源なし）**：
  - `minase_core::notation::cecp`：`parse_square`の全144升の往復一致と、空文字列・範囲外筋（`m1`）・範囲外段（`a0`、`a13`）・先頭ゼロ（`a01`）・余剰文字（`a1,`、`a1b2`）の拒否。また、合法手文脈を持たない表記層の`cecp::parse`単体は引き続き`e6e6`と`@@@@`を拒否し、`e6e6`の受理が`minase::protocol::cecp`の`usermove`入口だけに閉じていること（`@@@@`は`usermove`入口と対局ハーネス審判がそれぞれの合法手集合で解決する）。
  - `minase::protocol::cecp`：`protover`の`feature highlight=1`宣言、ハイライトの色優先順位と第1・第2レグ遷移、同一升1レグじっと受理、`JCSA`と`forced-last-rank-promotion`での最奥段成りの対比、`undo`・`remove`の状態遷移・`Game::same_state`一致・規則分離・置換表既知エントリ保持、探索中の4分類ディスパッチ（`option RuleSet=`→`new`のFIFO順と`move`出力直後の遅着`force`→`ping`→`undo`1回を含む）、および合成`SearchEvent`による思考出力（`MATE_THRESHOLD`境界と`partial_score`抑制を含む）と1行2レグ`move`出力。これらにはNNUEファイルも探索スレッドも使わない（フェーズ2に伴いテスト内の旧2行`move`集計補助関数は1行形式に合わせて整理する）。
  - `minase::harness::engine::cecp`：`interpret_cecp_response`が1行形式`move e6d6,d6c6`と2行形式`move e6d6,`＋`move d6c6`の両方を同じ指し手文字列へ解釈すること。
- **層1（ユニットテスト、テスト用固定ネット`nets/test-layer-stack.bin`と置換表1 MiB）**：`run_channel`経由で`post`有効時の`sd 2`探索を実行し実際の`Searcher`から思考行と`move`が出力される配線確認1件、および`new`でネット準備を通した後の着手と`remove`の配線確認1件に絞る。既存の統合テスト（層2：`crates/minase/tests/search_cli.rs`および`network_loading.rs`）も引き続き通す。
- **変異による検出力確認**：実装後に、ハイライト優先順位の入れ替え、`put`直後以外の`lift`での第2レグ発火、`remove`での1手切り詰めと置換表クリア、詰み換算の`- 2`欠落、`partial_score`チェックの除去、および`nopost`判定の反転を一時的に入れて対応するユニットテストが失敗することを確かめる。

### マージ前の自動検査

[テスト運用の手引き](../guides/testing-operations.md#マージ前の検査)が定める全コマンド（コード整形`cargo fmt --all --check`、4構成のclippyと時計・待機禁止検査`check_clock_exceptions.py`、全テスト実行`cargo nextest run --workspace`、追加フィーチャ限定テスト`run_feature_only_tests.sh`、5構成の公開ドキュメント生成`cargo doc`、4構成のドキュメント内コード例テスト`cargo test --doc`、2クレートの最小対応Rust版検査`check_msrv.sh`、CIワークフロー検査`check_workflow_tests.py`、バイナリ起動補助検査`check_engine_launches.py`、`#[cfg(test)]`配置検査`check_cfg_test.py`）、`crates/minase`と`crates/minase-core`の変更に伴う開発用コンテナ内でのPython製のAlphaZero学習器の厳格テスト`(cd tools/train/zero && uv run --frozen python -m tests.strict_run)`、およびMarkdownリンク検査`python3 scripts/ci/check_doc_links.py`を実行してすべて通す。測定機で他の測定が進行中の場合は[測定中の負荷の教訓](../lessons/check-running-measurements-before-cpu-load.md)に従ってスレッド数を抑える。

### XBoard 4.9.1実機による手動確認

Linux上のXBoard 4.9.1（ディスプレイのない環境でも実行できるよう仮想Xサーバー`xvfb-run`上で起動し、エンジン側の`--io-log`とXBoard側の`-debugMode true -nameOfDebugFile`を有効化）で、新設した`docs/guides/cecp-xboard.md`の手順どおりに実バイナリを起動し、次の10項目をすべて確認して`--io-log`およびデバッグログで証跡を確かめる（[探索呼び出し境界のADR](../adr/call-search-from-protocol-modules.md)が求める実バイナリの持ち時間制御ありの探索・停止・探索中`quit`確認を含む）。

1. 人間が先手を持つ対局（`MachineBlack`）と人間が後手を持つ対局（`MachineWhite`）の双方で、固定の試験局面（`-lpf`）から通常の移動、隣接敵駒を「取って止まる1段階手」、「取って進む2段階手」、居喰い、移動元升の再クリックによるじっと、任意成りの成・不成、および`forced-last-rank-promotion`有効時の最奥段不成拒否（盤面巻き戻し）を入力でき、`--io-log`の受理手順とXBoard保存FEN（`-spf`）の最終盤面・手番が一致する。
2. エンジンが経由捕獲および居喰い（段10〜12の2桁座標を含む）を最善手とする固定局面で`sd 2`または持ち時間制御ありの探索を実行し、1行の`move`で送られてXBoardの盤面が1手分だけ正しく更新される。
3. 項目2の2段階移動局面（`st 2`）でエンジンの思考中にPauseを押し、`--io-log`で1行の`move`送出を確認した後にPauseを解除したとき、第1レグの捕獲が失われずに手全体が1回だけ盤面へ適用される。
4. 持ち時間制御ありの探索の思考中に(a)`Move Now`（`?`）で即座に着手が返ること、(b)思考中にXBoardを終了（`quit`）してエンジンプロセスが正常終了すること、(c)思考中に`Edit Game`へ入って中断した際に`force`が先に届いた場合は`move`が出ないこと、またエンジンの標準出力を遅延させるラッパースクリプト経由で1行の2段階`move`を`force`の後かつ`pong`の前に遅着させた場合はXBoardからの打ち消し`undo`がちょうど1回だけ届いて直前の人間の手が残ること、を確認する。
5. 人間の手番でのRetract Move（`remove`）による2手戻しと、終局後にEdit Gameで1手戻して（`result`→`force`→`undo`）から指し継ぐ操作が正常に動く。
6. Engine Outputウィンドウを開いた状態で深さ、評価値（王駒捕獲確定の詰み局面での`#N`表示を含む）、時間、ノード数、およびPVが表示されることを確認し、続いて`-hideThinkingFromHuman true`かつEngine Outputを閉じた状態で`Show Thinking`と`Hide Thinking`を切り替えて`--io-log`上で`post`・`nopost`の送信と思考行の出力・停止が切り替わることを確認する。
7. エンジンの思考中に人間が自駒をクリックしたときに全升空の`highlight`が返って不正着手が防がれ、エンジンの着手後に人間が改めて駒を選び直して指せる。
8. `TwoMachines`モードでminase同士の1局が反則と時間切れなしに終局まで完走し、結果行と保存したPGNファイルの結果が一致する。
9. 2段階移動と同一升1レグのじっとを含む対局をPGNファイルに保存し、`-lgf`で読み直して各`usermove`がエラーなく受理され終局盤面が保存前と一致する。
10. `-firstOptions`で`EvalFile`を、`-firstInitString`で`RuleSet`を渡す起動を、プリセットと規則オプションの列（minaseが出力し得る最長の列である295バイトの列を含む）の2通りで行い、`option`と`new`の送信順および適用される規則が手引きの記述どおりであることを確認する。

## 完了条件

- フェーズ1からフェーズ6までのすべての実装と文書整備が完了している。
- 「検証」節に掲げたユニットテスト、既存の統合テスト、変異による検出力確認、マージ前の自動検査一式、および`python3 scripts/ci/check_doc_links.py`がすべて成功している。
- 「検証」節に掲げたXBoard 4.9.1実機による手動確認10項目がすべて成立している。
- 新規および改訂したMarkdown文書すべてに対してGeminiによる推敲を実施して採否を報告に記録し、完了後の仕様が英語rustdocへ、設計判断がADRへ移し替えられている。

## 参考資料

- [XBoard 4.9.1の人間対局入力とCECP先行実装の調査](../research/xboard-4-9-1.md)：GNU XBoard `v4.9.1`（コミット`2baeb7af1e0bc2b3bf6139ca83b318490eba4bcd`）、HaChu Debianパッケージ版0.21（コミット`822d512180b7d94bb85a55f871445b30393f7f8a`、上流コミット`df26f4a7493554971440503ae788686fdcd4cf75`）、Fairy-Stockfish（コミット`ac4564824deed7fd0ea3eb1dcc7b50b91907d1c5`）、およびcutechess（コミット`5e84232be4546aaedc9d87a96c91867a1da06ada`）の該当実装とライセンス、ならびにXBoard 4.9.1実機での予備検証の記録。
- [CECPプロトコルとWinBoard変則将棋拡張の調査](../research/cecp.md)および[HaChu調査](../research/hachu.md)：CECP基本仕様、駒文字表の照合、およびフォーク版HaChuの調査記録。
- [中将棋統合競技規則案](../rules/chu-shogi.md)第20版：2段階移動、居喰い、じっと、成り、先獅子、反復、および規則オプション（第33条）の定義。
- [探索の起動と停止を対局状態機械に入れず、プロトコルの各モジュールが直接呼ぶ](../adr/call-search-from-protocol-modules.md)、[着手を経由升の捕獲だけを区別する正準形で表す](../adr/represent-moves-in-canonical-form.md)、[次局の規則を、対局開始前に受理した最初の局面設定で確定する](../adr/commit-pending-rules-on-first-position.md)、[投了はUSI層が採用結果の評価値で単発に判定する](../adr/decide-resignation-in-the-usi-layer.md)、および[棋力測定の対局ではエンジンの投了を無効にする](../adr/disable-resignation-in-strength-measurements.md)。
