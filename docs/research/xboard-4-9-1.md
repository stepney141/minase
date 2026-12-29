# XBoard 4.9.1の人間対局入力とCECP先行実装の調査

## 結論

人間がXBoard 4.9.1およびWinBoard 4.9.1（以下、これらの対局画面をGUI（Graphical User Interface）と呼ぶ）上で中将棋エンジンとマウス操作で対局し、手戻しと思考表示を使うために必要なCECP（Chess Engine Communication Protocol）の挙動を、XBoard 4.9.1、HaChu 0.21（Debian収録の原作者版）、Fairy-Stockfish、およびcutechessのソースコードとXBoard 4.9.1実機で確認した。

1. `feature highlight=1`によるエンジンの移動先ハイライトを有効にするには、GUI側で`testLegality`を偽、`showTargetSquares`を真、`highlightDragging`を真にする3条件が揃う必要がある。`testLegality`が真のままだと、組み込み変種`chu`ではエンジンが返した`highlight`行が捨てられる。
2. シアン（`C`）で塗られた中間升（2段階移動の1歩目に経由する升）をクリックして離すと、GUIは`put <中間升>`と`lift <中間升>`を連続して送る。その後のクリックは、同じ中間升の再クリックで1段階手`<移動元><中間升>`、元の升のクリックで往復2段階手`<移動元><中間升>,<中間升><移動元>`、別の印つき到達升のクリックで2段階手`<移動元><中間升>,<中間升><到達升>`として送信される。
3. XBoardの2段階移動送信処理にはチェス960のキャスリング判定と共用された条件分岐があり、後手（黒）の駒が空升を中間升とする2段階移動を行うと送信文字列が壊れる。HaChu 0.21と同様に、敵駒が存在する経由升だけを`C`にする設計ならこの分岐に入らない。
4. 1回目の`highlight`で移動元の升自身に大文字の色文字（`Y`または`R`）を塗ると、同じ駒の再クリックは選択解除にならず、`put <升>`に続けて同一升の1段階分（1レグ）を表す`usermove <升><升>`が送られ、GUI側の盤面を変えずに手番が進む。これにより、じっと（隣接する空升へ出て元の升へ戻る非捕獲の2段階手）を動かす駒を指定してマウスで入力でき、棋譜保存形式であるPGN（Portable Game Notation）にも保存と再読み込みが可能な形で記録される。一方、エンジンからGUIへ送る`move <升><升>`はXBoardの指し手解析器が拒否するため、エンジンが送出するじっとにはCECPのヌルムーブ（パス）表記である`move @@@@`を使う必要がある。
5. XBoardはエンジンの思考を中断した後に遅れて届いた`move`行を1行ごとに`undo`で打ち消すほか、一時停止（Pause）中に届いた`move`行を1行分しか退避しない。2段階移動を2行の`move`で送ると、中断時に`undo`が2回届き、一時停止中には第1レグが失われる。XBoard 4.9.1の受信処理には1行形式`move <第1レグ>,<第2レグ>`を分解する分岐がある。ただしXBoard側は第1レグの終点と第2レグの始点の一致検査を筋の文字1字だけで行い、段番号の違いを検出しない。同じ筋の上で段だけが異なる非連続な指し手を受理してしまうのを防ぐため、エンジン側で2レグの連続性を保証して送る必要がある。

## 調査対象と典拠

参照日はすべて2026年12月10日である。手元に複製があるリポジトリは`git status --short`で追跡対象ファイルに未コミットの改変がないことを確認したうえで引用した。

