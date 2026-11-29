# 対局用PV-MCTSの葉収集、バッチ推論、およびNNキャッシュの高速化の設計書

## 先に読む要約

方策と価値を用いるモンテカルロ木探索の対局用PV-MCTS（Policy-Value Monte Carlo Tree Search）について、同期停止型の葉収集と推論ループを見直し、1手あたりの実質探索ノード数と時間管理の安定性を高める。
[ボトルネック調査報告](../audits/gpu-computation-bottlenecks-2026-11-28.md)の実測では、RTX 3060 Ti上のTensorRTによるFP16（半精度浮動小数点数）推論がバッチ幅16ですでにピーク性能7,728.0局面毎秒の93%に達する一方、既定バッチ幅256では`OnnxEvaluator::evaluate`が完了するまで探索駆動部`Driver`が停止している。
本計画ではまず1手の詳細内訳と評価重複率の計測基盤を整備したうえで、自己対局の生成器に入っている有界NN出力キャッシュとバッチ内重複排除を対局用の推論器にも有効にし、さらにバッチ幅の再選定と先行チェスエンジンLeela Chess Zeroの`lc0`および将棋エンジン`dlshogi`に倣う衝突予算と平均行動価値Qを変えないQ値中立仮想訪問を比較検証する。
ここでNNはニューラルネットワークを指す。
次に、`LeafKind::New`到達時に`Driver::classify_child`が行う完全な`Game`状態（千日手履歴と裁定を含む）の根からの再生を軽量化し、あわせて特徴符号化を`OnnxEvaluator::evaluate`の外へ切り出す。
そのうえで、`Driver`専有の探索スレッドと`OnnxEvaluator`専有の推論スレッドを二重バッファおよびチャネルで分離する非同期バッチ化（out-of-order batching）を構築し、5種の`StopReason`と評価エラーおよび木証明を含む全終了経路で`Driver::assert_finished`契約を破らない一回限りの完了と取消のプロトコルを定義する。
探索における葉の振り分けや予約規則を変える各変更は、まず速度と固定ノード数の診断で選別し、選別を通った変更をまとめた1つの候補を、基準エンジンに対する逐次確率比検定SPRT（Sequential Probability Ratio Test）の対局で判定して採否を決める。

## 状態

進行中。2026年11月28日に起案し、2026年11月29日に着手した。
フェーズ1〜4の実装と速度の選別は終わった。
[フェーズ1の計測](../measurements/mcts-search-gpu-speedup/mcts-search-gpu-speedup-profile.md)では、STCの1手の時間の91〜93%がネットの実行で、推論に送った局面の16〜18%は同じ対局で既に推論した局面だった。
選別を通ったのは、葉の収集の段階のNNキャッシュ（[測定](../measurements/mcts-search-gpu-speedup/mcts-search-gpu-speedup-cache-batch.md)、STCの再生でバッチの上限256の毎秒のシミュレーション数が+38%）と、推論と葉の収集の重ね合わせ（[測定](../measurements/mcts-search-gpu-speedup/mcts-search-gpu-speedup-pipeline.md)、約+2%）であり、符号化の分離は重ね合わせの前提として入れた。
衝突の予算とQを動かさない仮想訪問（[測定](../measurements/mcts-search-gpu-speedup/mcts-search-gpu-speedup-collision.md)）、経路の再生の軽量化（[測定](../measurements/mcts-search-gpu-speedup/mcts-search-gpu-speedup-replay.md)）、およびバッチの上限の既定値の変更は採らなかった。
まとめた候補は[スモークテスト](../measurements/mcts-search-gpu-speedup/mcts-search-gpu-speedup-bundle-smoke.md)で時間切れと異常が0件だった。
2回目の強化学習のネットどうしと既定の`NnBatchSize` 256ではSTCの対局がほとんど反復の引き分けに終わるので、段階ゲートは、利用者の決定に従って1回目の強化学習のサイクル32のネットを現行の形式に書き換えたものと規則JCSAを使い、過去のMCTSどうしの測定と同じ`NnBatchSize` 16で行う。
2026年11月29日17時44分に、着手前のmasterを基準とするSTCのGSPRT（測定名`mcts-search-gpu-speedup-bundle-stc`）を始めた。
次の一手は、STCの判定を待ち、`H1`ならLTCへ進むことである。

## 目的

この設計書の目的は、USIおよび外部対戦パスを含む通常対局探索におけるPV-MCTSの単位時間あたり探索ノード数と持ち時間制御の正確さを高め、同一持ち時間かつ同一GPU環境下での実戦棋力を向上させることにある。

