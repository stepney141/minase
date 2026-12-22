# MCTSの反復の近似による勝敗を証明として扱わない変更

## 先に読む要約

本設計書は、対局用および自己対局用のモンテカルロ木探索であるMCTSで、同一局面の2回目の出現を勝敗確定の証明として扱う現在の挙動を改め、対局で弱くならないかを確かめて採否を決める計画を定める。
MCTSでは現在の局面を探索木の「根」、一手ずつ進めた末端の局面を「葉」、ある局面の別の候補手を「兄弟手」と呼び、一手ごとに手番が代わるため子から見た勝ちは親から見た負けになる。
中将棋では、駒の捕獲や成りを含まない可逆手が12手以上続き、同じ局面が4回出現したとき、一方だけが連続して王手や駒への攻撃を続けていればその側を負けとする反復規則R1がある（[中将棋規則書の第31条](../../rules/chu-shogi.md)）。
現在のminaseは探索の循環を防ぐため2回目の出現で探索を打ち切る近似を使うが、審判が規則どおりに確定した勝敗と同じ「証明」の印を付けるため、確定していない負け筋として兄弟手を除外したり根の探索を途中で止めたりしている。
本案では、2回目の出現で探索を打ち切って勝ち、負け、および引き分けの固定勝率を親へ戻す処理は保ちつつ、その葉を未確定の反復近似の葉として区別し、審判の裁定と、1手先で最後の王駒である玉将や太子を捕獲できる局面だけを厳密な証明として扱う。
あわせて、未確定の平均勝率を評価値へ換算する処理では、確定した詰みや反復の勝敗に予約された大きい数値の範囲へ入らないように通常評価値の上限と下限で丸める。
実装の検証では、葉の分類、証明の伝播、対局用の手選択、自己対局における探索回数の予算消費、および探索後の統計表示の各段階をユニットテストと不変条件検査で確かめる。
強さの検証では、1回目の強化学習のサイクル32で得たニューラルネット（以下、ネット）と日本中将棋連盟の標準規則である規則コードJCSAを使い、短時間対局であるSTCの選別を通過したうえで長時間対局であるLTCによる許容差10 Eloの非劣性の一般化逐次確率比検定であるGSPRTを行う。
長時間対局で非劣性が認められ、プログラムの異常や不正終了である異常件数、時間切れ、および拒否着手が0件であれば仕様と設計判断の記録を更新して採用し、不採用の基準を満たした場合はコードの変更を戻して不採用として凍結する。

## 状態

本書は完了時点で凍結した記録であり、以後の変更を反映しない。現行の仕様はコードのコメントに、設計判断は[docs/adr/](../../adr/README.md)にある。

2026年12月10日に起案して2026年12月21日に着手し、2026年12月22日に完了（採用）とした。
2回目の出現で反復規則R1の一方だけの連続攻撃を検出した葉を未確定の状態`ApproximateRepetition(Outcome)`へ分離し、未確定の勝率を評価値へ換算する`probability_to_score`の出力を`±28,999`で丸めた。
あわせて、根の候補手の統計出力`VerboseMoveStats`では根の直接の子が反復の近似による勝敗に達したときだけ手数の距離を付けずに表示する変更と、葉の分類から統計出力までの全5段のユニットテストおよび不変条件の検査を実装した。
着手前の`master`を基準とする4ペア8局の[スモークテスト](../../measurements/mcts-repetition-approximation/mcts-repetition-approximation-smoke.md)と994ペア1,988局の[STCの非劣性検定](../../measurements/mcts-repetition-approximation/mcts-repetition-approximation-stc.md)では、クラッシュ、応答タイムアウト、不正着手、および拒否着手がすべて0件であった。
有効989ペア時点の対数尤度比は`+0.018`（作業機の一時的な負荷で双方に生じた時間切れを含む17ペアを除いた有効972ペアでは`-0.155`）であり、明らかな棋力低下や資源消費の異常も認められなかった。
このため、2026年12月22日の利用者の決定により残りのSTCとLTCを省略して本変更を採用し、設計判断の記録を[ADR](../../adr/adjudicate-mcts-leaves-by-the-referee-and-keep-repetition-approximations-unproven.md)へ移した。

## 目的

本設計書の目的は、MCTSが2回目の出現による反復の近似の勝敗を厳密な証明と誤認し、探索木を歪める問題を解消することである。
規則R1では、捕獲や成りのような盤面の駒組みを不可逆に戻せない指し手を「不可逆手」、戻せる指し手を「可逆手」と呼ぶ。
審判層は不可逆手から数えて可逆手が12手以上連続し、かつ同一局面が4回出現したうえで最初の出現から一方だけが連続攻撃していたときに限り、その側の負けと裁定する。
これに対し葉を分類する`Driver::repetition`は、探索経路上の2回目の出現、または根より前の対局履歴と合わせて通算2回目となる一致をもって反復とみなし、12手の条件を課さず直近の出現からの連続攻撃の有無だけで勝敗を返す（[葉の分類処理](../../../crates/minase/src/search/mcts/driver.rs)）。
ゲーム木では親と子で手番が反転するため、従来の実装がこの近似結果に厳密な証明の構造体`Proof`を付けると、子の1つでも「子から見て負け」と近似されただけで親は勝ちと確定し、すべての応手が「子から見て勝ち」と近似されれば親は負けと確定していた。

