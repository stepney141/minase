# 最短の詰み手数の確定と余詰の検索に関する先行実装と規約の調査

本書は、[最短手数の確定と余詰の検査の設計書](../plans/archived/mate-search-shortest-and-cooks.md)の根拠として、詰将棋を解くプログラムが最短の詰み手数をどう確定し、作意と別の詰み手順（余詰）をどう探すかを、公開のソースと説明書で調べた結果をまとめる。
あわせて、詰将棋と詰め中将棋の規約が早詰と余詰をどう定義するか、および将棋エンジンの通信規格USI（Universal Shogi Interface）がこれらを表す手段を持つかを記す。
調査日は2026年12月12日である。
df-pn（depth-first proof-number search、深さ優先の証明数探索）そのものの文献と実装は[詰み探索（df-pn）の先行研究と既存実装の調査](mate-search-prior-art.md)に、詰中将棋ソルバfmcsの詳細は[fmcsの調査](archived/fm-fmcs-survey.md)にあり、本書はそれらに書かれていない事項を扱う。

事実の収集は、調査役のエージェントが実装ごとに分担して行った。
設計書が方式の根拠に引く項目は、設計書の書き手が出所を読み直して照合しており、該当する項目を「参考資料」節に挙げる。
GPL（GNU General Public License）のコードと、利用条件の表示がない文章は転記せず、要旨と所在だけを記す。

## 結論

最短の詰み手数を確定する公開の実装は、調べた範囲では、どれも「M手以内で詰む」ことと「それより短い上限では詰まない」ことの組を使って最短を確定する。
KomoringHeights、fmcs、およびrshogiは、最初に見つけた詰みの手数から上限を2手ずつ縮めて探索し直し、詰まなくなる直前の手数を最短とする。
上限つきの結果を置換表に持つ方法は2通りあり、KomoringHeightsは1つのエントリに詰み手数の上界と不詰手数の下界を持ち、fmcsは表を引く鍵に深さを含める。
証明木の中で手を選び直すだけの後処理を行う実装（tanuki-詰将棋エンジン、shtsume、KomoringHeightsの旧版）については、作者自身が最短を保証しないと書いている。
df-pnの枠内で最短性を証明する学術論文は、先の調査と同じく見つからなかった。

余詰の検索を持つ実装（fmcs、柿木将棋、脊尾詰、SnifferDog）は、1本の基準の手順（作意、または最初に得た解）に現れる攻め方の手番だけを調べる。
最終手だけが異なる詰みは、柿木将棋とfmcsが通常の余詰から外す。
手順前後や迂回を余詰と区別して分類する実装は柿木将棋とSnifferDogであり、分類の基準は公開されていない。

用語については、どの典拠も早詰を余詰の一種（作意より短い余詰）として扱う。
持ち駒のない詰め中将棋では、駒余りと、打った合駒についての無駄合の概念がなくなる。
「攻め方は最短、受け方は最長」だけを正解とする最善詰の規則では、作意より長い余詰を問わない。

USIは、最短性と複数の解のどちらについても定めていない。
最短の確定や余詰の検索を切り替える実装は、どれもUSIオプションを使い、`go mate`の引数は増やしていない。

## 最短手数を確定する実装