- ［X1］GNU XBoard タグ`v4.9.1`（コミット`2baeb7af1e0bc2b3bf6139ca83b318490eba4bcd`、2016年7月31日）。`https://git.savannah.gnu.org/cgit/xboard.git/tree/?h=v4.9.1`。各Cソースファイル（`backend.c`、`dialogs.c`、`args.h`、`common.h`、`parser.c`、`engineoutput.c`、`moves.c`、`winboard/winboard.c`、`winboard/woptions.c`、`winboard/wsettings.c`）のライセンスはGPL-3.0-or-laterである。Digital Equipment Corporationの許諾文が付くファイルと付かないファイルがあり、［X3］で確かめた範囲は［X3］の項に記す。［X3］による箇所を除き、以下の`backend.c`の行番号はこのタグ（全19,136行）を基準とする。
- ［X3］XBoard Debian収録版（`https://salsa.debian.org/games-team/xboard`、タグ`upstream/4.9.1`、コミット`346867ba8253b949d393f64ebb0d509adde68bac`）。`backend.c`、`dialogs.c`、`gtk/xoptions.c`、`winboard/wsettings.c`、`args.h`、および`common.h`を2026年12月29日に参照した。ライセンスはGPL-3.0-or-laterである。このうち`backend.c`、`args.h`、および`common.h`の冒頭にはDigital Equipment Corporationの許諾文があり、`dialogs.c`、`gtk/xoptions.c`、および`winboard/wsettings.c`の冒頭にはFree Software Foundationの著作権表示とGPLの告知だけがある。第3章で文字列型オプションとファイル名型オプションの値の保存を扱う記述の行番号は、この版による。
- ［W1］UCI2WB（`https://sources.debian.org/src/uci2wb/4.1%2Bgit200714-1/`、版`4.1+git200714`）。単一ファイル`UCI2WB.c`（全779行）を2026年12月29日に参照した。ライセンスはGPL-3.0-or-laterである。
- ［X2］CECP仕様書`engine-intf.html`（［X1］のタグ`v4.9.1`同梱版）。`https://git.savannah.gnu.org/cgit/xboard.git/plain/engine-intf.html?h=v4.9.1`。ファイル内にライセンス表記はない（GNU公式サイト掲載版にはCC BY-ND 4.0の表記がある。詳細は[cecp.md](cecp.md)第2章）。
- ［H1］HaChu Debianパッケージ版（`https://salsa.debian.org/debian/hachu`、タグ`debian/0.21-29-gdf26f4a-4`、コミット`822d512180b7d94bb85a55f871445b30393f7f8a`、上流コミット`df26f4a7493554971440503ae788686fdcd4cf75`、版数0.21）。単一ファイル`hachu.c`（全3,125行）。パブリックドメイン（`hachu.c`5行目および`debian/copyright`）。
- ［F1］Fairy-Stockfish（`https://github.com/fairy-stockfish/Fairy-Stockfish`、コミット`ac4564824deed7fd0ea3eb1dcc7b50b91907d1c5`）。GPL-3.0-or-later（`Copying.txt`および`src/xboard.cpp`1〜17行）。
- ［U1］cutechess（`https://github.com/cutechess/cutechess`、コミット`5e84232be4546aaedc9d87a96c91867a1da06ada`）。GPL-3.0-or-later（`COPYING`および`projects/lib/src/xboardengine.cpp`1〜17行）。
- ［Y1］なお、やねうら王（`https://github.com/yaneurao/YaneuraOu`、コミット`3b8d53fa8b976bf6d54656de43026e03f28722ce`、GPL-3.0）およびfastchess（`https://github.com/Disservin/fastchess`、コミット`319f46bc3e311ea4d6aba1a9fe02d3d1fa932211`、MIT）も確認したが、前者はUSI（Universal Shogi Interface）専用、後者はUCI（Universal Chess Interface）専用でありCECP実装を持たないため、以降の典拠からは除外する。

## 第1章　`feature highlight=1`とマウス入力の状態遷移

### 有効化の条件と送信先

エンジンが`protover`に対して`feature highlight=1`を返すと、XBoardは`ParseFeatures`（`backend.c`17,347行）で`cps->highlight`を真にし、`accepted highlight`を返す。駒の選択と配置を通知する`ReportClick`（7,530〜7,540行）は、`first.highlight`が真で`gameMode`が局面編集（`EditPosition`）でなければ、常に第1エンジン（`&first`）へ`lift <升>`または`put <升>`を送る。Ctrlキーを押しながら置いた場合は`put <升>,`のように末尾にコンマが付く（7,538行）。第2エンジンへは送られない。

一方、エンジンが返した`highlight <COLORFEN>`（各升の着色をFEN（Forsyth-Edwards Notation）と同じ盤面並びで表した文字列）を`HandleMachineMove`（9,321〜9,325行）が盤面の印と合法升の表へ反映するには、次の2つの条件分岐を通過しなければならない。第1に、`appData.testLegality && !*engineVariant && appData.markers`（`testLegality`が真、かつ外部のエンジン定義変種ではなく、かつ後述の`markers`が真）が成立すると、その行は破棄される（9,322行）。中将棋（`-variant chu`）はXBoardの組み込み変種`VariantChu`であるため`engineVariant`が空であり、`testLegality`（既定は真、`args.h`403行）を偽にしない限りエンジンの`highlight`は無視される。`-variant chu`の選択時に`testLegality`を自動で偽へ切り替える処理はXBoardにもWinBoardにもない。第2に、`MarkByFEN`（7,399〜7,429行）は冒頭で`!appData.markers || !appData.highlightDragging`を検査し、どちらかが偽なら何もせずに戻る（7,402行）。`markers`は起動引数`-showTargetSquares`（既定は偽、`args.h`686行）に対応する。Linux版のXBoardはシステム設定ファイル`xboard.conf`（42行）で`-showTargetSquares true`を上書きするが、WinBoardには同設定ファイルがなく、画面のメニューにもShow Target Squaresを切り替える項目がない（`winboard/woptions.c`198〜264行）。したがって両GUIで確実に動かすには、`-testLegality false -showTargetSquares true -highlightDragging true`の3つを明示する必要がある。