事前の再生診断は、この誤った証明の伝播が対局用の探索で実際に指し手を変えている実態を示した。
[反復近似の診断](../../measurements/adhoc/mcts-repetition-approximation-20261205.md)によると、1回目の強化学習のサイクル32と従来の先読み探索であるαβ探索の対局データから取り出した組65第2局では、ここで「組」とは同じ開始局面で先手と後手を入れ替えた2局の対を指すが、対局開始の最初の指し手`2b2a`が乱数生成された開始手順の中に含まれていた既出局面へ合流したことで根が近似による証明とみなされ、わずか22ミリ秒で探索を終えた。
さらに保存棋譜を使った再生実験では、実戦形式の方策温度1.4のもとで対局用の選択式であるPUCTを3つの棋譜条件（4,024局面、471局面、および2,423局面の計6,918局面）で調べたところ、近似を証明として扱う場合と扱わない場合とで合計74局面において最終の選択手が変化した。
変化率にして0.41〜3.18%に及ぶこの74局面は、すべて根自身は近似確定していなかったため、根の早期終了を止めるだけでは不十分であり、根以外の節点へ伝わる証明の印と枝刈りが原因であることが裏付けられた。

一方で、自己対局で教師データを作るGumbel AlphaZero探索でも別の歪みが生じる。
保存棋譜の自己対局20局の13,434局面では選択手の変化こそ0件だったが、根以外の節点における近似確定は1手32回の探索で1.64%にあたる220局面、64回の探索では12.19%にあたる1,637局面で起き、さらに32回と64回のどちらでも0.77%にあたる103局面が探索予算を使い切る前に2〜15回で探索を早期終了した。
自己対局では探索が作った方策教師値`softmax(logit + σ(q̂))`と価値教師値（Gumbelが選んだ辺の平均勝率`Edge::q()`、未訪問なら混合価値`mixed_value`）を記録するため、選択手が変わらなくても早期終了や近似による確定値への教師値の上書きは教師データの質を変える。
ただし、対局の選択手が変化する局面は全体のごく一部であるため、本変更は棋力を大きく押し上げるのではなく探索の誤った歪みを取り除く修正と位置づけ、3回目の強化学習を始める前に証明扱いの廃止で弱くならないかを判定する。

## 適用範囲

本計画が変更する対象は、MCTS探索木、葉分類の駆動部、探索終了時の統計出力、統計の仕様手引き、関連するテスト、および完了時の設計判断記録である。
実装ファイルとしては、`crates/minase/src/search/mcts/tree.rs`、`crates/minase/src/search/mcts/tree/validate.rs`、`crates/minase/src/search/mcts/driver.rs`、および`crates/minase/src/search/mcts/move_stats.rs`を改める。
`Proof`、`NodeState`、および`Child`はクレート外にも公開されている型であるため、型定義の変更を含むフェーズ1のコミットには[CONTRIBUTING.md](../../../CONTRIBUTING.md)に従い破壊的変更の記号と注記を付ける。
手選択を担う`puct.rs`や`gumbel.rs`、探索制御の`engine.rs`、通信規約の`protocol/usi.rs`、および自己対局の`zero_selfplay/game.rs`には新たな例外分岐を加えず、既存の処理のままテストの追加と期待値の更新によって変更後の振る舞いを確かめる。
統計書式については、将棋系の汎用通信規約USIの独自拡張をまとめた[USI拡張の手引き](../../guides/usi-extensions.md)の記述を改め、採用時には設計判断の記録であるADRを更新する。

対象外とする項目もここで明確にする。
第1に、αβ探索における反復の扱いと置換表の保護は変更しない。
第2に、探索木の中の2回目の出現で探索を打ち切る近似そのものは廃止しない。
2回目の出現をそのまま展開すると同じ局面を何度も往復する循環探索を止められなくなるため、打ち切りと固定勝率の返却は維持する。
第3に、根より前の対局履歴との一致を反復の近似に含める仕様、および探索木の深さ上限の位置に作られた葉を探索木の持ち越し後に再分類する仕様の変更は今回の対象から外す。

## 依存関係

本計画は、[3回目の強化学習の設計書](../alphazero-rl-3.md)を実行に移す前に完了させる計画として位置づける。
過去の学習で得た自己対局データや重みを書き換えることはなく、既存の学習系列から独立して着手し採否を判定できる。
利用者が2026年12月10日に3回目の学習前の検討を選んだため、同計画の着手より先に本計画の測定と採否を終える。

設計の基準と参照資料には次の内部文書がある。
現行の葉の裁定と証明の仕様は、[審判層による裁定を反復の近似より先に行うADR](../../adr/archive/adjudicate-mcts-leaves-by-the-referee-before-the-repetition-approximation.md)および[最後の王駒を捕獲できる節点を証明するADR](../../adr/prove-mcts-nodes-whose-side-to-move-can-capture-the-last-royal.md)にある。
対局の順位付け、統計出力、および自己対局の投了判定は、複数の読み筋を扱う[MultiPVの順位規則のADR](../../adr/rank-pv-mcts-root-edges-by-the-best-move-rule-for-multipv-and-leave-unvisited-edges-unscored.md)、根の統計を出力する[VerboseMoveStatsのADR](../../adr/print-pv-mcts-root-move-statistics-once-at-the-end-of-search-through-verbosemovestats.md)、および[自己対局の投了閾値とGumbel選択値のADR](../../adr/calibrate-the-zero-self-play-resignation-threshold-as-aobazero-does-and-record-the-gumbel-choice-value.md)に基づく。
棋力検定の基準と例外の扱いは、逐次確率比検定である[SPRTの対立仮説を10 Eloに置くADR](../../adr/set-gsprt-h1-to-10-elo-and-judge-non-improving-changes-by-noninferiority.md)、[棋力測定の手引き](../../guides/sprt.md)、および[隣接シードで対局が重複する教訓](../../lessons/derive-seed-adjacent-collision.md)を参照する。
テスト設計と先行実装の調査根拠は、[テストの手引き](../../guides/testing-minase-rules.md)、[lc0の探索調査メモ](../../research/lc0-transfer/search.md)、[反復の先行実装調査メモ](../../research/search-repetition-prior-art.md)、および[GPU高速化のスモークテスト記録](../../measurements/mcts-search-gpu-speedup/mcts-search-gpu-speedup-bundle-smoke.md)による。

