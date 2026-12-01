# 複数の変種を扱うエンジンの先行実装と古将棋の規則が求める機能の調査

本書は、中将棋エンジンminaseを中将棋以外の古将棋へ広げる設計の根拠として、複数の変種を一つのコードで扱う既存のエンジンの構成と、古将棋の各変種の規則が合法手生成と探索に求める機能を、一次資料で調べた結果をまとめる。
調査日は2026年12月1日であり、ウェブ資料とリポジトリはすべてこの日に確認した。
二次資料（Wikipediaなど）でしか確かめられなかった事実には、その旨を書く。
調べた事実をminaseへどう当てはめるかは、[minaseを中将棋以外の古将棋へ広げる抽象化の候補](../proposals/multi-variant-old-shogi.md)に書く。

事実の収集は8つの領域に分けて行った。
内訳は、先行実装4件（Fairy-Stockfish、haitaka-variants、HaChu、およびそのほかの実装）、古将棋の規則2件（中型以下の変種と、大大将棋以上の大型の変種）、Rustの言語機能1件、および記法とプロトコル1件である。
本書の数値と引用のうち主要なものは、本書をまとめる際にソースと資料に当てて確かめ直した。

本書で使う用語を先に定める。
古将棋は、本将棋のほかに歴史資料に記録が残る日本の将棋の諸種をいい、本書では平安将棋から大局将棋までの11種を扱う。
変種は、盤、駒、および規則の組で区別される将棋またはチェスの一つのゲームをいう。
王駒は、玉将や太子のように、すべて取られると負けになる駒をいう。
王手放置は、自分の王駒が取られる状態を残したまま手を指すことをいう。中将棋の日本中将棋連盟の規則はこれを許す。
ビットボードは、盤の升の集合を整数のビットの並びで表すデータ構造である。
走りは、飛車や角行のように、遮られるまで同じ方向へ何升でも進む動きをいい、進める升数に上限があるものを有限の走りという。
複数段の移動は、獅子の2回の移動のように、1手の中で駒が経由升を通り、そこで駒を取れる移動をいう。3段まで動けるものを本書では3歩の移動と呼ぶ。
跳越し取りは、天竺将棋の大将などが、間にある格の低い駒を跳び越えて先の駒を取る動きをいう。
焼きは、天竺将棋の火鬼が、動いた先の周囲にいる相手の駒を盤から取り除く効果をいう。
perftは、ある深さまでの全着手を数える処理であり、合法手生成の正しさと速さの確認に使う。
αβ探索は、ゲームの木を読み、結果に影響しない枝を省く探索の方式である。NNUEは、駒の配置の差分から効率よく計算できるニューラルネットワークによる評価関数である。
USIとCECPは、将棋やチェスのエンジンとGUIの間の通信規格であり、SFENはUSIで局面を書く表記法である。
単相化は、Rustのコンパイラが型引数を持つ関数を、使われた具体的な型ごとに別々の機械語へ展開することをいう。
閉じたenumは、扱う変種をすべて列挙子として持つenumをいう。
Cargoのフィーチャは、crateの一部のコードをビルドに含めるかを選ぶ名前つきの指定である。
nativeは、WebAssembly（以下WASM）ではない通常の実行環境をいう。

## 結論

複数の変種を扱う既存のエンジンは、変種の選び方で3つに分かれる。
Fairy-Stockfish（C++）とHaChu（C）は、変種の規則を実行時の値として持ち、一つの生成器と一つの探索で全変種を扱う。
haitaka-variants（Rust）は、変種を排他的なCargoのフィーチャで1つだけ選び、1つのバイナリは1つの変種しか扱えない。
shakmaty（Rust、チェスの変種）は、変種ごとの型が共通のtraitを実装し、実行時には閉じたenumで変種を1回だけ判別して、その後の処理を変種ごとに単相化する。

古将棋の大型の変種を扱える実装は少ない。
Fairy-Stockfishは盤の上限が12筋×10段の120升であり、中将棋の盤を持てず、獅子の2回の移動も着手の型で表せない。
HaChuは小将棋、中将棋、大将棋、天竺将棋などを実装するが、鉤行（1回だけ直角に曲がれる走りを持つ駒）のような曲がる走りは実装していない。作者は、中将棋以外の変種の評価関数などを個別に調整していないと書いている。
haitaka-variantsは平安将棋から大局将棋までの14規則を実装するが、変種の系統ごとに5つの別の実装を持ち、古将棋に共通の一つの実装ではない。
haitaka-variantsは、2026年11月28日のコミット`dac35b84`で、古将棋にも使う汎用の実装`ClassicalGame`の上に28の変則将棋の規則を加え、探索の共通の部品を本将棋用の探索と古将棋などの拡張規則用の探索で共有する形にまとめ、中将棋に限りminaseのNNUEを読めるようにした。

一般化による速度の低下を、同じ局面の探索の速さで比べた記録は見つからなかった。
見つかったのは、Fairy-Stockfishが標準のチェスで、基準となる公式のチェスエンジンStockfishより2倍を超えて遅いという作者の概算と、haitaka-variantsのperftの記録である。
haitaka-variantsでは、汎用の`ClassicalGame`に載せた9×9前後の規則が、専用のビットボードを使う安南将棋の初期局面のperftに比べて、最初は約7〜26倍の時間を要し、プロファイルに基づく高速化の後も約2.0〜2.7倍の時間を要した。
小さな差としては、成りの判定を汎用の表引きにしたときに約3.7%、ビット集合の更新方式を変えた試作で約6%遅くなったという記録がある。

古将棋の規則が求める表現の幅は、変種によって段階的に広がる。
段が12を超えるのは平安大将棋から、駒種が32を超えるのは大将棋から、升の通し番号が8ビットに収まらなくなるのは大大将棋からである。
着手を「移動元、経由升での捕獲1つ、到達升、成り」で表せるのは平安将棋、平安大将棋、小将棋、和将棋、中将棋、大将棋までであり、天竺将棋からは3歩の移動、焼き、および格を見た跳越し取りが加わる。
多くの変種で、盤の大きさ、成りの条件、終局の条件、および獅子の捕獲の制限の適用について典拠が割れており、実装の間でも採用が違う。

Rustの安定版では、盤の大きさを表すconst引数から配列の長さを計算する型（`[u64; W * H / 64]`など）を書けない。
haitaka-variantsは、ビット集合の語数を別のconst引数として渡す方法と、traitの関連型に配列型そのものを割り当てる方法で、この制約を回避している。
Cargoの文書は、フィーチャを加法的にすることを求め、排他的なフィーチャを避けるよう勧めている。

## Fairy-Stockfish

対象はコミット`4e3d0147d5b8da1b780a29f0b3e1d24311d028fa`である。
以下のFSF（Fairy-Stockfishの略）のリンクは、いずれも`https://github.com/fairy-stockfish/Fairy-Stockfish/blob/4e3d0147d5b8da1b780a29f0b3e1d24311d028fa/`の下のファイルを指す。
Fairy-Stockfishのリポジトリのmasterは調査日の時点でより新しいコミット`fb78cb56`にあり、公式Wikiの一部の記述は確認したソースと食い違う（後述）。

### 変種の表し方