具体的には、バッチ幅と衝突制御をハードウェア飽和特性へ適合させるとともに、重複推論のキャッシュ化、盤面経路再生の軽量化、およびGPU推論とCPU探索のオーバーラップ実行を通じて計算機の遊休時間を削減する。

## 適用範囲

本計画の対象は、`crates/minase/src/search/mcts/`配下の`engine.rs`、`driver.rs`、`tree.rs`、および`puct.rs`を含む探索制御と、`crates/minase/src/nn/`配下の`onnx.rs`、`encoding.rs`、および`evaluator.rs`を含む対局推論境界である。

一方で、`crates/minase/src/bin/minase/zero_selfplay/`とPyTorch製学習器は[AlphaZero型探索の学習器と自己対局生成のGPU実行の高速化の設計書](archived/alphazero-rl-gpu-speedup.md)へ分離する。
さらに`crates/minase`全体の`unsafe_code = "forbid"`制約およびPUCT（Predictor Upper Confidence Trees）定数自体の数値最適化は変更対象から外し、定数調整は[PUCTの係数と方策の温度をSPSAで調整する設計書](mcts-puct-spsa.md)で扱う。

## 依存関係

設計および実装は、以下の既存規約と提案文書を出発点とする。
ここでADRはArchitecture Decision Record（アーキテクチャ決定記録）を指す。

- 木構造と仮想損失の枠組みは[仮想損失バッチ付きPUCTによるMCTS探索のADR](../adr/search-mcts-games-by-puct-with-virtual-loss-batches.md)に従う。
- GPUとCPU間の推論境界では、[ピン留めメモリのuint8入力とパック済みFP16方策によるZero推論テンソル交換のADR](../adr/exchange-zero-inference-tensors-as-uint8-inputs-and-packed-fp16-policies-in-pinned-memory.md)と`unsafe_code = "forbid"`制約（[GPU学習器コードにのみunsafeを許可するADR](../adr/allow-unsafe-only-in-the-trainer-gpu-code.md)）を維持する。
- 本設計書は[Leela Chess Zeroから移せる工夫の提案](../proposals/lc0-transfer-candidates.md)の4項目および[AlphaZero型探索の棋力差の提案](../proposals/alphazero-strength-gap.md)の3項目を統合して実現する。
前者から引き継ぐ項目は第1に実戦のバッチ幅の選び直しと1手の時間の内訳の計測、第2にNN評価の重複の計数と対局用のNNキャッシュおよびバッチ内の重複の除去、第3にQを動かさない仮想訪問と木が大きいときだけの衝突の予算、第4にNNの推論の間に次の葉を集める重ね合わせと推論器が空いたときの早期の送信である。
後者から引き継ぐ項目は、経路の再生を軽くすること、推論と木の処理を重ね合わせること、およびNNキャッシュである。
- 先行エンジン比較の根拠として[lc0探索調査メモ](../research/lc0-transfer/search.md)および[棋力差探索調査メモ](../research/alphazero-strength-gap/search.md)を参照する。

## 設計判断

### バッチ幅、衝突予算（collision budget）、およびQ値中立仮想訪問virtual visitと先行実装比較

[lc0探索調査メモ](../research/lc0-transfer/search.md)に確認されたとおり、`lc0`のコードは小バッチ最適化のプルリクエストPR `#1532`、木規模に応じた衝突予算拡大関数`CalculateCollisionsLeft`を導入したPR `#1540`、推論器空き時の早期送信を導入したPR `#1503`、バッチ内重複排除のPR `#2417`、および探索項分母のみで進行中訪問数を数えて平均行動価値Qを下げない`GetNStarted()`を備える。
これに対して`dlshogi`および現行の`minase`は、仮想損失を訪問回数とQ値の分母双方へ加算しており（`puct.rs` 94〜99行目）、かつ`engine.rs`の`run_inner`が最初の`Step::Collision`で即座にバッチ収集を打ち切るため、既定バッチ幅256が衝突で細切れに割れるか逆に長大バッチで`timed_batch_size`の時間残余見積もり誤差を拡大させる。

そこでフェーズ1では1手の時間を木の持ち越し準備、葉収集と盤面再生、特徴符号化、GPU推論、逆伝播、および最善手構築に分けて実測し、`HardLimit`や衝突発生頻度を定量化する。
そのうえで、バッチ幅再選定、`CalculateCollisionsLeft`型の衝突予算、および`GetNStarted()`型のQ中立予約を別々のコミットの候補として実装し、速度で選別する。