`OKToStartUserMove`（6,826〜6,925行）は、人間対エンジンのモード（`MachinePlaysWhite`および`MachinePlaysBlack`）では手番を検査せず、人間側の色の駒であれば選択を許す（6,854〜6,868行）。そのため、エンジンが自分の手番を思考している最中でも人間が自駒をクリックすれば`lift`が届く。同じ駒をもう一度クリックして選択を解除したとき（7,759〜7,766行）や対局終了時には、取り消しを知らせるコマンドはエンジンへ送られない。別の自駒（印が付いていない升の自駒）をクリックして持ち替えたときは、新しい升の`lift`だけが送られる（7,721行）。`ReportClick`は`lift`を送る時点で、エンジンの`piece`定義がなければ全升を仮に`legal = 1, marker = 0`で初期化する（7,534〜7,536行）。エンジンが全升空の`highlight 12/12/12/12/12/12/12/12/12/12/12/12`を返すと、`MarkByFEN`が全升を`legal = 0, marker = 0`に書き換えるため、無印の升への着手はGUI側で拒否される（7,777〜7,782行）。

### 色文字の解釈と2段階移動のクリック遷移

`MarkByFEN`（7,405〜7,427行）は後手側最奥段（段12）から先手側最下段（段1）へ`/`区切りで読み、2桁の連続空升数にも対応する。大文字の色文字は着手可能な升、小文字は着色のみで着手不可（`legal = 0`）を表す。主な大文字の格納値とクリック時の挙動は次のとおりである。

| 色文字 | `legal` | `marker` | 表示色 | `testLegality`が偽のときのクリック挙動 |
|---|---|---|---|---|
| `Y` | 6 | 1 | 黄 | 通常の到達升。`put <到達升>`と接尾辞なしの`usermove`を送る |
| `R` | 6 | 2 | 赤 | 捕獲の到達升。`Y`と同じく接尾辞なしで確定し、ポインタ進入時に`hover`を送る |
| `C` | 6 | 5 | シアン | 複数レグの中間升。ボタンを離した時点で中間升として記憶し、`put <中間升>`と`lift <中間升>`を続けて送る（7,853〜7,864行） |
| `M` | 2 | 6 | マゼンタ | 成り選択。成りダイアログまたはスイープ選択を経て`+`または不成で送る。ポインタ進入時に`hover`も送る |
| `B` | 4 | 4 | 青 | エンジンからの`choice`応答による自動成り。`choice`が届くまで盤操作を止める（7,912〜7,919行） |
| `T` | 6 | 0 | 無印 | 印を描かない合法升。移動元の升自身に付けた場合は`marker == 0`のため再クリックが選択解除になる |

`hover <升>`（`HoverEvent`、7,503〜7,528行）への応答は仕様書［X2］（1,145〜1,148行）で任意と定められており、HaChu［H1］（2,879行）もFairy-Stockfish［F1］（`src/xboard.cpp`224行）も無応答で無視する。

シアン（`C`）の升をクリックして離した後の第2段階のクリックは、`LeftClick`で次の3通りに分かれる。

1. **同じ中間升をもう一度クリック**：7,806〜7,807行で中間升の記録を取り消し、7,777行の`legal`検査を免除して`put <中間升>`と1段階手`usermove <移動元><中間升>`を送る。これにより、隣接する敵駒を「取って止まる1段階手」と「取ってさらに動く2段階手」が共存する升を`C`1色で兼ねることができる。
2. **元の升をクリック**：7,688行の条件`killX < 0 || x != fromX || y != fromY`（`killX >= 0`は中間升のX座標が記録済みであること、`(fromX, fromY)`は移動元座標を表す）により選択解除とは扱われず、2回目の`highlight`で元の升が合法（`R`など）になっていれば`put <移動元>`と2段階手`usermove <移動元><中間升>,<中間升><移動元>`（居喰い）を送る。
3. **別の合法升をクリック**：2回目の`highlight`で合法（`Y`または`R`）とされた到達升であれば、`put <到達升>`と`usermove <移動元><中間升>,<中間升><到達升>`を送る。

