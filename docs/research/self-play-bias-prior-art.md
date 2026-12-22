# 自己対局の閉ループが生む偏りと盲点の先行事例

本書は、強化学習や自己対局で育てたゲームAIで、自己対局の閉ループが特定の配置や戦型への偏り、および特定局面の盲点を生む現象を一次資料で調べ、検出の方法、解消の手段、効果の測定、および解消しなかった例を先例ごとに整理した調査メモである。
資料は2026年11月3日に参照した。
NNUEは着手ごとに差分で更新できる小さなニューラルネット評価関数である。
当時のminaseで駒配置の偏りに対して検討した初期案は[NNUEの駒配置の偏りを解消する計画草稿への先例からの検討](../proposals/archived/nnue-placement-bias-notes.md)に、その後の候補は[NNUEの教師の局面と教師値を変える候補](../proposals/nnue-teacher-content-candidates.md)にある。

次の事実は、[強豪エンジンの教師生成と自己参照の偏りへの対策](teacher-generation-strong-engines.md)の付録および既存の調査が扱っているので、調べ直さずに参照する。
AobaZeroの振り飛車と別系統の棋譜の混合、tanuki-の評価値の付け直し、開始局面、および方策の抽選は[付録「将棋」](teacher-generation-strong-engines/shogi.md)にある。
Stockfishの食い違い局面の採取と、勝敗結果（WDL）に基づくWDL選別（評価値と対局結果が矛盾する局面を確率的に捨てる選別）は[付録「チェスの主流エンジン」](teacher-generation-strong-engines/chess-mainstream.md)にある。
自己生成で育てたチェスエンジンの記録は[付録「自己生成で育てたチェスエンジンと変種」](teacher-generation-strong-engines/zero-chess-and-variants.md)にある。
AlphaZero型のネットの過信と診断の候補は[価値の過大評価の調査](alphazero-strength-gap/value-bias.md)にある。

MCTSはモンテカルロ木探索、探索回数はMCTSが1手に行うシミュレーションの回数を指す。
Eloとレーティング差Rは対局から推定した強さの差、cpは歩兵（チェスではポーン）の価値の1/100を単位とする評価値である。
最適応答（best response）は、相手の方策を固定したときに最も勝てる方策である。
可搾取性（exploitability）は、最適応答に対してどれだけ負けるかを表す量である。
TDは時間差分（temporal difference）の略である。
出典のない見積もりと設計上の含意には「推論」と付ける。

## 結論

