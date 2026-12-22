# MCTSは新しい節点を審判層の裁定と王駒捕獲で確定させ、2回目の出現による反復の近似は証明として伝播させない

## ステータス

承認済み。決定日は2026年12月22日。

## コンテキスト

モンテカルロ木探索（以下、MCTS）の新しい節点の扱いについて、[MCTSの葉を審判層で裁定してから反復の近似を適用する決定](archive/adjudicate-mcts-leaves-by-the-referee-before-the-repetition-approximation.md)は3つの規則を定めた。
探索木の駆動部が対局を管理する審判層`Game`の複製に根からの経路の着手を`Game::play`で適用して終局の裁定を得ること、引き分けの勝率を終局の理由によらず同じ値にすること、および終局でない葉で直近の出現からの1周による反復の近似を適用することである。
その後、[最後の王駒を取れる節点を1手の勝ちに確定させる決定](prove-mcts-nodes-whose-side-to-move-can-capture-the-last-royal.md)が審判層の裁定の直後に1手先の王駒の捕獲による証明を加え、[全部の規則コードで探索する決定](search-all-rule-codes-in-mcts-without-encoding-deferred-promotion.md)が成りの規則の制限を外した。

しかし従来の実装は、反復規則R1のもとで2回目の出現による近似の勝敗にも、審判層の厳密な裁定と同じ証明の構造体`Proof`を与え、近似であることを示す真偽値だけを添えていた。
規則R1では、捕獲や成りを含まない可逆手が12手以上続き、かつ同一局面が4回出現したときに、一方だけが連続して攻撃していればその側を負けとし、そうでなければ引き分けとする。
これに対し探索木の近似は、同一局面の2回目の出現で直近の出現から一方だけが連続して攻撃していれば、12手の条件を待たずに勝敗を返す。
探索木の逆伝播は子に`Proof`があるだけで親の勝敗を確定させるため、子の1つが子から見て近似の負けになれば親が勝ちと確定し、すべての応手が子から見て近似の勝ちになれば親が負けと確定して、兄弟手の除外や根の探索の早期終了を引き起こしていた。

この証明の伝播は、実際の探索でも指し手や探索回数を歪めていた。
2026年12月5日の[反復近似の出現頻度と探索木への影響の診断](../measurements/adhoc/mcts-repetition-approximation-20261205.md)では、保存した棋譜の再生で、根以外の内部節点が近似によって確定したことで、対局用MCTSが手を選ぶ式であるPUCTの最終の選択手が変わる局面が6,918局面中74件あった。
自己対局で教師データを作るGumbel AlphaZero探索でも、探索回数の予算を使い切る前に根が早期終了する局面が生じた。
なお、チェスのMCTSエンジンであるlc0は、探索中の2回目の出現を終端の引き分け値として扱っても、確定した上下界としては伝播させない（[lc0の探索調査メモ](../research/lc0-transfer/search.md)、[反復の既存実装の調査メモ](../research/search-repetition-prior-art.md)）。

エンジンの開発者は[反復の近似による勝敗を証明として扱わない変更の設計書](../plans/archived/mcts-repetition-approximation.md)で本変更を実装し、[スモークテスト](../measurements/mcts-repetition-approximation/mcts-repetition-approximation-smoke.md)と[STCの対局測定](../measurements/mcts-repetition-approximation/mcts-repetition-approximation-stc.md)で異常や明らかな棋力低下がないことを確かめたうえで、残りのSTCとLTCを省略して2026年12月22日に上記の葉を審判層で裁定する決定を置き換える本決定を採用した。

## 決定

MCTSの駆動部は、引き続き根の`Game`の複製に経路の着手を`Game::play`で適用して審判層の終局の裁定と合法手を得る。
終局でなければ、深さの上限未満での1手先の最後の王駒の捕獲、探索経路上または根より前の履歴との2回目の出現による反復の近似、および深さの上限の順で新しい葉を分類する。
引き分けの勝率を終局の理由によらず自己対局では`0.5`、通常対局では汎用通信規約であるUSIで引き分けの評価値を与えるオプション`DrawValue`から求める規則と、古い根の`Game`を指された手で進めた状態が新しい根の`Game`と一致し、かつ展開済みの節点へ一意にたどれるときにだけ部分木を持ち越す規則は維持する。