## 設計判断

本計画では、2026年12月10日の利用者の決定として次の3点を先に確定した。
第1に、MCTSの反復の近似による勝敗を証明として扱わない変更を、3回目の強化学習を始める前に実装して検証する。
第2に、採用の判定には[対立仮説を10 Eloに置くADR](../../adr/set-gsprt-h1-to-10-elo-and-judge-non-improving-changes-by-noninferiority.md)が定める標準仮説（帰無仮説0 Elo、対立仮説プラス10 Elo）への今回限りの明示的な例外として、帰無仮説`H0`をマイナス10 Elo、対立仮説`H1`を0 EloとするペンタノミアルGSPRTの非劣性検定を用いる。
ペンタノミアルGSPRTとは、2局1組の勝ち・勝ち分け・引き分け・負け分け・負けという5値の組から対数尤度比を計算し、所定の閾値へ達した時点で打ち切る逐次検定である。
標準仮説ではプラス10 Eloの優位を示す必要があり、選択手の変化率が0.41〜3.18%にとどまる本変更では現実的な時間内に差が出にくいうえ、誤った確定を除く変更で棋力が下がらないことを確かめられれば十分であるためである。
この統計契約に従い、LTCで`H1`が得られた場合の結論は「許容差10 Eloの非劣性が認められた」こととして記録し、基準より強いとはみなさない。
第3に、短時間対局および長時間対局の測定は、双方ともMCTSとし、1回目の強化学習のサイクル32のネット`data/nets/rl1-cycle-0032-u8f16.onnx`、勝率尺度の定数`NnCpPerLogit`を1072.6529541015625、バッチ幅16、規則コードJCSA、および同時対局数2で行う。
このネットは旧形式の重みを現行のuint8入力と半精度FP16方策出力の形式へ無損失で変換したものである。
なお、より強く均衡が保たれやすい2回目の強化学習のサイクル100のネットどうしや、獅子の捕獲制限などを持つ規則セットである`lishogi`ではSTCの対局が反復の引き分けに偏って検定が決着しないことが[GPU高速化のスモークテスト記録](../../measurements/mcts-search-gpu-speedup/mcts-search-gpu-speedup-bundle-smoke.md)と[STCの実行記録](../../measurements/mcts-search-gpu-speedup/mcts-search-gpu-speedup-bundle-stc.md)で確かめられている。
ここで`NnCpPerLogit`はネットが出す勝率の対数オッズ比を評価値へ換算するときに乗じる定数であり、1072.6529541015625は同一ネットの先行測定で用いた値である。
`JCSA`と`lishogi`は獅子に関する捕獲制限などの規則は異なるものの、本変更の対象である反復規則R1の定義は同一であるため、JCSAでの測定はR1の挙動変化を過不足なく検証できる。

技術的な設計判断の一覧と、それぞれについて採った方式と棄却した代案を次の表と各項に示す。

| 項目 | 採った方式と一般名 | 棄却した代案 |
|---|---|---|
| 実施時期（利用者の決定） | 3回目の強化学習の前に実施して判定する | 強化学習の途中で探索仕様を変える |
| 検定の仮説（利用者の決定） | 非劣性のペンタノミアルGSPRTである下側マイナス10 Eloと上側0 Eloを使う | 標準の優越性検定の0 Eloとプラス10 Eloを使う |
| 対局のネットと規則（利用者の決定） | 1回目のサイクル32ネット、バッチ幅16、規則JCSAを使う | 2回目のサイクル100ネットや規則lishogiを使う |
| 近似葉の表現（2回目の出現で打ち切る葉） | `ApproximateRepetition(Outcome)`を設け、`Proof::approximate`を消す | 根の停止だけを止める、または`Draw`状態を勝敗へ流用する |
| 勝率から評価値への換算 | `probability_to_score`の出力を通常評価値帯の上限と下限で丸める | 大きい尺度を許したまま反復帯や詰み帯へ漏らす |
| 対局用USIの投了判定 | 既存の`should_resign`の契約を保ち、未確定の近似は通常評価として扱う | 探索結果へ近似免除の旗を新しく引き回す |
| 統計出力（`VerboseMoveStats`） | 直接の近似葉だけを距離なしの近似勝敗で出し、内部の近似は出さない | 根や深い節点まで近似の印を伝播させて距離を偽造する |
| 探索木の持ち越し（subtree reuse） | 展開済みの節だけを新しい根にし、既存の深さ上限の葉は再分類しない | 持ち越しのたびに木全体の深さ上限の葉を作り直す |

### 近似葉の型と証明の分離