この3通りの遷移はXBoard 4.9.1の実機でも模擬エンジンを用いて検証し、段10〜12の2桁座標を含めて上記の文字列が送信されることを確認した。

### 空升経由の2段階移動における後手番の不具合と、同一升1レグによるじっと入力

`SendMoveToProgram`（5,163〜5,186行）は、内部の着手表現`<移動元><到達升>;<中間升>`をエンジン向けの2レグ文字列へ展開する際、5,167行で`(boards[moveNum][中間升] < BlackPawn) == (boards[moveNum][移動元] < BlackPawn)`を判定する（添字は該当升の駒種を表す）。この条件は、駒種列挙で先手（白）の駒が`BlackPawn`より小さい値に並ぶことを前提に、チェスの王が味方のルークの升を経由するキャスリング表現を識別する分岐である。しかし`common.h`（316行）の駒種列挙では空升を表す`EmptySquare`が`BlackKing`より後に定義されているため、空升は`< BlackPawn`が偽になる。その結果、後手（黒、`>= BlackPawn`）の駒が空升を中間升に選ぶと両辺がともに偽となって等号が成立し、キャスリング用の座標変換（5,168〜5,171行）へ入って壊れた指し手文字列が送られる。HaChu 0.21［H1］は経由升に敵駒がある捕獲手だけを2レグ手として生成し（1,681〜1,715行）、空升を経由する2歩移動は直接到達升へ跳ぶ1レグ手として生成するため、`C`は敵駒のある升にしか付かず、この不具合を踏まない。

じっと（隣接する空升へ出て元の升へ戻る非捕獲手）についても空升を`C`にできないが、1回目の`highlight`で移動元の升自身に大文字の印（HaChu 0.21は`R`、非捕獲に合わせた黄色なら`Y`）を付けると、`marker[y][x]`が非0になるため7,689行の選択解除・持ち替え分岐に入らない。そのまま同じ升を2回目にクリックすると、`put <升>`に続けて`usermove e6e6`のような同一升1レグの指し手が送られる。XBoard 4.9.1実機では、先手（`e6e6`）と後手（`e8e8`）の双方でこの入力が通り、盤上の駒配置を変えずに手番が進み、PGNファイルへは`Nxe6`のように捕獲記号つきの形式で保存され、そのPGNを起動オプション`-lgf`（`-loadGameFile`の短縮形）で読み直した際にも`usermove e6e6`としてエンジンへ再送されることを確認した。このほか、XBoardでは手番中に相手側の時計をクリックすると`usermove @@@@`が送られる（`ClockClick`、15,816行）。一方、エンジンからGUIへの`move`行を解析する`ParseOneMove`（5,601〜5,603行）は、`killX < 0`（中間升なし）で始点と終点が等しい指し手を不合法として弾くため、エンジンが送出するじっとは`move @@@@`で送る必要がある。

### 成り選択と強制成り

`testLegality`が偽でエンジンの`highlight`が適用されているとき、`HasPromotionChoice`（6,702行）は`legal == 6`（`Y`、`R`、`C`など）の升で無条件に偽を返す。したがって成り選択が生じるのは`M`（`legal == 2`）で塗られた升に限られる。`M`の升へ動かしたとき、XBoardのダイアログ（`dialogs.c`1,942行、1,990〜1,991行）とスイープ選択（`-sweepPromotions true`、`xboard.conf`40行の既定）は成りに`+`、不成に`=`を付けて送り、WinBoardのダイアログ（`winboard/winboard.c`4,604〜4,641行）は「YES」で`+`、「NO」で接尾辞なしを送る。またWinBoardでは`testLegality`が偽のとき成りダイアログに「King」ボタンも現れ（4,582〜4,586行）、押すと`k`が接尾辞として付く。

