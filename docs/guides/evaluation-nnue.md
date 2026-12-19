# NNUEによる評価関数の構造と推論

本書は、minaseの探索が使う評価関数であるNNUEの構造、入力特徴、差分更新、量子化、推論の計算式、重みファイル形式、探索用駒価値、および探索の測定に使う標準のネットを説明する。
学習の目的関数、教師値、最適化、および学習器の使い方は、[NNUEの学習の目的関数と最適化](evaluation-nnue-objective.md)にある。

**評価関数**とは、局面を受け取り、手番側から見た有利さを1つの整数で返す関数である。
**NNUE**（efficiently updatable neural network）は、着手で変わった入力だけを足し引きして第1層の出力を更新できるように設計した、小型のニューラルネットワークである。

minaseでは、通常のOS向けの実行ファイル（`native`）は2026年10月12日から探索にNNUEだけを使う。
それまで既定だった評価関数は、駒と升ごとの点数の表PST（piece-square table）と、2駒の組の関係を補うFactorization Machineの補正項FMの和である。
PSTとFMは、比較用の基準として、またブラウザ向けローカルセッション（Cargoのフィーチャ`embedded-pst-search`、[ADR](../adr/search-with-an-evalfile-nnue-and-allow-the-embedded-pst-and-fm-only-in-the-browser-session.md)）で選べる評価関数として、ソースコードに残っている。
NNUEの入力の基底特徴は[PSTとFMによる評価関数の構造と推論](evaluation-pst-fm.md)と、教師値の作り方は[PSTとFMの学習の目的関数](evaluation-pst-fm-objective.md#教師値)と共通なので、これらを先に読むと理解しやすい。

minaseでNNUEを学習するときの重みの形式、量子化の方法、学習器の設計は、将棋向けのNNUE学習器tataraに倣っている。
この構成は、[NNUEをtataraに倣った枠組みへ載せ替え、HalfKP_vmを加える設計書](../plans/archived/nnue-tatara-framework-and-halfkp-vm.md)が定めたものであり、以下ではこの設計書を「tatara化の設計書」と呼ぶ。
本書の式は、仕様の正である`crates/minase/src/eval/nnue/`と`crates/minase-trainer/src/nnue/`のdocコメントに合わせて記す。
各方式を選んだ理由は、それぞれの節で示すADR（architecture decision record、設計判断の記録）にある。

## 前提となる用語

本書で用いる中将棋の盤面と規則の用語を、以下に整理する。

- **中将棋**：12×12の盤で各対局者が46枚の駒を使うボードゲームであり、規則は[chu-shogi.md](../rules/chu-shogi.md)にある。
- **局面**：盤上の全ての駒の配置と、次に指す側（手番）を合わせた状態である。最初に指す側を**先手**、相手を**後手**と呼ぶ。
- **王駒**：王将、玉将、および醉象が成った太子をいい、相手の王駒を全て取るか詰めた側が勝つ。王将と玉将は同じ駒種なので、本書では両方を王将と呼ぶ。
- **先獅子**：獅子以外の駒が相手の獅子を取った直後に、条件によって相手がこちらの獅子を取れなくなる一時的な禁止であり、chu-shogi.md第15条が定める。獅子が取られた升を**先獅子の対象升**と呼ぶ（角鷹や飛鷲が2段階移動の経由升で獅子を取って移動を続けた場合は捕獲升と到達升が異なり、1手で2枚の獅子を取った場合は到達升を記録する。詳細は`crates/minase-core/src/position/lion_trigger.rs`）。

続いて、探索、評価の単位、および学習の用語を整理する。

- **探索**：現在の局面から先の着手を枝分かれさせて何手か先まで読み、読みの末端の局面を評価関数で採点して、最も良い結果につながる着手を選ぶ計算である。評価関数は探索の中で非常に多くの回数呼ばれるので、速く計算できることが求められる。
- **センチポーン（cp）**：評価値の単位であり、成っていない歩兵1枚をおよそ100とする目盛りである。この目盛りは、駒ごとの価値と升ごとの点数を手で定めた評価関数v0の駒割に由来する。駒割とは、盤上の駒の価値を手番側から足し引きした値である。
- **教師**：学習の目標にする値を付けた局面の記録である。NNUEの学習は、前の世代のネットで教師を生成して次の世代のネットを学ぶ**世代反復**を基本とし、第1世代はv0が生成した教師から学ぶ。教師の探索値はcpで記録され、学習したネットはその目盛りで評価値を返すので、目盛りは世代を通じて引き継がれる。

## 全体の構成

minaseのNNUEは、入力特徴集合とネットの構造の組で決まる。
**入力特徴集合**とは、局面と視点（特徴に番号を付けるときに自分とみなす側）から、第1層のどの行を足し合わせるかを定める規則である。
**ネットの構造**とは、第1層の出力から評価値を計算する部分の形である。
現行の学習器が対応する組は次の2つであり、どちらも第1層の出力の幅は $`H = 256`$ である。
構造の名前はtataraに従う。

| 入力特徴集合 | 構造 | 第1層の行数 | 第1層より後ろの計算 |
|---|---|---:|---|
| A型 | LayerStack | 13,680 | 第1層の2成分の積、幅16と幅32の層、出力、およびPSQT |
| HalfKP_vm | Simple | 964,224 | 幅32と幅32の層、および出力 |

**A型**は、王駒の位置で特徴を条件付けない入力特徴集合であり、名前のAはStockfishの学習器nnue-pytorchで王を含む全部の駒と升の特徴を指す名前に合わせた。
2026年11月25日まではP型と呼び、構造記述の名前も`P`だった（[改名のADR](../adr/rename-the-p-type-input-features-to-a.md)）。
文書の呼び名はすべてA型に書き換えたが、それより前のコミットメッセージ、ブランチ名、文書のファイル名、変換前のネットのヘッダ、およびminase 3.0.0までのコードでは、`P`がA型を指す。

A型と組むLayerStackは、局面に応じて後段の重みの組を切り替える区分を1つだけ持ち、その横に駒と升の組ごとの点数を足す表を並べる。
この表はtataraとStockfishの呼び名で**PSQT**（piece-square table）といい、NNUEの中の1つの項であって、以前の評価関数PSTとは別物である。

**HalfKP_vm**は、視点側の王駒の升ごとに第1層の別の行を参照する入力特徴集合である。
HalfKP_vmと組むSimpleは、将棋エンジンやねうら王の構成256x2-32-32と同じく、両視点の第1層の出力を0以上1以下へ切り詰めて連結し、2つの隠れ層へ通す。

[第3世代で中断した世代反復](../plans/archived/nnue-generation-iteration.md)では、A型とLayerStackを組み合わせた。
HalfKP_vmでの世代反復を始めるときは、[開発計画](../ROADMAP.md)に従って別の設計書を起案する。
構造の決定は[A型をLayerStackとPSQTで、HalfKP_vmをSimpleで組むADR](../adr/compose-p-as-a-tatara-layerstack-with-a-psqt-and-halfkp-vm-as-a-simple-network.md)にある。

現行のエンジンは、A型と直接出力（`Direct`）の組にも対応している。
[通常対局と探索の測定に使う重み](#探索の測定に使う標準のネット)は直接出力の構造で、tataraの形式を導入する前に学習した。
直接出力では、両視点で第1層の出力を0〜127に切り詰めて2乗し、整数で尺度を調整してから重みを掛けて足す。
こうして求める非線形の項に、盤上の駒数で序中盤と終盤の点数を補間する線形の項を加える。
計算式と丸め方は[直接出力の仕様](../../crates/minase/src/eval/nnue/network/direct.rs)に、重みの識別方法は[ファイル形式の一覧](file-formats.md)にある。
エンジンは[重みファイルの先頭4バイトから構造を判別する](../adr/select-the-nnue-head-on-load-and-allow-direct-screlu-for-inference.md)。

NNUEという名前が指すのは第1層を差分で更新できる構造のことであり、第1層より後ろの計算はエンジンごとに異なる。
たとえば、やねうら王が採用した将棋用NNUEの代表的な構成であるHalfKP 256x2-32-32は、第1層の出力を2つの隠れ層に通して1つの値を出力し、線形の項を持たない（[やねうら王の構成](https://github.com/yaneurao/YaneuraOu/blob/c1b80eaa09fe13d5f12b1599d1ae4d53c224de30/source/eval/nnue/architectures/halfkp_256x2-32-32.h#L30-L37)）。
一方でチェスエンジンのStockfishは、第1層と同じ入力から線形の出力も計算し、隠れ層を通した出力との和を評価値にしている（[2つの出力の和](https://github.com/official-stockfish/Stockfish/blob/17a6c8f1eb0da45c2ca405321919519bf4e211ba/src/evaluate.cpp#L50-L52)）。
この線形の出力は、自玉の位置、駒、および升の組ごとの点数を盤上の駒数で8区分した表から読み出して足し合わせたものであり、tataraのPSQTも同じ役割を持つ（[線形の出力の計算](https://github.com/official-stockfish/Stockfish/blob/17a6c8f1eb0da45c2ca405321919519bf4e211ba/src/nnue/nnue_feature_transformer.h#L233-L236)）。

minaseのLayerStackのPSQTは区分が1つであり、王駒の位置で条件付けない。
tatara化の直前に使っていたA型は、直接出力の次に導入した構造である。
序中盤と終盤の2組の点数を駒数で補間する線形の経路と、minase独自の要素積の出力部を持っていたが、tataraの形式で表せないので置き換えた（[以前の構造のADR](../adr/archive/compose-the-nnue-of-a-piece-value-initialized-linear-path-and-pairwise-products-with-two-hidden-layers.md)）。
LayerStackの導入後には、第1層の要素積を4等分して鏡映を畳み込む`QuarterPairwise`と、PSQTおよび後段の重みを盤上の総駒数で補間なしに4帯域へ切り替える区分も検討した。
これらはいずれも探索速度と対局の選別測定で基準を満たさなかったため採らず、区分1つと従来の要素積を保っている（[QuarterPairwiseと補間なし駒数4区分を導入しないADR](../adr/reject-quarter-pairwise-and-uninterpolated-piece-count-buckets-in-layerstack.md)）。

以下で説明する量子化と推論の計算式は、現行の学習器が出力するLayerStackとSimpleを対象とする。

学習した実数の重みは、整数へ丸めて（量子化して）重みファイルに保存し、エンジンは整数演算だけで評価する。
学習器はLayerStackとSimpleの重みをtataraの形式で`nnue.bin`に書き出す。
重みファイルは実行ファイルに埋め込まず、gitにも入れない。

エンジンは、USI（将棋のエンジンとGUIの通信規約）のオプション`EvalFile`で指定したファイルを、対局の準備を確かめるコマンド`isready`を受けたときに1回だけ読んで検証し、ファイル全体のSHA-256を`info string network_sha256`で始まる行で報告する。
`EvalFile`が未設定の場合、ファイルを読めない場合、または検証に通らない場合は停止する（[EvalFileのNNUEで探索するADR](../adr/search-with-an-evalfile-nnue-and-allow-the-embedded-pst-and-fm-only-in-the-browser-session.md)）。

エンジンはファイルの先頭から構造を読み取るので、同じ実行ファイルでA型とHalfKP_vmのどちらのネットも使える。
推論のRust実装は`crates/minase/src/eval/nnue/`にあり、学習器は`crates/minase-trainer`の実行ファイル`minase-trainer`のサブコマンド`nnue train layerstack`と`nnue train simple`である。

局面 $`p`$ の評価値 $`E(p)`$ は、どちらの構造でも、ネットの整数の出力 $`N(p)`$ を正の整数の除数 $`m`$ で割って求める。
$`m`$ はtataraの呼び名で`fv_scale`といい、重みファイルの構造記述（ネットの構造を表す文字列）に書く値である。

```math
E(p) = \mathrm{clip}\Bigl(\mathrm{trunc}\bigl(N(p) / m\bigr)\Bigr),
\qquad
\mathrm{clip}(y) = \max\bigl(-28999,\ \min(28999,\ y)\bigr).
```

本書では、値を範囲の端で止める操作 $`\mathrm{clip}`$ を**切り詰め**、小数点以下を0の方向へ落とす操作 $`\mathrm{trunc}`$ を**切り捨て**と呼んで区別する。
LayerStackの $`N(p)`$ は後段の出力にPSQTの寄与を足した値であり、Simpleの $`N(p)`$ は後段の出力そのものである。

絶対値の上限28,999は、探索の実装との取り決めである。
この上限を設ける目的は、**静的評価**（探索せずに局面だけから計算する評価関数の値）を詰みの値と区別し、置換表の16ビット整数に収めることにある。
**置換表**とは、探索した局面の結果を記録して再利用する表である。
$`m`$ の決め方は、[NNUEの学習の目的関数と最適化の「勝率のモデル」](evaluation-nnue-objective.md#勝率のモデル)で述べる。
以下では、入力特徴、累算器、量子化、PSQT、LayerStack、Simple、鏡映の共有、重みファイル、探索用駒価値、および標準のネットの順に説明する。

## 入力特徴

### 基底特徴

NNUEの入力は、PSTとFMと同じ13,680個の**基底特徴**から作る。
内訳は次のとおりである。

- **盤面特徴（13,536個）**：「視点側の駒か相手の駒か」の2通り、駒状態の47通り、および升の144通りの組からなる。**駒状態**は駒種と現在の成り可否の組であり、たとえば初期配置の金将と歩兵が成った金将は、動きが同じでも成れるかどうかが違うので別の状態になる。
- **先獅子の特徴（144個）**：先獅子の対象升を表す。

1つの視点で成り立つ特徴は、盤上の駒ごとに1個と、先獅子があればその対象升の1個である。
対局で現れる局面では、盤上の駒が初期配置の92枚より増えず、先獅子の対象升は高々1つなので、成り立つ特徴は高々93個である。
144升すべてに駒を置いた入力局面でも、高々145個である。

**視点**とは、特徴に番号を付けるときに「自分」とみなす側である。
盤の筋を $`f`$、段を $`r`$ とし、ともに0から11の番号で表す。
筋は盤の左右方向の列、段は前後方向の行である。
駒が視点側のものなら $`c = 0`$、相手のものなら $`c = 1`$ とし、駒状態の番号を $`d`$（0から46）とすると、特徴の番号 $`i`$ は次の式で決まる。

```math
r_{\mathrm{rel}} =
\begin{cases}
r, & \text{視点の側が先手},\\
11 - r, & \text{視点の側が後手},
\end{cases}
\qquad
i = (47c + d) \cdot 144 + 12\, r_{\mathrm{rel}} + f.
```

先獅子の特徴の番号は、獅子が取られた升の筋 $`f`$ と、上と同じ規則で求めた $`r_{\mathrm{rel}}`$ から、$`13536 + 12\, r_{\mathrm{rel}} + f`$ とする。
後手の視点では段だけを反転し、筋は反転しない。
中将棋の全ての駒の動きは左右対称なので、前後の向きをそろえれば十分だからである。
王将の駒状態は11、太子の駒状態は21であり、この式と駒状態の割り付けはPSTとNNUEが共有する`crates/minase/src/eval/features.rs`の`feature_index`と`piece_state`のdocコメントが定める。

NNUEは、手番側と相手側の両方の視点で特徴を作る。
以下では、手番側の視点を $`v = 0`$、相手側の視点を $`v = 1`$ とし、局面 $`p`$ で視点 $`v`$ について成り立つ基底特徴の番号の集合を $`\mathcal{A}_v(p)`$ と書く。
両方の視点を使うと、同じ駒配置を自分の側から見た情報と相手の側から見た情報を別々の重みで扱える。
この使い方は、チェスと将棋のNNUEで一般的な2視点の構成に当たる。

入力特徴集合は $`\mathcal{A}_v(p)`$ の各番号を第1層の行の番号へ写し、本書ではその行の集合を $`\mathcal{R}_v(p)`$ と書く。
入力特徴集合ごとの行数、**発火数**（1局面の1視点で成り立つ特徴の数）の上限145、構造記述での名前、および鏡映の扱いは、`crates/minase/src/eval/nnue/input/mod.rs`の`FeatureSet::spec`が返す仕様を表す1つの値にまとめてあり、エンジンと学習器は同じ値を参照する。

### A型の入力特徴集合

A型は、基底特徴の番号をそのまま第1層の行の番号にする入力特徴集合である。
したがって第1層の行数は13,680であり、$`\mathcal{R}_v(p) = \mathcal{A}_v(p)`$ となる。
A型は王駒の位置で特徴を条件付けないので、どの着手でも特徴の番号の付け方は変わらない。
左右鏡映は番号付けでは扱わず、後述の「左右鏡映による重みの共有」で重みを共有して扱う。

### HalfKP_vmの入力特徴集合

HalfKP_vmは、視点側の基準の王駒の升を72区分にまとめ、区分ごとに13,392行の組を持つ入力特徴集合である。
将棋のNNUEでは、自玉の升と駒の升の組を特徴にするHalfKPが広く使われており、HalfKP_vmはやねうら王の同名の入力に合わせた。
入力特徴集合を選んだ理由は、[A型とHalfKP_vmを置くADR](../adr/provide-p-and-halfkp-vm-input-features-and-drop-halfkp-hm-b8.md)にある。

基底特徴のうち、両陣営の王将の特徴は入力に含めず、太子の特徴は含める。
視点側の王将の位置はその視点の区分で、相手の王将の位置は相手側の視点の区分で表されるので、王将を駒としても入れると位置が二重に入るからである。
一方で太子は王将と併存できるので、王将を基準にしている間の太子の位置は駒として表す必要がある。
王将を除いた駒状態は46通りなので、1区分の行数は2陣営×46駒状態×144升＋先獅子の144升＝13,392行となり、全体では72×13,392＝964,224行になる。
通常の対局では、1つの視点で使う行は、王将を除く駒の90枚と先獅子の1個を合わせた91行以下である。

基準の王駒は、視点側の王将とし、王将がなければ視点側の太子とする。
基準の王駒の筋を $`f_a`$ とし、基準の王駒の段を $`r_{\mathrm{rel}}`$ と同じ規則で視点から見た段に直して $`r_a`$ とする。
$`f_a < 6`$ なら、盤全体を左右に鏡映して番号を付け、基準の王駒、全ての駒、および先獅子の対象升の筋をそれぞれ $`11 - f`$ へ写す。
鏡映の後の筋を $`f^{*}`$ と書くと、区分の番号 $`\kappa`$ と、駒状態 $`d \ne 11`$ の駒の行の番号は次の式で決まる。

```math
f^{*} =
\begin{cases}
11 - f, & f_a < 6,\\
f, & f_a \ge 6,
\end{cases}
\qquad
\kappa = 6\, r_a + \bigl(11 - f_a^{*}\bigr),
\qquad
d' =
\begin{cases}
d, & d < 11,\\
d - 1, & d > 11,
\end{cases}
```

```math
\mathrm{row} = 13392\,\kappa + (46c + d') \cdot 144 + 12\, r_{\mathrm{rel}} + f^{*}.
```

鏡映の後の基準の王駒の筋 $`f_a^{*}`$ は6から11なので、$`\kappa`$ は0から71の値を取る。
先獅子の対象升の行は $`13392\,\kappa + 13248 + 12\, r_{\mathrm{rel}} + f^{*}`$ である。
ここでいう区分は基準の王駒の升をまとめた単位であり、LayerStackの区分（局面に応じて後段の重みの組を切り替える単位）とは別物である。
番号付けの実装は`crates/minase/src/eval/nnue/input/half_kp_vm.rs`にある。

区分の番号と鏡映の有無の組を、その視点の**文脈**と呼ぶ。
区分の番号だけでは文脈を表せないのは、中央の境界をまたぐ移動があるからである。
たとえば基準の王駒が筋5から筋6へ移ると、鏡映の後の筋はどちらも6なので区分は変わらないが、鏡映の有無が変わるのでほかの駒の筋の写し方が変わる。

HalfKP_vmの静的評価は、両方の視点で文脈が一意に決まることを要求し、次のいずれかに該当する場合はエラーを返す。

- 視点側に王将が2枚以上ある場合。
- 視点側に王将がなく、太子が2枚以上ある場合。
- 視点側に王駒が1枚もない場合。

探索がこのエラーに当たらないことは、探索の根で確かめる。
HalfKP_vmのネットで探索を始めるとき、エンジンは両陣営について「王将が1枚以下であること」「太子と成っていない醉象の合計が1枚以下であること」「王駒が1枚以上あること」を検査し、満たさなければ探索を始めずにエラーを返す。
中将棋には持ち駒がなく、王将は成りで増えず、太子は成っていない醉象の成りでしか増えないので、この検査を通った根からの探索では基準の王駒が2枚以上にならない。
また、王駒をすべて失った側は負けになり（chu-shogi.md第21条）、探索は最後の王駒を取る着手を評価せずに詰みの値として扱うので、王駒のない視点を評価することもない。

## 累算器と差分更新

**累算器**（accumulator）とは、局面で使う第1層の行の和を、評価のたびに数え直さずに保持しておく配列である。
minaseの累算器は、両方の視点について第1層の出力を $`H`$ 成分ずつ16ビット整数で持つ。
LayerStackの累算器は両方の視点のPSQTの和も32ビット整数で持ち、HalfKP_vmの累算器は両方の視点の文脈も持つ。
後段の計算は手番側を先に、相手側を後にして両方の視点を使い、着手のたびに手番が入れ替わるので、累算器は常に両方の視点を更新しておく。

着手の後の累算器は、親の局面の累算器を複写してから、着手で変わった特徴の行だけを足し引きして作る。
複写と足し引きを1回の走査へまとめる方法は、測定で速くならなかったので使っていない（[記録](../measurements/nnue-architecture-revision/nnue-architecture-revision-speed.md)）。
差分で加減する特徴は次のとおりである。

- **引く特徴**：動かした駒の移動元の特徴、取られた駒（獅子などは1手で2枚まで取れる）の特徴、および着手前に成り立っていた先獅子の特徴。
- **足す特徴**：動かした駒の移動先の特徴と、着手後に新たに成り立つ先獅子の特徴。成った駒は成った後の駒状態で足す。

隣接する相手の駒を取って元の升へ戻る居喰いと、隣接升へ動いて元の升へ戻るじっとも、移動元と移動先が同じ升の着手として同じ規則で扱う。
HalfKP_vmでは、入力に含めない王将の特徴の変化を飛ばす。
手番だけを相手に渡す**null move**（探索の枝刈りで使う仮想的な手）では、先獅子の特徴だけを引く。
1つの特徴を足し引きする計算量は、視点ごとに第1層の $`H`$ 成分であり、LayerStackではこれにPSQTの和1つが加わる。

探索の根では、両方の視点の累算器を最初から計算する（**全再計算**）。
A型では着手で番号の付け方が変わらないので、根の後は全再計算をしない。
HalfKP_vmでは、着手の後に視点ごとの文脈を求め直し、着手の前と同じならその視点を差分で更新し、違えばその視点だけを全再計算する。

区分の番号と鏡映の有無の組は基準の王駒の升を一意に決めるので、文脈が変わるのは、その視点の基準の王駒が動いた場合と、王将を取られて基準が太子へ移った場合である。
王将が残っている間の太子の移動と、醉象が太子に成る着手は、基準の王駒を変えないので通常の差分の更新になる。
相手の王駒の移動も、この視点の文脈を変えない。
探索の診断コマンド`bench`は、累算器の更新の回数を`accumulator_updates`、そのうちの全再計算の回数を`accumulator_refreshes`として報告する。

探索の評価器は、ネットと、根から各深さまでの累算器の列を、1つの列挙型`SearchEvaluator`に収める。
着手、null move、および評価のたびに、列挙子を照合してLayerStack、Simple、直接出力のいずれかを選ぶ。
これはtataraと同じ作者の将棋エンジンrshogiの方式に倣ったものであり、理由は[EvalFileのNNUEで探索するADR](../adr/search-with-an-evalfile-nnue-and-allow-the-embedded-pst-and-fm-only-in-the-browser-session.md)にある。

Cargoのフィーチャ`invariants`を有効にしたビルドでは、探索中の各局面で差分更新した累算器を全再計算と照合する（`SearchEvaluator::assert_accumulator`）。
第1層と累算器の実装は`crates/minase/src/eval/nnue/transformer.rs`に、探索が使う評価器の列挙型`SearchEvaluator`は`crates/minase/src/eval/search.rs`にある。

## 量子化と整数の範囲

量子化の倍率は、両方の構造でtataraと同じである。
学習器は、実数の重みに倍率を掛けて最も近い整数へ丸め、ちょうど中間の値は0から遠い側へ丸める。

| 重み | ファイル上の型 | 倍率 |
|---|---|---:|
| 第1層の重み $`U_{ij}`$ とバイアス $`B_j`$ | 16ビット整数 | 127 |
| 後段の重み | 8ビット整数 | 64 |
| 後段のバイアス | 32ビット整数 | 127×64＝8,128 |
| PSQT $`Q_i`$（LayerStackだけ） | 32ビット整数 | 8,128 |

第1層の出力は、実数の1が整数の127に当たる。
後段の層は0から127の入力に倍率64の重みを掛けて足すので、積和の目盛りは127×64＝8,128になり、倍率8,128のバイアスとPSQTをそのまま足せる。
その結果、ネットの整数の出力 $`N(p)`$ は実数の出力 $`Y(p)`$ のおよそ8,128倍になり、評価値 $`E(p)`$ はおよそ $`(8128/m)\, Y(p)`$ になる。
この係数 $`8128/m`$ が、出力の換算の尺度 $`K_o`$ である（詳細は[勝率のモデル](evaluation-nnue-objective.md#勝率のモデル)）。

第1層の累算値は16ビット整数で持ち、足し引きは16ビットの範囲を超えると折り返す演算で行う。
エンジンは重みファイルの読み込みのときに、区分と成分ごとに次の3つの値の和が32,767以下であることを確かめる。

1. バイアスの絶対値。
2. 升ごとにその升の全ての駒の行の重みの絶対値の最大値を取り、144升分を足した値。
3. 先獅子の行の重みの絶対値の最大値。

各升には駒が高々1枚、先獅子は高々1つなので、この3つの値の和は累算値の絶対値の上限であり、途中で折り返しても最終の値は真の和に一致する。

後段のバイアスは絶対値が $`2^{24}`$ 以下、PSQTの重みは絶対値が $`2^{22}`$（4,194,304）以下でなければ、エンジンは読み込みを拒否する。
第1層の幅の上限は1,024なので、この条件の下では次の値がすべて32ビット整数に収まる。

- 後段の積和の絶対値：$`2^{24} + 2 \times 1024 \times 128 \times 127`$ 以下。
- PSQTの和：$`145 \times 2^{22}`$ 以下。
- 両視点のPSQTの和の差：$`145 \times 2^{23}`$ 以下（片側上限の2倍以下）。

2乗と、最後の加算および除算は64ビット整数で計算する。

## PSQT

PSQTは、基底特徴ごとに1つの重みを持つ表であり、A型のLayerStackだけにある。
実数の重みを $`q_i`$、量子化した整数を $`Q_i`$ とし、視点 $`v`$ のPSQTの和を次のように定める。

```math
\pi_v(p) = \sum_{i \in \mathcal{A}_v(p)} q_i,
\qquad
\Pi_v(p) = \sum_{i \in \mathcal{A}_v(p)} Q_i.
```

PSQTの評価値への寄与は、実数では $`(\pi_0 - \pi_1)/2`$、整数では $`D(p) = \mathrm{trunc}\bigl((\Pi_0 - \Pi_1)/2\bigr)`$ である。
整数の差が奇数のときは、負の値も0の方向へ切り捨てる。
手番を入れ替えると2つの視点の和が入れ替わるので、PSQTの寄与は符号だけが変わる。

たとえば、視点側の駒の行に駒価値 $`V`$ を、相手の駒の行に $`-V`$ を置くと、手番側の和は駒割 $`M`$、相手側の和は $`-M`$ になり、寄与はちょうど $`M`$ になる。
PSQTは区分を1つしか持たず、駒数による序中盤と終盤の補間も行わない。
v0は序盤と終盤に同じ点数を置いているので、区分1つのPSQTでv0を正確に表せる（後述の「v0の表現」）。

PSQTは、評価値のほかに探索の2か所で直接使われる。

- **静かな手の並べ替えの同点破り**：駒を取らない静かな手の並べ替えで、過去の探索の結果から手ごとに付けた並べ替えの値が同じ手どうしを順位付ける。同点破りには、着手した側の視点のPSQTの和の変化から相手側の視点の和の変化を引いた整数を使い、大きい手を先にする（[静かな手の並べ替えのADR](../adr/order-quiets-by-the-stockfish-history-sum-and-update-histories-in-stockfish-form.md)）。この差には先獅子の変化を含めず、成る手は移動先を成った後の駒で数える。
- **USIの診断コマンド`eval`**：LayerStackでは、升ごとと先獅子のPSQTの両視点の差、PSQTの寄与、後段の出力、および $`m`$ を、本体と同じ足し算と割り算の順で表示する。

SimpleにはPSQTがないので、静かな手の同点破りでは手の生成順を保ち、`eval`は後段の出力と $`m`$ だけを表示する。

## LayerStack

### 実数による定義

LayerStackの実数の重みは、第1層の重み $`u_{ij}`$（行 $`i`$、成分 $`j = 0, \dots, H-1`$）、第1層のバイアス $`b_j`$、PSQTの $`q_i`$、および後で定める後段の重みである。
視点 $`v`$ の第1層の出力 $`h_{vj}`$ と、値を0以上1以下へ切り詰める関数 $`C`$ を次のように定める。

```math
h_{vj}(p) = b_j + \sum_{i \in \mathcal{A}_v(p)} u_{ij},
\qquad
C(x) = \min\bigl(1,\ \max(0,\ x)\bigr).
```

負の値を0にする活性化関数は**ReLU**（rectified linear unit）と呼ばれる。
$`C`$ はReLUに上限1を加えたものであり、一般にclipped ReLU、略して**CReLU**と呼ばれる。
各視点の第1層の出力の前半と後半の成分を掛けて、要素積 $`s_{vj}`$ を作る（$`0 \le j < H/2`$）。

```math
s_{vj}(p) = \alpha\, C\bigl(h_{vj}(p)\bigr)\, C\bigl(h_{v,\, j+H/2}(p)\bigr),
\qquad
\alpha = \frac{127}{128}.
```

各視点の要素積は $`H/2`$ 個あり、手番側に相手側を続けた $`H`$ 個を後段の入力とする。
以下では、この入力の $`i`$ 番目の成分を $`s_i`$ と書き、後段を次の式で計算する。

```math
\begin{aligned}
z_k &= \sum_{i=0}^{H-1} W^{(1)}_{ki}\, s_i + b^{(1)}_k &&(k = 0, \dots, 15),\\
t_k &= C\bigl(\alpha\, z_k^2\bigr), \quad t_{15+k} = C(z_k) &&(k = 0, \dots, 14),\\
g_k &= \sum_{i=0}^{29} W^{(2)}_{ki}\, t_i + b^{(2)}_k &&(k = 0, \dots, 31),\\
n &= \sum_{k=0}^{31} w^{(3)}_k\, C(g_k) + b^{(3)} + z_{15},\\
Y &= n + \frac{\pi_0 - \pi_1}{2}.
\end{aligned}
```

幅16の層の出力のうち、$`z_0`$ から $`z_{14}`$ の15成分は、2乗して切り詰めた値とそのまま切り詰めた値の2通りにして連結し、30成分として幅32の層へ渡す。
この形は一般に**dual activation**と呼ばれ、2乗の項は $`z_k`$ が負でも切り詰めずに2乗する。
残りの1成分 $`z_{15}`$ は、隠れ層を通らずに出力へ直接足す経路（**skip接続**）である。

係数 $`\alpha = 127/128`$ は調整する値ではなく、整数の式の目盛りから決まる値である（次の小節）。
要素積は第1層の2成分の積なので、2つの特徴の重みの積が出力に現れ、駒の組の関係を表せる。
隠れ層は要素積の出力をさらに組み合わせるので、3駒以上がそろったときだけ働く関係も表しやすくなると見込んでいる。

$`Y`$ はcpではなく、勝率のロジットに比例する単位で表す（詳細は[勝率のモデル](evaluation-nnue-objective.md#勝率のモデル)）。
学習器はtataraと同じく、幅16の層の重みとバイアスを、区分ごとの組と区分の間で共有する組（tataraの`L1 shared`）の和 $`W^{(1)} = W^{(1)}_{\mathrm{bucket}} + W^{(1)}_{\mathrm{shared}}`$ として持つ。
tataraの学習器は区分が1つの場合を特別に扱っていないので、minaseも区分1つのまま2組を別に学び、書き出しのときに足してから1回だけ量子化する。

### 整数による計算

量子化した後段の重みとバイアスは、$`\hat{W}^{(1)}`$、$`\hat{b}^{(1)}`$ のように記号の上に^を付けて書く。
累算値 $`A_{vj}(p) = B_j + \sum_{i \in \mathcal{A}_v(p)} U_{ij}`$ を0以上127以下へ切り詰めた値を $`c_{vj}`$ とし、要素積を7ビット右シフトで求める。

```math
S_{vj} = \left\lfloor \frac{c_{vj}\, c_{v,\, j+H/2}}{128} \right\rfloor
\qquad (0 \le j < H/2).
```

$`S`$ は0から126の値を取る。
実数の1が整数の127に当たるので、$`S`$ は $`127 \cdot \tfrac{127}{128}\, C\, C = 127\, s`$ の近似であり、実数の式の係数 $`\alpha`$ はこの目盛りに合わせたものである。
手番側と相手側の $`S`$ を連結した $`S_i`$ から、後段と出力を次のように計算する。

```math
\begin{aligned}
Z_k &= \sum_{i=0}^{H-1} \hat{W}^{(1)}_{ki}\, S_i + \hat{b}^{(1)}_k &&(k = 0, \dots, 15),\\
T_k &= \min\Bigl(127,\ \bigl\lfloor Z_k^2 / 2^{19} \bigr\rfloor\Bigr), \quad T_{15+k} = \min\Bigl(127,\ \max\bigl(0,\ \lfloor Z_k / 64 \rfloor\bigr)\Bigr) &&(k = 0, \dots, 14),\\
G_k &= \sum_{i=0}^{29} \hat{W}^{(2)}_{ki}\, T_i + \hat{b}^{(2)}_k, \quad G'_k = \min\Bigl(127,\ \max\bigl(0,\ \lfloor G_k / 64 \rfloor\bigr)\Bigr) &&(k = 0, \dots, 31),\\
R &= \sum_{k=0}^{31} \hat{w}^{(3)}_k\, G'_k + \hat{b}^{(3)} + Z_{15},\\
N &= R + D.
\end{aligned}
```

$`Z_k`$ と $`G_k`$ は倍率8,128の目盛りにあるので、64で割ると0から127の目盛りに戻る。
2乗の枝では、$`Z_k^2 / 2^{19} = 8128^2 z_k^2 / 2^{19} = 127 \cdot \tfrac{127}{128}\, z_k^2`$ なので、$`T_k`$ は $`127\, t_k`$ の近似になる。
右シフトは床関数に当たり、負の値は直後の切り詰めで0になる。

$`R`$ は倍率8,128で表した $`n`$ であり、PSQTの整数の寄与 $`D`$ を足した $`N`$ を $`m`$ で割って切り捨て、切り詰めた値が評価値 $`E`$ である。
後段とPSQTの実装は`crates/minase/src/eval/nnue/network/layer_stack.rs`の`LayerStackNetwork`にある。

## Simple

### 実数による定義

Simpleの実数の重みは、第1層の重み $`u_{ij}`$、第1層のバイアス $`b_j`$、および後段の重みであり、PSQT、要素積、およびskip接続を持たない。
視点 $`v`$ の第1層の出力を、HalfKP_vmの行の集合 $`\mathcal{R}_v(p)`$ から作る。

```math
h_{vj}(p) = b_j + \sum_{i \in \mathcal{R}_v(p)} u_{ij}.
```

手番側の $`C(h_{0j})`$ の $`H`$ 個に相手側の $`C(h_{1j})`$ の $`H`$ 個を続けた $`2H`$ 個を、後段の入力 $`x_i`$ とする。

```math
\begin{aligned}
z_k &= \sum_{i=0}^{2H-1} W^{(1)}_{ki}\, x_i + b^{(1)}_k &&(k = 0, \dots, 31),\\
g_k &= \sum_{i=0}^{31} W^{(2)}_{ki}\, C(z_i) + b^{(2)}_k &&(k = 0, \dots, 31),\\
Y &= \sum_{k=0}^{31} w^{(3)}_k\, C(g_k) + b^{(3)}.
\end{aligned}
```

第1層の幅256の出力を両視点で連結して幅32、幅32、出力1の層へ通すので、この構成は256x2-32-32と呼ばれる。

### 整数による計算

累算値 $`A_{vj}(p) = B_j + \sum_{i \in \mathcal{R}_v(p)} U_{ij}`$ を0以上127以下へ切り詰め、手番側、相手側の順に連結した $`2H`$ 個を $`X_i`$ とする。
後段の各層は、積和を6ビット右シフトしてから0以上127以下へ切り詰める。

```math
\begin{aligned}
Z_k &= \sum_{i=0}^{2H-1} \hat{W}^{(1)}_{ki}\, X_i + \hat{b}^{(1)}_k, \quad Z'_k = \min\Bigl(127,\ \max\bigl(0,\ \lfloor Z_k / 64 \rfloor\bigr)\Bigr),\\
G_k &= \sum_{i=0}^{31} \hat{W}^{(2)}_{ki}\, Z'_i + \hat{b}^{(2)}_k, \quad G'_k = \min\Bigl(127,\ \max\bigl(0,\ \lfloor G_k / 64 \rfloor\bigr)\Bigr),\\
N &= \sum_{k=0}^{31} \hat{w}^{(3)}_k\, G'_k + \hat{b}^{(3)}.
\end{aligned}
```

活性化どうしの積がないので、Simpleの整数の式には係数127/128が現れず、$`N`$ は倍率8,128で表した $`Y`$ の近似になる。
評価値 $`E`$ は、$`N`$ を $`m`$ で割って切り捨て、切り詰めた値である。
後段の実装は`crates/minase/src/eval/nnue/network/simple.rs`の`SimpleNetwork`にある。

## 左右鏡映による重みの共有

A型のネットは、局面とその左右鏡映に厳密に同じ評価を返すように、鏡映の対で第1層とPSQTの重みを共有する。
盤面全体を左右に裏返す（鏡映する）と、特徴 $`i`$ は筋 $`f`$ を $`11 - f`$ に替えた特徴 $`\mu(i)`$ に写る。
基底特徴の番号は12個ずつ同じ段に並ぶので、写像は $`\mu(i) = 12 \lfloor i / 12 \rfloor + 11 - (i \bmod 12)`$ と書ける。
第1層では鏡映の対の行どうしで、成分を半幅 $`H/2`$ だけ回した位置の重みを共有し、バイアスは成分 $`j`$ と $`j + H/2`$ で同じ値を持ち、PSQTは鏡映の対で同じ値を持つ。

```math
U_{\mu(i),\, j} = U_{i,\, (j + H/2) \bmod H},
\qquad
B_j = B_{(j + H/2) \bmod H},
\qquad
Q_{\mu(i)} = Q_i.
```

局面を鏡映すると、各視点の累算値の成分 $`j`$ と $`j + H/2`$ が入れ替わる。
LayerStackの要素積は同じ視点の成分 $`j`$ と $`j + H/2`$ を掛けるので、入れ替わっても積は変わらず、後段に渡る値も変わらない。
PSQTの和も鏡映で変わらないので、評価値全体が鏡映で不変になる。
したがって後段に共有の制約を課す必要はなく、後段の重みは自由なパラメータとして学ぶ。
重みファイルの読み込み時には、第1層の全ての鏡映の対、バイアスの前半と後半、およびPSQTの鏡映の対について、この関係が成り立つことを検査し、外れていれば拒否する。

学習器は共有したパラメータだけを持つ。
第1層の重みとPSQTは、鏡映の対の片方に当たる6,840行に、常に0の埋め草1行を加えた6,841行で表す。
この6,841行を**正準行**と呼び、特徴 $`i`$ の正準行の番号は、筋を $`\min(f, 11 - f)`$ へ畳んで $`72 \lfloor i / 144 \rfloor + 6 \lfloor (i \bmod 144) / 12 \rfloor + \min(f, 11 - f)`$ とする。

筋が6以上の特徴は、第1層では正準行の成分を半幅だけ回して読み、PSQTでは正準行の値をそのまま読む。
第1層のバイアスは $`H/2`$ 個を自由なパラメータとし、使うときに全幅へ展開する。
鏡映の対の勾配は平均せずに足し、書き出しでは全行に展開してtataraの配置で保存する。
このように重みそのものを共有するので、FMの学習で使っていた、局面を確率的に鏡映するデータ拡張は行わない。
共有の方式を選んだ理由は[A型の鏡映の対で第1層とPSQTを共有するADR](../adr/share-p-type-mirror-weights-in-the-first-layer-and-the-psqt.md)にある。
HalfKP_vmは基準の王駒の筋で盤を鏡映して番号を付けるので、この共有を使わない。

## 重みファイル

直接出力の重みファイルは、先頭4バイトが`DSA1`である（[配列の順序と各値の範囲](../../crates/minase/src/eval/nnue/network/direct.rs)）。
LayerStackとSimpleの重みファイルはtataraの形式で、全ての値をリトルエンディアンで並べる。
どちらの形式も、版の番号、ネットのハッシュ、構造記述の文字列の長さ、および構造記述の文字列で始まる。
**構造記述の文字列**とは、ネットの構造を表すUTF-8の文字列であり、tataraと同じ組み立て方で、入力特徴集合の名前、行数、幅、構造ごとの層の並び、および末尾の`,fv_scale=<m>`を書く。
主な違いは次のとおりである。

| 項目 | LayerStack（A型） | Simple（HalfKP_vm） |
|---|---|---|
| 版の番号 | `0x7AF32F21` | `0x7AF32F16` |
| 構造記述の先頭 | `Features=A(Friend)[13680->256x2],PSQT=1,` | `Features=HalfKPVm(Friend)[964224->256x2],` |
| 第1層のバイアスと重み | 符号付きLEB128（可変長の整数の符号化）で圧縮した16ビット整数 | 圧縮しない16ビット整数 |
| PSQT | 0のバイアスと13,680個の32ビット整数 | なし |
| 後段 | 幅16、幅32、出力1の層のバイアスと重み | 幅32、幅32、出力1の層のバイアスと重み |

後段の各層は、32ビット整数のバイアスと8ビット整数の重みを置き、重みの各行は入力の数を32の倍数へ切り上げて0で埋める。
LayerStackでは、構造記述の後に区分の数（常に1）を置く。
ファイルはチェックサムを持たず、ネットの取り違えと破損はファイル全体のSHA-256で見つける（[ファイル全体のSHA-256で識別するADR](../adr/identify-nnue-networks-by-the-sha256-of-the-whole-file.md)）。

エンジンは、先頭の版の番号でLayerStackかSimpleかを選び、構造記述の文字列から入力特徴集合の名前、幅、および $`m`$ を読み取る。
読み取った値から構造記述を組み立て直し、ファイルの文字列とバイト単位で一致することと、ハッシュが一致することを確かめてから本体を復号する。
次のいずれかに該当する場合は、原因ごとのエラーで読み込みを拒否する。

- 版の番号に対応する構造がない。
- 構造記述またはハッシュが一致しない。
- 第1層の幅が2から1,024の偶数でない、または $`m`$ が1以上でない。
- ファイルが途中で切れている、または末尾に余りのバイトがある。
- 詰め物が0でない、または値が値域を外れている。
- A型の鏡映の共有に違反している。

LayerStackのファイルは第1層を圧縮するので、長さは重みの値で変わり、固定の長さとは比べない。
Simpleの第1層は964,224行×256成分×2バイト＝493,682,688バイト（約494 MB）である。
バイト配置の詳細と検査の一覧は、`crates/minase/src/eval/nnue/network/mod.rs`、`layer_stack.rs`、`simple.rs`、および`leb128.rs`のdocコメントと、[ファイル形式の一覧](file-formats.md)にある。
以前のminase独自の形式MNUEのネットは読めないので、MNUEのネットを動かすにはtatara化より前のコミットを使う。

### v0の表現

v0は、A型のLayerStackの後段と第1層をすべて0にし、PSQTにv0の駒割と位置評価を入れたネットとして書き出せる。
書き出しのコマンドは`minase-trainer nnue export-handcrafted`である。

視点側の駒の行には、その駒の持ち主から見た升でのv0の点数 $`V`$（駒価値と升の点数の和）を入れ、相手の駒の行には $`-V`$ を入れる。
王駒の行にもv0の点数を入れ、先獅子の行は0とする。
このとき両視点の和の差の半分はv0の評価値に等しく、差は常に偶数なので切り捨ても起きない。

後段の寄与がないため、PSQTの上限（$`2^{22}`$）に収まる範囲の除数 $`m`$ に合わせてPSQTを設定すればv0を正確に再現でき、書き出しでは $`m = 1`$ に固定する。
v0のネットは第1世代の教師の生成に使い、教師の勝率尺度 $`K_t`$（[勝率のモデル](evaluation-nnue-objective.md#勝率のモデル)）はその教師から求めるので、$`K_t`$ から $`m`$ を決めると手順が循環するからでもある。
v0の評価関数`crates/minase/src/eval/handcrafted.rs`と全ての検査局面で一致することは、学習器の`crates/minase-trainer/src/nnue/handcrafted.rs`のテストで確かめる。

## 探索用駒価値

**探索用駒価値**は、v0の駒割から作る47の駒状態ごとの固定の表であり、`crates/minase/src/eval/piece_values.rs`にある。
探索用駒価値は静的評価 $`E(p)`$ には含まれず、重みファイルにも含まれない。
探索は、次の4か所でこの表を使う。

- 同じ升での駒の取り合いの損得を見積もる静的交換評価（SEE、static exchange evaluation）。
- 駒を取る手の並べ替え。
- 歩兵の価値を単位とする枝刈りの幅。
- 成りの得の最大値。

成った駒も成る前の駒もその時点の駒種の値を取り、成っていない歩兵は100 cp、獅子は2,500 cp、王将と太子は2,600 cpである。
王駒の値は、王駒以外の最大値である獅子の値に歩兵の値を足したものに等しく、成りの得の最大値は麒麟から獅子への2,115 cpである。
表はエンジンと学習器が共有し、学習器はPSQTの初期値と駒除去差分の参照値にも同じ表を使う。
値は学習で更新せず、ネットを学び直しても導き直さないので、世代を重ねても探索の交換評価と枝刈りの基準は変わらない。
値を固定する理由は、[探索用駒価値をv0の駒割の表から取るADR](../adr/take-search-piece-values-from-the-v0-material-table.md)にある。

## 探索の測定に使う標準のネット

通常対局と探索の性能比較には、[未成の龍馬に対する補正量を全升でそろえた重み](../adr/use-the-uniform-dragon-horse-adjustment-for-play-and-search-comparisons.md)を使う。
入力特徴集合はA型で、構造は直接出力である。
この重みは、[駒の価値を初期値として学び直した重み](../measurements/nnue-material-linear-init/nnue-material-linear-init-noninferiority-ltc.md)の序中盤の点数を[対局結果に合わせて補正](../measurements/adhoc/direct-screlu-correction-and-piece-removal.md)し、さらに[未成の龍馬の補正量](../measurements/adhoc/direct-screlu-dragon-horse.md)を全升で144.875点にそろえたものである。
補正前の龍馬の升ごとの点数の差は残る。
終盤の点数は変えていないので、盤上の駒数が減るにつれて補正の効果は小さくなる。

ファイル全体のSHA-256は`546d2085eeadd7bf54f4e2d3dbe777cdbf6e77698ce3187377b17a2cf3f483c7`である。
この重みファイルは、Hugging Face Hubのモデルリポジトリ`stepney141/minase-nets`に`nnue/a/minase-nnue-direct_a_128-lishogi-20261215-546d2085.nnue`として公開している（[公開の手順](release.md#評価ネットの公開手順hugging-face-hub)）。
リビジョンを固定したダウンロードURLは`https://huggingface.co/stepney141/minase-nets/resolve/c26d6297bfec48871bbba835caf912d7fa35216d/nnue/a/minase-nnue-direct_a_128-lishogi-20261215-546d2085.nnue`である。

Hugging Face Hubから取得せずに手元のgit履歴から同じファイルを作る場合は、補正前の重みを含むコミット`6d47da2a`と、補正後の重みを含むコミット`5ea52649`を参照できるリポジトリが必要になる。
リポジトリのルートで次のコマンドを実行すると、[重みを作るスクリプト](../measurements/adhoc/direct-screlu-piece-selection/restore.py)が履歴から2つの重みを取り出し、新しいディレクトリに対局用のファイルを書き出す。
スクリプトは入力と出力のSHA-256を検査する。
最後のコマンドでは、エンジンがファイルを読み込んで探索できることをUSIで確認する。

```bash
(
  set -eu
  cargo build --release --locked --bin minase
  mkdir -p data
  dir=$(mktemp -d "$PWD/data/horse-XXXXXXXX")
  net=$(python3 -I docs/measurements/adhoc/direct-screlu-piece-selection/restore.py "$dir")
  sha=546d2085eeadd7bf54f4e2d3dbe777cdbf6e77698ce3187377b17a2cf3f483c7
  printf '%s  %s\n' "$sha" "$net" | sha256sum -c
  printf 'EvalFile=%s\n' "$net"
  printf 'usi\nsetoption name RuleSet value lishogi\nsetoption name EvalFile value %s\nisready\nposition startpos\ngo depth 5\n' "$net" \
    | target/release/minase --protocol usi
)
```

応答の`info string network_sha256`に続く値が上記のSHA-256と一致し、`readyok`に続いて探索が進み、`bestmove`で着手が返ることを確認する。
以降の対局では、[USIの独自拡張](usi-extensions.md)に従い、`setoption name EvalFile value`の後に、取得したファイルのパス（上の手順で作った場合は`EvalFile=`に続いて表示された絶対パス）を指定する。
探索の変更を比べる対局では、変更前と変更後の両者に同じファイルを指定する。

### 全升でそろえる前の補正版を使う場合

[2026年12月13日の補正版](../adr/archive/use-the-selected-direct-network-for-play-and-search-comparisons.md)での測定を再現する場合は、未成の龍馬の序中盤の補正量が升によって異なる重みを使う。
ファイル全体のSHA-256は`d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451`である。
履歴にコミット`5ea52649`とv2.6.0のコミット`bac8e2c9`があれば、[変換スクリプト](../measurements/direct-screlu-evaluation/direct-screlu-evaluation-compatibility/convert.py)で当時の補正版とv2.6.0の重みを取り出せる。
リポジトリのルートで次の例を実行すると、補正版の絶対パスが表示される。

```bash
(
  set -eu
  mkdir -p data
  dir=$(mktemp -d "$PWD/data/direct-screlu-XXXXXXXX")
  python3 -I docs/measurements/direct-screlu-evaluation/direct-screlu-evaluation-compatibility/convert.py "$dir"
  sha=d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451
  net="$dir/$sha.bin"
  printf '%s  %s\n' "$sha" "$net" | sha256sum -c
  printf 'EvalFile=%s\n' "$net"
)
```

### 第3世代のネットを使う場合

第3世代での測定を再現する場合も、その測定記録にある重みとコミットを使う。
2026年12月13日に補正版を採用する直前の標準は、[世代反復](../plans/archived/nnue-generation-iteration.md)の第3世代のA型のネット（`/mnt/synology_nas/minase/nnue/nets/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin`）である。
このファイルは、構造記述の名前が`P`だった第3世代のネットを、名前`A`へ変換したものである（[改名のADR](../adr/rename-the-p-type-input-features-to-a.md)）。

同じファイルを、Hugging Face Hubのモデルリポジトリ`stepney141/minase-nets`に`nnue/a/minase-nnue-sfnn_a_256x16x32_psqt-lishogi-20261124-41502087.nnue`として公開している（[公開の手順](release.md#評価ネットの公開手順hugging-face-hub)）。
教師、学習の条件、および書き出しの結果は[学習の記録](../measurements/nnue-generation-iteration/nnue-generation-iteration-gen3-training.md)にあり、世代ごとの推移は[系列のページ](../training/nnue-generation-iteration/README.md)にある。

このネットは、教師の生成も学習も規則セット`lishogi`で行ったものである。
2026年11月24日に開発者は、世代反復を第3世代でいったん中断して、このネットを標準にすると決めた。
それまでの標準は、[tatara化の設計書](../plans/archived/nnue-tatara-framework-and-halfkp-vm.md)で載せ替えを確かめるために規則セット`JCSA`で学んだA型のネット（SHA-256は`37054c9e49c9218bb18efdd1814fe1b298de5cbfc9c14352f6ad6eaecbb70dea`）だった。

第3世代のネットは、規則セット`lishogi`の短時間条件STC（持ち時間10秒と1手ごとの加算0.1秒）で、それまでの標準のネットに対して109ペア、得点率0.899の`H1`となった（[測定記録](../measurements/nnue-generation-iteration/nnue-generation-iteration-gen3-master-stc.md)）。
規則セット`JCSA`での2本の強さは比べていない。
世代反復の設計書が定める採否の測定（世代反復を始める前のネットを埋め込んだ版との配置の距離、STC、および持ち時間60秒と1手ごとの加算0.2秒の長時間条件LTC）も行っていない（採否の条件は[損失で決めないもの](evaluation-nnue-objective.md#損失で決めないもの)および[棋力測定の手引き](sprt.md)にある）。

## 参考資料

- [NNUEの学習の目的関数と最適化](evaluation-nnue-objective.md)
- [PSTとFMによる評価関数の構造と推論](evaluation-pst-fm.md)
- [NNUEをtataraに倣った枠組みへ載せ替え、HalfKP_vmを加える設計書](../plans/archived/nnue-tatara-framework-and-halfkp-vm.md)
- [NNUEの構造を読み込み時に選び、推論用にA型の直接出力を認める](../adr/select-the-nnue-head-on-load-and-allow-direct-screlu-for-inference.md)
- [通常対局と探索の性能比較に、未成の龍馬の補正量を全升でそろえた重みを使う](../adr/use-the-uniform-dragon-horse-adjustment-for-play-and-search-comparisons.md)
- [通常対局と探索の性能比較に使う標準の重みをA型の補正版に替える](../adr/archive/use-the-selected-direct-network-for-play-and-search-comparisons.md)
- [A型をtataraのLayerStackにPSQTを足した構造で、HalfKP_vmを256x2-32-32のSimpleで組み、量子化をtataraにそろえる](../adr/compose-p-as-a-tatara-layerstack-with-a-psqt-and-halfkp-vm-as-a-simple-network.md)
- [探索は、EvalFileで読んだNNUEだけを使い、その構造を読み込みのときに選んで、評価器の列挙型で着手ごとに分岐する](../adr/search-with-an-evalfile-nnue-and-allow-the-embedded-pst-and-fm-only-in-the-browser-session.md)
- [NNUEの入力特徴集合にA型とHalfKP_vmを置き、HalfKP-hm-b8を削除する](../adr/provide-p-and-halfkp-vm-input-features-and-drop-halfkp-hm-b8.md)
- [探索用駒価値はv0の駒割から作る固定の表とし、エンジンと学習器で共有する](../adr/take-search-piece-values-from-the-v0-material-table.md)
- [A型のNNUEは左右鏡映の対で、第1層の重みを半幅だけ回して共有し、PSQTを同じ値にする](../adr/share-p-type-mirror-weights-in-the-first-layer-and-the-psqt.md)
- [A型のLayerStackにQuarterPairwiseと補間なしの駒数4区分を導入しない](../adr/reject-quarter-pairwise-and-uninterpolated-piece-count-buckets-in-layerstack.md)
- [NNUEによるPST＋FMの完全代替](../plans/archived/nnue-replacement.md)
- [ファイル形式の一覧](file-formats.md)
- [NNUEの学習と診断の手順](nnue-training.md)
- [棋力測定の手引き](sprt.md)