Fairy-Stockfishは、変種の規則を実行時の構造体`Variant`に持つ。
`Variant`はデータメンバを約137個持ち、駒の定義、Betza記法で書く独自の駒（`customPiece`）、盤の大きさ（`maxRank`、`maxFile`）、成り、持ち駒、局面の反復の規則、終局条件、およびNNUEの入力の次元を含む（FSF [`src/variant.h#L38-L181`](https://github.com/fairy-stockfish/Fairy-Stockfish/blob/4e3d0147d5b8da1b780a29f0b3e1d24311d028fa/src/variant.h#L38-L181)）。
この個数は、宣言の行を数えた値である。
Betza記法は駒の動きを英字と修飾子の文字列で書く記法であり、Fairy-Stockfishが解釈できるのはその部分集合である（FSF [`src/variants.ini#L102-L107`](https://github.com/fairy-stockfish/Fairy-Stockfish/blob/4e3d0147d5b8da1b780a29f0b3e1d24311d028fa/src/variants.ini#L102-L107)）。

組み込みの変種は、変種ごとの関数が基底の変種を複製して項目を書き換える形で定義される。
利用者は`variants.ini`に`[子:親]`の継承つきのINI形式で変種を追加できる。
読み込み時に値の範囲と設定の矛盾を検査し、盤が上限を超える変種は登録しない（FSF [`src/variant.cpp#L2158-L2241`](https://github.com/fairy-stockfish/Fairy-Stockfish/blob/4e3d0147d5b8da1b780a29f0b3e1d24311d028fa/src/variant.cpp#L2158-L2241)）。
変種を選ぶと、駒の表と利きの表を作り直す（FSF [`src/ucioption.cpp#L55-L78`](https://github.com/fairy-stockfish/Fairy-Stockfish/blob/4e3d0147d5b8da1b780a29f0b3e1d24311d028fa/src/ucioption.cpp#L55-L78)）。

### 盤の大きさと着手の上限

盤の大きさの上限だけはコンパイル時に切り替える。
Makefileの`largeboards=yes`は`LARGEBOARDS`を定義し、このときビットボードは`unsigned __int128`、盤は12筋×10段の120升になる。
定義しなければビットボードは`uint64_t`、盤は8筋×8段である（FSF [`src/types.h#L113-L245`](https://github.com/fairy-stockfish/Fairy-Stockfish/blob/4e3d0147d5b8da1b780a29f0b3e1d24311d028fa/src/types.h#L113-L245)）。
駒種は6ビットの番号で64種まで、着手は32ビットに収めるというコンパイル時の表明（`static_assert`）がある（FSF [`src/types.h#L405-L435`](https://github.com/fairy-stockfish/Fairy-Stockfish/blob/4e3d0147d5b8da1b780a29f0b3e1d24311d028fa/src/types.h#L405-L435)）。

このため、12×12の中将棋は段数だけで上限を超え、中将棋、大将棋、天竺将棋、平安将棋、および和将棋の定義はソースにない。
組み込みの古将棋は小将棋（`shoshogi`）だけであり、酔象が成った太子を擬似王（`extinctionPseudoRoyal`）として表す（FSF [`src/variant.cpp#L1274-L1289`](https://github.com/fairy-stockfish/Fairy-Stockfish/blob/4e3d0147d5b8da1b780a29f0b3e1d24311d028fa/src/variant.cpp#L1274-L1289)）。
擬似王は取られる状態に置けない駒であり、この定義の小将棋は王手放置を許さない。

獅子の2回の移動は、現在の着手の型と、着手を盤へ反映する処理では表せない。
着手が持つ座標は移動元、到達升、およびゲーティング（チェスの変種で駒を盤に加える操作）用の1升だけであり、着手を反映する処理が取る駒は到達升の1枚に限られる（FSF [`src/position.cpp#L1564-L1660`](https://github.com/fairy-stockfish/Fairy-Stockfish/blob/4e3d0147d5b8da1b780a29f0b3e1d24311d028fa/src/position.cpp#L1564-L1660)）。
作者は、12×10を超える盤の対応を議論するIssue #38で、2023年3月10日に、中将棋には盤の大きさのほかに獅子の動きの課題があること、およびより大きな盤への対応は性能とメモリについて「another can of worms」（別の厄介な問題を抱え込むこと）であることを書いている（<https://github.com/ianfab/Fairy-Stockfish/issues/38>）。
16×16までの256ビットのビットボードを加える試みはフォークのプルリクエストとして存在し、閉じられている（<https://github.com/Belzedar94/Fairy-Stockfish/pull/14>）。

### 探索と評価の変種ごとの分岐

探索と評価は、局面を表すクラス`Position`が持つ、`Variant`の規則を返すラッパ関数（107個、FSF [`src/position.h#L119-L228`](https://github.com/fairy-stockfish/Fairy-Stockfish/blob/4e3d0147d5b8da1b780a29f0b3e1d24311d028fa/src/position.h#L119-L228)）を通して変種の規則を読む。
規則を読む行は、探索の`search.cpp`に約45行、手作りの評価の`evaluate.cpp`に約150行ある。
この行数は、ラッパ関数の名前の正規表現に一致する行を数えた概数である。
探索の分岐は、強制取り、王手の有無、持ち駒、壁などの規則による枝刈りの条件の変更が多い。

NNUEの入力特徴量の形式は`HalfKAv2Variants`の1種類で、次元は変種の盤と駒種から実行時に決まる（FSF [`src/variant.cpp#L2015-L2093`](https://github.com/fairy-stockfish/Fairy-Stockfish/blob/4e3d0147d5b8da1b780a29f0b3e1d24311d028fa/src/variant.cpp#L2015-L2093)）。
重みのファイルは、ファイル名が変種の名前で始まる場合にだけ読む（FSF [`src/evaluate.cpp#L85-L103`](https://github.com/fairy-stockfish/Fairy-Stockfish/blob/4e3d0147d5b8da1b780a29f0b3e1d24311d028fa/src/evaluate.cpp#L85-L103)）。
探索で手の順序づけに使うhistory表は、駒の次元を8つの枠に集約している（FSF [`src/movepick.h#L82-L127`](https://github.com/fairy-stockfish/Fairy-Stockfish/blob/4e3d0147d5b8da1b780a29f0b3e1d24311d028fa/src/movepick.h#L82-L127)）。

### 一般化の速度の代償

公式Wikiの「Playing strength」によると、標準のチェスでは変種用の特殊な駒（fairy pieces）と変種のための負担で公式のStockfishより2倍を超えて遅く、レーティングで100 Eloを超えて弱い。
同じ頁には、8×8以下の変種を大盤用のビルドで動かすと、速度の低下などにより50〜200 Elo弱くなるという記述もある（<https://raw.githubusercontent.com/wiki/fairy-stockfish/Fairy-Stockfish/Playing-strength.md>）。
同じ局面の探索の速さを並べた測定は見つからなかった。

公式Wikiの「Compiling Fairy Stockfish」は、重い変種も含めてビルドする指定`all=yes`を廃止したと書いているが、確認したコミットのMakefileには`all`が残っている。
Wikiの記述はmasterの新しいコミットの状態と考えられるが、廃止したコミットは確かめていない。

## haitaka-variants

対象は<https://github.com/na2hiro/haitaka-variants>の2つのコミット、`6222835915ea2a3886696e96c14034ca4294a7e2`（2026年11月19日）と`dac35b84d7c0b40946b4eb9a1ab556d5b52294c6`（2026年11月28日）である。
手元の複製は調査の途中で`6222835`から`dac35b84`へ更新された。
この間に42コミットがあり、284ファイルが変わった。
以下では、コミット`6222835`のファイルへのリンクをHT、コミット`dac35b84`のファイルへのリンクをHT2と略記する。
本節の「変種の選び方」から「性能の記録」までは`6222835`の時点の記述であり、`dac35b84`で変わった点は節の末尾の「dac35b84で加わった変更」にまとめる。

### 変種の選び方

haitaka-variantsは、規則をCargoのフィーチャで選び、排他的な規則の組を同時に選ぶとコンパイルを失敗させる。
排他は`compile_error!`、定数の`assert!`、およびビルドスクリプトの`assert!`で強制しており、古将棋などの拡張規則のフィーチャは合計1つまでである（HT [`haitaka/src/lib.rs#L256-L275`](https://github.com/na2hiro/haitaka-variants/blob/6222835915ea2a3886696e96c14034ca4294a7e2/haitaka/src/lib.rs#L256-L275)、HT [`haitaka_types/build.rs#L18`](https://github.com/na2hiro/haitaka-variants/blob/6222835915ea2a3886696e96c14034ca4294a7e2/haitaka_types/build.rs#L18)）。
したがって、1つのバイナリは1つの変種しか扱えない。
READMEは、使わない規則のコードをコンパイル時に取り除いて拡張の負担を小さくするためだと説明している（HT [`README.md#L7`](https://github.com/na2hiro/haitaka-variants/blob/6222835915ea2a3886696e96c14034ca4294a7e2/README.md#L7)）。
`#[cfg(feature =`という文字列は、6つのcrateに約330か所現れる。

### 盤の大きさの表し方

盤の形は、traitの関連型と関連定数で表している。
trait `BoardGeometry`は`type Bits`、`type Index`、`const WIDTH`、`const HEIGHT`を持ち、マクロ`geometry!`が幅`W`、高さ`H`の盤を表す`Rect<W, H>`ごとの実装を23種類生成する（HT [`haitaka_types/src/geometry.rs#L75`](https://github.com/na2hiro/haitaka-variants/blob/6222835915ea2a3886696e96c14034ca4294a7e2/haitaka_types/src/geometry.rs#L75)）。
64升までは`u64`、121升までは`u128`、144升以上は`MultiBitBoard<WORDS, BITS>`（`[u64; WORDS]`）を使い、升の番号は256升まで`u8`、それを超えると`u16`である。
`MultiBitBoard`のdocコメントは、安定版のRustで一般のconst式を使わずに済むよう2つの引数を明示的に渡すと書き、語数とビット数の対応をコンパイル時の表明で検査する（HT [`haitaka_types/src/fixed_bitboard.rs#L42`](https://github.com/na2hiro/haitaka-variants/blob/6222835915ea2a3886696e96c14034ca4294a7e2/haitaka_types/src/fixed_bitboard.rs#L42)）。
変種ごとの語数は、中将棋が3語、大将棋が4語、大大将棋が5語、大局将棋が21語（168バイト）である。

### 古将棋の実装の系統

古将棋の実装は一つの汎用の実装ではなく、次の5つの系統に分かれている。

| 系統 | 変種 | 実装 |
|---|---|---|
| 1 | 平安将棋（8×8、9×8、9×9） | 本将棋の盤の型に規則の定数を差し替える。 |
| 2 | 小将棋 | 汎用の`Position<R: CaptureRoyalRule>`に小将棋の規則型を与える。 |
| 3 | 中将棋 | 同じ`Position<R>`に、獅子の判定を加えた規則型を与える。 |
| 4 | 禽将棋、和将棋、平安大将棋、大将棋 | trait `ClassicalRule`と18引数のマクロで規則型を作り、汎用の`ClassicalGame<R>`に与える。 |
| 5 | 天竺大将棋、大大将棋、摩訶大大将棋、泰将棋、大局将棋 | フィーチャで定数と駒の表を1つだけ取り込む単一の`LargeRule`を使う。 |

出典はHT [`haitaka/src/extended/classical.rs#L51-L139`](https://github.com/na2hiro/haitaka-variants/blob/6222835915ea2a3886696e96c14034ca4294a7e2/haitaka/src/extended/classical.rs#L51-L139)とHT [`haitaka/src/extended/large.rs#L33-L51`](https://github.com/na2hiro/haitaka-variants/blob/6222835915ea2a3886696e96c14034ca4294a7e2/haitaka/src/extended/large.rs#L33-L51)である。
将棋ったーとhaitaka-variantsは、16×16の歴史的な天竺将棋を、9×9の別の変種「天竺将棋」と区別するために天竺大将棋と呼ぶ。本書のほかの節は、この16×16の変種を天竺将棋と書く。

駒の動きは静的な表（`PieceDef`の1歩で動ける相対位置と走り、大型の系統では`Primitive`と`Movement`）で書き、2段目以降の動きは規則ごとの`continuation`関数で書く。
表は、将棋の変種を対局できるウェブサイト「将棋ったー」の規則の定義から生成している（HT [`haitaka/src/extended/chu_defs.rs#L1`](https://github.com/na2hiro/haitaka-variants/blob/6222835915ea2a3886696e96c14034ca4294a7e2/haitaka/src/extended/chu_defs.rs#L1)）。
獅子や火鬼の特別な処理は、コードの中で駒のIDの文字列を照合して行っている。

着手の型も系統ごとに違う。
中将棋は最大2段の経路`BoundedPath<2>`、大型の系統は最大段数を表す定数`MAX_HOPS`を使う`BoundedPath<MAX_HOPS>`であり、`MAX_HOPS`は大局将棋だけ4、ほかは3である。
火鬼の焼きは着手の値に入れず、着手の完了時に計算して差分に記録する（HT [`haitaka/src/extended/large.rs#L168-L189`](https://github.com/na2hiro/haitaka-variants/blob/6222835915ea2a3886696e96c14034ca4294a7e2/haitaka/src/extended/large.rs#L168-L189)）。

### 探索と評価

探索は2つある。
本将棋の系統は、具体的な盤の型に対するαβ探索と、81升に固定したNNUEを持つ。
拡張規則の系統は、trait `SearchGame`（着手の列挙、終局、評価、着手の適用と取消し、局面のハッシュ値など）に対して書いた反復深化のαβ探索と、駒の価値に前進の段数を足した手作りの評価を使う（HT [`haitaka/src/extended/search.rs#L1-L19`](https://github.com/na2hiro/haitaka-variants/blob/6222835915ea2a3886696e96c14034ca4294a7e2/haitaka/src/extended/search.rs#L1-L19)）。
拡張規則の系統は、`6222835`の時点ではNNUE、USI、およびSFENを受け付けず、独自のJSONのAPIだけを使った。
`dac35b84`では、中将棋に限りminaseのNNUEとUSIの入口が加わった（後述）。

### 性能の記録

性能の記録はperftの速さであり、探索の速さではない。
Core i7-6700での初期局面のperftの速さは、本将棋が毎秒19,066,974局面、中将棋が5,606,869、大将棋が4,728,284、天竺大将棋が1,469,818、大局将棋が741,098である（HT [`docs/historical-shogi-benchmarks.md#L13`](https://github.com/na2hiro/haitaka-variants/blob/6222835915ea2a3886696e96c14034ca4294a7e2/docs/historical-shogi-benchmarks.md#L13)）。
古将棋を加える前後で、本将棋の初期局面のperftの速さはnativeで毎秒18,110,113局面から18,774,764局面であり、低下は確認されなかった（同ファイルの66行から86行）。
ただし、本将棋の系統と古将棋の系統はコードが分かれており、これは一つの実装を共有した結果ではない。

一方、平安将棋のために成りの判定を汎用の表引きにした最初の実装では、WASMで初期局面が約3.7%遅くなり、標準の成りの表を使う場合に従来の速い経路を残して解消した（HT [`docs/heian.md#L124`](https://github.com/na2hiro/haitaka-variants/blob/6222835915ea2a3886696e96c14034ca4294a7e2/docs/heian.md#L124)）。
大型の系統で、ビット集合の全部の語を直接更新する方式の試作は、天竺大将棋の途中局面で約6%遅くなり、4語以下の盤には適用しなかった（HT [`docs/large-shogi-performance-2.md#L57`](https://github.com/na2hiro/haitaka-variants/blob/6222835915ea2a3886696e96c14034ca4294a7e2/docs/large-shogi-performance-2.md#L57)）。

### dac35b84で加わった変更

`6222835`から`dac35b84`までの変更のうち、複数の変種を扱う設計に関わるものは4つある。

1つ目は、haitaka-variantsが「通常移動を使う追加ルール」と呼ぶ28の変則将棋の規則の追加である（HT2 [`docs/ordinary-shogi-rules.md`](https://github.com/na2hiro/haitaka-variants/blob/dac35b84d7c0b40946b4eb9a1ab556d5b52294c6/docs/ordinary-shogi-rules.md)）。
不成将棋、二歩あり将棋、仲人将棋、どうぶつしょうぎ、取る一手将棋、獅子王などであり、古将棋の系統4と同じ汎用の`ClassicalGame`を再利用する。
駒と初期配置の表は、将棋ったーの定義を書き出したJSONからスクリプトでRustのソース（`ordinary_defs.rs`、4,985行）へ生成し、王手放置や強制の捕獲などの規則ごとの振る舞いだけを`ordinary.rs`に手で書く。
規則型は、trait `ClassicalRule`の関連定数で、王手放置の禁止や獅子の有無などの規則の性質を宣言する（HT2 [`haitaka/src/extended/classical.rs#L51-L63`](https://github.com/na2hiro/haitaka-variants/blob/dac35b84d7c0b40946b4eb9a1ab556d5b52294c6/haitaka/src/extended/classical.rs#L51-L63)）。
この変更で、自玉の王手放置を禁じる従来の`CHECK`から、詰みを判定する`CHECKMATE`を分け、獅子の複数段の移動を表す従来の`LION`から、中将棋に固有の捕獲の制限を表す`LION_CAPTURE_RULES`を分けた。
新しく分けた定数は既定値で元の定数を引き継ぐ（`const CHECKMATE: bool = Self::CHECK`、`const LION_CAPTURE_RULES: bool = Self::LION`）。変則将棋の「獅子王」と「奔王vs獅子」では、捕獲の制限の定数だけを無効にする。
規則のフィーチャは引き続き排他的であり、拡張規則のフィーチャを合計1つ以下に制限するコンパイル時の検査の対象は43個のフィーチャに増えた（HT2 [`haitaka/src/lib.rs#L256-L305`](https://github.com/na2hiro/haitaka-variants/blob/dac35b84d7c0b40946b4eb9a1ab556d5b52294c6/haitaka/src/lib.rs#L256-L305)）。

2つ目は、汎用の`ClassicalGame`の速度の測定と高速化である。
初期局面のperft(3)で、28規則の1秒あたりの局面数は、専用のビットボードと最適化した王手の判定を持つ9×9の安南将棋の3.85〜67.94%にとどまり、同じ数の局面を数える時間に直すと約1.47〜25.96倍だった（HT2 [`docs/next-rules-perft.md#L17-L21`](https://github.com/na2hiro/haitaka-variants/blob/dac35b84d7c0b40946b4eb9a1ab556d5b52294c6/docs/next-rules-perft.md#L17-L21)）。
プロファイルでは、不成将棋の時間の77%が合法性の判定のための王手の検査だった。その検査は、候補手ごとに局面を複製し、全升を走査して敵の駒ごとに行き先の配列を作っていた。
局面ごとに王手とピンの候補を1回だけ求め、候補手を1つの作業用の局面で指して戻す形に改めると、28規則のうち王手放置を禁じる23規則は3.6〜10.5倍速くなり、安南将棋の37〜49%になった（HT2 [`docs/next-rules-nps.md#L12-L14`](https://github.com/na2hiro/haitaka-variants/blob/dac35b84d7c0b40946b4eb9a1ab556d5b52294c6/docs/next-rules-nps.md#L12-L14)）。
残る王手放置を許す5規則（どうぶつしょうぎ、ざりかに将棋など）は安南将棋の90〜120%になったが、これらは盤が7×6以下で、初期局面のperft(3)の局面数も1,000前後なので、9×9の規則とは比べられない。
比べた相手の安南将棋は別のゲームであり、これらの比は実装の方式による速さの差の目安にとどまる。

3つ目は、探索の部品の共有である。
新しいモジュール`haitaka::search`は、1つの節点の着手のループ、探索窓とαβの枝刈り、PVS（最初の手以外を狭い窓で試し読みする方式）とLMR（後ろの手を浅く読む方式）の試し読みと再探索、および中断時の指し手の選択を、型引数とクロージャを受け取る関数として提供し、置換表の上界と下界の判定を列挙型`Bound`のメソッド、静止探索の窓を状態を持つ型`QuiescenceWindow`として提供する（HT2 [`haitaka/src/search.rs`](https://github.com/na2hiro/haitaka-variants/blob/dac35b84d7c0b40946b4eb9a1ab556d5b52294c6/haitaka/src/search.rs)）。
本将棋の系統の探索と拡張規則の系統の探索は、それぞれの盤の状態、置換表、手の並べ替え、および評価を持ったまま、これらを呼ぶ。
`search_child`は、LMRで浅く読んだ結果がαを超えなければ値を返さず、呼び出し元はその節点を置換表に保存しない。
共通化の前後で、記載された構成と局面の探索の出力は一致した。中将棋の手作りの評価では将棋ったーの参照局面242件×ノード数の上限3通りで時間と速さを除く出力が、minaseのネットでは10局面×深さ2通り×ネット2種×探索の構成3通りで出力が一致した（HT2 [`plans/search-pvs-lmr/README.md`](https://github.com/na2hiro/haitaka-variants/blob/dac35b84d7c0b40946b4eb9a1ab556d5b52294c6/plans/search-pvs-lmr/README.md)の「移植後の照合」節）。これは速度が変わらないことを示す測定ではない。
拡張規則の探索のtrait `SearchGame`には、LMRを使ってよい規則かを表す関連定数`REDUCE_QUIET_MOVES`、ある手を浅く読んでよい静かな手かを判定するメソッド`quiet_for_reduction`、および王駒への脅威を判定するメソッド`royal_threatened`が加わった（HT2 [`haitaka/src/extended/search.rs#L12-L31`](https://github.com/na2hiro/haitaka-variants/blob/dac35b84d7c0b40946b4eb9a1ab556d5b52294c6/haitaka/src/extended/search.rs#L12-L31)）。2つのメソッドには既定の実装がある。
LMRは、浅く読んでよい静かな手を判定できる規則だけが使う。
`ClassicalGame`は`REDUCE_QUIET_MOVES`を規則型`R`の性質から`R::CHECK && !R::LION && !R::TRY && !R::FORCE_CAPTURE`として導く（HT2 [`haitaka/src/extended/classical.rs#L1558`](https://github.com/na2hiro/haitaka-variants/blob/dac35b84d7c0b40946b4eb9a1ab556d5b52294c6/haitaka/src/extended/classical.rs#L1558)）。`TRY`はどうぶつしょうぎのトライ勝ち、`FORCE_CAPTURE`は取る一手将棋の強制の捕獲を表す。大型の系統はこの定数を無効にしてPVSだけを使う。
中将棋は`REDUCE_QUIET_MOVES`を有効にし、`quiet_for_reduction`と`royal_threatened`を自前で実装して、成り、2段の手、先獅子の禁止がかかっている局面、王駒の移動、および移動の前後の王駒への脅威に関わる手を浅く読む対象から除く（HT2 [`haitaka/src/extended/chu.rs#L501-L520`](https://github.com/na2hiro/haitaka-variants/blob/dac35b84d7c0b40946b4eb9a1ab556d5b52294c6/haitaka/src/extended/chu.rs#L501-L520)）。
PVSとLMRは既定で無効のフィーチャであり、本将棋、5つの変則将棋、および中将棋で測った25の比較のうち、棋力の向上を確認できたものはない（HT2 [`plans/search-pvs-lmr/README.md#L6`](https://github.com/na2hiro/haitaka-variants/blob/dac35b84d7c0b40946b4eb9a1ab556d5b52294c6/plans/search-pvs-lmr/README.md#L6)）。

4つ目は、中将棋でのminaseのNNUEの読み込みとUSIの入口である（HT2 [`docs/chushogi.md#L104-L145`](https://github.com/na2hiro/haitaka-variants/blob/dac35b84d7c0b40946b4eb9a1ab556d5b52294c6/docs/chushogi.md#L104-L145)）。
haitaka-variantsは、minase v2.6.0に同梱のネット`nnue.bin`（minase独自の形式MNUEの版5）と、minase v3.0系のLayerStack構造のネットを読み、自前の中将棋の規則と探索で使う。
haitaka-variantsの駒のIDをminaseの47の駒の状態へ対応させる表を持ち、獅子以外の駒が最後に獅子を取った升もminaseと同じく入力に渡すが、履歴がなく先獅子の印だけを持つ局面ではこの升の特徴を省略する（HT2 [`haitaka/src/extended/chu/minase_nnue.rs#L1-L50`](https://github.com/na2hiro/haitaka-variants/blob/dac35b84d7c0b40946b4eb9a1ab556d5b52294c6/haitaka/src/extended/chu/minase_nnue.rs#L1-L50)、HT2 [`docs/chushogi.md#L113-L127`](https://github.com/na2hiro/haitaka-variants/blob/dac35b84d7c0b40946b4eb9a1ab556d5b52294c6/docs/chushogi.md#L113-L127)）。ネットはCLIの`json search --nnue`とWASMの`load_nnue`で読む。
将棋ったーの中将棋のAIの既定のモデルは「Minase NNUE (v2.6.0)」になった（HT2 [`docs/chushogi.md#L8`](https://github.com/na2hiro/haitaka-variants/blob/dac35b84d7c0b40946b4eb9a1ab556d5b52294c6/docs/chushogi.md#L8)）。
minase v3のネットを使ったhaitaka-variantsの探索は、Apple M4で1手1秒のとき、構成ごとの平均の速さが毎秒約11万〜14万局面、平均の完了深さが約3.3〜3.5だった（HT2 [`plans/search-pvs-lmr/chu.md#L134-L141`](https://github.com/na2hiro/haitaka-variants/blob/dac35b84d7c0b40946b4eb9a1ab556d5b52294c6/plans/search-pvs-lmr/chu.md#L134-L141)）。
また、中将棋にnative環境で動くUSIの入口が加わり、手はオンライン対局サイトlishogiと同じく始点、経由点、終点を連結して書く（`6f7e6f`）。USIの入口が使う評価は手作りの評価だけである。

## HaChu

対象は、Debianのパッケージを管理するリポジトリにあるコミット`822d512180b7d94bb85a55f871445b30393f7f8a`である。
以下のHCdのリンクは、いずれも`https://salsa.debian.org/debian/hachu/-/blob/822d512180b7d94bb85a55f871445b30393f7f8a/`の下のファイルを指す。

HaChuは、変種を実行時の表`variants[]`から選び、一つの生成器と一つの探索で小将棋、中将棋、大将棋などを扱う。
表には盤の配列の幅、筋数、段数、成りの段数、初期配置、および駒の名前の対応があり、CECPの`variant`コマンドで切り替える（HCd [`hachu.c#L565-597`](https://salsa.debian.org/debian/hachu/-/blob/822d512180b7d94bb85a55f871445b30393f7f8a/hachu.c#L565-597)）。
選べるのはchu、sho、dai、tenjiku、wa-shogiなどであり、大大将棋、摩訶大大将棋、泰将棋、および大局将棋は、表の終端の目印より後ろに置かれた未実装の項である。

盤はビットボードを使わず、0x88法（盤外の判定を容易にするため盤の配列の周囲に番兵の升を置く表現）に似た配列で表し、段の上限は16である（`#define BHMAX 16`、HCd `hachu.c`の70行から72行）。
駒は方向ごとの射程の配列`range[8]`で定義し、1から35の値は射程、36は無制限の走り、37は跳越し取りを表す。
負の値は桂馬、獅子、角鷹と飛鷲の2段、獅子犬の3段、鉤行などの特別な動きを表す（HCd [`hachu.c#L148-192`](https://salsa.debian.org/debian/hachu/-/blob/822d512180b7d94bb85a55f871445b30393f7f8a/hachu.c#L148-192)）。
複数段の着手は、到達升の欄に1400以上の値を入れて特別な着手の表の添字とする方式で表し、取消しの情報は取った駒を9枠持つ（HCd `hachu.c`の86行から92行、157行から161行、1090行から1108行）。

未完成の部分が複数ある。
鉤行の符号は定義されているが生成の分岐がなく、作者は「For the larger variants, the hook movers still need to be implemented」と書いている（<https://hgm.nubati.net/HaChu.html>）。
天竺将棋は火鬼の焼き（HCd `hachu.c`の1532行から1557行）と格による跳越し取り（同1409行から1422行）を実装しているが、3歩の範囲移動の関数はどこからも呼ばれていない。

獅子の捕獲の制限は、中将棋とチェスの変種Mighty Lion Chessにだけ適用する（HCd `hachu.c`の1076行、2309行から2324行）。
評価関数は変種で分岐せず、中将棋を前提にした項を持つ。
作者は「HaChu is only optimized for Chu Shogi … Sho and Dai Shogi have not been separately tuned」と書いている（<https://hgm.nubati.net/ShogiVars.html>）。

## そのほかの実装

scalashogi（オンライン対局サイトlishogiの規則の実装、Scala）は、変種を抽象クラス`Variant`を継承したオブジェクトで表し、盤の上限は全変種で12×12である（[`src/main/scala/variant/Variant.scala#L12`](https://github.com/WandererXII/scalashogi/blob/9a1c2c3ae9167da60f47366e922b2f84c8bcda4e/src/main/scala/variant/Variant.scala#L12)、[`src/main/scala/Pos.scala#L71`](https://github.com/WandererXII/scalashogi/blob/9a1c2c3ae9167da60f47366e922b2f84c8bcda4e/src/main/scala/Pos.scala#L71)）。
獅子の2回の移動は、USIの着手に経由升`midStep`を持たせて表す（[`src/main/scala/format/usi/Usi.scala#L16`](https://github.com/WandererXII/scalashogi/blob/9a1c2c3ae9167da60f47366e922b2f84c8bcda4e/src/main/scala/format/usi/Usi.scala#L16)）。
対応する変種は、本将棋、5五将棋、中将棋、安南将棋、京都将棋、王手将棋、および動物将棋の7つで、中将棋のほかに古将棋はない。

shakmaty（チェスとその変種のRustのライブラリ）は、変種ごとの型が共通のtrait `Position`を実装し、実行時に変種を選ぶ閉じたenum `VariantPosition`を別に持つ。
版0.30.3で加わった`VariantPosition::with_position`のdocコメントは、変種による分岐を1回だけ行い、渡した処理を変種ごとに単相化して、以後は動的な分岐なしに`Position`のメソッドを使えると説明している（[`shakmaty/src/variant.rs`](https://github.com/niklasf/shakmaty/blob/a573408799fe4cf36742873d2e45ba502d912f7d/shakmaty/src/variant.rs)の317行から343行）。
変種は加法的なフィーチャ`variant`で有効にし、ビットボードは`u64`に固定されている。

複数の変種を扱うほかのエンジンの構成は次のとおりである。
Sjaak II（C++）は、盤の升数に応じて`uint64_t`と`uint128_t`のテンプレートの実体を選び、上限は16筋、16段、かつ128升である（<http://mirrors.mit.edu/parrot/pool/main/s/sjaakii/sjaakii_1.4.1.orig.tar.gz>）。
ChessV 2.2（C#）は、変種をクラスの継承で表し、盤の上限は16×16である（<http://chessv.org/downloads/ChessV2.2-Source.zip>）。
multi-variant Stockfish（C++）は、変種を`#ifdef`とテンプレート引数で分け、盤は64升に固定されており、リポジトリはFairy-Stockfishを使うよう案内してアーカイブされている（[`src/types.h#L109`](https://github.com/ddugovic/Stockfish/blob/8a59ec9844987ca493106465de9029b6ec59b574/src/types.h#L109)）。

Rustで盤の大きさを型の引数にした公開の実装は、haitaka-variantsのほかに見つからなかった。
チェスのライブラリのcozy-chess、Pleco、およびshakmaty、将棋のライブラリのshogi_coreとyasaiは、いずれも盤の大きさが固定である。

Ludii（Java、汎用のゲーム記述言語の処理系）は、古将棋のうち天竺将棋、泰将棋、および大局将棋を完成扱いとし、中将棋、大将棋、大大将棋、摩訶大大将棋、和将棋、平安将棋、および平安大将棋を「Incomplete」の保留とする（[`Common/res/lud/reconstruction/pending/board/war/replacement/checkmate/shogi`](https://github.com/Ludeme/Ludii/tree/8ba67089dd65129c9256031f00c5a32b4618da76/Common/res/lud/reconstruction/pending/board/war/replacement/checkmate/shogi)）。
人工知能の国際会議ECAI 2020の論文の表2では、ランダムな着手で終局まで進めるチェスの対局の数が、Ludiiで毎秒14、規則記述言語RBG（Regular Boardgames）のコンパイラで毎秒704である（<https://ludii.games/publications/ECAI2020.pdf>）。

大局将棋を探索する実装として、jh85/taikyokushogi（RustとPython）がある。
1296升を`u16`の配列で持ち、駒の一覧と、升と方向ごとの射線の表を使う（[`src/types.rs#L43-L49`](https://github.com/jh85/taikyokushogi/blob/dedf86bef97907c19254d4d9a60e7abdff63146b/src/types.rs#L43-L49)）。

## 記法とプロトコル

チェスと変種のためのGUIであるXBoardは、盤の上限が16筋、17段である。
`common.h`は`#define BOARD_RANKS 17`と`#define BOARD_FILES 16`を定め、上限を超える盤は致命的なエラーにする（<https://sources.debian.org/src/xboard/4.9.1-3/common.h/#L174>）。
XBoardが変種名を知っている将棋の系統は`shogi`と`chu`だけであり、それ以外はエンジンが`variant`への応答として`setup`と`piece`（Betza記法）を送ってGUIに盤と駒を教える。
HaChuは、小将棋を`9x9+0_shogi`、和将棋を`11x11+0_chu`の形で親の変種の上に宣言し、大将棋と天竺将棋には`setup`を送らない（HCd `hachu.c`の3078行から3112行）。
CECPでは、複数段の手を1段ずつの移動（レグ）に分けてコンマで区切る（`c5d5,d5e4`）。
駒の文字は、英字26文字のそれぞれに接尾辞なし、`'`、および`!`の3通りがあるので、26×3 = 78個まで使える（<https://hgm.nubati.net/CECP.html>）。

lishogiのUSIとSFENは、筋を数字（2桁まで）、段を英字で書き、成駒に`+`を付け、経由升を挟んだ3升の手を使う。
盤の上限は、サーバー側のscalashogiで12×12、クライアント側のshogiopsで16×16（段は`a`から`p`）である（<https://github.com/WandererXII/shogiops/blob/9b4b09b5a369749235cb8f18356ed81f813a5483/src/util.ts>）。
lishogiのエンジン連携は、USIのオプション`USI_Variant`に変種のキー（`chushogi`など）を渡す。

段が26を超える盤や、英字の52文字を超える駒種を書く方法について、複数の実装が共有する取り決めは見つからなかった。
実在するのは実装ごとの方式であり、XBoardは接尾辞つきの78個の駒の文字、jh85/taikyokushogiは段を`a`から`z`の後に`aa`から`aj`とし駒の略号を括弧で囲む独自のSFEN、haitaka-variantsは数値の座標と2文字の駒のIDを使うJSON（`dac35b84`の中将棋のUSIの入口だけはlishogiの表記）、Ludiiは英字2文字の筋と英単語の駒名を使う。

## 古将棋の規則が求める機能

次の表は、11の変種が合法手生成と探索に求める機能を並べたものである。
駒種数は「成ったときにだけ現れる駒種を除く数／含む数」であり、括弧の中はhaitaka-variantsが実装で使うIDの数である。
haitaka-variantsは、同じ動きでも成った駒を初期配置の駒と別のIDにするので、数が多くなる。

| 変種 | 盤（升数） | 片側の駒数 | 駒種数 | 持ち駒 | 複数段の移動 | 跳越し取りと範囲取り | 焼き | 王駒 | 成り |
|---|---|---|---|---|---|---|---|---|---|
| 平安将棋 | 8×8、9×8、9×9の諸説（64〜81） | 16または18 | 6／6 | なしと推定 | なし | なし | なし | 玉1 | 敵陣3段、すべて金 |
| 平安大将棋 | 13×13（169） | 34 | 13／13 | なし | なし | なし | なし | 玉1 | 敵陣3段、金 |
| 小将棋 | 9×9（81） | 21 | 9／16 | なし（導入の時期は諸説） | なし | なし | なし | 玉と太子 | 敵陣3段 |
| 和将棋 | 11×11（121） | 27 | 17／25 | 典拠が割れる | なし | なし | なし | 靏玉1 | 敵陣3段 |
| 中将棋 | 12×12（144） | 46 | 21／29 | なし | 獅子、角鷹、飛鷲 | なし | なし | 玉と太子 | 敵陣4段 |
| 大将棋 | 15×15（225） | 65 | 29／37 | なし | 獅子、角鷹、飛鷲 | なし | なし | 玉と太子 | 敵陣5段 |
| 天竺将棋 | 16×16（256） | 78 | 36／44（66） | なし | 獅子、獅鷹、奔鷲、角鷹、飛鷲、火鬼と副将の3歩、四天王 | 大将、副将、飛将、角将が格の低い駒を跳び越えて取る | 火鬼 | 玉と太子 | 敵陣5段 |
| 大大将棋 | 17×17（289） | 96 | 64／68（85） | なし | 獅子、狛犬の3歩、奮迅。鉤行と天狗は1回曲がる走り | なし | なし | 玉1 | 取ったときに強制的に成る。敵陣なし |
| 摩訶大大将棋 | 19×19（361） | 96 | 50／76（77） | なし | 獅子、狛犬、奮迅、教王、法性。鉤行、摩羯 | なし | なし | 玉と王子 | 取ったときに成る。提婆と無明は取った駒の動きを引き継ぐ |
| 泰将棋 | 25×25（625） | 177 | 93／100〜101（131） | なし | 摩訶大大将棋の駒に加えて角鷹、飛鷲 | なし | なし | 自在天王と太子を含め最大3 | 取ったときに強制的に成る |
| 大局将棋 | 36×36（1296） | 402 | 209／253〜435 | なし | 獅子、獅鷹、奔鷲など。haitaka-variantsでは最大4段 | 大将など6種が格の低い駒を跳び越える | 火鬼はいるが焼かない | 玉と太子を含め最大3 | 敵陣11段（多数説） |

表のほかに、和将棋には2升と3升まで、大将棋には2升までの有限の走りを持つ駒がある。
中将棋の走りはすべて盤端まで進めるので、有限の走りは中将棋にない動きである。

表の典拠は、変種ごとに日本語版と英語版のWikipedia、The Chess Variant Pages（以下CVP）、John Fairbairnの論文（*SHOGI*誌、1980年）、H. G. Mullerの規則の頁、将棋ったーの規則の頁、高見友幸らの論文（2016年、2017年）、haitaka-variantsの文書、HaChu、およびLudiiである。
CVPの本体はボット対策のため応答しなかったので、Internet Archiveの版を読んだ。
個々の出典は本書の末尾の「出典」に挙げる。
WikipediaとCVPでしか確かめられなかった項目は、平安将棋と平安大将棋の駒の動きの多く、大大将棋以降の駒種数と動きの多くであり、いずれも二次資料の記述である。

この表から、表現の幅が広がる位置が分かる。
段が12を超えるのは平安大将棋から、駒種が32を超えるのは大将棋から、升の通し番号が8ビットに収まらなくなるのは大大将棋から、10ビットに収まらなくなる（1024升を超える）のは大局将棋である。
着手の形は、平安将棋、平安大将棋、小将棋、和将棋、中将棋、および大将棋が「移動元、経由升での捕獲1つ、到達升、成り」に収まる。
天竺将棋からは、3歩の移動の途中での停止、格を見た跳越し取り、焼きによる多数の駒の除去、および動かした駒自身が相手の火鬼の焼きで消えることが加わり、この形に収まらない。

規則の典拠は多くの箇所で割れており、実装の間でも採用が違う。
採否に関わる主なものを挙げる。

- 平安将棋は、典拠の『二中歴』に盤の大きさ、駒数、初期配置の記述がない。末句「敵玉一将則為勝」の読みも、詰みで勝ちとする読みと、相手を玉1枚にすれば勝ちとする読みに割れる。
- 小将棋は、王手放置の可否、裸玉（王駒以外の駒をすべて失った状態）、手詰まり（指せる手がない状態）の扱いが実装の間で違う。haitaka-variantsが採る将棋ったーの規則43（将棋ったーが規則に振る番号）は、王手放置を許し、最後の王駒を実際に取ったときに終局とし、合法手がないことだけでは終局しない。Fairy-Stockfishは太子を擬似王として王手放置を禁じる。
- 和将棋は、持ち駒を使うかどうかが典拠で割れる。
- 大将棋は、成りを中将棋の方式とするか本将棋の方式とするか、および中将棋の獅子の捕獲の制限を適用するかが割れる。HaChuとLudiiは制限を適用せず、haitaka-variantsは適用する。英語版WikipediaとCVPは適用しないと書く。
- 天竺将棋は、火鬼の走りの方向、焼きの順序、跳越しで取れる駒の格、および四天王の動きが典拠ごとに違う。haitaka-variantsが採る四天王の「凍結」には、江戸時代の典拠が見つからなかった。
- 大局将棋は、原典の『大局将棋駒』に動きが点で書かれているだけで、現行の解釈は梅林勲の『世界の将棋』による。3本線の矢印の意味と範囲取りの対象が割れ、初期局面の合法手の数がhaitaka-variantsで282、jh85/taikyokushogiで約512と記録されている。差の原因は確かめられなかった。

## RustとCargoの制約

調査日の時点の最新の安定版は、Rust 1.100.1（2026年11月27日）である。

const引数から配列の長さを計算する型は、安定版では書けない。
Rust Referenceは、const引数は型の中で単独の引数としてだけ使え、「they cannot be combined with other expressions」と定め、`[u8; {N + 1}]`を書けない例に挙げる（<https://doc.rust-lang.org/reference/items/generics.html>）。
traitの関連定数を配列の長さに使う`[u8; T::NUM_BYTES]`も、安定版では書けない（<https://blog.rust-lang.org/inside-rust/2026/10/02/generic-const-args-and-you/>）。
一般のconst式を許す`generic_const_exprs`の追跡のIssue #76560は開いたままで、後継の`min_generic_const_args`も算術を扱わない（<https://github.com/rust-lang/rust/issues/76560>）。
回避策は、語数を別のconst引数として渡すことと、traitの関連型に配列型そのものを割り当てることであり、haitaka-variantsが両方を使っている。

traitの関連定数は単相化の後に評価され、使用箇所に展開される（Rust Referenceの規則の識別子`items.associated.const.eval`と`items.const.behavior`）。
ただし、関連定数による分岐が機械語の段階で必ず取り除かれることを保証する一次資料は見つからなかった。
traitの関数は`const fn`にできない（Rust Referenceの規則の識別子`items.traits.const-fn`）ので、現在の`const fn`をtraitのメソッドへ移すと、定数の文脈で使えなくなる。

単相化はコンパイル時間とバイナリの大きさを増やす（rustc dev guide）。
型引数を持つ関数は、定義したcrateではなく、具体的な型で使った下流のcrateの中で機械語に展開される。
定量的な公式の数値は見つからなかった。

trait objectを通した呼び出し（`dyn`）は、仮想関数テーブル（vtable）を引く間接呼び出しになり、インライン展開を妨げる（The Rust Programming Languageの18.2節）。
関連定数を持つtraitはtrait objectにできない（[dyn-compatibility](https://doc.rust-lang.org/reference/items/traits.html#dyn-compatibility)）。
enumとmatchによる分岐については、crate `enum_dispatch`が公表したベンチマークがあるが、これは小さな関数の呼び出しの比較であり、探索の速さへは換算できない（<https://docs.rs/enum_dispatch/latest/enum_dispatch/>）。

Cargoのフィーチャは加法的であることが求められる。
Cargo Bookは、依存関係の中で同じcrateのフィーチャが和集合に統合されるので、フィーチャを有効にすることが機能を無効にしてはならないと書く。
排他的なフィーチャは「should be avoided if at all possible」とし、代わりにcrateを分けること、同時に有効にできる構成にして実行時に選ぶことなどを勧める（<https://doc.rust-lang.org/cargo/reference/features.html>）。

Cargo Bookの版の互換性（SemVer、Semantic Versioning）の頁は、版`0.y.z`では`y`の変更を破壊的な変更の単位とする。そのうえで、`#[non_exhaustive]`のないenumへの列挙子の追加、公開の項目の移動と削除、およびフィーチャの削除を破壊的な変更に、既定値つきの型引数の追加を破壊的でない変更に分類する（<https://doc.rust-lang.org/cargo/reference/semver.html>）。

WebAssemblyの整数型は64ビットまでであり、128ビットの算術は、提案wide-arithmeticの説明によるとnativeより2倍から7倍遅い（[`proposals/wide-arithmetic/Overview.md#L26-L55`](https://github.com/WebAssembly/wide-arithmetic/blob/024d4ce1b28cee7fd006d9c5175e3b7ece52b429/proposals/wide-arithmetic/Overview.md#L26-L55)）。
`u128`のビット演算がWebAssemblyでどう実装されるかを述べた一次資料は見つからなかった。

## 確かめられなかった事項

採否に関わる事項のうち、次のものは確かめられなかった。

- 一般化の代償を、同じ局面の探索の速さで測った先行実装の記録は見つからなかった。見つかったのは、Fairy-Stockfishの概算の記述とhaitaka-variantsのperftの記録だけである。
- ビット集合の語数だけを変えて速さを比べた測定は見つからなかった。
- haitaka-variantsの作者が実行時の規則の切り替えを検討して退けた経緯と、フィーチャの保守の費用についての評価は見つからなかった。
- 『大局将棋駒』、『世界の将棋』、『象戯図式』、『諸象戯図式』、およびThe Shogi Associationの冊子の本文は読めなかった。これらはWikipedia、CVP、または個人の文書を通してだけ確かめた。
- 大型の変種の記法を決めるのに要る、XBoardで11段以上の盤の段の番号の始まりを定めた明文と、WinBoardの派生版Alien Editionの盤の上限は確かめられなかった。
- 将棋ったーの棋譜の形式が公開の仕様であるかは確かめられなかった。将棋ったーは古将棋の対局の記録を持つ数少ない場なので、棋譜を照合に使えるかに関わる。

## 出典

### 先行実装

- Fairy-Stockfish、コミット`4e3d0147d5b8da1b780a29f0b3e1d24311d028fa`。<https://github.com/fairy-stockfish/Fairy-Stockfish/tree/4e3d0147d5b8da1b780a29f0b3e1d24311d028fa>
- Fairy-Stockfishの公式Wiki「Playing strength」と「Compiling Fairy Stockfish」。<https://github.com/fairy-stockfish/Fairy-Stockfish/wiki>
- haitaka-variants、コミット`6222835915ea2a3886696e96c14034ca4294a7e2`と`dac35b84d7c0b40946b4eb9a1ab556d5b52294c6`。<https://github.com/na2hiro/haitaka-variants/tree/dac35b84d7c0b40946b4eb9a1ab556d5b52294c6>
- HaChu、Debianのリポジトリのコミット`822d512180b7d94bb85a55f871445b30393f7f8a`。<https://salsa.debian.org/debian/hachu/-/tree/822d512180b7d94bb85a55f871445b30393f7f8a>
- H. G. Muller「HaChu」と「ShogiVars」。<https://hgm.nubati.net/HaChu.html>、<https://hgm.nubati.net/ShogiVars.html>
- scalashogi、コミット`9a1c2c3ae9167da60f47366e922b2f84c8bcda4e`。
- shakmaty、コミット`a573408799fe4cf36742873d2e45ba502d912f7d`。
- Ludii、コミット`8ba67089dd65129c9256031f00c5a32b4618da76`。
- jh85/taikyokushogi、コミット`dedf86bef97907c19254d4d9a60e7abdff63146b`。

### 古将棋の規則

各変種について、日本語版と英語版のWikipediaの記事（`action=raw`で取得したので版は固定していない）を読んだ。
そのほかの資料は次のとおりである。

- John Fairbairn, "Shogi history .... and the Variants", *SHOGI*, 1980. <http://history.chess.free.fr/papers/Fairbairn%201980.pdf>
- CVP「Heian Shogi」「Heian-Dai Shogi」（Internet Archiveの2024年の版）。<https://web.archive.org/web/20241114040753/https://www.chessvariants.com/shogivariants.dir/heian.html>
- H. G. Muller「Dai Dai Shogi」「Maka Dai Dai Shogi」（CVP、Internet Archiveの2026年の版）。<https://web.archive.org/web/20260129014259/https://www.chessvariants.com/rules/dai-dai-shogi>
- H. G. Muller「The large Shogi variants: Chess on a huge scale」。<https://hgm.nubati.net/LSV/large.html>
- L. Lynn Smith訳「Taikyoku Shogi」（梅林勲『世界の将棋』の英訳）。<http://ftp.chessvariants.com/shogivariants.dir/taikyoku_english.html>
- 高見友幸・中根康之・原久子「摩訶大将棋の復刻」『大阪電気通信大学人間科学研究』19、2017年。<https://oecu.repo.nii.ac.jp/record/236/files/ningen19-05.pdf>
- 高見友幸「摩訶大将棋の復刻および大型将棋の歴史に関する研究」中山隼雄科学技術文化財団年次報告書、2016年。<https://www.nakayama-zaidan.or.jp/report/h27/b-8.pdf>
- 将棋ったーの規則の頁（規則43、48、60、61、63、64など）。<https://shogitter.com/rule/60>
- 日本中将棋連盟「古典将棋コラム十 様々な将棋盤」。<https://www.chushogi-renmei.com/koramu/koramu10.htm>
- haitaka-variantsの規則の文書（`docs/heian.md`、`docs/shoshogi.md`、`docs/classical-stage4.md`、`docs/dai-dai.md`、`docs/maka-dai-dai.md`、`docs/taishogi.md`、`docs/taikyoku.md`、`docs/tenjiku-dai.md`）。

### RustとCargo

- Rust Reference。<https://doc.rust-lang.org/reference/>
- The Cargo Book「Features」と「SemVer Compatibility」。<https://doc.rust-lang.org/cargo/reference/features.html>、<https://doc.rust-lang.org/cargo/reference/semver.html>
- Inside Rust Blog「Generic const args and you」（2026年10月2日）。<https://blog.rust-lang.org/inside-rust/2026/10/02/generic-const-args-and-you/>
- rust-lang/rust Issue #76560。<https://github.com/rust-lang/rust/issues/76560>
- rustc dev guide「Monomorphization」。<https://rustc-dev-guide.rust-lang.org/backend/monomorph.html>
- The Rust Programming Language 18.2節「Using Trait Objects That Allow for Values of Different Types」。<https://doc.rust-lang.org/book/ch18-02-trait-objects.html>
- WebAssemblyの提案wide-arithmetic。<https://github.com/WebAssembly/wide-arithmetic/blob/024d4ce1b28cee7fd006d9c5175e3b7ece52b429/proposals/wide-arithmetic/Overview.md>