2回目の出現で反復規則R1における一方だけの連続攻撃を検出した葉は、新しい状態`ApproximateRepetition(Outcome)`で表し、`Proof`から`approximate`の欄を取り除く。
チェスのMCTSであるLeela Chess Zeroの実装は、通常対局で2回目の出現を引き分けの終端にしても上下界や確定値としては扱わず、自己対局では設定`TwoFoldDraws`を偽にして2回目の打ち切り自体を無効化する（[lc0の探索調査メモ](../../research/lc0-transfer/search.md)）。
将棋のdlshogiの実装は、直近16手の再現による連続王手の勝敗を辺の証明としてAND/OR伝播に乗せるが、R1の連続攻撃は連続王手より長い経路の依存があり誤確定の範囲が広い（[反復の先行実装調査メモ](../../research/search-repetition-prior-art.md)）。
なお、先行実装調査で確認したαβ探索のエンジンであるやねうら王、Stockfish、およびFairy-Stockfish、中将棋エンジンHaChu、ならびに対局ツールcutechess-cliとfastchessには、MCTSの探索木上で反復の近似をAND/ORの証明として伝播するかどうかの先例は存在しない。
自己対局で2回目の打ち切り自体を廃止すると循環する枝の評価が増えるため採らず、根の停止だけを止める案も診断で確認された全74件の選択手の変化を防げないため棄却した。
`Draw`状態へ負けを表す`0.0`や勝ちを表す`1.0`の勝率を入れる案は、統計表示や不変条件検査で本来の引き分けとR1の勝敗を区別できなくなるため採らない。
`ApproximateRepetition(Outcome)`を分離し、従来は「証明された手番側勝敗」と定義していた`Outcome`の定義を「手番側から見た勝敗」へ改めることで、`Proof`は審判層の裁定と1手先の王駒捕獲だけに限定される。

### 勝率換算の上限と下限の保護

MCTSの対局探索では、各葉の勝率を親の辺ごとの平均勝率`Q`へ集計し、最善手の平均勝率、未訪問時の根のネット評価値、およびMultiPVの2本目以降の訪問済み未確定辺の評価値を出力する段では、`probability_to_score`が値を歩1枚の約100分の1に相当するcentipawn単位である`cp`へ変換する。
この換算関数`probability_to_score`の戻り値を、`±EVALUATION_LIMIT`であるマイナス28,999〜28,999の範囲に丸める。
minaseの評価値空間は、通常の静的評価値を`EVALUATION_LIMIT`である`±28,999`以下に置き、経路依存の反復勝敗を`REPETITION_BAND_START`である29,487から`MATE_THRESHOLD`である29,744未満までの反復帯に、詰みの評価値を`MATE_THRESHOLD`以上の詰み帯に割り当てて区別する（[探索定数の定義](../../../crates/minase/src/search/mod.rs)）。
`probability_to_score`は入力された平均勝率`value`を内部で`p`として`0.001`から`0.999`の範囲に丸めたうえで`NnCpPerLogit * ln(p / (1 - p))`を計算する。
しかし現在は`NnCpPerLogit`に任意の正の実数を受け付けるため、近似葉の勝率`1.0`や`0.0`が`0.999`や`0.001`に丸められた後でも尺度が5,000のように大きいと変換値が34,534 cpに達し、未確定なのにUSIへ詰み表示`mate +0`や反復帯の値を返してしまう。
これまでは近似勝敗の葉が`Proven`として扱われて反復帯の専用値を返していたため、通常評価の`probability_to_score`は通らなかったが、証明扱いの廃止により近似勝敗が通常評価経路へ合流し`Q`が`0.0`や`1.0`へ張り付きやすくなることでこの上限逸脱が顕在化する。
引き分け設定値の上限である`DRAW_VALUE_LIMIT`もすでに`±28,999`以下であるため、換算関数自体を`±EVALUATION_LIMIT`で丸めることで未確定の探索結果が予約済みの反復帯や詰み帯へ侵入することを防げる。
なお、この丸め上限の絶対値28,999は標準尺度1072.6529541015625での上限値7,409 cpより十分に大きいため、標準設定の対局における換算値はこの丸め処理の有無で変わらない。

### 対局用USIと自己対局における投了判定

自己対局の生成器では、`Node::has_approximate_result()`が部分木内のすべての近似葉を検知し、近似を含む局面で投了を抑止する既存の安全弁をそのまま保つ。
自己対局で近似による投了を抑止するのは、2回目の出現だけで生じた未確定の勝率低下を真の敗勢と誤認し、価値の教師が歪んだり対局が早く打ち切られたりするのを防ぐためである。
一方、対局用USIの`should_resign`は評価値、深さ、および反復帯かどうかの判定値`in_repetition_band`だけを受け取って投了を決める。
そのため、厳密なR1の証明を得た局面は従来どおり反復帯に入って投了を免除される一方、未確定の`ApproximateRepetition`は通常の低い勝率と同様に扱われる。
既定の投了閾値である`ResignValue`は20,000 cpであり、標準尺度での下限であるマイナス7,409 cpでは投了しないが、`NnCpPerLogit`を十分に大きく設定して換算値がマイナス20,000 cp以下になるか、または利用者が小さい投了閾値を設定した場合には、深さ1以上で他の未確定の低勝率と同様に投了し得る。
対局測定ではハーネス側が投了閾値を99,999 cpに設定して投了による勝敗への影響を取り除く。
本設計では反復近似による低勝率を通常の未確定な劣勢と区別する必要がないため、探索結果の構造体に新しい近似免除の旗を足す代案は複雑さを増すとして採らない。

### 統計出力の書式と探索木の持ち越し

根の統計出力である`VerboseMoveStats`と固定局面診断の`dev bench`が出す`result`欄は、従来、未確定なら`none`、引き分けなら`draw`、確定勝敗なら`win distance <手数>`または`loss distance <手数>`を出し、反復由来なら`repetition`を、さらに近似由来なら`approximate`を後ろに付けていた。
本変更後は、根の候補手の直接の子が`ApproximateRepetition`である場合に限り、子の勝敗を1回反転して距離の記述を省いた`win repetition approximate`または`loss repetition approximate`を出力する。
直接の子の局面はネットを通していないためネット評価値欄は`value -`のままとし、展開済みの子を通った2手目以降にだけ近似葉がある場合は`result none`を出力して距離の偽造や状態の曖昧さを避ける。
この出力書式の変更に合わせて[USI拡張の手引き](../../guides/usi-extensions.md)の記述も更新する。

