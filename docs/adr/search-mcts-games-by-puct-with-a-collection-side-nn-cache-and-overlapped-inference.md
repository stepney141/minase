# MCTSの対局の探索は、dlshogiの式のPUCTと仮想損失によるバッチ評価で行い、葉を集める段階でNNキャッシュを引き、推論と次の葉の収集を重ねる

## ステータス

承認済み。決定日は2026年11月30日。

## コンテキスト

[仮想損失によるバッチ評価のADR](archive/search-mcts-games-by-puct-with-virtual-loss-batches.md)では、対局の探索をdlshogiの式のPUCTと仮想損失によるバッチ評価で行い、推論結果のキャッシュは頻度と効果を測るまで持たないと決めた。
[対局用PV-MCTSの高速化の設計書](../plans/archived/mcts-search-gpu-speedup.md)では、1手あたりの時間の内訳と推論の重複を測った。
作業機（GPUはRTX 3060 Ti）でSTCの対局記録を指し直すと、1手あたりの時間の91〜93%がニューラルネットワーク（以下、ネット）の実行であり、推論に送った局面の16〜18%は同じ対局で既に推論した局面と合法手の組だった（[計測](../measurements/mcts-search-gpu-speedup/mcts-search-gpu-speedup-profile.md)）。
重複の大半は、同じ探索の中で別の手順から同じ局面に達する合流だった。
一方、自己対局の生成器は、推論器`OnnxEvaluator`の中に、符号化した入力全体と方策ラベルの列を鍵とするキャッシュを既に持っていた（[自己対局のキャッシュのADR](reuse-network-outputs-per-thread-in-zero-self-play.md)）。

## 決定

[元のADR](archive/search-mcts-games-by-puct-with-virtual-loss-batches.md)の選択式、係数、仮想損失、最初の衝突で葉の収集を打ち切る規則、および持ち時間の配分は変えない。
葉を集める段階で、局面`Position`と合法手の列の組を鍵とする有界のNNキャッシュを引き、キャッシュに当たった葉はバッチを待たずにその場で木へ反映し、1回の収集で同じ局面が複数現れた場合は1回だけネットへ送る。キャッシュの当たりと重複した葉はバッチの枠を使わず、その数は1回の収集でバッチの上限の2倍までとする。
推論は専用のスレッドで行い、探索のスレッドはその間に次のバッチを集めて符号化する。推論中の収集も持ち時間の目安（soft）の時刻で打ち切り、バッチの幅を残り時間で抑えるのに使う1葉あたりの時間は探索をまたいで持ち越す。

## 検討した代案

自己対局の推論器の中のキャッシュをそのまま対局で使う案は採らなかった。
キャッシュに当たった局面もバッチの枠を使うので、実際に推論するバッチの行数が減るだけで、小さいバッチではGPUの推論時間がほとんど変わらず、22,896バイトの入力に対するハッシュと照合の費用が加わるためである。
STCの対局記録の指し直しで、毎秒のシミュレーション数はバッチの上限16で変わらず、256で+19%にとどまった。一方、葉の収集の段階でキャッシュを引く方式では、それぞれ+15%と+38%だった（[測定](../measurements/mcts-search-gpu-speedup/mcts-search-gpu-speedup-cache-batch.md)）。

温度を適用する前の方策の行全体（16,108ラベル）を保存する案は採らなかった。1項目あたりの大きさが合法手のlogitだけを保存する方式の数十倍になり、同じ容量で持てる局面が減るためである。

収集中の衝突を複数回許すlc0の`CalculateCollisionsLeft`による衝突の予算は採らなかった。
この方式ではバッチの上限256での平均バッチが102から141へ増えたが、GPUの推論の速さはバッチ100と140でほとんど変わらず、毎秒のシミュレーション数の増加（+2.6%）は同じ版どうしの測定の揺れ（約4%）を超えなかった（[測定](../measurements/mcts-search-gpu-speedup/mcts-search-gpu-speedup-collision.md)）。

lc0の`GetNStarted()`に倣い、評価待ちの訪問をQから外して探索項の分母にだけ数える仮想訪問は採らなかった。
評価待ちの経路のQを下げないので同じ経路への衝突が増えてバッチが小さくなり、NNキャッシュの当たりも減って、バッチの上限64で8%、256で24%遅くなった。

推論器が空いたときに部分的なバッチを送る早期送信（lc0のPR #1503）は採らなかった。
バッチを送る時点が推論の完了時刻に依存し、同じ評価器の出力でも探索結果が変わるので、ネットを使わないハッシュの評価器で探索結果の一致を確かめる`bench`の回帰検出が使えなくなる。
作業機では、探索のスレッドが推論の結果を待つ時間がネットの実行時間の94〜99%であり、推論のスレッドが収集を待って空く時間は小さいと考えられるが、推論のスレッド側の待ち時間は直接測っていない（[測定](../measurements/mcts-search-gpu-speedup/mcts-search-gpu-speedup-pipeline.md)）。

新しい葉ごとに根から経路を指し直す処理で、直前の経路と共通する接頭辞の対局状態を再利用する案は採らなかった。
審判層と同じ裁定を保ったが、推論と収集を重ねた版に適用すると`bench`が2〜3%遅くなった（[測定](../measurements/mcts-search-gpu-speedup/mcts-search-gpu-speedup-replay.md)）。

`NnBatchSize`の既定値256を変える案は採らなかった。NNキャッシュを入れた後も、STCの対局記録の指し直しではバッチの上限が大きいほど毎秒のシミュレーション数が多かった。

## 結果

STCの対局記録の指し直しで、毎秒のシミュレーション数はバッチの上限256で約40%、16で約17%増えた。
これらの変更をまとめた版は、利用者の決定（明確な棋力の低下がなければ速さを上げる変更を採る）に従い、着手前のmasterを基準とする非劣性の段階ゲート（H0はelo=−10、H1はelo=0）で判定し、[STC](../measurements/mcts-search-gpu-speedup/mcts-search-gpu-speedup-bundle-stc.md)（337ペア、得点率55.3%）と[LTC](../measurements/mcts-search-gpu-speedup/mcts-search-gpu-speedup-bundle-ltc.md)（175ペア、得点率62.3%）の双方で`H1`となった。
段階ゲートは1回目の強化学習のサイクル32のネットと`NnBatchSize` 16で行ったので、既定の256での棋力は、速さの測定と時間切れのスモークテスト（[記録](../measurements/mcts-search-gpu-speedup/mcts-search-gpu-speedup-bundle-smoke.md)）を根拠とする。
NNキャッシュは推論器と同じ寿命で128 MiBの容量を持ち、エンジンのプロセスの常駐メモリがその分増える。
推論のスレッドは探索ごとに`std::thread::scope`で立てて回収し、どの終了経路でも、集めた葉を1回だけ木へ反映するか、選択を取り消して仮想損失を戻す。
推論と収集を重ねたので、時間の予算の判定から次の判定までの間に収集が1回分増える。そのため、推論と並行する収集もsoftの時刻で打ち切る（[教訓](../lessons/time-check-collection-during-pipelined-inference.md)）。
`VerboseMoveStats`を有効にすると、時間の内訳、バッチ、キャッシュの当たり、および重複を数える`movestats profile`の行を出す。
実装は`crates/minase/src/search/mcts/`の`engine.rs`、`engine/batch.rs`、`profile.rs`、および`crates/minase/src/nn/output_cache.rs`にある。
