# ソルバとモデル検査器をゲームの規則と並行処理に使った先行例、および関連する道具の調査

本書は、SMTソルバ、状態遷移系のモデル検査器、およびRustの並行コードの実行順序を探索する道具について、盤上ゲームの規則とゲームエンジンの並行処理へ使った先行例と、道具の現状を一次資料で調べた結果をまとめる。
調査日は2026年12月19日であり、ウェブ資料とリポジトリはすべてこの日に確認した。
二次資料でしか確かめられなかった事実と、資料から推論した事項には、その旨を書く。
先行する調査メモ[ゲームの規則実装を形式検証した先行例とRustの検証器の調査](formal-verification-prior-art.md)に書いた事実は繰り返さない。
調べた事実を中将棋エンジンminaseへどう当てはめるかは、[規則実装の形式検証の実現可能性と検証を強める候補](../proposals/rules-formal-verification.md)の「2026年12月19日の追記」の節に書く。

本書で使う用語を先に定める。
SATソルバは論理式を真にする割り当てがあるかを判定するプログラムであり、SMTソルバはそれを整数やビット列の式へ広げたものである。
状態遷移系のモデル検査は、対象を状態と遷移の規則として専用の言語で書き、到達できる状態を機械的に調べて、性質に反する状態や実行列を探す方法である。
実行順序の探索は、並行プログラムのスレッドが切り替わる順序を道具が制御し、多数の順序で同じテストを実行する方法であり、全部の順序を調べる全数の方式と、乱数で選ぶ乱択の方式がある。
弱いメモリは、スレッドの間で共有する値への原子操作に、最も強い順序である`SeqCst`より弱い順序を指定したときに、あるスレッドの書き込みが別のスレッドから遅れて見える振る舞いをいう。
有界モデル検査は、ループの展開の回数などに上限を置き、その範囲で起こり得る全部の入力を調べる方法であり、検査器に渡す検査の入口の関数をハーネスという。
実行記録の照合は、実装が出力した事象の列を、モデルが許す実行列かどうかモデル検査器で調べる方法をいう。

## 結論

盤上ゲームの規則を、SMTソルバや状態遷移系のモデル検査器で書いた例は、小さなパズルと教材にほぼ限られる。
中将棋を対象にした例は見つからず、変則将棋ではどうぶつしょうぎをZ3へ符号化した未完成のリポジトリが1件あるだけである。
ビットボードの演算や合法手生成器を、素朴な定義とSMTソルバで突き合わせた例も見つからなかった。
規則書の不備を見つけた記録は、ボードゲームSplendorの規則をTLA+で書いた1件である。
規範文書の条項の衝突と欠落を機械で探す検査は、法令を形式化する言語Catalaにある。

有界モデル検査器Kaniは、0.65.0からZ3、cvc5、およびBitwuzlaをソルバとして選べる。
ソルバの交換で検査の時間が大きく縮んだ例と、逆に延びた例の両方がある。
交換が、ソルバを呼ぶ前の段階である記号実行の時間とメモリに効くと明記した資料は見つからなかった。

Rustの並行コードの実行順序を探索する道具のうち、loomとshuttleは同期の型をビルドの条件で差し替える必要があり、標準ライブラリの`thread::Builder::spawn_scoped`に当たる手段を持たない。
RustのインタプリタであるMiriは、コードを書き換えずに実行順序を乱択で試せるが、全数ではなく、他言語の関数を実行できない。
Kaniは並行処理を対象外とし、逐次のコードとして扱う。

チェスと将棋のエンジンで、loom、shuttle、またはMiriを使う例は見つからなかった。
並行探索、スレッドの間で共有する置換表、または停止の通知をモデル検査や証明で扱った例と、エンジンとGUIの間の通信手順であるUCIやUSIを状態機械として形式化した例も見つからなかった。
エンジン本体の継続的な検査でThreadSanitizerを使うのは、調べた13本のうちStockfishだけである。

手書きのモデルと実装を結びつける作業は、先例では主な費用になっている。
実行記録の照合は、分散台帳CCFで仕様の導出に約2人月を要し、MongoDBでは2人が10週かけた後に中止された。

## 盤上ゲームの規則をソルバやモデル検査器で扱った例

次の表は、見つかった例を、道具と検査した性質とともに並べる。
KringsとKörnerによるチェスの例は、先行する調査メモにあるので除く。

