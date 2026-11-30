# 対局AIの棋力を下げる手法と難易度段階の先行研究・先行実装の調査

本書は、対局AIの棋力を意図的に下げる手法と、利用者が難易度を選ぶ仕組みについて、論文、対局サイトとエンジンのソース、および公開の記録を調べた結果をまとめる。
調査の動機は、ブラウザ版の対局アプリ[minase-chushogi-wasm](https://stepney141.net/minase-chushogi-wasm/)（以下、wasmアプリ）のAIが強すぎて人間がほとんど勝てず、難易度を選べるようにしたいという要望である。
確認日はすべて2026年11月30日である。
本書は外部の事実と、各手法がminaseに当てはまるかの判定までを扱い、minaseで設けるレベルの構成と校正の手順は扱わない。
本書では、利用者が選ぶ難易度の各段階を「レベル」と呼び、将棋や囲碁の人間の段級位と区別する。
資料にない記述のうち、推論には【推論】、計算だけで出した値には【計算】を付けた。

## 結論

探索量で弱める方式のうち、思考時間で止める方式は端末の速さで強さが変わり、探索の深さかノード数で止める方式は端末によらず同じ手を指す。
ぴよ将棋は、端末ごとに違っていた棋力をver5.3.0で揃えるために、遅い端末では思考時間を長くする方式へ移った。
囲碁の接待の研究では、思考時間を8%に減らしても3級以下の人間に対する勝率は92%から91%にしか下がらなかった。

Stockfishの`Skill Level`は、候補手を評価値の高い順に複数本読むMultiPVの上位の手に、乱数を加えて選ぶ方式である。
lichess、lishogi、およびpychess-variantsの弱いレベルはすべて、この方式を受け継いだFairy-Stockfishで作られている。
この方式には、最低のレベルでも初心者には強すぎるという報告と、劣勢になると理由なく駒を捨てるという報告が、Stockfishのコミット本文とissueにある。
選ぶ手の悪さに上限を置く方式として、AperyとMadChessには、最善手との評価値の差が指定値以内の手から一様に選ぶ実装がある。

人間の手を学習して人間らしく弱く指す手法（Maia、Allie、KataGoのHuman SLモデルなど）は、1つのレーティング帯あたり数万局から1,200万局の人間の棋譜で学習している。
SLは教師あり学習（supervised learning）の略である。
確認できた中将棋の人間どうしの棋譜は、lishogiから取得した60手以上の対局を、先手と後手をそれぞれ1件と数えて12,990件にとどまる。

対局中に形勢を見て強さを変える動的難易度調整と、評価値を0に近づける接待の方式は、将棋と囲碁の対人実験で不自然な手を指すと評価されている。
対局中の調整は、勝率を50%に揃えられなかった（Wuらの囲碁の実験で15〜73%）。

中将棋には日本中将棋連盟が2003年に定めた10段階の公認手合がある。
どの手合でも上手が先に指し、ハンデの大きい手合では下手の駒を獅子に替える。
ドイツ中将棋協会は、約10名の会員のEloレーティングの差と手合の対応表を公開している。

棋力のレベルを人間のレーティングへ校正した公開の値は、lichess、lishogi、pychess-variants、MadChessのどれにも見つからなかった。
minaseでも、旧版どうしの自己対局で+354〜+420 Eloあった評価関数の差が、lishogiでの人間との対局ではパフォーマンスレーティング（その期間の成績から逆算したレーティング、以下perf）の差+30にしか現れていない。
比べた評価関数は、差分更新できる小型のニューラルネット（NNUE）と、駒の位置の表に2駒の関係の項を加えた線形の評価関数（PST＋FM）である。

## minaseの現状

以下は、2026年11月30日のmasterと、wasmアプリが取り込んでいるminase 3.2.0のコードで確かめた事実である。
USIは将棋エンジンとGUIの間の通信規約であり、UCIはそのもとになったチェスの通信規約である。
対局ハーネスは、エンジンどうしを自動で対局させて強さの差を測るminaseの道具である。

| 項目 | 事実 | 場所 |
|---|---|---|
| 探索の制限 | `depth`、`nodes`、`movetime`、および時計を併用でき、どれかに達した時点で止まる | `crates/minase/src/search/limits.rs` の `SearchLimits::new` |
| 棋力制限のオプション | Stockfishの`Skill Level`、`UCI_LimitStrength`、`UCI_Elo`に当たるオプションはない | `crates/minase/src/protocol/usi.rs` の `option` の一覧 |
| MultiPV | `MultiPV`は1〜35,856である。αβ探索は各深さで、`MultiPV`で指定した本数Nだけ根の探索を繰り返し、N本すべてが完了した反復だけを結果にする | `crates/minase/src/protocol/usi.rs` の冒頭の文書、[ADR](../adr/search-alphabeta-multipv-by-repeating-the-root-search-and-keep-only-complete-iterations.md) |
| 完了結果の形 | 探索の終了を表す `SearchEvent::Finished` は、評価値の降順に並んだ読み筋 `lines` をUSIの層へ渡す。予想手は1本目の読み筋から作る | `crates/minase/src/protocol/usi.rs` の `SearchEvent::Finished` の分岐 |
| 深さ1が完了しない場合 | 結果は深さ0になり、着手は根の合法手列の先頭、値は根の静的評価である | `crates/minase/src/search/alphabeta/deepening.rs` の `SearchResult` の初期値 |
| 探索の乱数 | 探索本体は乱数を使わない。乱数生成器 `XorShift64` は `minase-core` にあり、校正用のランダムエンジン `random` が `Seed` オプションとともに使う | `crates/minase-core/src/rng.rs`、`crates/minase/src/bin/minase/usi_random.rs` |
| 対局ハーネス | 局ごとのシードを送る先は、`Seed` を宣言する `random` だけである。開始局面は平手の初形から8〜12手を乱数で進めて作り、駒落ちの局面は指定できない | `crates/minase/src/harness/engine/process.rs`、`crates/minase/src/harness/opening.rs` |
| ブラウザ版の探索 | Worker内の単一スレッドのαβ探索であり、PST＋FMを選べるのはブラウザ用のセッションだけである | `crates/minase/src/protocol/usi/local.rs` の冒頭の文書 |
| ブラウザ版の `go` | 共通の画面部品 minase-chushogi-ui が、`go movetime` と `go btime … wtime … byoyomi …` の2形式だけを組み立てる | minase-chushogi-ui の `src/usi-commands.ts` の `formatGoCommand` |
| 同じ深さの仕事量 | 9局面で、深さ20の完了に83,774〜728,794ノードを要した | [チュン将棋の調査](chun-shogi-engine-weaknesses.md) |
| 合法手数 | 乱数対局の74,118局面で、平均87.9手、99パーセンタイル151手、最大206手であった | [合法手数の測定](../measurements/adhoc/legal-move-counts-random-play.md) |
| 人間との対局成績 | lishogiで動くminaseのBotアカウント minase-bot は、NNUEの版（2.4.0〜2.6.0）が119局で得点率78.6%、相手の平均レーティング2068、perf 2294であった。PST＋FMの版は203局でperf 2264であった。相手は33人で、うち1人が128局を占める | [駒配置の調査](../measurements/adhoc/piece-placement-census.md)、`docs/measurements/adhoc/piece-placement-census/bot.out` |

## 探索量による制限

探索の深さ、ノード数、または時間で探索を止めると、弱くするほど1段階あたりのElo差が大きくなる。
FerreiraはHoudini 1.5aの自己対局24,000局で、深さ1あたりのElo差が、相手の深さが6のとき142.0、13のとき86.5、20のとき66.3へ小さくなることを示した（[Ferreira 2013, ICGA Journal 36(2)](https://web.ist.utl.pt/diogo.ferreira/papers/ferreira13impact.pdf)）。
同じ論文は、深さ6未満では毎回同じ棋譜になるので測定から除いている。
Stockfishの公式文書は、深さ2対1で+169.9、13対12で+91.0、18対17で+51.8 Eloという値を載せているが、版と持ち時間は書いていない（[Useful data](https://official-stockfish.github.io/docs/stockfish-wiki/Useful-data.html)）。
同じ文書によれば、Stockfish 10はStockfish 17の約338倍のノードを使わないと深さ49に届かず、同じ深さの意味は版によって大きく変わる。

時間を倍にしたときの伸びは、Stockfish 14の開発版で、持ち時間10秒・1手ごとの加算0.1秒の基準に対して、2倍が+77.7、4倍が+144.3、64倍が+289.0 Eloであった（[Discussion #3402](https://github.com/official-stockfish/Stockfish/discussions/3402)）。
ノード数の倍率とEloを対応させた公式の測定は見つからなかった。
Crafty作者のHyattは、ノード数の固定は1秒あたりの探索ノード数（NPS）の低いプログラムに有利に働き、持ち時間制の結果とは有意に違ったとフォーラムで述べているが、定量の記録は示していない（[talkchess t=30565](https://talkchess.com/viewtopic.php?t=30565)）。

時間で弱める方式は、端末の速さで強さが変わる。
ぴよ将棋は40段階で1段階あたり約80のレート差を目安にしており、ver5.3.0で端末ごとに違っていたレートを揃えた（[公式ページ](https://www.studiok-i.net/android/piyo_shogi.html)）。
開発者のブログによれば、それ以前は速い端末ほど強く、ver5.3.0からは基準の端末より遅い端末で思考時間を長くしている（[ブログ](https://blog.studiok-i.net/2258.html)）。
同じ公式ページは、レベル1を「ただで駒損するような手をできるだけ指さない」ぎりぎりの強さに調整したと説明しているが、内部の実装は公開されていない。
IkedaとViennotの囲碁の実験では、思考時間を通常の8%にしても、3級以下の人間に対する勝率は92%から91%にしか下がらなかった（[Ikeda & Viennot, IEEE CIG 2013](http://hdl.handle.net/10119/11646)）。

NPSに上限を置いて待たせる方式は、Rodent IVとMadChessにある。
Rodent IVはEloからノード数を指数関数で決め、100 Eloごとにノード数が約2倍になる【計算】（[rodent-iv `e8d84c8` params.cpp L459–L500](https://github.com/nescitus/rodent-iv/blob/e8d84c8c8c189a1cf4eb27c578fc573af3b916d2/sources/src/params.cpp#L459-L500)）。
MadChessは、600 EloでNPSを836、2000 Eloで81,180とする（[MadChess `4265624` Search.cs](https://github.com/ekmadsen/MadChess/blob/426562493088ca75e2bba849d9587a009a87aca7/src/Engine/Intelligence/Search.cs#L232)）。
どちらも人間に対する校正の記録はない。

## StockfishとFairy-Stockfishの`Skill Level`

Stockfishの`Skill Level`は、MultiPVの上位の手の評価値に、レベルに応じた補正と乱数を加え、最大になった手を選ぶ。
以下はタグ`sf_19`（コミット`edb0d9db`、GPL-3.0）のソースで確かめた。
`Skill Level`は0〜20で、20未満で有効になり、有効なときはMultiPVを4以上に引き上げる（[search.cpp L313–L321](https://github.com/official-stockfish/Stockfish/blob/sf_19/src/search.cpp#L313-L321)）。
手を選ぶのは反復の深さが`1 + int(level)`に達したときであり、探索の停止条件には関わらない（[search.h L244–L272](https://github.com/official-stockfish/Stockfish/blob/sf_19/src/search.h#L244-L272)）。
選択の式は次のとおりである（[search.cpp L2061–L2101](https://github.com/official-stockfish/Stockfish/blob/sf_19/src/search.cpp#L2061-L2101)）。

$$\text{weakness}=120-2\,\text{level},\quad \delta=\min(\text{top}-\text{min},\ \text{PawnValue}),\quad \text{push}_i=\frac{\text{weakness}\,(\text{top}-s_i)+\delta\,(r_i \bmod \text{weakness})}{128}$$

ここで$s_i$は候補$i$の評価値、$\text{top}$と$\text{min}$はMultiPVの候補のうち最も高い評価値と最も低い評価値、$r_i$は乱数、`PawnValue`は208である（[types.h L199](https://github.com/official-stockfish/Stockfish/blob/sf_19/src/types.h#L199)）。
$s_i+\text{push}_i$が最大の手を選ぶ。
乱数生成器は現在時刻をシードにするので、同じ局面でも実行ごとに手が変わる。
level 0では評価値の差に掛かる重みが1/16になるので、MultiPVの上位4手に入った手は、最善より約3,100内部単位劣っていても選ばれうる【計算】。

`UCI_Elo`からレベルへの変換は、2023年のコミット[`a08b8d4`「Update UCI_Elo parameterization」](https://github.com/official-stockfish/Stockfish/commit/a08b8d4e9711c20acedbfe17d618c3c384b339ec)で決めた。
このコミットは、各レベルに設定したStockfishの開発版と、コンピュータチェスのレーティング一覧CCRLで格付けされたStashエンジンの各版とを対局させ、その結果を3次多項式で近似している。
本文の値は、Skill 0が1320.1±32.9、5が2203.7、10が2788.3、15が3069.5、19が3191.1±40.4であり、Stashの格付けはCCRL Blitzに対して±100程度の精度だと書かれている。
近似した式で`UCI_Elo`を2721にした開発版とStash v21.0との確認の対局は51勝16敗19分（得点率0.703、Elo差+150.1±70.2）で、勝敗数から再計算したElo差も+150.1である。
コミット本文の件名と勝敗数は、ローカルにクローンしたStockfishのリポジトリで照合した。

`Skill Level`の改訂の記録は、弱いレベルでも初心者には強すぎるという問題を繰り返し扱っている。
2011年の[`2e6839c`](https://github.com/official-stockfish/Stockfish/commit/2e6839c9a0bd5d071f8f03f224ed59c1c665ead8)は、弱いプレイヤーには強すぎるという試験結果を受けて、手を選ぶ深さを`1 + SkillLevel`に固定した。
2015年の[`ce0a95c`](https://github.com/official-stockfish/Stockfish/commit/ce0a95c2c013f4aa9d41a80b8f12f005fe162fcb)は、ポーン2個分を超える悪手を候補から除く処理を削り、Stockfishの分散試験基盤fishtestでlevel 0が約170 Elo、level 1が約130 Elo、level 10が8 Elo下がったと書いている。
同じ本文は、level 0でもまだ多くの初心者には強すぎ、Stockfishを積んだAndroidアプリDroidfishの利用者の感想でも繰り返し報告されていると述べている。
2019年の[`ca51d1e`](https://github.com/official-stockfish/Stockfish/commit/ca51d1ee63f376e0eb6efb6f3d5d901e4b2a5bb0)は、level 10からlevel 11への差を、短い持ち時間（STC）の10,000局で+143.65±6.7 Eloと測っている。

利用者からの不満は、issue [#3635](https://github.com/official-stockfish/Stockfish/issues/3635)に集まっている。
最低のレベルでも始めたばかりの人には強すぎるという指摘、劣勢になると抵抗をやめて駒を捨てるという報告（棋譜つき）、およびFairy-Stockfishの負のレベルの手は自然に感じないという感想がある。
高いレベルは時間制御に依存し、`UCI_Elo=2000`の実測は持ち時間10秒で1914.8、120秒で2030.8であった（[PR #2225](https://github.com/official-stockfish/Stockfish/pull/2225)）。
MultiPVを増やすこと自体も棋力を下げる要因になる。
Stockfish 15.1の60秒+0.6秒では、MultiPV 4はMultiPV 1より199.3 Elo弱かった。一方、深さ18に固定すると、MultiPV 4はMultiPV 1より59.5 Elo強かった（[Useful data](https://official-stockfish.github.io/docs/stockfish-wiki/Useful-data.html#elo-cost-of-using-multipv)）。

Fairy-Stockfish（master `52838835`、GPL-3.0）は同じ形の式を使い、`Skill Level`を−20〜20に広げている（[ucioption.cpp L191–L200](https://github.com/fairy-stockfish/Fairy-Stockfish/blob/52838835f7234e29fb48fd88eb39fb3c7e46fcfa/src/ucioption.cpp#L191-L200)）。
負のレベルでは深さ1で手を選び、`weakness`はlevel −20で160になる（[search.cpp L96–L104](https://github.com/fairy-stockfish/Fairy-Stockfish/blob/52838835f7234e29fb48fd88eb39fb3c7e46fcfa/src/search.cpp#L96-L104)、[L1904–L1935](https://github.com/fairy-stockfish/Fairy-Stockfish/blob/52838835f7234e29fb48fd88eb39fb3c7e46fcfa/src/search.cpp#L1904-L1935)）。
負のレベルのEloの校正記録は見つからなかった。
Fairy-Stockfishの盤は最大12筋×10段であり、組み込みの中将棋はない（[types.h L536–L553](https://github.com/fairy-stockfish/Fairy-Stockfish/blob/52838835f7234e29fb48fd88eb39fb3c7e46fcfa/src/types.h#L536-L553)、[issue #38](https://github.com/fairy-stockfish/Fairy-Stockfish/issues/38)）。

## 対局サイトと将棋ソフトのレベル

対局サイトのレベルは、`Skill Level`、深さ、および思考時間の3つの値の組で作られている。

| 実装 | レベルの作り方 | 出典 |
|---|---|---|
| lichess（レベル1〜8） | Fairy-Stockfishに、`Skill Level` −9, −5, −1, 3, 7, 11, 16, 20、`movetime` 50〜1000ミリ秒、`depth` 5, 5, 5, 5, 5, 8, 13, 22を送る。序盤には、レベルごとのレーティング帯の人間の実戦の手から重みつきで選ぶ仕組みがあるが、本番で何手目まで使うかは確かめられなかった | [fishnet `17d4d06` api.rs L229–L275](https://github.com/lichess-org/fishnet/blob/17d4d06359af8f6c25e432deca7f6cfe26d90177/src/api.rs#L229-L275)、[lila `869c1a0` FishnetOpeningBook.scala](https://github.com/lichess-org/lila/blob/869c1a06f0e6bc720f26584bf31b7cf760bf3afe/modules/fishnet/src/main/FishnetOpeningBook.scala) |
| lishogi（レベル1〜10） | 本将棋のレベル5以上はやねうら王（`depth` 2〜22と`movetime`）で、それ以外はFairy-Stockfish（`Skill_Level` −9〜20、`depth` 5〜22）で指す。中将棋はAI対局の対象外である | [lishogi `ed88d41` EngineConfig.scala L42–L48](https://github.com/WandererXII/lishogi/blob/ed88d41fe4f854170e8d31cf5bd0692de6194380/modules/game/src/main/EngineConfig.scala#L42-L48)、[Config.scala L92–L100](https://github.com/WandererXII/lishogi/blob/ed88d41fe4f854170e8d31cf5bd0692de6194380/modules/setup/src/main/Config.scala#L92-L100)、[shoginet `2669e52` move.ts](https://github.com/WandererXII/shoginet/blob/2669e52994445e772a043fa76f471b7a8b2ba884/src/work/move.ts#L33) |
| pychess-variants（レベル0〜8） | `Skill Level` −4, 0, 3, 6, 10, 14, 16, 18, 20と、`depth` 1, 1, 1, 2, 3, 5, 8, 13, 22を組み合わせる | [fairyfishnet `44c8b90` constants.py](https://github.com/gbtami/fairyfishnet/blob/44c8b9030e93fa0042e414c8da8d4908d1beaf81/src/fairyfishnet/constants.py#L39-L41) |
| やねうら王 v9.40 | `Skill Level`は`#if STOCKFISH`の中にあり、通常のビルドでは無効である。使えるのは`DepthLimit`と`NodesLimit`だけである。作者は2020年3月9日のブログで、手加減は『将棋神やねうら王』のGUI側のプリセットで処理していると書いている | [YaneuraOu `v9.40` yaneuraou-search.cpp L182–L203](https://github.com/yaneurao/YaneuraOu/blob/717da871e7a620702b8b9433bd8f9f181710435a/source/engine/yaneuraou-search.cpp#L182-L203)、[engine.cpp L111–L116](https://github.com/yaneurao/YaneuraOu/blob/717da871e7a620702b8b9433bd8f9f181710435a/source/engine.cpp#L111-L116) |
| Apery | `Max_Random_Score_Diff`が0でなければ、指定手数まではMultiPVを4以上にし、最善手との差が指定値以内に収まる上位の手から一様に選ぶ | [apery `d14471f` search.cpp L83–L120](https://github.com/HiraokaTakuya/apery/blob/d14471fc879062bfabbd181eaa91e90c7cc28a71/src/search.cpp#L83-L120)、[usi.cpp L113–L114](https://github.com/HiraokaTakuya/apery/blob/d14471fc879062bfabbd181eaa91e90c7cc28a71/src/usi.cpp#L113-L114) |
| 技巧 | `DepthLimit`だけがある | [Gikou `ca25edf` usi.cc L348](https://github.com/gikou-official/Gikou/blob/ca25edf02fe29f58d18890af604bd9cf7a455c01/src/usi.cc#L348) |
| チュン将棋（中将棋） | レベル1〜10がある。最大深さは1, 2, 4, 8, 14, 40, 60…、思考時間は150ミリ秒〜26秒、評価値に加える乱数の幅は450, 160, 30, 0…であり、上位のレベルは思考時間だけが違う | `https://chu.punomo.dev/js/engine.js` の `LEVELS`（2026年11月30日に取得した。版は固定できない）、[チュン将棋の調査](chun-shogi-engine-weaknesses.md) |
| HaChu（中将棋） | H.G. Mullerの中将棋エンジンには棋力制限の機能はなく、深さ制限の命令`sd`は使える。作者は、対局GUIのWinBoardで持ち時間に倍率をかけて弱めることを案内している | Debian `hachu 0.21-29-gdf26f4a-4` の [hachu.c](https://sources.debian.org/data/main/h/hachu/0.21-29-gdf26f4a-4/hachu.c) 3002–3031行、[HaChu.html](http://hgm.nubati.net/HaChu.html) |

lishogiは、レベル1が初心者には強すぎるという報告（[issue #755](https://github.com/WandererXII/lishogi/issues/755)）を受けて、2025年12月にレベルの割り当てを改めた（[lishogiのブログ](https://lishogi.org/blog/post/aUhtgBEAAC0ABLJI)）。
lichessのフォーラムには各レベルのレーティングの目安が書き込まれているが、書き込んだ本人が下位のレベルの値には根拠がないと断っており、公式の値は見つからなかった。

## 評価値のノイズ、根の確率選択、評価関数の劣化、意図的な見落とし

探索の外側か内側に乱数や制約を入れて弱める手法は、次のとおりである。
表のcpは評価値の単位で、チェスではポーン1個の価値を100とする。
MCTSはモンテカルロ木探索の略である。

| 手法 | 仕組み | 効果の数値 | 弱点 | 出典 |
|---|---|---|---|---|
| 評価値への乱数 | 葉の評価に乱数を足す。Rodentの`EvalBlur`は、局面のハッシュと対局ごとの鍵から擬似乱数を作る。Bonanzaの`mnj`とGPS将棋の`--eval-randomness`も評価値に正規乱数を加えるが、用途は複数の探索の結果を持ち寄って手を決める合議である | αβ探索での乱数の幅とEloの対応は見つからなかった | 乱数だけの評価でも、深く読むほど強くなる（Beal & Smith 1994。一次資料は入手できず、Chessprogramming wikiの記述による）。Stockfishの開発者が試した評価値の揺らぎでは、戦術は鋭いまま残ったと報告されている（#3635） | [rodent-iv `e8d84c8` eval.cpp L193–L196](https://github.com/nescitus/rodent-iv/blob/e8d84c8c8c189a1cf4eb27c578fc573af3b916d2/sources/src/eval.cpp#L193-L196) |
| 根のソフトマックス選択 | MCTSで、訪問数が最大値の$R$倍以上の手に候補を絞り、訪問数の$z$乗に比例して選ぶ（$R=0.1$） | ELF OpenGo、1手1秒で、元のELF OpenGoに対して$z=2$が−153、$z=0$が−644、$z=-2$が−983 Elo | 人間の手との一致率は、囲碁で42.56%と、通常のMCTS（50.35%）より低い | [Wu ほか, AAAI 2019](https://ojs.aaai.org/index.php/AAAI/article/download/3917/3795)、[Chen ほか, ICLR 2025, arXiv:2502.17109](https://arxiv.org/abs/2502.17109) |
| 上限つきの誤り | MadChessは、最善から一定のcp以内の手を一様に選ぶ（600 Eloで100 cp、2000 Eloで18 cp）。さらに10.9%〜3.1%の確率で広い範囲から選び、相手の駒を取り返さない手や同じ2升の往復などは候補から除く | 対人の校正はない | 作者は、表示するEloがどの尺度に対応するかは分からず、対人の校正には数千局が要ると書いている | [MadChessの解説](https://www.madchess.net/the-madChess-uci_limitstrength-algorithm) |
| 乱数手の混入 | 確率$p$で合法手から一様に選ぶ | 1手100万ノードのStockfishに混ぜると、その実験に参加したエンジンの間だけで求めたEloで、$p=0$が2644、1/16が2020、1/4が1278、1/2が976、1が439であった | 唯一の受けも王の安全も区別しない。出典は冗談論文の体裁である | [Murphy, SIGBOVIK 2019](https://tom7.org/chess/weak.pdf) |
| 評価関数の劣化 | 評価項を外すか、弱い評価関数に替える | Stockfish 9前後の手作りの評価で、パスポーンの項を外すと−73.24 Elo、王の駒位置表を外すと−55.87 Eloであった | 駒割りだけにした本格エンジンの測定は見つからなかった。Komodoは、攻撃的や守備的といった指し方の型（personality）を選ぶとNNUEをやめ、強さがおよそSkill 1段階分下がる | [Stockfish Feature's Estimated Elo worth](https://github.com/official-stockfish/Stockfish/files/3828738/Stockfish.Feature.s.Estimated.Elo.worth.1.xlsx) |
| 探索内の確率的な見落とし | Glaurungの作者Romstadが、人間に見えにくい手ほど高い確率で、木の全体で枝刈りした | エンジン相手には10〜90%の得点に調整できたが、最低の設定でも人間相手に44局で33勝10敗1分、早指し（blitz）のレートは約2100であった | 人間に対する校正に失敗した。H.G. Mullerは、枝ごとに独立に刈ると、探索が刈られていない枝で同じ狙いを見つけると指摘した | [talkchess t=21264](https://talkchess.com/viewtopic.php?t=21264) |

## 人間らしい弱さを学習する手法

人間の手を予測するモデルは、深さを制限したエンジンより人間の手とよく一致するが、どれも大量の人間の棋譜を前提にしている。
Maiaの論文は、深さを制限したStockfishの人間の手との一致率が33〜41%にとどまり、深さを変えても、強いレーティング帯ほど一致率が上がるだけで特定の帯に似ていくわけではないと報告している（[McIlroy-Young ほか, KDD 2020, arXiv:2006.01855](https://arxiv.org/abs/2006.01855)）。
表のPUCTは、MCTSでどの子を訪れるかを決める式である。

| 手法 | 仕組み | 必要な人間の棋譜 | 効果の数値 | 弱点 | 出典 |
|---|---|---|---|---|---|
| Maia | レーティング帯ごとに、人間の次の手を教師あり学習する。探索はしない | 1帯あたり1,200万局 | 一致率50.8〜52.9% | 対象の帯より強く指し、毎回同じ手を指す | [arXiv:2006.01855](https://arxiv.org/abs/2006.01855)、[maia-chess `749204c` README](https://github.com/CSSLab/maia-chess/blob/749204cf5979ce7f8b0412e804a4ee7c83c49ff8/README.md) |
| Maia-2 | 全帯を1つのモデルで扱う | 1.69億局 | 平均の一致率53.25% | 探索を組み込んでいない | [arXiv:2409.20553](https://arxiv.org/abs/2409.20553) |
| Allie | 棋譜をトークン列として学習し、予測した人間の思考時間に比例する回数だけMCTSを行う | 9,100万局 | 対人7,483局で、相手との強さのずれは平均49 Elo | 終盤の大悪手が利用者から指摘された | [arXiv:2410.03893](https://arxiv.org/abs/2410.03893) |
| 強さ推定器つきMCTS | 局面と手の組から強さを推定し、PUCTの事前確率の項を置き換える | 囲碁で1段位あたり4.5万局、チェスで1帯あたり24万局 | 囲碁で一致率51.33% | 強さの調整は、AIどうしの対局でしか確かめていない | [arXiv:2502.17109](https://arxiv.org/abs/2502.17109) |
| KataGo Human SL | 段位と年代を条件にした人間の方策で手を選ぶ | 局数は公表されていない | 公表された測定値はない | 多く探索するとその段位より強くなり、弱い段位ではパスが早すぎることがある | [KataGo `v1.15.3` Analysis_Engine.md](https://github.com/lightvector/KataGo/blob/v1.15.3/docs/Analysis_Engine.md) |
| KomodoとRodentの指し方の型 | 探索の深さ、NPS、評価の重み、および評価値の揺らぎを組み合わせる | 不要 | KomodoのSkillは1段階あたり約125 Elo | 時間をかけて指す人間に対しては、表示するレーティングが実際より高くなるとKaufmanが述べている（二次資料） | [rodent-iv `e8d84c8` params.cpp](https://github.com/nescitus/rodent-iv/blob/e8d84c8c8c189a1cf4eb27c578fc573af3b916d2/sources/src/params.cpp#L459-L500) |

人間の誤りを評価値の差の関数で表すReganとHaworthのモデルは、パラメータが2個で、1帯あたり5,000〜25,000手番のデータで当てはめられる（Regan & Haworth, "Intrinsic Chess Ratings", AAAI 2011）。
ただし、対局用のエージェントとして使った記録はない。

## 接待と動的難易度調整

形勢を見て手を変える方式は、人間から見た自然さで評価されている。
仲道と伊藤の接待将棋は、評価値を最も0に近づける手を選ぶ方式で、オンライン対局サイトの81Dojoで運用して47件のアンケートを集めた（JSAI2014 1E5-OS-23b-5in）。
不自然な手として挙げられたのは、形を損ねる手、一手パス、駒損する手、詰みを逃す手、および無駄な連続王手であり、勝負を長引かせようとしているという指摘もあった。
IkedaとViennotの囲碁の方式は、勝率が上限を超えたときに、人間の手の自然さのモデルで選ばれやすい手の中から劣る手を選ぶ。
10人の評価で、不自然と判定された手は1局あたり平均1.9手で、自然さを考えない手加減の5.2手より少なかった（[Ikeda & Viennot, IEEE CIG 2013](http://hdl.handle.net/10119/11646)）。
この方式には、人間の棋譜で学習した手の自然さのモデルが要る。

動的難易度調整の文献は、調整に気づかれると体験が損なわれることと、勝率を揃えにくいことを報告している。
最後の1件を除き、対象は盤上ゲームではなくビデオゲームである。

| 文献 | 対象 | 内容 |
|---|---|---|
| [Hunicke & Chapman 2004](https://users.cs.northwestern.edu/~hunicke/pubs/Hamlet.pdf) | 一人称視点の射撃ゲーム | 交戦中の要素を直接変える調整は、プレイヤーの没入を損なう危険がある |
| [Andrade ほか, AIIDE 2006](https://ojs.aaai.org/index.php/AIIDE/article/download/18739/18516/22396) | 格闘ゲーム | 調整の要件の一つとして、手加減していると悟られないことを挙げる。被験者は4名である |
| [Spronck ほか, Machine Learning 63, 2006](https://spronck.net/pubs/DynamicScripting.pdf) | ロールプレイングゲーム | AIが互角に持ち込もうとすると自分の勝利の価値が下がると感じるプレイヤーがいるので、難易度の調整は切れるようにすべきだとする |
| [Demediuk ほか, IEEE CIG 2017](https://exertiongameslab.org/wp-content/uploads/2018/02/monte_carlo_cig2017.pdf) | 格闘ゲーム | 両者の体力の差を0に寄せるMCTSは、ボット相手の勝率が24〜40%で50%に届かなかった。5名の被験者は、最も非現実的な方式と述べた |
| [Wu ほか, AAAI 2019](https://ojs.aaai.org/index.php/AAAI/article/download/3917/3795) | 囲碁 | 対局の間に強さを調整すると勝率は43.4〜54.8%に揃ったが、対局中の調整では15〜73%で揃わなかった。調整の幅を減衰させないと、リード中に不自然に譲歩する |

盤上ゲームの動的難易度調整で、人間が手加減に気づいたかを多人数で測った結果は確かめられなかった。

## 駒落ちと持ち時間差

日本中将棋連盟は2003年8月31日に公認の手合を施行した（[連盟版・駒落ち手合いルール](https://www.chushogi-renmei.com/kouza/teai/teai.htm)）。
ハンデの小さい順に、平手、小駒落、横行落、竪行落、二枚王、獅子二、獅子二飛車落、獅子三、獅子三奔王落、獅子三奔龍落の10段階である。
小駒落は上手の金将、銀将、銅将、または猛豹のどれか1枚を落とし、二枚王は下手の酔象を太子に替え、獅子二は下手の麒麟を獅子に替える。
獅子三は、上手の麒麟と下手の鳳凰を入れ替えたうえで、下手の麒麟2枚を獅子に替える。
どの手合でも上手が先に指し、上手は手合ごとに決められた手数まで小駒を事前に動かせる。

ドイツ中将棋協会（GCSA）は、2008年5月時点の会員約10名のEloをもとに、Elo差と手合の対応表を公開している（[rating](https://www.chushogi.de/rating.htm)）。
この表では、Elo差161〜240が銅将1枚落ち、241〜320が横行落ち、321〜400が竪行落ち、481〜560が獅子二枚（Two Lions）に当たる。
連盟の段級位規定には、Eloとの換算はない。

持ち時間差は、チェスの人間対エンジンで試されている。
チェスのグランドマスター（GM）であるErenburgは、Komodoとの持ち時間を30対1にしても0.5対3.5で負けたが、GMのSmerdonはナイト落ち（持ち時間15分、1手ごとの加算10秒）のKomodoに5対1で勝った（[chess.comのアーカイブ](https://www.chess.com/article/view/man-versus-machine-historical-archive)、[Smerdonの対局の記事](https://www.chess.com/news/view/smerdon-beats-komodo-5-1-with-knight-odds)）。

## minaseに当てはめるときの判定

以下の判定は、前節までの事実とminaseの現状から導いた【推論】である。
判定の観点は、レベルの順に強くなること、校正のしやすさ、人間から見た指し手の自然さ、端末の速さに左右されないこと、実装の置き場所、および中将棋に特有の事情である。
ネイティブの対局ハーネスは、ブラウザではなくOS上で直接動くminaseのUSIエンジンを対局させる。

| 手法 | 判定 | 理由 |
|---|---|---|
| 深さの固定 | 当てはまる | 端末によらず同じ手を指し、minaseはすでに`go depth`を受け付ける。ただし深い段階では、局面によって同じ深さの仕事量が約8.7倍違う |
| ノード数の固定 | 当てはまる | 端末によらず同じ手を指し、深さより細かく刻める。予算が小さすぎて深さ1が終わらないと、minaseは合法手列の先頭の手を指す |
| 時間の固定 | レベルの作り方としては当てはまらない | 端末の速さで強さが変わり、対局ハーネスで再現できない |
| Stockfishの式の移植 | 式は当てはまらない | 悪手の大きさに上限がなく、レベルとEloの対応もチェスエンジンどうしの対局で校正した値なので流用できない。MultiPVの完了結果から選ぶ構造は、minaseが読み筋を探索の終了時にUSIの層へ渡しているので流用できる |
| 上限つきの根の確率選択 | 当てはまる | 探索の終了時に1回選ぶだけで済み、Aperyに同じ形の先例がある。ただし評価値の差の上限で除けるのは、その浅い探索が見積もれた損だけであり、読みの外で生じる損は防げない |
| 乱数手の混入 | 当てはまらない | 王駒や獅子のただ捨てを防げない。AIが1局に150〜200手を指すなら、$p=1\%$でも1回以上混ざる局が約78〜87%になる【計算】。中将棋の1局は両者で300〜400手とされる（[佐々木, GPW2015](https://ipsj.ixsq.nii.ac.jp/records/145794)） |
| 評価値のノイズ、探索内の見落とし | 当てはまらない | 探索の内側に手を入れる必要があり、探索済みの局面の結果を再利用する置換表との整合も崩れうる。設定とレベルの強さの順序は保証されず、見落としの方式は人間に対する校正に失敗した先例がある |
| PST＋FMへの切り替え | レベルの作り方としては当てはまらない | PST＋FMはブラウザ用のセッション専用で、ネイティブの対局ハーネスでは同じ設定を測れない。旧版の自己対局の差が、人間との対局ではほとんど現れなかった |
| 人間の手の学習 | 当てはまらない | 確認できた中将棋の棋譜は、Maiaが1帯あたりに使った量より3桁少なく、強さ推定器つきMCTSが囲碁の1段位あたりに使った4.5万局にも届かない |
| 対局中の調整、接待 | 当てはまらない | 決まったレベルとして測れず、不自然な手を指すと評価されている |
| 駒落ち | 当てはまる | 指し手に細工が要らず、連盟の公認手合がある。ただし現在の対局ハーネスは駒落ちの開始局面を扱えず、平手の自己対局で学習したNNUEが駒落ちの局面を正しく評価できるかは分からない |

## 確かめられなかった事項

次の事項は、調査の時点で確かめられなかった。

- lichess、lishogi、およびpychess-variantsの各レベルを人間のレーティングに校正した値と、lichessの序盤の定跡を本番で何手目まで使うか。
- Stockfishのfishtestの個別の試験ページと、`a08b8d4`の対局のハッシュ、開始局面集、およびスレッド数。
- Fairy-Stockfishの負のレベルのEloの校正と、`UCI_Elo`の変換式の負の側の根拠。
- ぴよ将棋、将棋ウォーズ、きのあ将棋、ChuDo、SDIN中将棋、NailiangのChu shogi、Ai Ai、およびZillions of Gamesの弱いレベルの内部の作り方。
- やねうら王の`SkillLevel`が削除された版。
- Beal & Smith 1994、Hunicke 2005、Sephtonほか2015、Liuほか2020、および仲道・伊藤2016の本文。
- αβ探索での根のソフトマックスの温度とEloの対応、駒割りだけの評価にした本格エンジンのElo、およびノード数の倍率とEloの対応。
- Middle Shogi Manual、『中将棋全集』、『中象戯補録集』、および『中将棊絹篩』の原本。
- HaChuの人間に対する棋力と、lishogiの中将棋の総対局数。
- minase 3.2.0の、深さ1や1万ノードでの人間に対する強さ。旧版の対人成績は、時間制御の混在した119局の値である。
- 現在のwasmアプリの、1手1秒の対局での到達深さとノード数の分布、および遅い端末でのNPS。