XBoardには中将棋の強制成り（[中将棋統合競技規則案](../rules/chu-shogi.md)における規則オプション`deferred-pawn-last-rank-only`または`forced-last-rank-promotion`での最奥段への歩兵や香車の成りなど、成りのみが合法で不成が不合法な手。なお標準の成り規則`promotion:standard`では同規則第19条により最奥段の歩兵も不成を選べる）で自動的に`+`を付ける規則がない。HaChu 0.21［H1］は成りの版が存在する到達升を任意成りと強制成りの区別なくすべて`M`で塗り（2,763行）、受信側では接尾辞なしでも強制成りなら黙って成りに読み替える（2,716〜2,729行）が、後者はGUI側の盤面が不成のまま残ってエンジン内部と食い違う。青（`B`）と`choice +`を組み合わせる方法も、仕様書［X2］（1,874〜1,883行）が`choice`の引数を駒文字と定めているうえ、1回の駒選択につき1種類の文字しか保持できず升ごとに切り替えられない。一方、エンジンが`Illegal move`を返したときは、XBoardの`HandleMachineMove`（9,406〜9,459行）が人間対エンジンでもEdit Game（`force`）中でも直前の着手を1手戻して盤面を再描画する（`currentMove = forwardMostMove - 1`、9,448〜9,455行。`-forceIllegalMoves`が偽の既定動作）。したがって、成れる到達升はすべて`M`で塗り、強制成りの升で人間が不成を選んだ場合やWinBoardの「King」を選んだ場合はエンジンが`Illegal move`を返してGUIに取り消させるのが、盤面の一致を保つ方式となる。なお中将棋で2段階移動を行う獅子（成麒麟を含む）、角鷹（XBoardの駒文字表では`+H`）、および飛鷲（同`+D`）はいずれも成れないため、同じ升で`C`と`M`が重なることはない。

## 第2章　エンジンが送出する2段階移動の送信形式と中断・一時停止

CECP仕様書［X2］（1,685〜1,686行）は、エンジンからGUIへの複数レグ着手を、非最終レグの末尾にコンマを付けた複数の`move`行（例：`move e6d6,`に続けて`move d6c6`）で送ると定める。しかしXBoard 4.9.1の`HandleMachineMove`（8,794〜8,910行）には、2行形式に対して2つの欠陥がある。

1. **一時停止中の第1レグ消失**：`feature pause=1`を宣言しないエンジンが一時停止（Pause）中に`move`を返すと、XBoardは行を単一のバッファ`stashedInputMove`にコピーして戻る（8,797〜8,811行）。2行形式では2行目が同じバッファを上書きするため、一時停止を解除したときに第2レグだけが単独の手として処理され、第1レグの捕獲が失われる。
2. **思考中断後の遅着に対する二重`undo`**：人間対エンジン対局中にEdit Gameなどへ入ってエンジンの思考を中断すると、XBoardは`force`と`ping`を送って`abortEngineThink`を真にし、`pong`が届く前に到着した`move`行に対して1行ごとに`undo`を送り返す（15,252〜15,263行、8,816〜8,822行）。この判定は末尾コンマの蓄積処理（8,887行）より前にあるため、2行形式の1手が遅れて届くと`undo`が2回送られ、エンジン側が2手戻して人間の直前の着手まで消してしまう。

同じ`HandleMachineMove`の8,892〜8,910行には、定跡手などのために1行形式`move e6d6,d6c6`（末尾の成り`+`を含む）を受け取って`firstLeg`と第2レグに分割し、2行形式と同一の内部表現（始点`e6`、終点`c6`、捕獲升`d6`）へ変換する分岐がある。2桁の段番号も`isdigit`のループ（8,902〜8,904行）で正しく処理され、XBoard 4.9.1実機でも`move d10e10,e10f10`が1手として盤面とPGN（`Nxe10-f10`）へ反映されることを確認した。1行形式であれば一時停止中の退避も中断時の`undo`も1手につき1回で済む。なお、8,906行の連続性確認は第1レグの終点と第2レグの始点の筋の文字1字だけを比較しているため、エンジン側は常に連続した2レグだけを出力する必要がある。

## 第3章　手戻し、思考出力、オプション指定、および時計

### `undo`と`remove`

XBoardが`remove`を送るのは、人間対エンジンのモードで人間の手番にあり、これまでに2手以上指されている状態で利用者がRetract Moveを選んだときだけである（`RetractMoveEvent`、16,232〜16,251行）。前後に`force`や`go`は送られず、エンジンは2手戻して同じ担当手番を保つ［X2］（949〜950行）。`undo`は、Edit GameやAnalyze Modeでの1手戻し（`BackwardInner`、16,123行、16,140行）、対局中や終局後にEdit Gameへ入ったときの表示位置までの巻き戻し（15,319〜15,320行。終局時には`GameEnds`の11,739行と11,820行が`result`に続けて`force`を送るため、エンジンはすでに`force`モードに入っている）、および前章の思考中断後の遅着手の打ち消し（8,820行）で送られる。なお、`BackwardInner`がエンジンから送出された`@@@@`（null move）をまたいで戻るときは、`undo`ではなくそれ以前の局面の`setboard`と着手の再送に切り替わる（16,126〜16,139行）。またエンジンが`Error (...): undo`を返しても、XBoardのエラー処理（9,406行）は警告も盤面の再送も行わないため、未対応のままではGUIとエンジンの盤面がずれる。