選別の結果、どれも採らなかった。
NNキャッシュを入れた後も、STCの再生ではバッチの上限が大きいほど速く、既定の256が最も速かったので、既定値は変えない。
衝突の予算は、上限256の平均バッチを102から141へ増やしたが、GPUの推論の速さはバッチ100と140でほとんど変わらず、毎秒のシミュレーション数の増加（+2.6%）は測定の揺れ（約4%）を超えなかった。
Q中立の仮想訪問は、評価待ちの経路のQを下げないので同じ経路への衝突が増えてバッチが小さくなり、NNキャッシュの当たりも減って、上限64で8%、256で24%遅くなった。
lc0は衝突の予算と仮想訪問を組み合わせて使うが、minaseの選択式と中将棋の探索では、dlshogiと同じくQの分母にも仮想損失を入れる方式のほうが速い。

### 盤面経路再生の軽量化とGame状態の保持

`driver.rs`の`classify_child`（346行目）は`LeafKind::New`の葉に対してのみ呼び出され、`self.snapshot.game().clone()`に対して経路上の全着手を順番に適用し、`Game::play`の終局裁定、千日手の反復キー履歴`repetition_key`、および3手以内詰み判定を維持したうえで`Position`と合法手を組み立てている。

したがって、単に`Position`の差し替え戻しスタックだけを導入しても、`Game`が保持する反復履歴と裁定状態が脱落してしまい正しく代替できない。
本設計書では、既定256 MiBの探索木メモリ予算を圧迫して大容量木が溢れる弊害をなくすため全節点に盤面を保持する方式は採らず、`Game`状態全体を保ったまま`LeafKind::New`1回あたりの再生長さを圧縮する方式を比べる。

再生の内訳を測ると、`Game::play`が約50%、葉の合法手の生成が約38%、`Game`の複製は約2%であり、経路の着手の55%は直前に再生した経路と共通していた。
共通する接頭辞の`Game`を再利用する版は、審判層と同じ裁定を保ったが、推論と収集を重ね合わせた版の上では`bench`を速くせず（中央値で2〜3%遅い）、採らなかった。
合法手の生成は葉ごとに要るので、再生から省ける時間は対局の時間の1%程度にとどまる。

### 探索側の有界NN出力キャッシュ（NN cache）、当たりの即時の逆伝播（out-of-order evaluation）、およびバッチ内重複除去

起案の時点では、ネットの出力を保持するキャッシュはどこにもなかった。
`crates/minase/src/nn/hash_evaluator.rs`の`HashEvaluator`は`bench`専用の無状態非暗号ハッシュ関数FNV-1a（Fowler-Noll-Vo hash function 1a）評価器であり、実モデル出力を保持しないので、キャッシュの実装母体には使わない。
その後、[AlphaZero型探索の学習器と自己対局生成のGPU実行の高速化](archived/alphazero-rl-gpu-speedup.md)が、自己対局の生成器のために、推論器`OnnxEvaluator`の中に有界のキャッシュとバッチ内の重複除去（`OnnxEvaluator::with_output_cache`、`crates/minase/src/nn/output_cache.rs`）を入れた。

このキャッシュを対局用の推論器でそのまま有効にすると、キャッシュに当たった局面もバッチの枠を使うので、バッチの行が減るだけで、小さいバッチではGPUの1回の推論の時間がほとんど変わらない。
さらに、符号化した22,896バイトの入力の全体をハッシュして照合する費用が加わる。
フェーズ2の測定では、ネットへ送る行は16%減ったが、`NnBatchSize` 16の毎秒のシミュレーション数は変わらず、符号化の時間の割合は1.3%から4.1%へ増えた。

そこで、対局ではlc0と同じく、葉を集める段階でキャッシュを引き、当たった葉はバッチの推論を待たずにその場で木へ反映し、バッチの枠には外れた葉だけを数える。
同じ収集の中で同じ局面を2度集めた場合は、1回だけネットへ送り、推論の後で両方へ同じ結果を反映する。
当たりと重複の処理は1回の収集でバッチ上限の2倍までとし、lc0の`MaxOutOfOrderEvalsFactor`（既定2.4）と同じく、当たりが続いて収集が終わらない事態を防ぐ。