| 実装（版、利用条件） | 方式 | 出所 |
|---|---|---|
| KomoringHeights v1.1.0（コミット`f1627f48`、GPL v3） | 探索を「残りlen手以下で詰むか」の判定にし（lenは探索に与える手数の上限）、詰みが返るたびに上限を結果の手数から2手下げて探索し直す。詰まなくなったら2手戻して手順を作り直す。置換表は反復の間で消さない。USIオプション`PostSearchLevel`の値は`None`、`UpperBound`、`MinLength`であり、既定の`MinLength`が最短性を保証する。`None`では、N手詰の問題にN手より短い手順を返すことがあると同梱の文書が断っている。 | `komoring_heights.cpp`の`SearchMainLoop`、`engine_option.hpp`、`docs/EngineOptions.txt` |
| KomoringHeights v1.1.0（置換表） | 置換表のエントリは64バイトで、詰み手数の上界と不詰手数の下界を持つ。照会の手数が上界以上なら詰み、下界以下なら不詰、その間なら未確定として扱う。千日手に依存する結果は、手順の経路を鍵として引く別の表に手数つきで入れる。 | `ttentry.hpp`、`repetition_table.hpp` |
| KomoringHeights v0.4.0とv0.5.0 | v0.4.0は証明木を掘り直す追加の探索で、v0.5.0は詰みの後に手数を値とするαβ型の再探索で、手順を組み直す。どちらも最短を保証しない。作者は、千日手を避ける手順での無限ループと、置換表のエントリの回収との干渉を理由にv0.5.0の後処理を廃し、探索そのものを手数つきの判定に改めたと述べている。 | 作者の記事（2022年1月11日、2022年12月30日） |
| fmcs 0.03.003（神無次郎） | 最初の解の手数mに対し、上限をm−2に下げた探索を、詰まなくなるまで繰り返す。続いて、変化の中にある早詰を探して、短い詰みに置き換える。置換表に当たる節点の表の鍵は、局面と深さの組である。`/ENSSM`の指定で早詰の検索を省ける。 | [fmcsの調査](archived/fm-fmcs-survey.md)とその付録 |
| rshogi（コミット`92edb02`、GPL v3） | USIオプション`MateShortest`の値は`Off`（既定）、`Tsume`、`All`、`Estimate`である。`Tsume`と`All`は、ある手数で詰むことと、2手短くは詰まないことを証明する。手順を求め終わる前に制限時間に達すると`checkmate timeout`を返す。余詰と変化同手数は報告しないと明記している。 | `crates/rshogi-usi/README.md` |
| SnifferDog 1.15（神無七郎） | 攻め方最短かつ受け方最長だけを正解とする最善詰の検討を主な用途とする。検討は、詰みの発見、早詰の確認、および非限定と変化別詰の検出の3段で進む（非限定と変化別詰の意味は、後の用語の表にある）。「略式検討」で早詰の確認を省ける。 | 取扱い説明書（2024年9月25日） |
| やねうら王（コミット`360caa07`、GPL v3） | 詰み探索の共通の入口は、探索の目標として`AnyMate`、`PreferShort`、`OptimalLine`の3つを定義するが、公開ビルドのソルバは`AnyMate`だけを受け付け、得た手順が最短である保証はないとコメントに書く。研究用のビルドにだけ、11手から31手までの上限の範囲で最短の手順を証明する試験的なソルバがある。 | `source/mate/mate.h`、`source/mate/gps_dfpn/` |
| tanuki-詰将棋エンジン（同コミット） | `MorePreciseMatePv`（既定は有効）は、探索済みの節点の中で攻め方は最短、受け方は最長の手を選び直す。正規の手順である保証はないとコメントに書く。 | `tanuki-mate-search.cpp` |
| shtsume v1.2.7e（コミット`c48a8fa9`、MIT） | 置換表の値は証明数、反証数、詰み手数の3つ組である。`search_level`（既定0）の回数だけ、解の手順に現れる局面で、より短い別の詰みを追加で探す。最短は保証しないとWikiに書かれている。 | `shtsume.c`、Wiki「探索レベルと詰手順」 |
| 柿木将棋 | 長手数用の解図は最短を保証せず、変化別詰を答えることがある。短手数用（二十数手以下）は最短の解を出す。 | 作者の「柿木将棋の詰将棋の機能」（2017年8月12日） |
| 脊尾詰 1.2 | 余詰の検索をしなければ最初に見つけた手順を答え、最短は保証しないと明記する。 | 配布ページ（2017年5月20日版） |
| Popeye v4.103、Chest 3.x（チェスプロブレムの解図ソフト） | Popeyeは、手数を短い方から2半手（双方が1手ずつ指す分）ずつ増やす反復深化で、最短の解を先に得る。Chestは、探索のどの深さの局面でも、深さ1から反復深化する。 | Popeyeの`solving/find_shortest.c`、ChestのREADME |