先行実装では、HaChu 0.21［H1］が開始局面のFEN文字列と着手配列を保持して先頭から再生し直し（`TakeBack`、2,842〜2,850行）、Fairy-Stockfish［F1］が着手の双方向キューと状態スタックを1手または2手巻き戻す（`src/xboard.cpp`141〜150行、427〜447行）。

### 思考出力（`post`と`nopost`）

XBoardは各局の初期化（`InitChessProgram`、10,902〜10,906行）で既定設定（`!hideThinkingFromHuman`）に従い`post`を送る。実行中の切り替えを担う`ShowThinkingEvent`（17,444〜17,468行）は、メニューのShow Thinking設定（`showThinking`）、起動オプション`-hideThinkingFromHuman`の否定、自動裁定の閾値設定（`adjudicateLossThreshold != 0`）、およびEngine Outputウィンドウの表示状態（`EngineOutputIsUp()`）のいずれかが真であるかどうかを監視し、その合成真偽値が変化したときだけ`post`または`nopost`を送る。そのため、Engine Outputウィンドウを開いている間や`-hideThinkingFromHuman`が偽（既定）のままではメニューのHide Thinkingを押しても`nopost`は送られず、`-hideThinkingFromHuman true`を指定しかつEngine Outputウィンドウを閉じた状態でShow Thinkingを切り替えたときに限り`post`と`nopost`が往復する。思考出力行は`backend.c`9,736行の`sscanf(message, "%d%c %d %d " u64Display " %[^\n]\n", ...)`で解析される（`u64Display`は64ビット符号なし整数用の書式マクロ）。

- 第1欄は深さ（整数）であり、直後の文字が空白またはタブ以外だと第3欄の時間がセンチ秒ではなく秒と解釈されて100倍される（9,743〜9,744行）。
- 第2欄の評価値はエンジン視点（手番側有利が正）のセンチポーン（チェスのポーン1枚＝100を基準とする評価値単位）の整数である（`-firstScoreAbs`が偽の既定動作、9,748〜9,756行）。詰みの評価値は仕様書［X2］（1,949行）がN手詰みを`100000 + N`、N手詰まされを`-(100000 + N)`と定め、XBoard（`common.h`230行の`MATE_SCORE = 100000`、`engineoutput.c`620〜621行）は100,000との差をそのまま`#N`や`#-N`として表示し、cutechess［U1］（`xboardengine.cpp`581〜602行）は`100000 < |score| < 100100`の範囲を詰み手数として扱う。Fairy-Stockfish［F1］（`src/uci.cpp`447行）も同じ100,000基準へ変換して出力する。
- 第3欄は経過時間のセンチ秒、第4欄は探索ノード数、第5欄は自由文字列の読み筋（PV）である。XBoardは表示時にはPV文字列をそのままEngine Outputウィンドウへ出すが、右クリックによるPV盤面再生（`ParsePV`、`backend.c`5,644〜5,698行および`parser.c`530行）は1手ずつ順に適用しつつ多段移動の区切りとして`-`と`x`だけを認識し`,`を認識しないため、コンマ区切りの2段階移動が現れると第1レグだけを1手として適用した直後の第2レグが相手番の不正手となって再生が打ち切られる。

### `-firstOptions`のコンマ区切り制限、文字列型オプションの書き込み越え、および時計の送信

XBoardの`-firstOptions`および`-secondOptions`は、`ParseOption`（17,252〜17,274行）がエンジンから`feature option=`を受け取った時点でオプション名を検索し、次のコンマ（`,`）の手前までを切り出して`option 名前=値`を送る。引用符やエスケープで値の中にコンマを含める機構はない。一方、Engine Settingsダイアログ（`dialogs.c`171〜173行、`winboard/wsettings.c`451行）は文字列型の入力欄の内容をそのまま`option 名前=値`として送るため、コンマを含む値も送信できる。また起動引数`-firstInitString`（既定は`"new\nrandom\n"`、`common.h`214行）は各局の初期化時に`InitChessProgram`（10,852行）が`new`の位置でそのまま送信するため、たとえば`option RuleSet=...\nnew\nrandom\n`のような文字列を与えれば、起動時から任意の値を`new`より前に送れる。