キャッシュの鍵は、推論を依頼する局面`Position`と合法手の列の組であり、完全に一致したときだけ当たりとする。
同じ`Position`は同じ159面の入力（盤面、手番、および先獅子の升`lion_capture_square`）に符号化されるので、ネットの出力も同じである。
索引のハッシュは`Position`のZobristハッシュと合法手の列から計算し、入力の全体はハッシュしない。
中将棋には持ち駒がないので、鍵に持ち駒は要らない。
規則コードは鍵に入れないが、ネットの出力は入力だけで決まり、規則が変える合法手の集合は鍵に入るので、規則の違う局面に別の規則の出力を返すことはない。
キャッシュは推論器と同じ寿命で`Engine`が持ち、推論器はネットを替えると作り直されるので、モデルのSHA-256も鍵に入れる必要がない。
値は温度適用前の合法手のlogitと勝率であり、温度はキャッシュから読んだ後に掛けるので、`PolicyTemperature`を変えてもキャッシュの内容は正しいままである。
容量は項目の見積もりバイト数で制限し、古く追加した項目から捨てる方式を自己対局のキャッシュと共有する。
起案時に考えた、温度適用前のパック済みFP16の方策の行全体（16,108ラベル×2バイト）を保存する方式は、1項目が合法手のlogitだけを保存する方式の数十倍になり、同じ容量で持てる局面が減るので採らない。

### 特徴符号化の分離と二重バッファ非同期オーバーラップ（out-of-order batching）

現在の`engine.rs`は`select_leaf`の収集後に`OnnxEvaluator::evaluate`を呼び出しており、`OnnxEvaluator::evaluate`の内部でホスト側配列への特徴符号化`encode`（`onnx.rs` 367〜369行目）とGPU推論実行`run_binding`を一体で行っている。
したがって、GPUがバッチ`k`を推論している間に次のバッチ`k+1`の特徴符号化をCPU側で完了させるには、符号化処理を`OnnxEvaluator::evaluate`の同期境界から外側へ分離する必要がある。

そのうえで`unsafe_code = "forbid"`制約の下で、`Driver`を専有する探索スレッドと`OnnxEvaluator`を専有する推論スレッドを、`std::thread::scope`の中で容量1のチャネルと再利用可能な2面の入力バッファ（`Vec<u8>`）で接続する2段パイプラインを組む。
探索スレッドは、推論中のバッチの葉の仮想損失を残したまま次のバッチを集めて符号化し、推論の結果を反映してから次のバッチを送る。
入力のバッファと依頼の局面は所有権ごと推論スレッドへ渡して返してもらい、写しを作らない。

推論スレッドが空いたときに最大バッチ幅未満でも送る早期送信（`lc0`のPR `#1503`）は入れない。
送る時点が推論の完了の時刻に依存し、同じ評価器の出力に対しても探索の結果がスレッドの実行の順序で変わるので、ハッシュの評価器で探索の結果の一致を確かめる`bench`の回帰検出が使えなくなるからである。
さらに、作業機では探索スレッドが推論の結果を待つ時間がネットの実行時間の94〜99%であり（[測定](../measurements/mcts-search-gpu-speedup/mcts-search-gpu-speedup-pipeline.md)）、推論スレッドが葉の収集を待って空くことはほとんどないので、早期送信で得られる時間もない。

並列パイプライン導入にあたっては、全5種の停止理由`StopReason`（`DepthCompleted`、`NodeLimit`、`SoftLimit`、`HardLimit`、および`ExternalStop`）、`Step::Capacity`の扱い、評価器エラー、ワーカースレッド終了、根の勝敗確定、ならびにGPU推論実行中の外部停止割り込みに対する終了契約を厳密に定める。
`Step::Capacity`に到達した際は、有限探索では`NodeLimit`として探索を停止し、無期限探索では外部停止まで待機する。
具体的には、投入済みキューとインフライト中にあるすべての`EvaluationRequest`について、各葉が1回だけ`driver.evaluate`で反映されるか1回だけ`driver.cancel`で仮想損失を取り消されること（重複反映および取り消し漏れゼロ）を構造上保証し、時間とノード数の予算消費は確定評価済みとインフライト中の合計で管理する。
また、現行`engine.rs`の573行目では`assert_finished`が正常終了時のみ呼ばれているが、エラーや早期停止を含む試験検証ではパイプライン回収後に仮想損失の残存がないことも検査対象に加える。

## 実装フェーズ

### フェーズ1: 1手の時間内訳と重複率および衝突頻度の計測基盤

`engine.rs`に1手内の各区間時間（準備、葉収集と`Game`再生、特徴符号化、GPU推論、逆伝播、最善手選択）、実効バッチ幅分布、衝突停止回数、`HardLimit`停止割合、および重複局面割合を記録する軽量統計機能を加え、実戦に近い持ち時間設定での主要負荷を確定する。

### フェーズ2: バッチ内重複排除、有界NNキャッシュ、およびバッチ幅と衝突予算の再設計

温度適用前のlogitを保持する既存の有界NNキャッシュとバッチ内重複除去を対局用の推論器にも有効にし、キャッシュ有無およびバッチ幅（16、32、64、128、および256）の性能差を測定する。
あわせて衝突予算とQ中立仮想訪問を、実行時の切り替えではなく、それぞれ別のコミットの候補として実装し、速度と固定ノード数の診断で選別する。