詰将棋では詰みが必ず攻め方の着手で成立するので、手数の偶奇が一定になり、上限を2手ずつ縮める方式で足りる。
KomoringHeights、fmcs、およびrshogiは、いずれもこの前提に立つ。

最初の詰みの発見に対して最短の確定が要した時間を記録した資料は、2件だけ見つかった。
1件は本リポジトリのfmcsの測定（[測定記録](../measurements/adhoc/fmcs-tsume-collection.md)）であり、fmcsの作者が詰むと注記した122問で、詰みの発見までの時間の中央値が0秒、最短の確定までの時間の中央値が2秒、最大が176秒だった。
もう1件はKomoringHeights v0.5.0の第三者の報告であり、本探索の39ミリ秒に対し、後処理を含む終了までに12,375ミリ秒を要した（KomoringHeightsのIssue 5、2022年9月19日のコメント）。

文献では、Kishimoto「詰将棋を解くための探索技術について」（人工知能学会誌26巻4号、2011年）が、df-pnは最短の詰み手順を常には返せないが、返した詰みと不詰の正しさは保証できると述べる。
Saffidine「Minimal Proof Search for Modal Logic K Model Checking」（JELIA 2012）は、費用が最小の証明を返す証明数探索の変種を示すが、最良優先の探索であり、置換表を扱わない。

## 余詰の検索を持つ実装

| 実装 | 調べる範囲と定義 | 打ち切りと出力 |
|---|---|---|
| fmcs、fmza | 採用した手順に現れる攻め方の節点で、その手順に属さない未確定の手を、問題に指定された手数以内で探索し直す。fmzaは`/EXXD=<n>`でこの上限を延ばす手数を指定でき、既定の0では延ばさない。説明書は、長手数の余詰は最善ではないので問わないと述べる。 | fmcsの最善詰では、解の数の上限`/L<n>`（既定10）が2以上であっても上限の件数で余詰の検索を止めず、1のときに余詰の検索を始めない（[2026年12月26日の調査](fmcs-best-mate-spec.md)で確かめた）。`/ENSAM`で余詰の検索を省ける。上の測定記録では、最終手だけが異なる解は余詰の数に含まれていない。 |
| 柿木将棋 | 利用者が設定した作意の手順に対し、作意と異なる手で詰めば余詰とする。単純に判定できる場合だけ、非限定または迂回と表示する。通常の検査は最終手の余詰を検出せず、1手詰の局面で実行すると調べる。 | 設定により余詰を1件検出した時点で中断できる。 |
| 脊尾詰 1.2 | 最初に見つけた手順から分岐する別の詰み手順を探す。迂回と非限定も余詰として示すことがあると断る。 | USIオプション`Do_YoTsume_Search`と`YoTsume_Second`（1秒から3,600秒）で切り替える。最大20通りを表示する。 |
| SnifferDog 1.15 | 標準では、作意以外の解を非限定として、存在だけを報告する。最善詰の規則で「余詰検討」を指定すると長手数の余詰も探し、上限の手数を指定できる。既出の局面へ戻る余詰と作意へ合流する余詰は迂回と表示する。 | 打ち切りの条件と出力の形は確かめていない。 |
| KomoringHeights v0.5.0 | 手順に現れる攻め方の局面（最終手を除く）で、手順以外の手の置換表の状態を表示するだけで、追加の探索はしない。v1.0.0で廃止された。v1.xは、根に限り`MultiPV`で次善の手も詰むかどうかを調べる。 | `info`の行に出す。 |
| ShogiBoardQ（詰将棋の生成の検査） | 攻め方の王手をすべて調べ、詰む王手が2つあれば手数の長短を問わず余詰とする。受け方の同手数の応手はすべて本手順として扱う。最終手の複数解は設定で許容できるが、初手では許容しない。 | 生成した問題の採否に使う。 |
| Popeye | 余詰という分類を持たない。条件を満たす初手をすべて解として出力するので、余詰に当たる初手は複数の解として現れる。 | 木の形で出力する。 |