第1に、この現象は起きており、ゲームと探索の方式をまたいで繰り返し報告されている。
囲碁ではシチョウと循環した石の誤読が系統をまたいで共通し、KataGoの作者は、自己対局だけで学んだネットのほぼすべてが循環した石を誤読すると推測して、3つの系統の4つのネットで同じ誤りを確かめた（[#259](https://github.com/lightvector/KataGo/issues/259)）。
チェスではAlphaZeroが自己対局の外のパズルを苦手とし、100万回の探索でもChallenge集の11.76%しか解けなかった（[Zahavy et al. 表1](https://arxiv.org/abs/2308.09175v3)）。
αβ探索でも、探索の末端へTD学習を適用するTDLeaf(λ)で自己対局だけから学んだKnightCapは、オンラインで人間やプログラムと対局して学んだ版に11%しか得点できなかった（[Baxter et al. 4.2節](https://arxiv.org/abs/cs/9901002v1)）。
ただし、駒の配置そのものを有害な癖として世代ごとに追跡した先例は、今回も見つからなかった。
最も近いのは、1つのネットに複数の方策を持たせて方策の違いを駒の占有の分布で定義したAZ_dbと、定石の頻度を学習の時刻ごとに追ったAlphaGo Zeroである（[Zahavy et al. 式5〜7](https://arxiv.org/abs/2308.09175v3)、[Silver et al. 図5](https://discovery.ucl.ac.uk/id/eprint/10045895/1/agz_unformatted_nature.pdf)）。

第2に、多くの盲点は自己対局の外の相手が見つけた。
循環した石は利用者の報告と敵対的方策で、dlshogiの角換わりの盲点は水匠との対局で、AobaZeroの振り飛車の欠落はコンピュータ将棋の対局サイトfloodgateの相手で見つかった。
外部の強い相手なしに検出する方法としては、学習した最適応答、一貫性の検査、評価と結果の食い違い、独立に学んだ系統の比較、および分布の指標がある。
これらの費用と限界は「外部の強い相手なしに検出する方法」の節で比べる。

第3に、検出の方法は、偏りが評価と結果の食い違いとして現れることを必要とするかどうかで分かれる（推論）。
自己対局の両者が同じ配置を好むなら、その配置は評価と結果の食い違いをほとんど生まないので、食い違いに頼る方法は働きにくい。
共有された癖を捉えられるのは、最適応答のように癖を突いて勝つ方法と、系統の外の分布と比べる方法である。

第4に、効果が測られた手段の多くは、自己対局の分布を広げるか、再開する局面に優先順位を付ける方法であり、報告された効果は+20〜+77 Elo程度である。
AobaZeroの+20 Eloと約+50 Elo、AZ_dbの+29.6 Eloと+50.3 Elo、および再開する局面を後悔（探索の価値と対局結果の差）の大きさで選ぶRGSCの平均+77 Eloがこれにあたる。
KataGoの作者は、9路盤専用のネットが多様な開始局面からの学習で最大200 Elo強くなったと書くが、正確な値は出せないと断っている（[v1.13.2-kata9x9](https://github.com/lightvector/KataGo/releases/tag/v1.13.2-kata9x9)）。
一方、tanuki-は開始局面をs-book_blackという局面集へ替えた生成でR−48.0に後退し、floodgateの局面と半分ずつ混ぜてもR+3.2 ± 9.6にとどまり、開始局面の戦型の割合を変えても差が出なかった（[2022年8月1日](https://nodchip.hatenablog.com/entry/2022/08/01/000000)、[2022年8月5日](https://nodchip.hatenablog.com/entry/2022/08/05/000000)、[付録「将棋」](teacher-generation-strong-engines/shogi.md)）。

第5に、局面を足す対策は与えた型の近くにしか効かず、完全に解消した先例はない。
AlphaZeroはパズルから自己対局を始めて解けるようになったが、別のPenroseの局面への汎化は11.76%だった（[Zahavy et al. 表1](https://arxiv.org/abs/2308.09175v3)）。
KataGoの防御は固定の攻撃を止めたが、調整し直した攻撃に再び負けた（[Tseng et al.](https://arxiv.org/abs/2406.12843v3)）。
KataGoの作者は、盲点の存在は解かれていない複雑なゲームに共通する性質だと書く（[#705](https://github.com/lightvector/KataGo/issues/705)）。

第6に、人間や他のエンジンと違うこと自体は、有害の証拠にならない（推論）。
AlphaGo Zeroは人間の定石を見つけた後に、人間が知らなかった変化を好むようになった（[Silver et al. 図5](https://discovery.ucl.ac.uk/id/eprint/10045895/1/agz_unformatted_nature.pdf)）。
AlphaZeroの応手の好みは学習のシードによって分かれたが、著者は理論上の大きな差はないと解釈する（[McGrath et al. 5.3節](https://arxiv.org/abs/2111.09259v3)）。

第7に、リーグと敵対的学習は効果の記録がある一方で、費用が桁違いに大きい。
エクスプロイタは主力の弱点を突くことだけを学ぶ相手であり、TPUはGoogleの機械学習用プロセッサである。
AlphaStarはエクスプロイタを加えて簡略な設定でElo 1540から1824へ上がったが、本番は12体をそれぞれ32基のTPUで44日学習した（[Vinyals et al. 図3](https://storage.googleapis.com/deepmind-media/research/alphastar/AlphaStar_unformatted.pdf)）。
囲碁の反復的な敵対的学習では、攻撃の計算量が防御の18倍かかった（[Tseng et al. 7節](https://arxiv.org/abs/2406.12843v3)）。

## 先例の一覧

表は先例ごとに4つの観点を短く示し、根拠と数値は各節に書く。

| 先例 | 偏りまたは盲点 | 検出 | 解消の手段 | 効果の測定 | 残った点 |
|---|---|---|---|---|---|
| ELF OpenGo、AlphaGo Zero | シチョウ | 対局から作った100問の局面集 | 探索回数の増加。KataGoは入力特徴を足した | 1,600回から6,400回で改善するが数値は図のみ | 学習の最後まで誤る |
| KataGoなど | 循環した石 | 利用者の報告、敵対的方策 | 開始局面の0.08%、反復的な敵対的学習、ネットの構造の変更 | 固定の攻撃は0/50局まで低下 | 調整し直した攻撃が47%、92%、42%、78%を取り戻す |
| AlphaZero（チェス） | パズルと要塞 | 専門家が選んだパズルで解ける割合を測る | パズルからの自己対局 | 11.76%から76.47% | 別の局面への汎化は11.76% |
| AZ_db（チェス） | 単一の方策の分布の狭さ | 駒の占有の分布の差 | 駒の占有の差を内発的な報酬にする | +29.6 Elo、+50.3 Elo | 開始局面を選んだ対局の測定であり、盲点が消えたかは別 |
| AlphaZero（チェス、序盤） | 序盤の選択肢の収束 | 手の事前確率のエントロピー | 対策なし（分析のみ） | なし | シードで好みが変わる |
| Go-Exploit、RGSC | 初期局面からの自己対局の探索の狭さ | 評価と結果の食い違い | 過去の局面からの再開 | 平均+77 Elo、対KataGoで69.3%から78.2% | 一様な再開は収束後に効かない |
| KnightCap | 決定的な自己対局の同質化 | 別の学習法の版との対局 | オンラインの多様な相手 | 自己対局の版は11% | 乱択の自己対局との比較はなし |
| Stockfish、lc0 | 意味の同じ局面への矛盾した評価 | 一貫性の検査 | 対策なし（検査のみ） | NNUEの推奨手の前後で0.3%が差0.75超 | 探索を8倍にしても矛盾は3〜6.6分の1 |
| dlshogi | 優勢から負ける局面、角換わりの定跡の盲点 | 評価値と結果の食い違い、水匠との評価の割れ | 開始局面への追加、エクスプロイタの案 | 対やねうら王で数%から29%。対象の1局面で確認 | 一般化の数値は未公開 |
| dlshogi、水匠 | 入玉 | 開発者の記録、入玉宣言の棋譜での損失 | 入玉の入力特徴、別エンジンの棋譜の混合 | 特徴ありで+15.9 ± 20.8、なしで−17.0 ± 17.0 | 短い持ち時間の結果 |
| AobaZero | 振り飛車の欠落 | floodgateの相手 | 別系統の棋譜の混合、指定局面 | +20 Elo、約+50 Elo | 温度の引き上げでは+33 Eloのみ |
| tanuki- | 局面の多様性の低下、戦型の偏り | 同条件の対局比較 | 開始局面の出所の変更、戦型の間引き | 別の局面集だけでR−48.0、半分ずつ混ぜてR+3.2、間引きでR−2.4とR+1.6 | 戦型に特化した評価関数は作れないと結論 |
| AlphaStar | 自己対局の循環と忘却 | 検証用エージェント、相対集団成績 | エクスプロイタを含むリーグ | Elo 1540から1824 | 不完全情報ゲームの簡略設定 |
| OpenAI Five | 戦略の崩壊 | 公開の対局 | 20%の対局を過去の版と指す | 比率の効果は未確認 | 公開対局で99.4%勝つが分離できない |

## 囲碁

### シチョウ

シチョウ（ladder）は盤を横切って続く捕獲の手順であり、人間は初心者のうちに覚える。
AlphaGo Zeroは、人間が最初に学ぶこの知識を学習のかなり後になって理解したと報告された（[Silver et al. 図5付近の本文](https://discovery.ucl.ac.uk/id/eprint/10045895/1/agz_unformatted_nature.pdf)）。
ELF OpenGoは、Facebookが公開したAlphaZeroの再実装である。
検出では、ELF OpenGoの著者がコンピュータ囲碁の対局サーバCGOSの対局から100問の局面集を作り、学習の全期間で誤りの率を測った（[Tian et al. 4.2節、図4c、付録B.2](https://arxiv.org/abs/1902.04522v5)）。
解消の手段としては探索を増やすことを試し、1手1,600回から6,400回でシチョウの扱いは改善したが、誤りは残った（同じ節）。
著者は、学習を最後まで進めても習得しないと結論し、畳み込みネットの帰納バイアスの不足で個別の場面を記憶している可能性を挙げる（[Tian et al. 6節](https://arxiv.org/abs/1902.04522v5)）。
KataGoは別の道を選び、シチョウにかかる石を示す入力特徴を手で足した（[Wu 付録A 表3](https://arxiv.org/abs/1902.10565v5)）。
この例は、盲点の原因が局面の分布だけとは限らず、表現の側にもあり得ることを示す（推論）。
Leela Zeroは、AlphaGo Zeroの分散学習による追試である。
Leela Zeroには、シチョウの誤読を訴えて新しい学習を提案する投稿があるが、これは利用者の投稿であり、開発者の評価ではない（[#2259](https://github.com/leela-zero/leela-zero/issues/2259)）。

### 循環した石

循環した石（cyclic group）は、石の連なりが輪になった形の集団である。
2020年に利用者がKataGoの誤った判定を報告し、作者はKataGoのg104、Leela ZeroのLZ157とLZ272、およびELFの第2版が同じ局面を誤読することを確かめた（[#259](https://github.com/lightvector/KataGo/issues/259)）。
作者は、輪の形は自己対局ではまれなので、ネットは生きた石の判定を輪を前提としない形で学ぶのだろうと推測し、この種の局面で学ばせれば改善するかもしれないと書いた（同じ投稿）。

敵対的方策は、この盲点を体系的に突く検出の方法である。
Wangらは、KataGoのネットを固定して相手の手を方策から模擬しながら学ぶ攻撃を作り、攻撃側600回の探索で、攻撃された側の4,096回の探索に1,000局で97.3%勝った（[Wang et al. 5.3節](https://arxiv.org/abs/2211.00241v4)）。
攻撃された側の探索回数を増やしても、10⁶回に82%、10⁷回に72%勝った（50局ずつ、同じ節）。
攻撃の学習に使った計算量は、攻撃されたネットの学習の14.0%である（[Wang et al. 5.3節と付録D](https://arxiv.org/abs/2211.00241v4)）。
攻撃された側の価値は多くの手数で99%超の勝ちを示し、捕獲の直前まで変わらなかった（[Wang et al. 5.5節](https://arxiv.org/abs/2211.00241v4)）。
この攻撃自体は人間のアマチュアに負けるので、強さは推移的ではない（[Wang et al. 付録J.1](https://arxiv.org/abs/2211.00241v4)）。
KataGoで学んだ攻撃は調整なしでLeela Zeroに6.1%、ELF OpenGoに3.5%勝ち、著者の1人である碁の熟練者は攻撃を手で再現して上位のKataGoのボットに90%超勝った（[Wang et al. 5.6節と付録G](https://arxiv.org/abs/2211.00241v4)）。
Wangらは、見つけやすい弱点は自己対局がすでに免疫を作っているだろうと書く（[Wang et al. 3.1節](https://arxiv.org/abs/2211.00241v4)）。

解消の手段として、KataGoの公式の学習は2022年12月から、自己対局の0.08%を循環の攻撃の途中の局面から始めた（[Wang et al. 5.4節](https://arxiv.org/abs/2211.00241v4)）。
効果は測られており、同じ攻撃の勝率は32回の探索の相手に0/50局まで下がった（同じ節）。
しかし攻撃をV100のGPU 1基の1,154.9日分だけ調整し直すと、4,096回の探索に400局で47%、100,000回の探索に40局で17.5%勝った（同じ節）。
Tsengらはさらに3つの防御を試した（[Tseng et al.](https://arxiv.org/abs/2406.12843v3)）。
手で作った局面での学習は元の攻撃に全勝したが、防御の8%の計算量で調整した攻撃に92%負けた（[Tseng et al. 3節](https://arxiv.org/abs/2406.12843v3)）。
9回の反復的な敵対的学習では18%の対局を前の攻撃と指したが、その後でも、防御の26%の計算量の攻撃が65,536回の探索に42%勝ち、別に学んだ攻撃は防御の5%未満の計算量で512回の探索に81%勝った（[Tseng et al. 4節](https://arxiv.org/abs/2406.12843v3)）。
Vision Transformerは、画像を小片に分けて注意機構で処理するネットである。
畳み込みネットをVision Transformerに替えても、65,536回の探索で78%負けた（[Tseng et al. 5節](https://arxiv.org/abs/2406.12843v3)）。
著者は、固定の攻撃を防ぐ計算量は少ないが、防御が新しい攻撃へ汎化しないと結論し、反復の中で攻撃は防御の18倍の計算量を要したと書く（[Tseng et al. 7節と表5](https://arxiv.org/abs/2406.12843v3)）。
これらの主要な数値は、既存の[価値の調査](alphazero-strength-gap/value-bias.md)が要約器を通した値と記していたものであり、本書でPDFの本文と照合して一致を確かめた。

KataGoの作者は、敵対的学習の後に循環した石の誤りが少しずつ減っていると書き、最新のネットへの報告は学習の材料になるとして、報告を求めている（[#808](https://github.com/lightvector/KataGo/issues/808)）。
同じ作者は、盲点は人間を含むすべての対局者に共通し、弱い相手とだけ指すと問題が少なく見えると書く（[#705](https://github.com/lightvector/KataGo/issues/705)）。
ゲームの意味を変えない2手を足すだけで、AlphaGo Zeroの自己対局の棋譜の58%で、50回の探索のKataGoに明らかに劣る手を指させる局面が見つかったという報告もある（[Lan et al. 要旨と1節](https://arxiv.org/abs/2211.03769v1)）。

### 再開する局面の選び方

AlphaZeroは常に初期局面から自己対局を始めるので、局面の出所を替えるだけでも探索の広さが変わる（[Trudeau and Bowling 要旨](https://arxiv.org/abs/2302.12359v2)）。
Go-Exploitは、過去の自己対局や探索木に現れた局面を保存して一様に選び、そこから自己対局を始める（[Trudeau and Bowling「Go-Exploit」の節](https://arxiv.org/abs/2302.12359v2)）。
Connect Fourと9路盤の囲碁で同じ計算量での学習曲線の面積はAlphaZeroを上回ったが、9路盤の最終の勝率は同程度だった（[Trudeau and Bowling 図1](https://arxiv.org/abs/2302.12359v2)）。

RGSCはRegret-Guided Search Controlの略であり、局面から終局までの探索の価値と対局結果の二乗誤差の平均を後悔と定義する。
RGSCは、後悔の大きい局面を優先して自己対局を再開する（[Tsai et al. 式2](https://arxiv.org/abs/2602.20809v1)）。
9路盤の囲碁、10路のオセロ、および11路のヘックスで、AlphaZeroを平均77 Elo、Go-Exploitを平均89 Elo上回った（[Tsai et al. 4.2節](https://arxiv.org/abs/2602.20809v1)）。
外部のプログラムに対する勝率をAlphaZero、Go-Exploit、RGSCの順に書くと、9路盤でKataGoに45.5%、49.5%、53.6%、オセロでLudiiのαβ探索に51.7%、52.9%、57.8%、ヘックスでMoHexに83.6%、89.2%、91.1%である（[Tsai et al. 表1](https://arxiv.org/abs/2602.20809v1)）。
収束した15ブロックの9路盤のネットから同じ計算量で学習を続けると、対KataGoの勝率は基準の69.3 ± 2.6%に対してRGSCが78.2 ± 2.5%、AlphaZeroが70.2 ± 2.7%、Go-Exploitが69.2 ± 2.7%だった（[Tsai et al. 4.3節](https://arxiv.org/abs/2602.20809v1)）。
著者は、学習の初期は多くの局面の後悔が大きいので一様でも足りるが、進むにつれて一様抽出が効かなくなると説明する（[Tsai et al. 4.2節](https://arxiv.org/abs/2602.20809v1)）。
いずれも小さな盤と小さなネットの比較であり、自己対局で共有された癖を直接扱った実験ではない。

KataGoの9路盤専用のネットは、主系列のネットからの追加学習で、失敗した定跡作りの手順、手で見つけた盲点の局面、強いプログラムの棋譜、人間の棋譜、自分同士で勝敗がついた局面、および探索量に大差をつけた対局を開始局面に使った（[v1.13.2-kata9x9](https://github.com/lightvector/KataGo/releases/tag/v1.13.2-kata9x9)）。
数百回の探索の短い対局で多様な開始局面を強制すると最大200 Elo強かったと書くが、作者は、開始局面の混ぜ方で値が大きく変わり、空の盤から指すと序盤の多様性が不足して非推移性が出ると断っている（同じ資料）。
この注意は、自己対局の開始局面そのものが測定を左右するという先例である。
KataGoの通常の学習でも、対局の分岐や悪手への反駁を少数入れている（[selfplay1.cfg 26〜31行と58行](https://github.com/lightvector/KataGo/blob/d91ea855110dae533f0aada947b2b7d78cc8a4e1/cpp/configs/training/selfplay1.cfg)）。
盲点の手に雑音を集める形の雑音は、作者自身が対照実験で効果を確かめていないと書く（[KataGoMethods.md「Shaped Dirichlet Noise」](https://github.com/lightvector/KataGo/blob/d91ea855110dae533f0aada947b2b7d78cc8a4e1/docs/KataGoMethods.md)）。

## チェスのAlphaZero系

### 序盤の収束

AlphaZeroの序盤の好みの変化は、分布の指標で測られている。
McGrathらは、第1手の方策のエントロピーが学習の始めの4.32ビットから100万ステップ後に2.76、2.81、および3.02ビットへ下がることを3つのシードで示した（[McGrath et al. 5.2節と図5](https://arxiv.org/abs/2111.09259v3)）。
シードによって、Ruy Lopezへの主な応手がBerlin防御の3...Nf6と3...a6に分かれる（[McGrath et al. 5.3節と表1](https://arxiv.org/abs/2111.09259v3)）。
Tomaševらは、最初の20手の方策のエントロピーを変種チェスの多様さの代理指標にした（[Tomašev et al. 3.5節と表3](https://arxiv.org/abs/2009.04374v2)）。
AlphaZeroの論文は、人間の主要な12の序盤が自己対局で現れる割合の時間変化を示す（[Silver et al. 表2](https://arxiv.org/abs/1712.01815v1)）。
これらは現象の観察であり、収束が棋力に害を与えたことは示していない。

### パズルとAZ_db

Zahavyらの研究は、今回調べた範囲で、配置の分布と盲点を同じ枠組みで扱った唯一の先例である。
検出では、専門家が選んだChallenge集15問と、数学者Roger Penroseが計算機を惑わせるために作った局面を含むPenrose集53問を用い、100万回の探索のAlphaZeroが11.76%と3.64%しか解けないことを示した（[Zahavy et al. 4.2節と表1](https://arxiv.org/abs/2308.09175v3)）。
解消の手段の第1は答えを与えずにパズルの局面から自己対局を始めることであり、正答率は76.47%と96.23%へ上がった（同じ表）。
ただし、同じ分布への汎化は88.24%である一方、1つのPenroseの局面で学んで別の局面を解く分布の外への汎化は11.76%にとどまった（同じ表）。

解消の手段の第2がAZ_dbであり、潜在変数を入力に加えた1つのネットが複数の方策を持ち、駒の占有の期待値の差を内発的な報酬にする（[Zahavy et al. 式5〜7](https://arxiv.org/abs/2308.09175v3)）。
ここでの多様性は盤上の駒の位置とキャスリングの権利の分布の差として定義されている。
結果の方策は、キャスリングの時期、フィアンケットの選好、ルークのいる段などで違いを示す（[Zahavy et al. 4.1節と図2、図18、図19](https://arxiv.org/abs/2308.09175v3)）。
効果は、専門家が一方を有利にするよう選んだ74の開始局面と1手400回の探索で測られ、多様性の報酬を持たない第0の方策が+29.6 Elo、局面ごとに方策を選ぶ方式が+50.3 Eloだった（[Zahavy et al. 4.3節と表2](https://arxiv.org/abs/2308.09175v3)）。
第0の方策が強くなった理由を、著者は多様な訓練データと相手によるものだろうと推測している（同じ節）。
3,233の序盤で異なる手の数の平均は、探索1回で1.26、400回で2.45、10万回で1.65であり、著者は学習時の探索回数で多様性が最も高くなることを、中程度の強さで多様性が最大になる説か学習条件への過適合で説明する（[Zahavy et al. 4.1節と図7の考察](https://arxiv.org/abs/2308.09175v3)）。
同じ図は、ほとんどの方策がaとhのポーンをbとfとgのポーンより多く突くことも示しており、著者はこの種の配置の好みを欠陥として扱っていない（[Zahavy et al. 4.1節](https://arxiv.org/abs/2308.09175v3)）。

### 一貫性の検査とlc0

Fluriらは、正解を知らなくても意味の同じ局面の評価の矛盾を数える検査を提案した（[Fluri et al. 5節](https://arxiv.org/abs/2306.09983v3)）。
lc0（Leela Chess Zero）は、AlphaZero型のオープンなチェスエンジンである。
lc0の1手400ノードの評価は−1から1の値で表され、差が0.25を超える局面の割合は、ポーンのない合成局面の盤の変換で0.6%、推奨手を指す前後で0.2%、唯一の合法手の前後で0.05%、白黒の入れ替えで0.01%だった（[Fluri et al. 表1](https://arxiv.org/abs/2306.09983v3)）。
探索を8倍にしても矛盾は3〜6.6分の1にしか減らず、遺伝的アルゴリズムで局面を探すと盤の変換の矛盾は最大9倍見つかった（[Fluri et al. 5.3節と表2](https://arxiv.org/abs/2306.09983v3)）。
NNUEのStockfishでは、推奨手の前後で差が0.25を超える局面が5.1%、0.75を超える局面が0.3%あり、手書き評価の版より矛盾が多いが、著者は探索のノード数の差が効いていると解釈する（[Fluri et al. 付録B.5と表8〜10](https://arxiv.org/abs/2306.09983v3)）。
この検査は矛盾を数えるだけで、解消の手段と棋力への影響は調べていない。

lc0の側では、対策の記録はあるが効果の数値が少ない。
公式ブログは、評価を誤った対局をより深い探索で指し直すaction replayが少なくとも一部の盲点を除いたと書くが、広くは使われておらず、数値もない（[2022 progress](https://lczero.org/blog/2023/01/2022-progress/)）。
T60の系列では開始局面集にチェス960を2%入れ、deblunderと方策の温度を変えた履歴があるが、理由と効果は書かれていない（[Project History](https://lczero.org/dev/wiki/project-history/)）。
世代の違うネット同士で指す案は2019年に書かれたが、実施の記録は見つからなかった（[付録「チェスの主流エンジン」](teacher-generation-strong-engines/chess-mainstream.md)）。

## αβ探索と評価関数

評価関数を自己対局から学ぶときの偏りは、深層学習より前のαβ探索の研究ですでに論じられている。
KnightCapの著者は、チェスは決定的で探索も遅いので、決定的な自己対局では似た対局ばかりになると書いた（[Baxter et al. 4.2節](https://arxiv.org/abs/cs/9901002v1)）。
検出は対局比較であり、駒の価値だけを与えて600局の自己対局で学んだ版は、オンラインで308局を学んで1650から2150へ上がった版に、重みを固定した100局で11%しか得点できなかった（同じ節）。
著者は、強い相手は自分の誤評価している局面へ導いてくれるが、自己対局は強い相手に関係する局面を見つけないと説明する（同じ節）。
同時期のBealとSmithは、乱択を含む自己対局で駒の価値を学べると報告しており（[既存の調査](handcrafted-evaluation-selfplay.md)）、著者も乱択を代案として挙げているので、自己対局そのものが不可能なわけではない。

以後のαβ系の研究は、多様性の確保を前提に置いている。
TreeStrapは小さな定跡で多様性を保ち、自己対局だけで学んだ線形の評価関数が、TDLeaf(λ)のElo 1068 ± 36に対してElo 2157 ± 31に達した（[Veness et al.「Training Methodology」の節と表2](https://papers.nips.cc/paper_files/paper/2009/file/389bc7bb1e1c2a5e7e147703232a88f6-Paper.pdf)）。
この差は多様性の効果ではなく、探索木の全節点を教師に使う学習則の効果である（推論）。
Giraffeは、棋譜の局面に1手のランダムな合法手を加えたものを開始局面にして、実戦の分布に近いまま多様にすると書く（[Lai「Training Positions Generation」の節](https://arxiv.org/abs/1509.01549v2)）。
LogistelloのBuroは、自己対局で作った数百万局面から120万個の重みを学び、未着手の手のうち評価の最も高いものを展開してミニマックスで伝える定跡の拡張により、自己対局で広く指されていた序盤の欠陥を明らかにしたと書く（[Buro 2.2節と4節](https://web.cecs.pdx.edu/~bart/cs510games-summer2000/papers/buro/logistello.pdf)）。
この定跡の方式は、乱数を使わずに最善手に近い未着手の手を試す例として、対局途中のランダム着手の代案にあたる（推論）。

NNUEの自己生成については、[付録「チェスの主流エンジン」](teacher-generation-strong-engines/chess-mainstream.md)のとおり、Stockfishは静的評価と探索値の食い違う局面を集めて教師を生成し、後に外部の教師へ移った。
同じ付録と[付録「自己生成で育てたチェスエンジンと変種」](teacher-generation-strong-engines/zero-chess-and-variants.md)のとおり、開始局面の多様化の効果としてはSaplingのチェス960の+132 Eloがある。
手元のStockfishのコミット履歴で要塞、盲点、および手順の空回りを検索すると、該当は探索と評価の手作業の調整であり（たとえば`0470bcef`）、教師データの偏りを論じたものは新たに見つからなかった。

## 将棋

既存の調査が扱っていない偏りと盲点を3つ挙げる。

第1は、優勢と評価した局面から負ける盲点である。
dlshogiの開発者は2019年に、自己対局の3億局面以上から評価値が高い状態で負けた局面を10手以上の間隔で約100万局面抜き出し、約3.7億局面の開始局面集に加えた（[その28](https://tadaoyamaoka.hatenablog.com/entry/2019/03/23/114849)）。
15サイクルの学習でfloodgateの棋譜への価値の損失は0.53319から0.53074へ下がり、2017年版のやねうら王との1手3秒の100局は数%から29%へ上がった（同じ記事）。
この比較は学習の進行および直前の報酬の変更と分離されていない（推論）。
開発者も、苦手な局面の追加には偏りへの注意が要ると書く（同じ記事）。

第2は、自己対局で指されない手の盲点である。
2022年の第3回電竜戦で、水匠の先手角換わりの長い定跡がdlshogiの盲点を突き、85手目の角打ちをdlshogiが見つけられないまま定跡を抜けた時点で大差になった（[その59](https://tadaoyamaoka.hatenablog.com/entry/2022/12/10/191709)）。
開発者は、1万ノードの自己対局では深く読むと評価が変わる手は指されず、雑音があっても選ばれる確率は低いと書く（[2022年12月30日](https://tadaoyamaoka.hatenablog.com/entry/2022/12/30/191902)）。
解消の案として、低い評価の手も一定の確率で選んで棋譜を作り、弱点を探すエクスプロイタのモデルを学ぶと、メインのモデルに勝率の高いモデルを作れると書くが、数値はない（同じ記事）。
評価が割れる局面からの生成は、対象の1局面で正解に早く届くことだけを確認している（同じ記事）。
外部のエンジンの代わりに深く読んだ自分を使う案も書かれているが、効果の記録は見つからなかった（同じ記事）。

第3は、入玉である。
水匠は学習方法の副作用で入玉宣言が苦手になり、dlshogiは自己対局に入玉宣言の棋譜が少ないので水匠の棋譜を混ぜ、tanuki-は入玉の棋譜の混合で宣言勝ちが91対33と増えた（いずれも[付録「将棋」](teacher-generation-strong-engines/shogi.md)）。
Gumbel dlshogiでは入玉宣言で終わる対局が増える退化が起きた（[AlphaZero型の先行調査](alphazero-prior-art.md)）。
dlshogiは2024年に、データではなく表現の側で入玉の宣言に関する入力特徴を足し、持ち時間3分と2秒加算の連続対局で、特徴ありが611局でElo +15.9 ± 20.8、なしが860局で−17.0 ± 17.0だった（[入玉特徴量 その4](https://tadaoyamaoka.hatenablog.com/entry/2024/12/29/141617)）。
入玉宣言で勝った棋譜での価値の損失は0.1036から0.0820へ下がったが、開発者は短い持ち時間の互角局面集の結果なので大会での効果は検証が要ると書く（同じ記事）。

多様性の低下が棋力に効くことを示唆する記録もある。
tanuki-は、対局前に履歴の統計を消すと5,000局で有意なR−10.2 ± 9.6となり、同じ棋譜が増えて学習データに過学習した可能性を書いた（[2023年8月17日](https://nodchip.hatenablog.com/entry/2023/08/17/000000)）。
一方、同じtanuki-は置換表のクリアでR+12.8を記録している（[付録「将棋」](teacher-generation-strong-engines/shogi.md)）。

開始局面の出所を替えた対照では、tanuki-のs-book_black（先手必勝を前提に作られた定跡）の3回の記録が最も条件の近い例である。
floodgateの8組にs-book_blackの1組を混ぜた生成はR−112.3 ± 10.1だったが、著者は局面集への過学習のほかに学習器の変更の影響を疑い、追試を予定した（[2022年7月12日](https://nodchip.hatenablog.com/entry/2022/07/12/000000)）。
s-book_blackの4組だけではR−48.0 ± 9.7であり、著者は局面集への過学習の可能性を挙げた（[2022年8月1日](https://nodchip.hatenablog.com/entry/2022/08/01/000000)）。
floodgateの4組とs-book_blackの4組を半分ずつ混ぜるとR+3.2 ± 9.6であり、著者はこの方針で強くするのは難しいと書いた（[2022年8月5日](https://nodchip.hatenablog.com/entry/2022/08/05/000000)）。
この記事は学習のeta2の値も前の2回の0.1から1.0へ変えているので、開始局面だけの比較ではない。

穴熊の過大評価を対局で測った一次資料は、AobaZeroの互角局面集についての記述（[本編の末尾](teacher-generation-strong-engines.md)）を除いて見つからなかった。

## 多人数ゲームとリーグ

対局相手を混ぜる方法には、費用を含めて効果を測った記録があるが、完全情報の盤上ゲームでの比較は少ない。

AlphaStarはStarCraft IIのエージェントであり、自己対局が循環を追い続ける恐れを動機にリーグ学習を導入した（[Vinyals et al.](https://storage.googleapis.com/deepmind-media/research/alphastar/AlphaStar_unformatted.pdf)）。
リーグは、自分に勝てない相手を優先して選ぶ主力の方策、主力の弱点だけを狙うメインエクスプロイタ、およびリーグ全体の弱点を狙うリーグエクスプロイタからなる（同じ論文）。
1マップ、同一種族、10¹⁰ステップに簡略化した比較では、主力のみのElo 1540と相対集団成績6%が、メインエクスプロイタを足して1693と35%、リーグエクスプロイタも足して1824と62%に上がった（[Vinyals et al. 図3AとB](https://storage.googleapis.com/deepmind-media/research/alphastar/AlphaStar_unformatted.pdf)）。
素の自己対局はElo 1519で主力の方式の1540と近いが、過去の版への最低勝率は46%と71%で開きがある（[Vinyals et al. 図3CとD](https://storage.googleapis.com/deepmind-media/research/alphastar/AlphaStar_unformatted.pdf)）。
本番の費用は、12体のエージェントをそれぞれ32基の第3世代TPUで44日である（同じ論文）。

OpenAI FiveはDota 2のエージェントであり、狭い戦略だけで直前の自分に勝てるようになる崩壊を避けるために、20%の対局を過去の版と指す（[OpenAI 付録N](https://arxiv.org/abs/1912.06680v1)）。
公開の対局で7,257局を99.4%勝ったが、勝ちの3,140局は人間の放棄であり、20%という比率の効果は読んだ範囲で分離されていない（[OpenAI「OpenAI Five Arena」の段落と脚注9](https://arxiv.org/abs/1912.06680v1)）。

PSROはPolicy-Space Response Oraclesの略で、方策の集合への最適応答を反復する枠組みである。
PSROの論文は、独立に学んだ方策同士を交差させて得点の落ちを測る指標を導入し、視野の狭いグリッドの対戦で34.2%から71.7%の損失を示した（[Lanctot et al. 4.1節](https://arxiv.org/abs/1711.00832v2)）。
この指標は盤上ゲームの結果ではないが、独立な系統の比較で自己適合を測るという検出の型を与える。
PBRLはpopulation based reinforcement learningの略で、対戦相手の集団を学ぶ方法である。
CzempinとGleaveはPBRLの防御を2つの低次元の環境で測り、自己対局の方策は自身の学習の60%未満のステップで攻略されるのに対し、集団の大きさを80にすると攻略に要するステップがほぼ2倍になるが、計算量は80倍になり、学習を続けた攻撃は最終的に勝つと報告した（[Czempin and Gleave 1節と5.3節](https://arxiv.org/abs/2208.05083v3)）。
Czarneckiらは、9つの零和ゲームで非推移性が中程度の強さで最大になる形を示し、集団の必要性をその形から説明する（[Czarnecki et al.](https://arxiv.org/abs/2004.09468v2)）。

## 外部の強い相手なしに検出する方法

次の表は、外部の強いエンジンがなくても使える検出の方法を、偏りが評価と結果の食い違いを生むことを要するかどうかで分けて比べたものである。
共有された癖の列は本書の推論であり、先例が測ったものではない。

| 方法 | 結果との食い違いを要するか | 共有された癖を捉えられるか（推論） | 先例と測定 | 費用 |
|---|---|---|---|---|
| 学習した最適応答（敵対的方策、エクスプロイタ） | 要さない。相手に勝つかどうかで測る | 捉えられる。癖を突けば勝てる | Timbersら、Wangら、dlshogi、AlphaStar | 大きい。Wangらは被攻撃ネットの14.0%、Timbersらは1実験でTPU132基 |
| 一貫性の検査 | 要さない | 一部。系統的なずれは矛盾にならないことがある | Fluriら | 小さい。評価の計算だけ |
| 正解のある局面集（パズル、詰み、終盤データベース） | 要さない | 局面集の型に限る | Zahavyら、ELF OpenGo、lc0のrescorer | 局面集を作る費用 |
| 評価と結果の食い違い（後悔、WDL選別、優勢から負けた局面） | 要する | 捉えにくい | RGSC、Stockfish、dlshogi 2019年 | 小さい。既存の棋譜で計算できる |
| 静的評価と探索値、または浅い探索と深い探索の食い違い | 要さないが探索の末端で同じ評価を使う | 捉えにくい | Stockfishの`wrongNNUE`、dlshogiの案 | 小さいから中程度 |
| 独立に学んだ系統の比較（交差対局、シード） | 要さない | 系統に依存する癖は捉えられる | Lanctotら、McGrathら | 学習の全工程を系統数だけ |
| 分布の指標（エントロピー、ユニークな局面の割合、駒の占有） | 要さない | 収縮は見えるが善悪は見えない | McGrathら、Tomaševら、AobaZero、Zahavyら | 小さい。棋譜の再生だけ |
| 意味を保つ変形による行動と評価の変化 | 要さない | 局所的な感度と盲点を捉える | Lanら | 小さい |

学習した最適応答は、Timbersらが可搾取性の下限として定式化した。
AlphaZeroの再実装を相手に、相手の方策ヘッドを探索中の相手の手に使って学ぶ最適応答は、800回の探索の相手に、価値を平均二乗誤差で学んだ版へ約20%、25手先のTD誤差で学んだ版へ約40%勝った（[Timbers et al. 4.2節と図2](https://arxiv.org/abs/2004.09677v5)）。
相手の探索回数を段階的に増やす学習では、図の読み取りで800回の探索に対して前者へ約66%、後者へ約81%勝った（[Timbers et al. 図3](https://arxiv.org/abs/2004.09677v5)）。
前者は直接対局で後者に23.25%しか勝てず、Elo差は−207なのに可搾取性は低いので、直接対局の強さだけで選ぶと最悪の場合の弱さを見落とすと著者は書く（同じ節）。
1実験の費用はTPUv4が128基とTPUv2が4基で、学習は100,000ステップである（[Timbers et al. 4節](https://arxiv.org/abs/2004.09677v5)）。

## 未確認の事項

次の点は確認できなかったので、本文の主張に含めていない。

- lc0のT60からT80までの変更の理由、引き分け率と要塞に関する開発者の分析、および開始局面集の効果の数値は見つからなかった。Project Historyには変更の記録だけがある。
- lc0の公式ブログが触れるKovaxのblunderbaseは、手法の詳細も効果の数値も確認できなかった。
- lc0の温度の訪問回数オフセット（`--temp-visit-offset`）の効果を論じた一次資料は見つけられなかった。
- Stockfishの学習データの切り替えの理由は既存の付録の範囲を超えて見つからず、局面の偏りを自己参照の問題として論じた記述も新たに見つからなかった。
- UHOの正式な選定基準は、既存の付録と同じく作者の説明を確認できていない。Chessformerの論文はUHO Lichess 4852を人間の不均衡な序盤の集合と書く（[arXiv:2605.19091v1](https://arxiv.org/abs/2605.19091v1)）。
- Go-Exploitの直接対局の表1は、PDFの本文抽出で数値を列と対応づけられなかったので、本文では図1の傾向だけを書いた。
- KataGoの自己対局の開始局面に循環の局面を入れる割合の最新の値と、最新のネットの可搾取性は調べていない。
- AlphaStarの本番の学習で各エクスプロイタを外した比較はなく、図3は簡略な設定の比較である。
- OpenAI Fiveで過去の版と指す比率の効果は、本文の該当箇所と付録Nの範囲では見つからなかった。
- Timbersらの図3の値は図からの読み取りであり、本文は全体で約90%とだけ書く。Wangらは同じ図を探索なしに90%、800回に65%と読んでいる。
- 将棋の穴熊の過大評価、および特定の戦型の過大評価を対局で測った一次資料は、既存の調査にあるものを除いて見つからなかった。dlshogiと水匠の開発者のブログの全文を調べたわけではない。
- arXiv:2607.08984（解かれたゲームを基準にAlphaZero型の方策の正確さを測る報告）は検索結果で見つけたが、本文を読んでいない。
- lc0のオッズ対局向けの追加学習（[2024年11月の記事](https://lczero.org/blog/2024/11/fine-tuning-lc0-network-for-odds-games/)）は、学習データの詳細と通常のネットとの比較が書かれていないので扱わなかった。

## 調べた版

論文はarXivの版を固定して読み、数値はPDFから抽出した本文で照合した。
図の数値は、AlphaStarの図3とTimbersらの図3を描画して読んだ。
日本語のブログは2026年11月3日に本文を取得して数値を照合した。
本文の他者の文章はすべて要旨であり、逐語の引用とソースコードの写しはない。

| 対象 | 版 | 読んだ箇所 |
|---|---|---|
| Wang et al.「Adversarial Policies Beat Superhuman Go AIs」 | arXiv:2211.00241v4 | 3〜6節、付録D、G、J |
| Tseng et al.「Can Go AIs Be Adversarially Robust?」 | arXiv:2406.12843v3 | 1節、3〜5節、7節、表3、表5 |
| Timbers et al.「Approximate Exploitability」 | arXiv:2004.09677v5 | 4節、図2、図3 |
| Zahavy et al.「Diversifying AI」 | arXiv:2308.09175v3 | 3〜5節、表1、表2、図2、図7、図18、図19 |
| Fluri et al.「Evaluating Superhuman Models with Consistency Checks」 | arXiv:2306.09983v3 | 5節、付録B |
| Lan et al.「Are AlphaZero-like Agents Robust to Adversarial Perturbations?」 | arXiv:2211.03769v1 | 要旨、1節 |
| Tian et al.「ELF OpenGo」 | arXiv:1902.04522v5 | 4.2節、6節、付録B.2 |
| Wu「Accelerating Self-Play Learning in Go」 | arXiv:1902.10565v5 | 付録A、D |
| Silver et al.「Mastering the game of Go without human knowledge」 | [UCLの原稿](https://discovery.ucl.ac.uk/id/eprint/10045895/1/agz_unformatted_nature.pdf) | 図5の周辺、拡張データ図1と図2の説明 |
| Silver et al.「Mastering Chess and Shogi by Self-Play」 | arXiv:1712.01815v1 | 表2 |
| McGrath et al.「Acquisition of Chess Knowledge in AlphaZero」 | arXiv:2111.09259v3 | 5節 |
| Tomašev et al.「Assessing Game Balance with AlphaZero」 | arXiv:2009.04374v2 | 3.5節 |
| Trudeau and Bowling「Targeted Search Control in AlphaZero」 | arXiv:2302.12359v2 | Go-Exploitの節、評価の節、図1 |
| Tsai et al.「Regret-Guided Search Control」（ICLR 2026） | arXiv:2602.20809v1 | 3節、4節、表1 |
| Baxter et al.「KnightCap」 | arXiv:cs/9901002v1 | 1節、4節 |
| Veness et al.「Bootstrapping from Game Tree Search」（NeurIPS 2009） | [会議論文](https://papers.nips.cc/paper_files/paper/2009/file/389bc7bb1e1c2a5e7e147703232a88f6-Paper.pdf) | Training Methodologyの節、表2 |
| Lai「Giraffe」 | arXiv:1509.01549v2 | Training Positions Generationの節 |
| Buro「Improving Heuristic Mini-Max Search by Supervised Learning」 | [配布された原稿](https://web.cecs.pdx.edu/~bart/cs510games-summer2000/papers/buro/logistello.pdf) | 2.2節、4節 |
| Vinyals et al.「Grandmaster level in StarCraft II」 | [DeepMindの原稿](https://storage.googleapis.com/deepmind-media/research/alphastar/AlphaStar_unformatted.pdf) | 本文、図3、図4 |
| OpenAI「Dota 2 with Large Scale Deep Reinforcement Learning」 | arXiv:1912.06680v1 | OpenAI Five Arenaの段落、付録N |
| Lanctot et al.「A Unified Game-Theoretic Approach」 | arXiv:1711.00832v2 | 4.1節 |
| Czempin and Gleave「Reducing Exploitability with Population Based Training」 | arXiv:2208.05083v3 | 1節、5節 |
| Czarnecki et al.「Real World Games Look Like Spinning Tops」 | arXiv:2004.09468v2 | 要旨 |
| Kirichenko et al.「Last Layer Re-Training」 | arXiv:2204.02937v2 | 要旨、1節 |
| KataGo | [d91ea85](https://github.com/lightvector/KataGo/tree/d91ea855110dae533f0aada947b2b7d78cc8a4e1)（2026年9月27日） | `docs/KataGoMethods.md`、`selfplay1.cfg`、リリース注記、issue #259、#705、#808 |
| Stockfish（手元の複製） | `5c4cef0b`（2026年10月13日） | 要塞、盲点、および空回りのコミット履歴の検索 |
| YaneuraOu（手元の複製） | `c1b80eaa`（2026年9月14日） | `source`と`docs`の偏りと盲点の語の検索（該当なし） |