探索木の持ち越しを行う`Driver::reuse`は、前の手番で育てた探索木のうち実際に指された着手列の先にある部分木を次の手番へ引き継ぐ処理である。
この処理は展開済みの`Expanded`な子孫だけを新しい根にする制約を保つため、近似葉へ直接手が進んだ場合は木を作り直す（なお、公開APIの`Tree::reroot`自体は`Unexpanded`な節も根として受理する仕様である）。
展開済みの子孫へ根を移したときは、移動した経路の履歴が根より前の対局履歴`history_before_root`へ移るため、同じ手順であれば直近の出現からの攻撃判定区間も保たれる。
また、1手で元の升へ戻れる獅子の往復手のように異なる手順で同じ盤面鍵へ達する場合では、手順の違いで連続攻撃の有無が変わり得るため、再利用時に同じ盤面鍵へ複数の辺が一致した段階で誤った再利用を拒み、作り直した根の下では通常の平均勝率に基づく評価値を返す。
なお、MCTSでは探索木の深さが際限なく伸びるのを防ぐため最大256手の深さ上限`MAX_PLY`を置いており、深さ上限の葉はそれ以上展開しない境界であることから1手先の王駒捕獲の検査を省略する一方、審判裁定と反復近似は動く現行仕様がある。
実戦の着手進行で深さ256手付近の葉が根付近まで持ち越しで近づく状況は極めて稀である。
仮に近づいた場合でも、その葉は不変条件を壊さず、既存の近似引き分け葉と同様に1手先の王駒捕獲の再判定を行わずに固定値のまま残ることを仕様上の境界として明記する。

## 葉の分類と探索木の状態遷移

MCTSの探索木は、局面と子への辺一覧を持つ節点`Node`、着手と訪問回数および親から見た勝率和を持つ辺`Edge`、節点の展開状態を表す`NodeState`、および新しい子を作るときに分類結果を渡す列挙型`Child`で構成される。
`tree.rs`の型定義では、`Proof`から`pub approximate: bool`を削除して`outcome`、`distance: u32`、および`repetition: bool`の3要素に整理する。
`Outcome`の公開文書コメントには、必ずしも厳密な証明に限らず手番側から見た勝敗を表す列挙型であることを明記する。
`Child<'a>`と`NodeState`の両方に`ApproximateRepetition(Outcome)`を追加し、`Draw { value: f32, approximate: bool }`は引き分け専用のまま残す。

`Node::fixed_value()`は`NodeState::ApproximateRepetition(Outcome::Win)`に対して`Some(1.0)`、同`Loss`に対して`Some(0.0)`を返す。
`Edge::parent_proof()`は子の状態が`NodeState::Proven(proof)`のときだけ`Some(proof.for_parent())`を返し、`ApproximateRepetition`や`Draw`では`None`を返す。
これにより`proof_from_children()`は厳密な`Proven`の子だけで親の勝ちまたは負けを判定し、近似の兄弟手を含めてすべての応手が負けであると誤認することがなくなる。
`Node::has_approximate_result()`は`Draw { approximate: true, .. }`に加えて`ApproximateRepetition(_)`でも真を返し、子孫のいずれかが真であれば親でも真を返す。

葉を分類する`Driver::classify_child`および`Driver::repetition`は、次の順で葉の状態を決める。
ここで審判層`Game::play`のあとに1手先の王駒捕獲を別に判定するのは、中将棋のルール上、玉将と太子のような最後の王駒を取れる手番が回ってきた局面は1手詰みに相当するものの、`Game::play`は実際に取られた局面で初めて終局を裁定するためである。

1. 審判層`Game::play`が勝ちまたは負けを裁定した場合は`Child::Proven`（`distance`は0、`repetition`は4回出現のR1なら真）とし、引き分けを裁定した場合は`approximate`が偽の`Child::Draw`とする。
2. 現在の深さが深さ上限未満であり、`game.can_capture_last_royal()`が真である場合は、`outcome`が`Win`、`distance`が1、`repetition`が偽の`Child::Proven`とする。
3. 探索経路上の2回目の出現または`history_before_root`との一致を検出し、規則R1で一方だけが直近出現から連続攻撃していた場合は`Child::ApproximateRepetition`の`Loss`または`Win`とし、双方が攻撃するか双方が攻撃していなければ`approximate`が真の`Child::Draw`とする。
4. 上記に該当せず、深さ上限に達していれば子辺を作らずにネット評価を要求して評価後は再訪時にその値だけを返す`Child::Unexpanded`とする。一方、深さ上限未満であれば審判裁定を経た合法手が必ず1つ以上存在するため、将来の展開用に子辺を登録したうえで`Child::Pending`としてネット評価を要求する。

実装上の重要な注意点として、`Driver::select_leaf`の末尾にある`NodeState`から`Child`への変換の分岐がある。
ここには`_ => unreachable!("a new child is pending or terminal")`という既定の分岐が置かれているため、`NodeState::ApproximateRepetition(outcome)`を明示的に`Child::ApproximateRepetition(outcome)`へ写さないとコンパイルが通ったまま実行時に異常終了する。
新しく近似葉を作成したときは`Tree::create_child`の中の終端反映処理`self.finish(path, value)`が子の手番側視点の固定勝率`value`を親視点の`1.0 - value`へ反転して逆伝播しシミュレーション回数を1増やす。
既存の近似葉を再訪したときは既定値葉の選択結果`LeafKind::Value(value)`から`Tree::backup_leaf`が同じくネット評価要求を出さずに1回分を逆伝播する。
探索途中の再訪時にはこの固定値の葉も`select_leaf`から`backup_leaf`まで未完了経路に載りPUCTでは入る辺に仮想損失が付く。
そのため、`Tree::validate`は探索中と探索後の両方で、近似葉が子辺を持たずネット評価が`None`であり、入る辺の勝率和が訪問回数と`1.0 - fixed_value`の積に一致することを確認し、すべての未完了経路が0件であることは探索終了時の`Driver::assert_finished`で確認する。