長井と今井の「詰将棋における変別チェックと余詰探索を同時に行える新しいアルゴリズムの提案」（ゲームプログラミングワークショップ2001）は、抄録で、作意以外の王手でも詰む手順を余詰と定義している（題名の「変別」は変化別詰の略である）。
本文は読めなかった。

## 証明木から本手順を取り出す方法

本手順は、攻め方が最短で詰め、受け方が最長で逃げる1本の手順をいう。
最短を保証する実装のうち、KomoringHeights v1.1.0は、最短の確定の後に、攻め方の節点では残りlen手で詰む手を、受け方の節点では残りlen−2手の探索で詰みを逃れる手を探し直して手順を作る。
fmcsは、木を整理して、攻め方の節点では残りの手数が最小の子を、受け方の節点では最大の子を残す。
最短を保証しない実装（tanuki-詰将棋エンジン、やねうら王の`Mate::Dfpn`、GPS将棋の将棋ライブラリOSL）は、証明済みの子の中で攻め方は最短、受け方は最長を選び、未探索の手は見ない。

受け方の応手が同手数で複数あるときの選び方を定めた規約は、詰め中将棋の資料には見つからなかった。
普通の詰将棋は持ち駒の余らない手順を優先し、それも複数ならどれを答えてもよいとする。
実装は、探索後の並びの先頭（KomoringHeights）か、手の生成順で先の手（tanuki-詰将棋エンジン、やねうら王）を採る。

## 詰将棋と詰め中将棋の用語と規約

| 用語 | 典拠が定める内容（要旨） | 持ち駒のない詰め中将棋での扱い |
|---|---|---|
| 余詰 | 作意の手順に直結して併存する、攻め方の別の着手による詰み。作意の手順に現れる攻め方の手番に限る（全日本詰将棋連盟の規約草案である綿貫規約、1963年）。 | 同じ概念がある。 |
| 早詰 | 余詰のうち、作意より短いもの。余詰と重ならない別の概念とする定義は見つからなかった。 | 同じ概念がある。 |
| 長手数の余詰 | 普通の詰将棋では余詰に含める（綿貫規約）。 | 最善詰の規則（Web Fairy Paradiseのルール集、fmzaの説明書）は問わない。 |
| 最終手余詰 | 最終の着手の別手順を、同手数に限って許容する（綿貫規約）。1手詰の作品では許容しない（スマホ詰パラのルール）。 | 同じ概念がある。Web Fairy Paradise第200号は、古図式の解析で、最終手余詰を許容の範囲としている。 |
| 手順前後、迂回、非限定 | 手順前後は手の順序を入れ替えた手順、迂回は遠回りして同じ局面へ合流する手順、非限定は打つ場所や成るかどうかがどれでも詰む手をいう。軽いものを許容し、完全と不完全の境界は選者の裁量とする（綿貫規約）。 | 手順前後は同じ概念がある。持ち駒を打つ場所の非限定はなくなる。迂回の扱いは確かめていない。 |
| 変化同手数 | 受け方の応手による同手数の分岐であり、余詰ではない。どちらを答えても正解とする（詰将棋パラダイス）。 | 同じ概念がある。 |
| 変化別詰 | 受け方が作意と違う応手をした後の、攻め方の別の詰め方。作品の欠陥ではない（綿貫規約）。 | 同じ概念がある。 |
| 無駄合、駒余り | 普通の詰将棋では、無駄合を受け方の応手と手数から除き、同手数なら駒の余らない手順を本手順とする。 | 駒余りと、打つ合駒の無駄合はなくなる。駒を動かす合駒は手数に数える（山口成夫のルール）。 |