### フェーズ3: 特徴符号化の分離とGame状態を保つ経路再生の軽量化

`encode`を`OnnxEvaluator::evaluate`から分離し、同時に`driver.rs`の`LeafKind::New`における`Game`再生を浅い枝のキャッシュや差分前進へ置き換えることで、3,200〜数万ノード探索時のCPU時間削減を測定する。

### フェーズ4: 二重バッファ非同期パイプラインと早期送信の統合

チャネルと二重入力バッファを用いた探索スレッドと推論スレッドの並列オーバーラップおよびアイドル時早期送信を実装する。
全5種の`StopReason`、評価エラー、根確定、および外部停止割り込み時の完全回収と取り消しを実装し、`features invariants`下の全不変条件テストを通過させたうえで、選別を通った変更をまとめた最終候補をSPRTの段階ゲートで判定する。

## 検証

検証は次の4水準で実施し、すべての変更は性能向上と棋力安全性の双方を満たした項目のみを採用する。

1. `cargo test -p minase --features invariants`を含む既存のMCTS単体およびエンジン結合テストに加え、GPU推論中の外部停止、評価エラー注入、根の早期証明、`Step::Capacity`の有限および無期限分岐、ならびにハッシュ衝突を含む境界試験ですべての`EvaluationRequest`が一回限り完了または`cancel`されることを検証する。
2. 800ノード、3,200ノード、および固定時間100〜500ミリ秒での1手内訳ベンチマークを実行し、バッチ充填率、有効キャッシュヒット率、CPUとGPUの重複率、および実効探索ノード数NPS（Nodes Per Second）の向上を記録する。
3. 短い秒読みおよび切れ負け近傍の持ち時間設定における高速検証対局で時間超過（Time Forfeit）がゼロであることを確かめる。
4. 探索における葉の振り分け、バッチ幅、衝突予算、仮想訪問、キャッシュ、または非同期順序を変える変更は、各段階では速度と固定ノード数の診断で選別し、選別を通った変更をまとめた1つの候補を、本計画の着手前のmasterを基準として、[棋力測定ガイド](../guides/sprt.md)の段階ゲート（STCとLTCのペンタノミアルGSPRT、H0はelo=0、H1はelo=10）で判定する。
候補ごとに個別のSPRTを行うと作業機のGPUを数週間以上占有するので、利用者の決定（2026年11月29日）により、まとめた候補の判定1回に絞った。
まとめた候補が`H0`となった場合は、変更を分けて原因を調べる。
同じノード数で同じ探索木を作る変更（経路の再生の軽量化、符号化の分離）は、棋力を変えないので、`bench`の出力の全行一致と速度で採否を決め、SPRTを行わない。

## 完了条件

- 対局用PV-MCTSの1手時間内訳、実効バッチ幅分布、および重複率が実測記録として可視化され、バッチ幅再選定、バッチ内重複排除、および有界NNキャッシュの有効性が実測データとSPRT結果で確定している。
- `Game`の裁定および千日手履歴を保った経路再生の軽量化と、`encode`分離後の二重バッファ非同期オーバーラップが`unsafe_code = "forbid"`制約と全終了経路の`invariants`検証を満たして実装されている。
- 採用された全変更の速度比較およびSTCとLTCのSPRT測定結果が`docs/measurements/`に保存され、棋力劣化がないことが証明されている。

## 参考資料

- [GPU計算ボトルネック調査報告](../audits/gpu-computation-bottlenecks-2026-11-28.md)
- [基礎測定記録（2026年11月28日）](../measurements/adhoc/gpu-bottlenecks-20261128.md)
- [Leela Chess Zeroから移せる工夫の提案](../proposals/lc0-transfer-candidates.md)
- [AlphaZero型探索の棋力差の提案](../proposals/alphazero-strength-gap.md)
- [lc0探索調査メモ](../research/lc0-transfer/search.md)
- [棋力差探索調査メモ](../research/alphazero-strength-gap/search.md)
- [PUCTの係数と方策の温度をSPSAで調整する設計書](mcts-puct-spsa.md)
- [仮想損失バッチ付きPUCTによるMCTS探索のADR](../adr/search-mcts-games-by-puct-with-virtual-loss-batches.md)
- [ピン留めメモリのuint8入力とパック済みFP16方策によるZero推論テンソル交換のADR](../adr/exchange-zero-inference-tensors-as-uint8-inputs-and-packed-fp16-policies-in-pinned-memory.md)