証明の構造体`Proof`は審判層の勝敗の裁定と1手先の最後の王駒の捕獲だけに限定して近似の真偽値を持たせず、2回目の出現で規則R1の一方だけの連続攻撃を検出した葉は未確定の`ApproximateRepetition(Outcome)`として表す。
`ApproximateRepetition`の葉は、作成時と再訪時にニューラルネットワーク（以下、ネット）による評価を要求せず、葉の手番側の勝ちに`1.0`、負けに`0.0`の固定の勝率を逆伝播し、`Node::has_approximate_result()`を通じて自己対局の投了を抑止するが、親への証明の伝播、PUCTで負けが確定した手を除く処理、および根の早期終了には参加させない。
あわせて、未確定の勝率を評価値へ変換する`probability_to_score`の出力は、通常の評価値の上限と下限である`±EVALUATION_LIMIT`（`±28,999`）で丸める。
根の候補手の統計を出すUSIオプション[`VerboseMoveStats`](print-pv-mcts-root-move-statistics-once-at-the-end-of-search-through-verbosemovestats.md)の`result`欄では、根の直接の子が`ApproximateRepetition`のときにだけ手数の距離を付けない`win repetition approximate`または`loss repetition approximate`を出し、2手目以降にだけ`ApproximateRepetition`の葉を含む未確定の手は`none`とする。

## 検討した代案

根の早期終了だけを止めて内部節点での証明の伝播を残す案は採らなかった。
[事前の再生診断](../measurements/adhoc/mcts-repetition-approximation-20261205.md)で選択手が変化した74局面は、すべて根自身ではなく内部節点が近似で確定したことに起因しており、根の特例だけでは探索木の歪みを解消できない。

lc0の自己対局と同様に、自己対局で2回目の出現による打ち切り自体を廃止する案は採らなかった。
中将棋では可逆手の往復で同じ局面へ戻る枝が多く、2回目の出現をそのまま展開すると循環する枝へのネットによる評価の要求が増えるからである。

既存の引き分け状態`NodeState::Draw`に勝率`0.0`または`1.0`を入れて規則R1の近似による勝敗を表す案は採らなかった。
この形では、探索木の不変条件の検査と`VerboseMoveStats`の出力で、引き分けと連続攻撃による勝敗を区別できなくなる。

通常対局の投了を判定するUSI層へ、反復の近似による投了を抑止するフラグを新しく渡す案は採らなかった。
未確定の近似による低い勝率は他の未確定の劣勢と区別する必要がなく、既存の投了判定`should_resign`の契約を単純に保てる。

`VerboseMoveStats`で2手目以降の`ApproximateRepetition`の葉の勝敗や仮の手数を根の候補手へ伝播して表示する案は採らなかった。
確定していない経路に手数を表示すると、厳密な証明の手数と区別がつかなくなるからである。

部分木の持ち越しのたびに深さの上限（256手）に達した葉を再分類する案も採らなかった。
実戦でほぼ到達しない深さ256手付近の葉のために持ち越しの処理を複雑にする利点がない。

審判層の部品を個別に呼び出して経路の再生を省く案と、駒枯れの引き分けだけを`0.5`に固定する案は、[置き換え前の決定](archive/adjudicate-mcts-leaves-by-the-referee-before-the-repetition-approximation.md)と同じ理由で引き続き採らない。

## 結果

MCTSの証明状態`NodeState::Proven`は規則上確定した勝敗だけを表すようになり、2回目の出現による近似を根拠に未確定の兄弟手を負け筋として除外したり、自己対局で探索予算を使い切る前に探索を早期終了したりすることがなくなる。
また、利用者が勝率を評価値へ換算するUSIオプション`NnCpPerLogit`に大きい値を設定した場合でも、未確定の評価値が反復による勝敗の専用帯や詰み帯へ入らない。

公開型`minase::search::mcts::tree::{Proof, NodeState, Child}`は`Proof::approximate`を削除して`ApproximateRepetition(Outcome)`を持つ定義へ変わる。
`VerboseMoveStats`とUSIの`bench`が出す`result`欄では、厳密な証明から`approximate`の語がなくなり、根の直接の子が`ApproximateRepetition`である手だけが距離なしで表示される。
同じ局面に至る別手順を合流させる探索グラフ（DAG）を将来検討するときに経路の再生の前提を見直す制約は、置き換え前の決定から変わらない。
実装は`crates/minase/src/search/mcts/tree.rs`、`crates/minase/src/search/mcts/tree/validate.rs`、`crates/minase/src/search/mcts/driver.rs`、および`crates/minase/src/search/mcts/move_stats.rs`にある。