山口成夫「普通詰中将棋のルール」は、攻め方は最も早く詰める手を、受け方は最も手数の長くなる手を選ぶとし、千日手は回数を問わず攻め方の負けとする。
日本中将棋連盟が定めた詰め中将棋の規約は見つからなかった。
同連盟が公開する『中将棊絹篩』の一覧には、各問題に「11手3種」「不詰」のような注記があるが、余詰と早詰の定義は書かれていない。

チェスプロブレムでは、世界チェスコンポジション連盟の規約が、作者の解と初手が異なる解をcook、初手の後に規定を満たす方法が複数ある状態をdual、規定より少ない手数で規定を満たす方法をshort solutionと呼び分ける。
詰将棋の余詰は、このうちcookとdualの両方を含む。

## USIでの表現とGUIの扱い

USIの正式な定義とされる将棋所の文書は、`go mate <ミリ秒>|infinite`と、応答の`checkmate <手順>|nomate|timeout|notimplemented`を定め、探索中の`info`を認める。
返す手順が最短であること、詰み手順が複数あるときの扱い、および`go mate`の最中に`stop`を受けたときの応答は定めていない。
USIの原案（2007年1月24日）は`go mate <x>`のxを手数としていたが、将棋所の文書は、これを制限時間に改めたと明記している。

エンジンの独自の拡張は、どれもUSIオプションで切り替える。
KomoringHeightsの`PostSearchLevel`、rshogiの`MateShortest`、tanuki-詰将棋エンジンの`MorePreciseMatePv`、shtsumeの`search_level`、および脊尾詰の`Do_YoTsume_Search`がこれに当たる。
`go mate`に時間以外の引数を足した実装と、複数の解を`checkmate`の行に載せる実装は見つからなかった。
KomoringHeightsは、詰みが返るたびに、手数とその上界を`info`の行で知らせる。
KomoringHeightsは、上限を縮める途中で停止すると、直前の詰みの手順をそのまま`checkmate`で返し、最短を確かめ終えていないことを示す出力を持たない（ソースの読解によるもので、実行しては確かめていない）。

GUIの側では、ShogiHome（コミット`dd807c94`）が、`checkmate`に続く手順の合法性だけを検査し、手順の長さをそのまま詰みの手数として表示する。
`checkmate timeout`を受けたときの表示については、対応する処理がソースに見当たらなかった（実行しては確かめていない）。
将棋所とShogiGUIの説明書には、最短性、複数の解、および余詰についての記述がない。

## 設計書の規約が確認を求める実装

[設計書の書き方](../plans/README.md)は、エンジンの機能の設計書を起案するときに、やねうら王、Stockfish（Fairy-Stockfish）、HaChu、および対局ツールの該当する実装を確かめるよう求めている。
確かめた結果は次のとおりである。

| 実装（版） | 最短手数の確定 | 余詰の検索 |
|---|---|---|
| やねうら王（`360caa07`） | 公開ビルドにはない。研究用のビルドに、上限つきの試験的なソルバがある。 | ない。 |
| Stockfish（タグ`sf_19`） | ない。`go mate N`は、反復深化の1回が終わった時点で、詰みの手数が指定以内なら探索を止める指定であり、より短い詰みがないことの証明にはならない。 | ない。 |
| Fairy-Stockfish（`4779441`） | ない。USIでも`go mate`の値を手数として読み、`checkmate`を返さない。 | ない。 |
| HaChu（Debianの`822d512`） | ない。詰将棋モードは、αβ探索の終局の判定を切り替える指定である。 | ない。 |
| cutechess-cli（v1.5.1） | ない。 | ない。 |
| fastchess（v1.8.3-alpha） | ない。`-check-mate-pvs`は、エンジンが申告した詰みの手数と読み筋（PV）の長さの整合を警告として検査するだけである。 | ない。 |