## 選択、停止、評価値換算、および統計出力

近似葉が`NodeState::Proven`ではなくなった結果、対局用の手選択と自己対局の処理は追加の例外分岐を持たずに自然な挙動へ移行する。
`puct::select_child`は`NodeState::Proven`だけを見て即時の選択と除外を行うため、`ApproximateRepetition`の子を持つ辺も未訪問を含む通常の辺と同じPUCTの式で競う。
子が`ApproximateRepetition(Loss)`であれば親側からの固定値は`1.0`となり、その直接の子の辺は初回訪問から平均勝率`Q`が`1.0`になって自然に選ばれやすくなる（2手目以降に近似葉を含む展開済みの子では、再訪を重ねるにつれて`Q`が固定値へ近づく）一方、より短い確定勝ちや評価値の高い兄弟手を不当に除外しない。
同様に最善手の順位付け`compare_edges`、複数の読み筋である`MultiPV`の組み立て、および終了理由の判定も`NodeState::Proven`だけに反応するため、根の勝敗が確定して即時に探索を終える現象は審判裁定または王駒捕獲の証明が根へ届いたときにだけ起きる。

自己対局のGumbel探索でも同じ一貫性が保たれる。
`zero_selfplay::Search::finished`は探索木の根が`Proven`になるか訪問数の予算に達したときに終わるため、根が過去の履歴と一致する局面でも途中で止まらずに予算の32回や64回を使い切る。
記録する教師データの価値である`selected_value`は、選択した辺が`Proven`のときだけ確定値で上書きされるため、近似の子や孫を含む未確定の辺では訪問済みなら`Edge::q()`を、未訪問なら混合価値`mixed_value`をそのまま教師へ記録する。

## 実装フェーズ

### フェーズ1: 探索木と葉分類の実装および単体テストと不変条件テスト

`tree.rs`、`tree/validate.rs`、`driver.rs`、`move_stats.rs`、`docs/guides/usi-extensions.md`、および「検証」節に定めるユニットテストを、新しく作成するブランチ`mcts-repetition-approximation`の作業用ディレクトリで実装する。
完了条件は、書式検査`cargo fmt`、静的検査`cargo clippy`、ワークスペース全体の`cargo test --workspace`、および探索木の整合検査を含む`invariants`機能を有効にしたテストがすべて通ることと、公開型の変更規約に従うコミットメッセージでブランチへ記録することである。

### フェーズ2: スモークテストとSTC・LTCの非劣性段階ゲート