文字列型（`-string`）のエンジンオプションには、値を保存するときに、確保したヒープ領域を越えて書き込む不具合がある。
以下、UCI2WBを除く各ファイルの行番号は、［X1］と同じ全19,136行の`backend.c`を収めるDebian収録版［X3］で、2026年12月29日に確認した。
`ParseFeatures`は`feature option="..."`を受け取ると`StringFeature`（17,166〜17,181行）を呼び、`StringFeature`は`option="`の直後から行末までの文字列に終端のNULを加えた長さの領域を確保する。
エンジンが`feature option="RuleSet -string "`を単独の行で送った場合、行末の`"`を含む`RuleSet -string "`の17バイトと終端のNULを合わせた18バイトが確保される。
この領域の先頭を指すポインタが`opt->name`である。
続く`ParseOption`は、既定値の位置を指す`opt->textValue`を、この領域の中の` -string `の直後に置く（17,212〜17,213行）。
`RuleSet -string `は16バイトなので、`opt->textValue`より後ろに残る領域は2バイトである。

値を保存する経路は3つあり、どれも領域を確保し直さない。
起動引数`-firstOptions "RuleSet=<値>"`の経路では、`ParseOption`が`safeStrCpy(opt->textValue, q+1, MSG_SIZ - (opt->textValue - opt->name))`を呼ぶ（17,265行）。
XBoardのEngine Settingsダイアログ（`dialogs.c`170〜179行）とWinBoardの同じダイアログ（`winboard/wsettings.c`の`GetOptionValues`、381〜418行）も、同じ上限で`opt->textValue`へ値を書き込む。
`MSG_SIZ`は512（`common.h`196行）であり、そこから`opt->textValue - opt->name`の16バイトを引いた上限は496バイトとなるので、上限は残りの2バイトとは無関係に決まる。
したがって、長さ`L`バイトの値を設定すると、終端のNULを含む`L + 1`バイトが残り2バイトの位置へ書き込まれ、書き込みは確保を要求した18バイトの領域を`L - 1`バイト越える。
4バイトの値なら3バイト、300バイトの値なら299バイトを越える。
領域を越えた書き込みが隣の領域を壊すかどうかは、メモリアロケータが実際に割り当てた大きさによる。

GTK版のEngine Settingsダイアログには、これとは別に入力欄の文字数の上限がある。
`gtk/xoptions.c`では、文字列型の入力欄の幅`w`を、オプションを表す構造体の`max`が0のときに205と決め（1,458行）、その値を`gtk_entry_set_max_length`へ渡している（1,516行）。
このため、205文字を超える値は入力欄に入らない。

一方、ファイル名型（`-file`）のオプションを`-firstOptions`の経路で指定した場合は、`opt->textValue`へ値が書き込まれない。
`ParseOption`の`switch (opt->type)`（17,259〜17,272行）には`ComboBox`、`TextBox`、`Spin`、および`CheckBox`の分岐しかなく、`FileName`は`default`の分岐へ進むため、`option 名前=値`の送信だけが行われる。
ただし、Engine Settingsダイアログの経路では、ファイル名型でも文字列型と同じ書き込み越えが生じる。
`dialogs.c`の該当の処理は`TextBox`（文字列型）、`FileName`（ファイル名型）、および`PathName`（ディレクトリ名型）を同じ分岐で扱い（166〜168行）、`safeStrCpy(*dest, val, MSG_SIZ - (*dest - opts[i].name))`で書き込む（179行）。エンジンのオプションでは、この`*dest`が`opt->textValue`である（170行）。
WinBoardの`GetOptionValues`も、この3つの型を同じ分岐で扱う（`winboard/wsettings.c`401〜403行）。
GTK版の入力欄の上限は、ファイル名型では150文字である（`gtk/xoptions.c`1,459行）。

`-firstOptions`の中のオプション名は、完全一致ではなく前方一致で探される。
`ParseOption`は、`-firstOptions`の文字列全体から、エンジンが宣言したオプション名を`strstr`で探し、見つかった位置が文字列の先頭かコンマの直後であれば、そこから次のコンマの手前までを取り出し、`option `に続けて送る（17,254〜17,258行）。
一致した文字列の直後でオプション名が終わっているかどうかは調べない。
このため、エンジンが文字列型のオプション`RuleSet`を宣言していると、`-firstOptions "RuleSetFile=/path"`の`RuleSetFile=/path`は、エンジンが`RuleSetFile`を宣言しているかどうかによらず、`RuleSet`の指定として処理される。
`ParseOption`は、送る行`option RuleSetFile=/path`の中の最初の`=`より後ろを`RuleSet`の値として`opt->textValue`へ書き込むので、上の書き込み越えが起こる。
書き込み越えを避けるには、エンジンに別のオプションを加えるときに、既存の文字列型のオプションの名前で始まる名前を避ける必要がある。