## 確かめられなかった事項

- fmcsとfmzaの説明書の原文は、2026年12月12日の調査では読み直しておらず、[fmcsの調査の付録](archived/fm-fmcs-survey/docs-and-collections.md)の記録によった。その時点で確かめられなかった`/L<n>`が数える解の定義、最終手だけが異なる解を除く条件、およびfmcsが同手数の応手のどれを本手順に採るかの3点は、2026年12月26日の[fmcsの最善詰の仕様の調査](fmcs-best-mate-spec.md)が逆コンパイル結果から読み取った。説明書はこの3点を定めていない。
- 柿木将棋の手順前後と迂回の判定の基準、脊尾詰の余詰の検索が調べる節点の範囲と手数の上限、およびSnifferDogの最終手余詰の扱いは確かめられなかった。
- 東大将棋となのは詰めは、機能を説明する一次資料が見つからなかった。なのは詰めのソースは公開されていない。
- 長井と今井（2001年）の本文、詰将棋の規約案である川崎規約（1999年）の本文、および全日本詰将棋連盟の現行の規約は確かめられなかった。
- KomoringHeights v1.xの最短の確定が、最初の詰みの発見に対して要する時間の比を記録した資料は見つからなかった。
- SnifferDog、ShogiBoardQ、柿木将棋、脊尾詰、および用語の典拠についての記述は、調査役の報告によるものであり、設計書の書き手は出所を読み直していない。

## 参考資料

設計書の書き手が出所を読み直して照合した項目は、次のとおりである。