フェーズ1の成果物とブランチ作成前の`master`を基準として、1回目のサイクル32ネット、規則JCSA、バッチ幅16、および同時対局数2で対局測定を行う。
最初に測定名`mcts-repetition-approximation-smoke`、STCと同じ持ち時間10秒と1手0.1秒加算、完走ペア数4、`elo --pairs 4`、およびSTC以降と少なくとも4以上離した未使用シードでスモーク対局を実行する。
このスモーク対局でエンジンの異常、審判が合法とした手をエンジンが拒否する反則である拒否着手、ルール上の反則である不正着手、および時間切れが0件であることを確認し、直ちに[測定記録の形式](../README.md#測定記録)に沿って記録を保存する。
いずれかの対局段階やスモークテストで異常、拒否着手、不正着手、または時間切れが発生した場合は原因を調査し、本変更に起因する不具合であれば修正して計測をやり直し、解消できなければ計測中止とする。
続いて、持ち時間10秒と1手0.1秒加算の短時間対局であるSTCを最大3,000ペアまで実行して記録する。
判定が`H1`または上限の3,000ペア到達時の対数尤度比であるLLRが0以上の保留状態`pending`であれば、持ち時間60秒と1手0.2秒加算の長時間対局であるLTCへ進む。
LLRは対立仮説`H1`と帰無仮説`H0`のもっともらしさの比を対数で表した統計量であり、0以上は候補側が基準側に対して非劣性の向きにあることを示す。
LTCのシードは、延長後に必要なペア数を含めてもSTCと重ならないようSTCのシードに100,000を加算した値のように十分に大きく離す。
LTCが保留状態`pending`で終わった場合は、同じ実行ディレクトリに対して`--resume`と引き上げた`--target-pairs`を指定して対局を延長し、`H1`または`H0`で決着させる。
完了条件は、実施したスモークテスト、STC、および進んだ場合はLTCの測定記録が`docs/measurements/mcts-repetition-approximation/`に保存され、各段階の停止規則に従い採否が確定することである。

### フェーズ3: 仕様の移し替えと凍結または棄却時の巻き戻し

LTCの非劣性検定が帰無仮説`H0`ではなく`H1`で決着し、かつ異常件数、時間切れ、不正着手、および拒否着手が0件であれば許容差10 Eloの非劣性を根拠に採用とする。
採用時は、変更後の仕様を英語の公開文書コメントであるrustdocと内部コメントへ整え、[審判による裁定を優先するADR](../../adr/archive/adjudicate-mcts-leaves-by-the-referee-before-the-repetition-approximation.md)と必要に応じて[VerboseMoveStatsのADR](../../adr/print-pv-mcts-root-move-statistics-once-at-the-end-of-search-through-verbosemovestats.md)を新しいADRで置き換えたうえで、本設計書を完了（採用）として`docs/plans/archived/`へ移して凍結する。
一方、STCまたはLTCで帰無仮説`H0`により棄却されたか、STCの3,000ペア到達時のLLRが負となった場合は、[不採用の候補を戻す教訓](../../lessons/revert-rejected-candidates-before-merge.md)に従ってコード、テスト、および[USI拡張の手引き](../../guides/usi-extensions.md)の変更をすべて巻き戻し、測定記録だけを残して本設計書を完了（不採用）として凍結する。
なお、スモークテストや対局中に解消不能な不具合が生じて計測を中止した場合は中断として凍結する。
いずれの結末でも、`master`へのマージは利用者の明示の承認を得てから行う。

## 検証

単体テストは[テストの手引き](../../guides/testing-minase-rules.md)の「判断のある段で検査する」方針に従い、実ネットファイルや外部プロセスを使わない層1のユニットテストとして判断のある次の5つの段に配置する。

1. 葉を分類する`Driver`の段は`driver/tests.rs`で検証する。ここでは、探索経路上の2回目の出現と`history_before_root`との一致で`ApproximateRepetition(Win)`および同`Loss`が返ること、双方が攻撃するか攻撃しないときは`Draw { approximate: true }`になること、R1の厳密裁定における可逆手11手と12手の境界で11手目が近似となり4回出現後の12手目では一方だけの連続攻撃なら`Proven`に、双方非攻撃なら厳密な`Draw { approximate: false }`になることを確かめる。さらに、深さ上限未満では1手先の王駒捕獲の証明が反復近似より優先されること、作成と再訪のいずれもネット評価要求を出さず訪問回数だけが1増えること、および反復帯の期待値を持っていた既存テストの期待値を更新することを検証する。
2. 探索木の証明伝播と整合検査の段は`tree/tests.rs`および`mcts/tests.rs`で検証する。ここでは、すべての子のうち1手が近似勝敗で残りが子側から見た厳密な勝ち、すなわち親から見れば負けである場合に親が負けと証明されていた従来の期待値を反転させ、未確定に留まることを確かめ、別の兄弟手に子側からの厳密な負けがあれば近似の兄弟があっても親が厳密な勝ちになること、`has_approximate_result()`が選ばれなかった兄弟側の近似でも真になることを確かめる。また、近似葉が未完了経路に載り仮想損失を伴う探索途中での`Tree::validate`の成功正例に加え、不正な親の証明、子辺や評価値を持つ近似葉、および符号誤りの逆伝播を`Tree::validate`がすべて拒否することを検証する。
3. 対局用MCTSの選択、停止、換算、および再利用の段は`engine/tests.rs`、`driver/tests.rs`、および小さな木を直接組む`puct`の単体テストで検証する。PUCT選択、最善手の順位付け、およびMultiPVの比較へ`ApproximateRepetition`の子が参加する検査は軽量な木を直接与えて行い、全枝が近似に達し得る木での`go nodes N`が`StopReason::NodeLimit`で終了し新規探索なら`nodes == N`かつ根の辺の訪問和が`N - 1`（再利用時は持ち越し分を加算）になる検査だけ最小の評価器を使う。さらに、尺度5,000で`Q = 0.0`を渡したときに`probability_to_score`が正確に`-28,999`、`Q = 1.0`で正確に`+28,999`を返すこと、ならびに別手順の獅子の往復手（1手で元の升へ戻れる移動を使う手順で同じ盤面鍵へ達し複数の辺が一致するため再利用を拒む手順）のテストで期待値が反復帯ではなく通常評価値になることを検証する。
4. 自己対局の探索予算、教師値、および投了抑止の段は`bin/minase/zero_selfplay/game/tests.rs`で検証する。Gumbelの最終手選択、`selected_value`、および投了抑止は小さな木を直接組んで検査し、予算`B`を与えた探索で直接の子が近似葉でも訪問数の和が`B`まで進み切る検査だけ最小の評価器を使う。あわせて、近似負けの訪問済み辺が除外されなくなることによる既存の未訪問選択テスト、近似証明の非投了テスト、および近似確定による古い価値上書きテストの3件を新しい契約へ更新し、近似の孫を持つ展開済みの子で`Edge::q()`が保たれることと未選択の枝の近似葉で投了が抑止されることを検証する。
5. 統計出力の契約の段は`move_stats/tests.rs`で検証する。共有関数である`move_stats::lines`を直接呼び出し、直接の子が`ApproximateRepetition(Loss)`なら`win repetition approximate`、同`Win`なら`loss repetition approximate`となりどちらも`value -`を保つこと、未確定の根や孫にだけ近似を含む展開済みの子は`none`となること、既存の近似引き分けが`draw approximate`を保つこと、および厳密な`Proven`から`approximate`の語が落ちることを検証する。

実装の各段階およびマージの前には、[テスト運用の手引き](../../guides/testing-operations.md#マージ前の検査)が定める全検査（`invariants`無効の`--workspace --lib --bins`を含む各フィーチャ構成でのClippy、全テスト、rustdocの警告検査、およびMSRV検査）を実行する。

```console
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --workspace --lib --bins -- -D warnings
cargo clippy -p minase --all-targets --features search-stats,tuning -- -D warnings
cargo clippy -p minase --all-targets --features embedded-pst-search -- -D warnings
cargo test --workspace
scripts/ci/run_feature_only_tests.sh
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps -p minase-core
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps -p minase
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps -p minase --lib --no-default-features
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps -p minase --lib --no-default-features --features embedded-pst-search
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps -p minase --features embedded-pst-search,search-stats
cargo test --doc -p minase-core
cargo test --doc -p minase
cargo test --doc -p minase --no-default-features
cargo test --doc -p minase --no-default-features --features embedded-pst-search
cargo test --doc -p minase --features embedded-pst-search,search-stats
scripts/ci/check_msrv.sh minase-core
scripts/ci/check_msrv.sh minase
python3 scripts/ci/check_doc_links.py
```

棋力測定は[棋力測定の手引き](../../guides/sprt.md)と[測定の実行スクリプト](../../measurements/mcts-search-gpu-speedup/mcts-search-gpu-speedup-bundle-stc/run-gate.sh)に沿い、STCとLTCを次の引数構成で実行する。

```console
cargo run --release --bin minase -- match run \
  --run-dir data/matches/mcts-repetition-approximation-stc --seed <STCシード> \
  --candidate commit:<新コミット> --baseline commit:<基準コミット> \
  --candidate-args "--search mcts" --baseline-args "--search mcts" \
  --candidate-option NnModel=<リポジトリ最上位の絶対パス>/data/nets/rl1-cycle-0032-u8f16.onnx \
  --candidate-option NnCpPerLogit=1072.6529541015625 \
  --candidate-option NnBatchSize=16 \
  --baseline-option NnModel=<リポジトリ最上位の絶対パス>/data/nets/rl1-cycle-0032-u8f16.onnx \
  --baseline-option NnCpPerLogit=1072.6529541015625 \
  --baseline-option NnBatchSize=16 \
  --rules JCSA --each time=10000+100 --concurrency 2 gsprt --elo0 -10 --elo1 0 --max-pairs 3000
```

LTCのコマンドでは、`--run-dir`を`data/matches/mcts-repetition-approximation-ltc`に替え、`--seed`へSTCのシードに100,000を加算したような3,000以上離れた未使用値を指定し、`--each time=60000+200`および`gsprt --elo0 -10 --elo1 0`を指定する。
なお、`VerboseMoveStats`の文言と探索木の変化により、`--search mcts`の`dev bench`が出力するノード数や結果列は一部の局面で変化し得るため、性能比較の基準には使わず動作確認として扱う。

## 完了条件

本設計書の完了条件は次の4項目であり、すべてを満たした時点で状態を完了または中断へ更新して凍結する。

1. 採用時の完了時点、および不採用で巻き戻す前の候補コミットにおいて、探索木、葉分類、評価値換算の上限処理、および統計表示の実装が完了し、定めた全5段のユニットテストに加え「検証」節に列挙したマージ前検査と`check_doc_links.py`がすべて通っている。
2. 実施した段階ごとに、スモークテストおよびSTC、さらにLTCへ進んだ場合はLTCの測定記録が`docs/measurements/mcts-repetition-approximation/`に保存されている。
3. 採用時はLTCの非劣性GSPRTで`decision: H1`かつ異常、時間切れ、不正着手、および拒否着手が0件であることを確かめ、不採用時は棄却条件への到達をもってコード、テスト、および[USI拡張の手引き](../../guides/usi-extensions.md)の変更を巻き戻している。
4. 採用時に限り変更後の仕様を英語rustdoc、コードコメント、手引き、および置換ADRへ移し終え、いずれの結末でも本設計書を凍結して`docs/plans/archived/`へ移動し、[ROADMAP.md](../../ROADMAP.md)と関連提案の状態表を更新している。

## 参考資料

- [中将棋統合競技規則案（第31条 R1）](../../rules/chu-shogi.md)
- [Leela Chess Zeroから移せる工夫の提案](../../proposals/lc0-transfer-candidates.md)
- [AlphaZero型探索の棋力差の提案](../../proposals/alphazero-strength-gap.md)
- [3回目の強化学習の設計書](../alphazero-rl-3.md)
- [MCTS反復近似の出現頻度と探索木への影響の診断（2026年12月5日）](../../measurements/adhoc/mcts-repetition-approximation-20261205.md)
- [GPU高速化のスモークテスト記録](../../measurements/mcts-search-gpu-speedup/mcts-search-gpu-speedup-bundle-smoke.md)
- [GPU高速化のSTC測定記録](../../measurements/mcts-search-gpu-speedup/mcts-search-gpu-speedup-bundle-stc.md)
- [lc0の探索調査メモ](../../research/lc0-transfer/search.md)（[LeelaChessZero/lc0](https://github.com/LeelaChessZero/lc0)のコミット`bf15d558e178aa6415e40ab476bd1a3617828f1f`、DeepLearningShogiのコミット`a9e7e5f69a29be090578f786629c2a18e3bd7b8f`）
- [探索内の反復の扱いに関する既存実装の調査メモ](../../research/search-repetition-prior-art.md)（dlshogiのコミット`24b2065`、Pikafishのコミット`6a59ee2`、ElephantEyeのコミット`a3e6890`）
- [審判層による裁定を反復の近似より先に行うADR](../../adr/archive/adjudicate-mcts-leaves-by-the-referee-before-the-repetition-approximation.md)
- [GSPRTの対立仮説を10 Eloに置くADR](../../adr/set-gsprt-h1-to-10-elo-and-judge-non-improving-changes-by-noninferiority.md)
- [棋力測定の手引き](../../guides/sprt.md)
- [テストの手引き](../../guides/testing-minase-rules.md)
- [USI拡張の手引き](../../guides/usi-extensions.md)
- [隣接シードで対局が重複する教訓](../../lessons/derive-seed-adjacent-collision.md)
- [不採用の比較候補はマージの前に戻し、採用候補との差分を確かめる教訓](../../lessons/revert-rejected-candidates-before-merge.md)