| 例 | 道具 | 対象と検査した性質 | 結果と、著者が書く限界 |
|---|---|---|---|
| [tlaplus/Examples](https://github.com/tlaplus/Examples)（コミット`59fd4c8`、2026年12月15日） | TLA+とその検査器TLC | N-Queens、Klotski、ハノイの塔などのパズル。「解に到達しない」という不変条件をわざと置き、反例を解として得る。 | 二人で対戦する盤上ゲームの仕様は一覧にない。 |
| [timdef/splendor-tla](https://github.com/timdef/splendor-tla/blob/f4631fd/FINDINGS.md)（コミット`f4631fd`、2026年12月2日） | TLA+とTLC | ボードゲームSplendorの規則。「手番の者に合法手が必ずある」などを不変条件として置き、反例を探す。全数の探索は小さな設定でしか終わらず、全体は乱択の模擬実行で調べている。 | 合法手が1つもない状態を約20手目に見つけ、規則書がこの状況を扱っていないと記録した。作者は、模擬実行の結果が示すのはその状態が起こり得ることまでであり、頻度は分からないと注記している。 |
| Krings、Leuschelほか「[Three is a crowd: SAT, SMT and CLP on a chessboard](https://stups.hhu-hosting.de/downloads/pdf/crowdedchessboard.pdf)」（PADL 2018） | 仕様記述言語BとProB、SAT、SMT | チェスの駒を互いに利かないように盤へ置くパズル。駒の利きの関係をBで書く。 | SMTの量化子を使う版は遅く、展開が要った。高水準のBのモデルは、ProBの既定のソルバでは5×5の盤しか解けなかった。 |
| [manfredscheucher/ksat-chess](https://github.com/manfredscheucher/ksat-chess/blob/6d282fb/doc/encoding.md)（コミット`6d282fb`、2026年12月8日） | SAT | 双方が協力してN手で詰みに至る手順を探す。キャスリング、アンパッサン、成り、および王の安全を符号化する。 | 詰みと手詰まりについては必要条件だけを符号化し、解の候補を参照用の指し手生成器で再生して確かめる。8手の問題は29,742変数、224,222節である。相手が最善を尽くす詰みは対象外である。 |
| Maliković「[SAT-based Analysis of the Legality of Chess Endgame Positions](https://archive.ceciis.foi.hr/public/conferences/1/papers2014/653.pdf)」（CECIIS 2014） | SAT | キングとルーク対キングの局面の合法性と1手の遷移。 | 1,041,262変数、6,391,975節で、式の生成に1,659.69秒、求解に909.02秒を要した。 |
| [shunichironomura/dobutsu-shogi-z3](https://github.com/shunichironomura/dobutsu-shogi-z3/tree/ede6eec)（コミット`ede6eec`、2025年7月9日） | Z3 | どうぶつしょうぎ。駒の動き、持ち駒、打ち、成り、および勝ちの条件を符号化し、N手の詰みを探す。 | リポジトリの説明には未完成と書かれており、2025年12月21日にアーカイブされた。反復（千日手）の扱いは見つからなかった。 |
| Schiffel、Thielscher「[Automated Theorem Proving for General Game Playing](https://ijcai.org/proceedings/2009/0155.pdf)」（IJCAI 2009） | 解集合プログラミング | ゲーム記述言語GDLで書いた12のゲームについて、手番がただ1つに定まること（手番の一意性）、升の内容がただ1つに定まること、およびゼロ和であることを、初期局面と1手の遷移の帰納法で証明する。 | チェッカーは手番の一意性を0.02秒で証明したが、盤の性質は1 GBのメモリの上限で打ち切られた。 |
| Ruan、Thielscher「[Model Checking Games in GDL-II](https://cgi.cse.unsw.edu.au/~mit/Papers/CGW12.pdf)」（2012年） | 知識のモデル検査器MCK | 不完全情報のゲームについて、合法手や終局を対局者が知っているかを検査する。 | 70変数の三目並べの変種で、深さ3の性質に26,782.95秒かかり、深さ4は24時間で終わらなかった。 |

次の例は見つからなかった。

- 中将棋をソルバやモデル検査器で扱った例。検索語は「中将棋 形式検証 OR モデル検査 OR SMT」と「chu shogi formal verification」である。
- ビットボードの演算または合法手生成器と、素朴な参照実装との等価性を、Z3、cvc5、またはBitwuzlaで検査した例。見つかったチェスエンジンは、どれも、指定した深さまでの手順の総数を数えるperftの値の一致で正しさを確かめていた。
- Alloy、SPIN、cvc5、またはBitwuzlaで、二人で対戦する盤上ゲームの規則を書いた例。
- 本将棋の詰将棋をSATやSMTへ符号化した例。

### 履歴に依存する規則の扱い

反復や手数のように対局の履歴に依存する規則は、どの例も範囲を限るか、仮定を置いて扱っている。

- GDLで書かれたチェス（[chess.kif](http://games.ggp.org/base/games/chess/chess.kif)、2006年5月10日改訂）は、手数を201で打ち切り、反復による引き分けを書いていない。
- [lighttransport/tinyshogi](https://github.com/lighttransport/tinyshogi/blob/9e43f5a/formal/PLAN.md)（コミット`9e43f5a`、2026年11月23日）は、Lean 4で書いた本将棋の仕様に千日手を含める。Cの実装は64ビットのハッシュ値を比べるので、計画書は、値の衝突がないという仮定の下で証明するとしている。計画書の原文は「Repetition compares 64-bit Zobrist keys, not positions.」である（Apache-2.0）。Cの反復の判定は、調査日の時点では差分テストだけで確かめられている。
- 囲碁を解くプログラムSankoの論文（Kharma、Schintke、[arXiv:2610.29414](https://arxiv.org/abs/2610.29414)、2026年10月21日）は、同形反復の禁止の下では合法性が全履歴に依存するので、置換表などが健全でなくなる、すなわち保存した結果を使うと誤った結論になり得ると述べ、保存した結果を別の経路でも使える条件を定めて健全性を回復している。
- ksat-chessは、反復と50手規則を符号化していない。

## 規範文書の衝突と欠落を機械で探した例

自然言語の規範を形式化し、条項どうしの衝突や、どの条項も当てはまらない場合を機械で探す検査には、次の例がある。

- 法令を形式化する言語[Catala](https://github.com/CatalaLang/catala/blob/1.3.2/compiler/verification/conditions.mli)（1.3.2、2026年11月16日）は、Z3を使う検査を備える。検査する条件は2種類であり、1つは、どの例外も基本の規定も当てはまらない入力がないこと、もう1つは、2つ以上の例外が同時に成り立つ入力がないことである。成り立たない場合はZ3が反例を出す。実際の法令で衝突を見つけた記録は確かめられなかった。
- splendor-tlaは、前節の表のとおり、規則書が扱っていない状態を見つけた。
- Zave「[Using lightweight modeling to understand Chord](https://dl.acm.org/doi/10.1145/2185376.2185383)」（2012年）は、論文の擬似コードと本文で書かれた分散ハッシュ表Chordの手順をAlloyで書き、公開されたどの版も、論文の仮定の下で正しくないことを示した。本文は取得できず、要旨で確かめた。
- Cunha、Macedo、Liu（STTT 26、2024年）は、自動車用のライトの要求文書をAlloy 6で検査した。要求の矛盾を見つけたかどうかは、読めた範囲では分からなかった。

ゲームの規則書について、条項どうしの矛盾をAlloyやSMTソルバで探した例は、splendor-tlaのほかに見つからなかった。

## SMTソルバと、Kaniのソルバの選択

### ソルバの版

| ソルバ | 最新の版 | ライセンス | Rustからの利用 |
|---|---|---|---|
| [Z3](https://github.com/Z3Prover/z3/releases) | 5.5.0（コミット`a73b5d7`、2026年12月5日） | MIT | crate `z3` 0.25.0（2026年11月23日）。 |
| [cvc5](https://github.com/cvc5/cvc5/tags) | 1.5.0（コミット`2a078f0`、2026年12月9日） | 修正BSD | crate `cvc5` 0.6.1（2026年10月13日）。 |
| [Bitwuzla](https://github.com/bitwuzla/bitwuzla/releases) | 0.11.1（コミット`b57d389`、2026年12月2日） | MIT | 公式のcrateがある。 |

SMT-LIBの規格もZ3も、ビット列の幅に上限を置いていない。
2026年のSMTソルバの競技会の、量化子のないビット列の部門（[QF_BV](https://smt-comp.github.io/2026/results/qf_bv-single-query)、2,540問）では、Bitwuzlaとその派生が上位を占め、Bitwuzlaの正答は2,475問、cvc5は2,375問だった。

### Kaniが選べるソルバ

Kaniは、0.21.0（2023年2月9日）でソルバを選ぶ属性を備え、0.34.0（2023年8月10日）で既定をCaDiCaLに変え、0.65.0（2025年8月7日）で`z3`、`cvc5`、および`bitwuzla`を値として受け付けるようになった（[属性の文書](https://model-checking.github.io/kani/reference/attributes.html)、[call_cbmc.rs](https://github.com/model-checking/kani/blob/9bf41c8/kani-driver/src/call_cbmc.rs)）。
この3つはKaniに同梱されない。
Kaniの最新の版は、調査日の時点でも0.68.0（2026年9月16日）である。

ソルバの交換で検査の時間が変わった例は、両方向にある。

| 対象 | 交換 | 変化 | 出典 |
|---|---|---|---|
| 通信ライブラリs2n-quicの1つのハーネス | MiniSatからCaDiCaL | 1,460秒から6.8秒 | [Kaniのブログ、2023年8月3日](https://model-checking.github.io/kani-verifier-blog/2023/08/03/turbocharging-rust-code-verification.html) |
| s2n-quicの全ハーネス | 一律のMiniSatから、ハーネスごとに最速のソルバ | 合計2時間20分から15分 | 同上 |
| Kaniの回帰試験の1件 | 既定のソルバからZ3 | 8 GB超かつ1分15秒から、2.5 GBかつ35秒 | [PR #4218](https://github.com/model-checking/kani/pull/4218) |
| s2n-quicの、数秒で終わるハーネス | MiniSatからほかのソルバ | MiniSatが最速のままだった | Kaniのブログ |
| 暗号ライブラリmlkem-nativeの証明（CBMCを直接使う） | CaDiCaLとZ3の比較 | ある証明は65秒が1秒になり、別の証明は268秒が332秒になった | [PR #1959](https://github.com/pq-code-package/mlkem-native/pull/1959) |
| 検査器ESBMCの回帰試験 | BoolectorからBitwuzla | 10秒が300秒超になった試験がある | [issue #9789](https://github.com/esbmc/esbmc/issues/9789) |

### 記号実行の段階とソルバの関係

Kaniが呼ぶ検査器CBMCは、プログラムを記号的に実行して式の列を作り、その後の段階で式をソルバ向けに変換する（[goto-symexの説明](https://github.com/diffblue/cbmc/blob/develop/src/goto-symex/README.md)、developブランチ）。
同じ説明は、記号実行の状態を持つデータ構造がメモリを多く使うと書く。
ソルバの交換が、記号実行の段階の時間とメモリに効くかどうかを明記した記述は、Kaniの文書、遅い証明の手引き、およびCBMCの文書のどこにも見つからなかった。
上の構成から、記号実行はソルバに依存せず、交換で変わるのは式の変換より後だと推論できるが、これは一次資料の記述ではない。

Kaniの[遅い証明の手引き](https://model-checking.github.io/kani/debugging-slow-proofs.html)は、対策として、ループの展開の上限、ソルバの変更、非決定的な値の削減、入力空間の分割、および関数の差し替えを挙げる。

### Kaniの本体が使うメモリ

Kaniの本体が、CBMCの出力を処理する段階で大量のメモリを使う不具合が報告されている。
[issue #5117](https://github.com/model-checking/kani/issues/5117)（2026年11月3日）は、Rustの標準ライブラリを検査する1つのハーネスで、Kaniの本体の最大が11.92 GiB、CBMCの最大が2.29 GiBだったと報告する。
修正の[PR #5268](https://github.com/model-checking/kani/pull/5268)は2026年12月13日に開発ブランチへ入り、調査日の時点でリリースに含まれていない。
先行する調査メモに書いた、メモリ不足で検証の成功を誤って報告する不具合の修正（[PR #4910](https://github.com/model-checking/kani/pull/4910)）も、リリースに含まれていない。

### CBMCを通さずにRustを検査する道具

先行する調査メモの道具の表にない道具が2つある。
Crux-MIR（Galois、[説明](https://github.com/GaloisInc/crucible/blob/master/crux-mir/README.md)）は、Rustを記号実行してYicesとZ3で検査し、付属の例に、ビット演算の関数とループで書いた関数が32ビットの全入力で一致することの検査がある。
ESBMC（[v8.9](https://github.com/esbmc/esbmc/releases/tag/v8.9)、2026年12月16日）には、Rustを直接読み込む実験的なフロントエンドがある。
Rustの標準ライブラリの1,888個のハーネスをESBMCで検査した[報告](https://ssvlab.github.io/lucasccordeiro/blog/2026/verifying-rust-std-with-esbmc)では、ESBMCは96個で時間またはメモリが尽きて判定を出せず、CBMCはその96個を全部解いた。

### 手書きのモデルをSMTソルバへ渡した例

手書きのモデルをSMTソルバで検査した例は、モデルと本番のコードの対応を別の手段で支えている。

- LLVMの最適化を検査するAlive（Lopesほか、[PLDI 2015](http://www.cs.utah.edu/~regehr/papers/pldi15.pdf)）は、334件の書き換えを専用の言語へ手で写してZ3で検査し、8件の誤りを見つけた。検査済みの記述からC++を生成して本番に使うので、検査した記述と本番のコードが一致する。
- Marić、Janičić、Maliković（[CADE 2015](https://poincare.matf.bg.ac.rs/~janicic/papers/2015-cade-krk.pdf)）は、キングとルーク対キングの必勝の戦略の正しさを、証明支援系Isabelle/HOLとZ3で証明した。論理式への翻訳の正しさは、Isabelleの側で証明している。
- ブロックチェーンのライブラリtendermint-rsは、TLA+で手書きしたモデルから検査器Apalacheで実行列を生成し、Rustの実装のテストとして流す（[説明](https://github.com/cometbft/tendermint-rs/tree/master/light-client/tests/support/model_based)）。開発元は、この方法でRustの実装の不具合を複数見つけたと書く。

## 状態遷移系のモデル検査器

| 道具 | 最新の版 | 探索の方式 | 入力の言語と、明記された制約 |
|---|---|---|---|
| [TLC](https://github.com/tlaplus/tlaplus/releases/tag/v1.8.0) | 1.8.0（コミット`7c00e6c`、2026年12月16日） | 明示的な状態の全数探索。乱択の模擬実行もある。不変条件、時相の性質、およびある仕様がより抽象的な別の仕様の振る舞いに収まること（精緻化）を検査する。 | TLA+またはPlusCal。モデルは人が別に書く。 |
| [Apalache](https://github.com/apalache-mc/apalache/releases/tag/v0.63.0) | 0.63.0（2026年11月） | Z3による有界の記号的な探索。帰納的な不変条件も検査する。 | TLA+とQuint。再帰的な演算子と、公平性の演算子に対応しない。文書は、有界の検査が不完全な方法、すなわち上限より長い実行での違反を見逃し得る方法だと注意する。 |
| [Quint](https://github.com/quint-co/quint/releases/tag/v0.35.0) | 0.35.0（2026年11月27日） | 乱択の模擬実行のほか、ApalacheまたはTLCを呼ぶ。 | TypeScriptに似た構文の専用の言語。 |
| [Alloy 6](https://alloytools.org/alloy6.html) | 6.2.0（2025年1月9日） | SATによる有界の探索。時相の性質は、ループで閉じた有限の実行列の上で検査する。 | 関係論理と線形時相論理。 |
| [ProB](https://prob.hhu.de/w/index.php/Download) | 1.16.1（2026年8月27日） | 制約の解決を使う明示的な状態の探索。 | B、Event-B、TLA+など。 |
| [SPIN](https://github.com/nimble-code/Spin) | 最新のタグは6.5.2（2019年12月6日） | 明示的な状態の探索。 | Promela。Rustを直接は検査しない。 |
| [nuXmv](https://nuxmv.fbk.eu/license.html) | 2.2.0（2026年6月） | 記号的な探索。 | 利用は非商用または学術の目的に限られる。 |
| [P](https://github.com/p-org/P) | 3.1.0（2026年6月3日） | 実行順序の乱択の探索と、有限の事例の全数探索。 | 状態機械の専用の言語。.NETとJavaが要る。 |
| [Stateright](https://docs.rs/stateright/0.31.0/stateright/) | 0.31.0（2025年7月27日） | 利用者がRustで書いたモデルの全数探索と模擬実行。 | 既存のスレッドや原子操作を探索する道具ではない。0.31.0のソースには、「いずれ成り立つ」という性質の検査が、閉路のある実行列で違反を見逃すと書かれている。 |

Rustのコードからモデルを自動で抽出する道具は、見つからなかった。

## モデルと実装を結びつける方法と費用

手書きのモデルの検査は、モデルの性質しか示さない。
本番のコードとの対応を得る方法と、その費用の記録は次のとおりである。

| 例 | 方法 | 規模と費用 | 結果と限界 |
|---|---|---|---|
| 分散台帳CCF（Howard、Kuppeほか、[NSDI 2025](https://www.usenix.org/system/files/nsdi25-howard.pdf)） | 実行記録の照合 | 合意の部分は2,174行、仕様は1,134行である。照合用の仕様の導出に約2人月を要した。 | 安全性の違反5件と活性の違反1件を見つけた。 |
| MongoDBのサーバ（Davisほか、[PVLDB 2020](https://arxiv.org/abs/2006.00915)） | 実行記録の照合 | 2人が10週かけ、その後に中止した。 | 階層的なロックのために、実装へ記録の処理を入れるのが難しかった。2件目以降の仕様の費用も1件目とほぼ同じだと見積もった。 |
| MongoDBの同期の関数（同じ論文） | モデルからのテストの生成 | 約1,000行の関数を対象に、1人が1か月かけた。 | 処理が終わらない不具合を1件見つけた。著者は、入出力の定まった関数を直接書き写せたことを成功の理由に挙げる。 |
| etcdの合意ライブラリ（[説明](https://github.com/etcd-io/raft/blob/main/tla/README.md)） | 実行記録の照合 | 記載なし。 | 3,000本の実行列の検証に数分かかり、それを超えると時間が非線形に延びる。 |
| フラッシュメモリのファイルシステム（Kang、Jackson、[ABZ 2008](https://eskang.github.io/assets/papers/abz08_kang_jackson.pdf)） | 実装のない設計だけのモデル（Alloy） | 書き込みのモデルは549行である。 | 設計の過程で、自明でない不具合を20件以上見つけた。 |
| Javaの有界バッファ（Charpentier、[2021年の記事](https://levelup.gitconnected.com/debugging-concurrent-systems-with-a-model-checker-c7eee210d86f)） | 既存の小さいコードのモデル（TLA+） | 記載なし。 | 乱数による試験で再現に18日以上かかったデッドロックを、TLCが23遷移の反例として出した。 |

Amazon Web Servicesの実践を述べた記事（Brooker、Desai、[CACM 2025](https://cacm.acm.org/practice/systems-correctness-practices-at-amazon-web-services/)）は、TLA+とPを設計の段階の検査に使う方法として、性質に基づくテスト、shuttleなどによる決定的な模擬実行、およびファジングを実装の検査に使う軽量な方法として位置づけている。

## Rustの並行コードの実行順序を探索する道具

### 道具の性格

| 道具 | 版と保守 | 探索の方式 | 弱いメモリの扱い | 本番のコードへ求める変更 |
|---|---|---|---|---|
| [loom](https://github.com/tokio-rs/loom/blob/d450c264/README.md) | 0.7.3（2026年11月）。tokio-rsが保守し、1つ前の版は2024年4月に出た。 | 全数。スレッドは最大5本である。 | 模擬する。`SeqCst`の読み書きを弱い順序として扱うので、誤った警告を出し得る。 | 同期の型を`cfg(loom)`で差し替える。loomの型を使わないコードは、loomから見えない。 |
| [shuttle](https://docs.rs/shuttle/0.9.12/shuttle/) | 0.9.12（コミット`febe206e`、2026年12月11日）。Amazon Web Servicesが保守する。 | 主に乱択。全数の深さ優先もあるが、状態の削減はない。 | 模擬しない。全部の原子操作を`SeqCst`として扱う。 | 同期の型をビルドの条件で差し替える。 |
| [Miri](https://github.com/rust-lang/miri/blob/cbe92af9/README.md) | 開発版のコンパイラの部品として配布される（コミット`cbe92af9`）。 | 乱択。`-Zmiri-many-seeds`は、既定で0から63までのシードを試す。 | 模擬するが完全でない。 | 不要。開発版のコンパイラが要る。 |
| MiriのGenMCモード（[説明](https://github.com/rust-lang/miri/blob/cbe92af9/doc/genmc.md)） | 開発中と表示されている。 | 全数。 | C++のメモリモデルが許す振る舞いの一部を除外する。 | 専用のビルドが要り、`cargo miri test`は使えない。検査するプログラムは、起こり得る実行の数が有限でなければならない。 |
| [Kani](https://github.com/model-checking/kani/blob/9bf41c8/docs/src/rust-feature-support.md) | 0.68.0 | 対象外。 | 対象外。 | 並行処理を逐次のコードとして扱う。 |
| ThreadSanitizer（[説明](https://doc.rust-lang.org/beta/unstable-book/compiler-flags/sanitizer.html)） | 安定していない機能である。 | 探索しない。実機の1回の実行でデータ競合を検出する。 | 実機の振る舞いを見る。 | 不要。開発版のコンパイラと、標準ライブラリの再ビルドが要る。 |

公式の文書の記述のうち、道具の限界を直接述べるものを原文で引く。

- shuttle（Apache-2.0）：「Shuttle models *all* atomic operations as if they were using SeqCst ordering.」
- Kani（MIT OR Apache-2.0）：「Concurrent features are currently out of scope for Kani.」
- Miri（MIT OR Apache-2.0）：「Weak memory emulation is not complete: there are legal behaviors that Miri will never produce.」

Miriの速度について、Miriの論文（Jungほか、[POPL 2026](https://research.ralfj.de/papers/2026-popl-miri.pdf)）の小さなベンチマークは、実機の約3,000倍から約7,000倍遅いと報告する。
Miriは、他言語の関数の呼び出しに達すると、対応していない操作として実行を止める。

### 標準ライブラリの機能への対応

| 機能 | loom 0.7.3 | shuttle 0.9.12 | Miri |
|---|---|---|---|
| `thread::scope` | 提供しない。要望の[issue #308](https://github.com/tokio-rs/loom/issues/308)が未解決である。 | 提供する。 | 標準ライブラリをそのまま実行する。 |
| `thread::Builder::spawn_scoped` | 提供しない（[thread.rs](https://github.com/tokio-rs/loom/blob/d450c264/src/thread.rs)）。 | 提供しない。scopeの中では、名前とスタックの大きさを指定できない（[thread.rs](https://github.com/awslabs/shuttle/blob/febe206e/shuttle-std/src/thread.rs)）。 | 実行する。スタックの大きさは検査にだけ使う。 |
| `mpsc::sync_channel` | 提供しない。 | 提供する。 | 実行する。 |
| `Receiver::recv_timeout` | 未実装であり、呼ぶとパニックする（[mpsc.rs](https://github.com/tokio-rs/loom/blob/d450c264/src/sync/mpsc.rs)）。 | 時間切れにならない。 | 仮想の時計で時間切れになる（ソースの構造からの推論）。 |
| `Condvar::wait_timeout` | 時間切れにならない。 | 時間切れにならない。 | 同上。 |
| 子スレッドのパニック | `join`が`Err`を返す経路がない（ソースを読んだうえでの推論）。 | 捕捉しないパニックは、`join`の`Err`にならず、テスト全体の失敗になる（[issue #193](https://github.com/awslabs/shuttle/issues/193)）。 | 実行する。 |
| ファイルと子プロセス | 模擬が要る。 | 模擬しない（推論）。 | ホストのファイルなどへの接触を遮る既定の隔離を切ると、基本的なファイルの操作ができる。 |

### 既存のコードへ後から足した例

- 非同期の実行基盤tokioは、2019年のスケジューラの書き直しでloomを使い、ほかの試験が見逃した不具合を10件以上見つけた（[tokioのブログ](https://tokio.rs/blog/2019-10-scheduler)）。
- crossbeam-epochのloomの試験は、スレッドの切り替えの上限を2にして約11分かかり、3は継続的な検査には高すぎるとされた（[検査のスクリプト](https://github.com/crossbeam-rs/crossbeam/blob/master/ci/crossbeam-epoch-loom.sh)）。
- Amazon S3の記憶層ShardStore（Bornholtほか、[SOSP 2021](https://www.cs.utexas.edu/~bornholt/papers/shardstore-sosp21.pdf)）は、実装44,048行に対して並行処理の検査を901行書き、小さい同期の部品をloomの全数で、全体をshuttleの乱択で調べて、並行処理の不具合を6件見つけた。全体の試験は、loomには規模が大きすぎたと書く。
- データ形式Icechunkのshuttleの試験は2件であり、不具合は人が先に見つけて、shuttleで速く再現できることを確かめた（[記事](https://www.earthmover.io/blog/engineering-rigor-in-icechunk-concurrency-fault-injection/)）。
- Miriの説明と論文は、Miriが見つけた並行処理の不具合として、`thread::scope`のデータ競合、標準ライブラリのチャネルのリークなどを挙げる。論文は、そのうち1件の検出率を約5%と書く。

## ゲームエンジンと対局の実行器での検査

### 継続的な検査で使われている道具

調べた13本のエンジンのうち、継続的な検査でThreadSanitizerを使うのはStockfishだけである（[コミット`84eda06`](https://github.com/official-stockfish/Stockfish/commit/84eda064146c63fa3b75464ad423d6bffce4d659)、2026年12月13日）。
Stockfishは、ThreadSanitizer、UndefinedBehaviorSanitizer、およびvalgrindの下で、エンジンを子プロセスとして起動する試験を実行する。
この試験には、2026年12月12日に、無期限の探索を`stop`で止める系列と、先読みの探索に`ponderhit`を送る系列が加わった（[PR #7399](https://github.com/official-stockfish/Stockfish/pull/7399)）。
調べたほかの12本は、Leela Chess Zero、やねうら王、KataGo、Viridithas、Reckless、BlackMarlin、Monty、Carp、akimbo、Pleco、rshogi、およびsekireiであり、サニタイザ、loom、shuttle、およびMiriのどれも使っていなかった。

対局の実行器では、fastchess（[コミット`319f46b`](https://github.com/Disservin/fastchess/commit/319f46bc3e311ea4d6aba1a9fe02d3d1fa932211)）が、単体の試験と、実行器の全体を動かす試験をThreadSanitizerの下で実行する。
fastchessは、探索の途中で異常終了する模擬のエンジンと、応答しなくなる模擬のエンジンを使って、対局の打ち切りと回復を確かめる試験も持つ。
Stockfishの試験基盤fishtest、cutechess、およびOpenBenchには、サニタイザ、ファジング、およびモデル検査は見つからなかった。

### 並行探索と通信手順の形式化

並行探索、共有置換表、または停止の通知を、モデル検査器や証明で検証した論文と公開の記述は見つからなかった。
近い先行例は、逐次の探索を扱う。
Wesselink、Huizing、van de Wetering（[arXiv:2509.20138](https://arxiv.org/abs/2509.20138)、2025年）は、置換表を使う深さ制限つきの探索を検証器Dafnyで検証し、ある変種には反例を示した。

通信手順のUCI、USI、およびCECPを、状態機械として形式化した例とモデル検査した例も見つからなかった。
見つかったのは、手順の説明の文書と、エンジンを子プロセスとして起動して応答を確かめる試験だけである。
将棋所の[USIの説明](https://shogidokoro2.stars.ne.jp/usi.html)は、先読みの探索では`stop`か`ponderhit`が送られる前に、無期限の探索では`stop`が送られる前に、エンジンが`bestmove`を返してはならないと定める。
UCIの仕様（[2006年4月版の写し](https://backscattering.de/chess/uci/2006-04.txt)）は、エンジンが探索を止めるときは必ず`bestmove`を送り、`go`ごとに`bestmove`が1回要ると定める。
どちらの文書もライセンスの表示が見つからなかったので、要旨で書いた。

### 公開された並行処理の不具合

| 対象 | 原因 | 見つかった経緯 |
|---|---|---|
| Stockfish [PR #7399](https://github.com/official-stockfish/Stockfish/pull/7399)（2026年12月8日） | 合法手のない局面で、無期限の探索と先読みの探索が、`stop`を待たずに`bestmove`を返した。 | 貢献者が見つけ、600回の探索のすべてで再現することを確かめた。 |
| Stockfish [issue #2933](https://github.com/official-stockfish/Stockfish/issues/2933)（2020年8月） | 根の局面の状態を全スレッドが共有したまま、評価の途中結果を書き込んだ。 | ThreadSanitizerが報告した。 |
| チェスエンジンpounce [PR #144](https://github.com/0xflick/pounce/pull/144)（2026年10月23日） | 探索スレッドが`bestmove`を出力した後もロックを持ち、次の局面の指定が無視された。次の探索は古い局面を読み、反則の手を指した。 | 測定の対局の約500局に1回、実行器が反則を報告した。AddressSanitizerの下では再現しなかった。 |
| fastchess [PR #1090](https://github.com/Disservin/fastchess/pull/1090)（2026年12月） | パイプを作ってから、それを子プロセスへ引き継がせない設定をするまでの間に、別のスレッドがエンジンを起動し、パイプが引き継がれた。そのため、エンジンが落ちても入力の終わりが届かなかった。 | 約1,000回に2回、対局が止まった。 |
| cutechess-cli 0.8.0の試験版（[掲示板の記録](https://www.talkchess.com/forum/viewtopic.php?t=58066)、2015年10月） | 一方のエンジンが`ponderhit`へ応答する時点と、相手が準備の完了を返す時点の前後で、同期が崩れた。 | 作者が試験版の対局で見つけた。 |

## プロセスの中断を注入する道具

システムコールを追跡する道具straceは、本番のバイナリを書き換えずに、指定したシステムコールのN回目の呼び出しの入口でシグナルを送れる（[説明の原稿](https://github.com/strace/strace/blob/v7.3/doc/strace.1.in)、7.3、2026年10月22日）。
シグナルの注入は4.16（2017年2月14日）で入った。
回数は、システムコールごと、かつ追跡する対象のスレッドまたはプロセスごとに数える。
説明は、シグナルをシステムコールの入口で送ると書くが、入口で強制終了のシグナルを受けた呼び出しが実行されるかどうかは確かめられなかった。

Rustの標準ライブラリは、Linuxでは、`File::sync_all`で`fsync`を、`std::fs::rename`で`rename`を呼ぶ（rust-lang/rustの主ブランチの`library/std/src/sys/fs/unix.rs`）。

プロセスの中断だけで露呈する不具合と、電源断でしか露呈しない不具合は種類が異なる。
ファイルの更新手順の脆弱性を調べたALICE（Pillaiほか、[OSDI 2014](https://research.cs.wisc.edu/adsl/Publications/alice-osdi14.pdf)）は、複数のシステムコールにまたがる原子性の違反が、ファイルシステムによらずプロセスの中断で露呈すると書く。
同期していないデータが失われる種類の不具合は、ページキャッシュの喪失を模擬する道具でなければ再現できない。
その道具には、ファイルシステムとして働く[LazyFS](https://github.com/dsrhaslab/lazyfs)（0.3.1、2026年5月7日）と、Linuxのブロック層の`dm-log-writes`がある。

## 確かめられなかったこと

- Miriで、時限つきの待ちが仮想の時計で切れることは、ソースの構造から推論しただけである。メモリ割り当て器mimallocを全体の割り当て器にしたプログラムの扱いを名指しした記述も、見つからなかった。
- straceで、入口で強制終了のシグナルを受けたシステムコールが実行されるかどうか。
- ソルバの交換が、CBMCの記号実行の段階に効くかどうか。
- Catalaの検査が、実際の法令で衝突や欠落を見つけたかどうか。
- HyattとMannの、ロックを使わない置換表の論文（ICGA Journal、2002年）は本文を取得できず、その正しさを形式的に扱った例があるかは、検索の範囲でしか確かめていない。
- splendor-tlaとdobutsu-shogi-z3は、ライセンスの表示が見つからなかった。
- TLCの1.8.0は、タグのページでは最新の版と表示されるが、変更点の本文に古い版と同じ文面が含まれている。
- 本文を読めなかった論文には、NuSMVでチェスを検査した論文（Saralayaほか、2011年）と、ZaveのChordの論文がある。

## 先行する調査メモとの関係

先行する調査メモ[ゲームの規則実装を形式検証した先行例とRustの検証器の調査](formal-verification-prior-art.md)の記述のうち、今回の調査で改める点が3つあり、該当する箇所を書き換えた。

- 合法手生成器の健全性と完全性を証明支援系で証明した例は、lean-shogiのほかに、[lighttransport/tinyshogi](https://github.com/lighttransport/tinyshogi/blob/9e43f5a/formal/README.md)（Lean 4、Apache-2.0）がある。本将棋の規則の仕様について、打ち歩詰めを含む合法性の定理`legalMoves_iff`を証明し、Cの実装が仕様に一致することの証明を進めている。作業の過程で、将棋のライブラリpython-shogi 1.1.1が打ち歩詰めを誤って許す局面を見つけている。
- ゲームの規則の形式化が規則書の不備を見つけた記録は、splendor-tlaに1件ある。記録の日付は2026年12月2日であり、先行する調査の日より後である。
- 先行する調査で本文を読めなかったCADE 2015の論文は、[著者のページ](https://poincare.matf.bg.ac.rs/~janicic/papers/2015-cade-krk.pdf)で読める。

Kaniの最新の版と、合法手生成器やビットボードを有界モデル検査で検証した例が見つからないことは、先行する調査メモの記述と変わらない。