- KomoringHeightsの上限を2手ずつ縮める反復、`PostSearchLevel`の値と既定、およびエントリの2つの手数（[komoring_heights.cpp](https://github.com/komori-n/KomoringHeights/blob/f1627f48eb5ea47f60eddf525d3e006a73a6e5cb/source/engine/user-engine/komoring_heights.cpp#L186-L254)、[engine_option.hpp](https://github.com/komori-n/KomoringHeights/blob/f1627f48eb5ea47f60eddf525d3e006a73a6e5cb/source/engine/user-engine/engine_option.hpp#L100-L109)、[EngineOptions.txt](https://github.com/komori-n/KomoringHeights/blob/f1627f48eb5ea47f60eddf525d3e006a73a6e5cb/source/engine/user-engine/docs/EngineOptions.txt)、[ttentry.hpp](https://github.com/komori-n/KomoringHeights/blob/f1627f48eb5ea47f60eddf525d3e006a73a6e5cb/source/engine/user-engine/ttentry.hpp#L105-L115)）。
- rshogiの`MateShortest`（[README.md](https://github.com/SH11235/rshogi/blob/92edb02f48b242089770cb70d69d70a69ffa6ec2/crates/rshogi-usi/README.md)）。
- やねうら王の探索の目標の定義と、手順が最短である保証はないというコメント（[mate.h](https://github.com/yaneurao/YaneuraOu/blob/360caa07f972258b9c222c83cbb1319727dbce05/source/mate/mate.h#L244-L252)）。
- Stockfishの`go mate`の停止条件（[search.cpp](https://github.com/official-stockfish/Stockfish/blob/sf_19/src/search.cpp#L549-L552)）と、Fairy-Stockfishの同じ条件（[search.cpp](https://github.com/fairy-stockfish/Fairy-Stockfish/blob/4779441312a5ddfbee5e340ce46a6b95d23cd421/src/search.cpp#L518-L523)）。
- HaChuの詰将棋モード（[hachu.c](https://salsa.debian.org/debian/hachu/-/blob/822d512180b7d94bb85a55f871445b30393f7f8a/hachu.c#L2046-L2064)）、cutechess-cliの裁定の一覧（[help.txt](https://github.com/cutechess/cutechess/blob/v1.5.1/projects/cli/res/doc/help.txt#L89-L112)）、およびfastchessの読み筋の検査（[match.cpp](https://github.com/Disservin/fastchess/blob/v1.8.3-alpha/app/src/matchmaking/match/match.cpp)）。
- ShogiHomeの手数の表示（[index.ts](https://github.com/sunfish-shogi/shogihome/blob/dd807c9495edd1ba460de607df72b1a6513e803a/src/renderer/store/index.ts#L1319-L1335)）。
- fmcsの最短の確定と余詰の数（[fmcsによる付属作品集150問の解答測定](../measurements/adhoc/fmcs-tsume-collection.md)）。

そのほかの出所は次のとおりである。

- shtsume：[shtsume.c](https://github.com/hkijin/shtsume/blob/c48a8fa9233df0ec9c0b3b382378d6d9a52974c9/source/shtsume.c#L196-L227)。
- Popeye：[v4.103](https://github.com/thomas-maeder/popeye/tree/v4.103)の`solving/find_shortest.c`。
- KomoringHeightsの作者の記事：[v0.4.0](https://komorinfo.com/blog/komoring-heights-v040/)（2022年1月11日）、[v1.0.0](https://komorinfo.com/blog/komoring-heights-v1/)（2022年12月30日）。第三者の報告は[Issue 5](https://github.com/komori-n/KomoringHeights/issues/5)にある。
- SnifferDog：[取扱い説明書](http://k7ro.sakura.ne.jp/sd/SnifferDog.pdf)（1.15版用、2024年9月25日）。
- 柿木将棋：[柿木将棋の詰将棋の機能](http://kakinoki.o.oo7.jp/free/KakinokiShogiTsume.pdf)（2017年8月12日）、[柿木将棋VIIIの補足説明](https://kakinoki.o.oo7.jp/kakinoki8hosoku.htm)（2007年5月8日）。
- 脊尾詰：[配布ページ](http://panashogi.web.fc2.com/seotsume.html)（2017年5月20日版）。
- ShogiBoardQ：`docs/dev/tsumeshogi-generator.md`（コミット`da925a4f`、2026年12月10日）。
- 綿貫規約の転載：<http://onkotisin.org/tume/tumeruru/watanuki.htm>。詰将棋パラダイス「詰将棋の解き方」：<http://tsumepara.com/contents/2rule/solution.htm>。スマホ詰パラ「詰将棋のルール」：<https://aws.tumepara.com/tsp/webs/rule>。
- 山口成夫「普通詰中将棋のルール」：<http://www.asahi-net.or.jp/~xr9s-ymgc/tume/tumechurule.html>。同「チェス式詰中将棋のルール」：<https://www.asahi-net.or.jp/~xr9s-ymgc/tume/tumechurule_hensoku.html>。同「詰中将棋・今後の課題」：<https://www.asahi-net.or.jp/~xr9s-ymgc/tume/tumechukadai.html>。
- Web Fairy Paradise第200号：<https://tsume-springs.com/web-fairy-paradise/WFP200.pdf>。神無七郎「WFP作品展登場ルールのまとめ」：<http://www.dokidoki.ne.jp/home2/takuji/wfprule97.pdf>。
- 日本中将棋連盟『中将棊絹篩』の一覧：<https://www.chushogi-renmei.com/DHTML/tumeshogi/index.htm>。世界チェスコンポジション連盟の規約：<https://www.wfcc.ch/rules/codex>。
- 将棋所「USIプロトコルとは」：<http://shogidokoro2.stars.ne.jp/usi.html>。USIの原案：<http://web.archive.org/web/20150525174702/http://www.glaurungchess.com/shogi/usi.html>。
- 長井と今井（2001年）の抄録：<https://ipsj.ixsq.nii.ac.jp/record/97475/files/IPSJ-GPWS2001002.pdf>。