`-firstInitString`の文字列は、`InitChessProgram`がそのままエンジンへ送る（10,852行）だけで、`ParseOption`も`opt->textValue`も通らないため、オプションの値を保存する領域を越える書き込みは生じない。
起動引数の値を読む領域は1つの131,072バイト（128×1,024）の配列であり（`args.h`70行と963行）、`SendToProgram`は受け取った文字列を別の領域へ複写せずに、その長さのまま書き出す（16,880〜16,881行）。
したがって、起動引数として直接渡した`-firstInitString`には、オプションの値の保存にかかる512バイト（`MSG_SIZ`）のような上限はかからない。
512バイトの領域を通るのは、エンジンを起動するコマンドの文字列の中に、目印の語`WBopt`に続けて埋め込んだXBoardの引数であり（`args.h`1,453〜1,465行）、この書き方で`-firstInitString`を渡すと512バイトで切り詰められる。

局ごとにエンジンを再起動する設定（`-xreuse`）では、再起動したエンジンに対して`-firstOptions`は解釈し直されず、保存してあるオプションの値が送り直される。
再起動したエンジンが送る`feature option=`は読み飛ばされ（17,355行）、`ParseOption`が呼ばれないからである。
代わりに`ResendOptions`（10,926〜10,949行）が、保存してあるオプションの値を`option 名前=値`として送り直す。
文字列型とファイル名型のオプションでは、送り直す値は`opt->textValue`である。
`-firstOptions`の経路はファイル名型の`opt->textValue`を更新しないので、送り直される値は、エンジンが宣言した既定値のままになる。
2026年12月29日に、minaseをXBoard 4.9.1の実機で動かしてこの挙動を確かめた（[実機確認の記録](../measurements/rule-set-input-forms/rule-set-input-forms-engine-and-xboard.md)）。
続けて対局させる設定（`-mg 2`）に`-xreuse`と`-xreuse2`を付けて`-firstOptions "EvalFile=<パス>,RulesFile=<パス>"`を指定すると、XBoardは起動時に始めたエンジンを1局目の前にも起動し直し、再起動したエンジンには`option EvalFile=`と`option RulesFile=`が値のないまま届き、`-firstOptions`に書いたパスは届かなかった。
同じ`-xreuse`と`-xreuse2`を付けた設定で`-firstInitString`に`option`の行を書いたときは、再起動のたびに、値のない`option`の後にその行が届いた。
局ごとの再起動をしない既定の設定では、`-firstOptions`の値は最初の対局の前に1回だけ届き、2局目には`new`だけが届いた。

GUIが送った行を受け取る側にも、行の長さの制限を持つものがある。
UCI（Universal Chess Interface）またはUSIのエンジンをCECPへ仲介するアダプターUCI2WB 4.1［W1］は、GUIから受け取る行を254バイトで切り詰める。
GUI側の受信ループは`UCI2WB.c`の`ReadLine(stdin, line, 254)`を呼び（464行）、`ReadLine`（240〜247行）は添字が上限の254に達した後の文字を同じ位置へ上書きして捨てる。

時計の残り時間については、XBoardの`SendTimeRemaining`（17,075〜17,101行）が人間対エンジン（`MachinePlaysWhite`、`MachinePlaysBlack`）でもエンジン対エンジン（`TwoMachinesPlay`）でも必ず自分の残り時間`time`と相手の残り時間`otim`を連続して送る。cutechess［U1］（`xboardengine.cpp`248〜268行）も時間無制限（1手あたり秒数上限を指定する`st 86400`を先に送る経路）を除き必ず`time`と`otim`の2行を続けて送る。

## 既存の調査メモに対する補足

- [hachu.md](hachu.md)はフォーク版（コミット`649ef114`、版数0.23）を対象とした記録であり、[中将棋統合競技規則案](../rules/chu-shogi.md)が典拠とするDebian収録の原作者版［H1］（コミット`df26f4a`、版数0.21）とは次の点が異なる。第1に、［H1］の`Highlight`（2,745〜2,803行）と`ParseMove`（2,715行）はじっとに対して移動元の升自身を`R`で塗り、`@@@@`だけでなく同一升1レグ（`e6e6`形式）の入力も受理する。第2に、［H1］は空き升を経由する2段階移動を生成しないため、空き升に`C`を塗らない。第3に、［H1］の`Setup2`（2,566〜2,581行）は`setboard`の引数で空白以降を切り落とさず盤面解析へ渡すため、手番欄つきのFENを受け付けない（手番欄の解析はフォーク版で追加された変更である）。
- [cecp.md](cecp.md)第5章が記す「じっとは`@@@@`に転用する」はHaChuのエンジン出力および時計クリック入力についての事実であり、XBoard上で人間が駒を指定してマウス入力する経路では、上記の移動元の升自身をハイライトする同一升1レグ（`usermove e6e6`）が使われる。
