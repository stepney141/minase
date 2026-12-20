# 開発ロードマップ

本書は、minaseの各マイルストーンの状態と次の計画を一覧するダッシュボードである。
各マイルストーンの計画は plans/ 配下の設計書（完了時に凍結する）、仕様の正はコードとそのdocコメント、設計判断は [adr/](adr/README.md)、測定記録は measurements/、教訓は lessons/ であり（docs/ 全体の配置は [README.md](README.md)）、本書は状態表、現在地、および次期候補だけを保持する。状態表と現在地は追記せず、マイルストーンの完了時または待機理由の変化時に書き直す。
完了したマイルストーンの結論を現在地に書かない理由と、その結論に依存する項目の書き方は、[plans/README.md](plans/README.md#上書きの規則) が定める。

## マイルストーン状態表

| マイルストーン | 設計書 | 状態 | 完了日 |
|---|---|---|---|
| 合法手生成とmake/unmake | [plans/archived/movegen.md](plans/archived/movegen.md) | 完了（採用） | 2026年7月30日 |
| 指し手正準化 | [plans/archived/move-canonicalization.md](plans/archived/move-canonicalization.md) | 完了（採用） | 2026年7月31日 |
| 対局管理層と審判層 | [plans/archived/game-referee.md](plans/archived/game-referee.md) | 完了（採用） | 2026年8月1日 |
| ローカルルール13コードの実装 | [plans/archived/local-rules.md](plans/archived/local-rules.md) | 完了（採用） | 2026年8月2日 |
| 合法手生成器の総仕上げ | [plans/archived/movegen-hardening.md](plans/archived/movegen-hardening.md) | 完了（採用） | 2026年8月3日 |
| 審判ロジック再編とR0撤去 | [plans/archived/adjudication-refactor.md](plans/archived/adjudication-refactor.md) | 完了（採用） | 2026年8月9日 |
| ランダム対局検証ハーネス | [plans/archived/random-play.md](plans/archived/random-play.md) | 完了（採用） | 2026年8月10日 |
| プロトコル層 | [plans/archived/protocol-layer.md](plans/archived/protocol-layer.md) | 完了（採用） | 2026年8月10日 |
| src構成の整理 | [plans/archived/src-layout.md](plans/archived/src-layout.md) | 完了（採用） | 2026年8月10日 |
| ブラウザGUI向けUSI照会 | [plans/archived/browser-gui.md](plans/archived/browser-gui.md) | 完了（採用） | 2026年8月11日 |
| 対局ハーネスのバイナリ対戦化 | [plans/archived/match-harness.md](plans/archived/match-harness.md) | 完了（採用） | 2026年8月11日 |
| 直前局面生成器 | [plans/archived/predecessor-generator.md](plans/archived/predecessor-generator.md) | 完了（採用） | 2026年9月18日 |
| 探索部 | [plans/archived/search.md](plans/archived/search.md) | 完了（一部不採用） | 2026年8月22日 |
| 外部対局接続 | [plans/archived/engine-connectivity.md](plans/archived/engine-connectivity.md) | 完了（採用） | 2026年8月14日 |
| Lazy SMP | [plans/archived/lazy-smp.md](plans/archived/lazy-smp.md) | 完了（一部不採用） | 2026年8月23日 |
| テストスイートのspec-first再構築 | [plans/archived/spec-first-tests.md](plans/archived/spec-first-tests.md) | 完了（採用） | 2026年8月15日 |
| 評価関数 | [plans/archived/evaluation.md](plans/archived/evaluation.md) | 完了（一部不採用） | 2026年8月26日 |
| 規則集合の代数的データ型化 | [plans/archived/rules-type.md](plans/archived/rules-type.md) | 完了（採用） | 2026年8月25日 |
| Rust設計監査対応 | [plans/archived/rust-design-audit-remediation.md](plans/archived/rust-design-audit-remediation.md) | 完了（採用） | 2026年8月26日 |
| 評価関数の世代反復 | [plans/archived/evaluation-gen1.md](plans/archived/evaluation-gen1.md) | 完了（一部不採用） | 2026年8月29日 |
| 棋力測定ハーネス基盤の効率化 | [plans/archived/match-harness-efficiency.md](plans/archived/match-harness-efficiency.md) | 完了（採用） | 2026年8月28日 |
| 棋力測定の段階ゲート | [plans/archived/match-staged-gate.md](plans/archived/match-staged-gate.md) | 完了（採用） | 2026年9月1日 |
| 早期投了の導入判定 | [plans/match-early-resignation.md](plans/match-early-resignation.md) | 待機中 | ― |
| 棋力向上の段階計画 | [plans/strength-stages.md](plans/strength-stages.md) | 進行中 | ― |
| 棋力向上段階1 | [plans/archived/strength-stage1.md](plans/archived/strength-stage1.md) | 完了（一部不採用） | 2026年9月2日 |
| 棋力向上段階2 | [plans/archived/strength-stage2.md](plans/archived/strength-stage2.md) | 完了（採用） | 2026年9月4日 |
| 棋力測定の所要時間削減 | [plans/archived/match-cost-reduction.md](plans/archived/match-cost-reduction.md) | 完了（採用） | 2026年9月4日 |
| lishogi Bot接続 | [plans/lishogi-bot.md](plans/lishogi-bot.md) | 進行中 | ― |
| 棋力向上段階3 | [plans/archived/strength-stage3.md](plans/archived/strength-stage3.md) | 完了（一部不採用） | 2026年9月5日 |
| 棋力向上段階4 | [plans/archived/strength-stage4.md](plans/archived/strength-stage4.md) | 完了（一部不採用） | 2026年9月6日 |
| 棋力向上段階5 | [plans/archived/strength-stage5.md](plans/archived/strength-stage5.md) | 完了（一部不採用） | 2026年9月7日 |
| PSTの序中盤と終盤の補間 | [plans/archived/tapered-pst.md](plans/archived/tapered-pst.md) | 完了（採用） | 2026年9月8日 |
| HaChu対minaseの条件格子測定 | [plans/archived/hachu-condition-grid.md](plans/archived/hachu-condition-grid.md) | 完了（採用） | 2026年9月9日 |
| Factorization Machineによる2駒関係評価 | [plans/archived/factorization-machine.md](plans/archived/factorization-machine.md) | 完了（不採用） | 2026年9月9日 |
| 棋力向上段階6 | [plans/archived/strength-stage6.md](plans/archived/strength-stage6.md) | 完了（一部不採用） | 2026年9月12日 |
| 棋力向上段階7 | [plans/archived/strength-stage7.md](plans/archived/strength-stage7.md) | 完了（一部不採用） | 2026年9月14日 |
| 合法手生成と利き計算の高速化 | [plans/archived/movegen-speedup.md](plans/archived/movegen-speedup.md) | 完了（一部不採用） | 2026年9月15日 |
| 合法手生成と利き計算の高速化（第2期） | [plans/archived/movegen-speedup-2.md](plans/archived/movegen-speedup-2.md) | 完了（一部不採用） | 2026年9月17日 |
| 合法手生成、利き計算、およびNNUEの後段の高速化（第3期） | [plans/archived/movegen-speedup-3.md](plans/archived/movegen-speedup-3.md) | 完了（一部不採用） | 2026年11月27日 |
| 棋力向上段階8（前向き枝刈りの第3層） | [plans/archived/strength-stage8.md](plans/archived/strength-stage8.md) | 完了（一部不採用） | 2026年9月21日 |
| 持ち時間の効率的な使用（issue #7） | [plans/archived/time-management-efficiency.md](plans/archived/time-management-efficiency.md) | 完了（一部不採用） | 2026年9月18日 |
| USI先読み（ponder） | [plans/archived/ponder.md](plans/archived/ponder.md) | 完了（採用） | 2026年9月21日 |
| 棋力向上段階9（利きの土台、教師データの改善、王の安全度と利きに基づく評価特徴） | [plans/archived/strength-stage9.md](plans/archived/strength-stage9.md) | 完了（一部不採用） | 2026年9月23日 |
| SPSAによる探索係数と時間管理係数の調整 | [plans/archived/spsa.md](plans/archived/spsa.md) | 完了（採用） | 2026年9月25日 |
| 先読み教師値（将来の探索値の幾何加重平均） | [plans/archived/lookahead-teacher.md](plans/archived/lookahead-teacher.md) | 完了（一部不採用） | 2026年9月23日 |
| SPSAの調整結果をソースへ反映するコマンド | [plans/archived/spsa-apply.md](plans/archived/spsa-apply.md) | 完了（採用） | 2026年9月22日 |
| 探索部の反復負け回避と反復禁止 | [plans/archived/search-repetition.md](plans/archived/search-repetition.md) | 完了（採用） | 2026年10月15日 |
| 不採用だった探索部の改良のSPSAによる再調整（issue #10） | [plans/archived/search-revival-spsa.md](plans/archived/search-revival-spsa.md) | 完了（採用） | 2026年10月4日 |
| AlphaZero型探索と深層強化学習の統括 | [plans/alphazero.md](plans/alphazero.md) | 進行中 | |
| AlphaZero型探索の実行環境と実現性の実測 | [plans/archived/alphazero-environment.md](plans/archived/alphazero-environment.md) | 完了（採用） | 2026年10月27日 |
| AlphaZero型探索のネットの入出力と推論 | [plans/archived/alphazero-network.md](plans/archived/alphazero-network.md) | 完了（採用） | 2026年10月27日 |
| 探索方式の共存とMCTS | [plans/archived/alphazero-mcts.md](plans/archived/alphazero-mcts.md) | 完了（採用） | 2026年10月27日 |
| AlphaZero型探索の自己対局生成器 | [plans/archived/alphazero-selfplay.md](plans/archived/alphazero-selfplay.md) | 完了（採用） | 2026年10月27日 |
| AlphaZero型探索の学習器 | [plans/archived/alphazero-trainer.md](plans/archived/alphazero-trainer.md) | 完了（採用） | 2026年10月28日 |
| AlphaZero型探索の強化学習の実行 | [plans/archived/alphazero-rl.md](plans/archived/alphazero-rl.md) | 中断 | 2026年11月9日 |
| AlphaZero型探索の強化学習の2回目の実行の準備 | [plans/archived/alphazero-rl-2-prep.md](plans/archived/alphazero-rl-2-prep.md) | 完了（採用） | 2026年11月10日 |
| AlphaZero型探索の強化学習の2回目の実行 | [plans/alphazero-rl-2.md](plans/alphazero-rl-2.md) | 進行中 | |
| 学習済みネットを拡張して行う3回目の強化学習 | [plans/alphazero-rl-3.md](plans/alphazero-rl-3.md) | 起案 | |
| 対局用MCTSを全部の規則コードで探索できるようにする | [plans/archived/mcts-rule-codes.md](plans/archived/mcts-rule-codes.md) | 完了（採用） | 2026年11月13日 |
| AlphaZero型探索の強さを測る固定の相手 | [plans/archived/mcts-fixed-opponents.md](plans/archived/mcts-fixed-opponents.md) | 完了（採用） | 2026年11月14日 |
| AlphaZero型探索のネットを診断する固定の検証用データ | [plans/archived/zero-validation-games.md](plans/archived/zero-validation-games.md) | 完了（採用） | 2026年11月15日 |
| AlphaZero型探索の学習レシピを先行実装に揃える | [plans/archived/zero-recipe-precedents.md](plans/archived/zero-recipe-precedents.md) | 完了（採用） | 2026年11月16日 |
| 対局用MCTSのPUCTの係数と方策の温度のSPSAによる調整 | [plans/mcts-puct-spsa.md](plans/mcts-puct-spsa.md) | 起案 | |
| 学習の系列の記録と進捗図 | [plans/archived/training-series-records.md](plans/archived/training-series-records.md) | 完了（採用） | 2026年11月16日 |
| AlphaZero型探索の学習と自己対局生成の複数GPU化 | [plans/archived/alphazero-multi-gpu.md](plans/archived/alphazero-multi-gpu.md) | 完了（採用） | 2026年11月11日 |
| AlphaZero型探索の推論で、ホストとGPUの間の転送を減らす | [plans/archived/alphazero-inference-transfer.md](plans/archived/alphazero-inference-transfer.md) | 完了（採用） | 2026年11月11日 |
| 開発環境とvast.aiの機械の実行環境を、1つのDockerイメージで用意する | [plans/archived/docker-environment.md](plans/archived/docker-environment.md) | 完了（一部不採用） | 2026年11月13日 |
| AlphaZero型探索の推論で、終了処理での異常終了をなくす | [plans/archived/alphazero-teardown-abort.md](plans/archived/alphazero-teardown-abort.md) | 完了（採用） | 2026年11月11日 |
| AlphaZero型探索の監査対応 | [plans/archived/alphazero-audit-remediation.md](plans/archived/alphazero-audit-remediation.md) | 完了（採用） | 2026年10月28日 |
| AlphaZero型探索の強化学習の再出発に向けた学習技法の導入 | [plans/archived/alphazero-restart-techniques.md](plans/archived/alphazero-restart-techniques.md) | 完了（採用） | 2026年10月31日 |
| 棋力向上段階12（探索の小改良と表の寿命） | [plans/archived/strength-stage12.md](plans/archived/strength-stage12.md) | 完了（不採用） | 2026年9月28日 |
| USI投了（issue #6） | [plans/archived/usi-resignation.md](plans/archived/usi-resignation.md) | 完了（採用） | 2026年9月25日 |
| SPSAの摂動幅と学習率の較正 | [plans/archived/spsa-gain-calibration.md](plans/archived/spsa-gain-calibration.md) | 完了（採用） | 2026年9月26日 |
| 教師の混合比λ=1.0（探索値だけの教師） | [plans/archived/teacher-mixing-ratio.md](plans/archived/teacher-mixing-ratio.md) | 完了（不採用） | 2026年9月26日 |
| 探索局面を用いた評価関数の学習 | [plans/archived/search-aware-evaluation.md](plans/archived/search-aware-evaluation.md) | 完了（不採用） | 2026年9月26日 |
| 相対位置の局所2駒関係による評価の補正 | [plans/archived/relative-pair-eval.md](plans/archived/relative-pair-eval.md) | 完了（一部不採用） | 2026年9月26日 |
| Athénanによる評価関数の強化学習と対局探索 | [plans/athenan.md](plans/athenan.md) | 起案 | |
| 静止探索の出力を学ぶPSTの学習 | [plans/archived/qsearch-output-training.md](plans/archived/qsearch-output-training.md) | 完了（不採用） | 2026年9月30日 |
| 浅い探索の手の順位を学ぶ損失 | [plans/archived/rank-loss-training.md](plans/archived/rank-loss-training.md) | 完了（不採用） | 2026年10月1日 |
| 残存誤りに対応する関係補正項 | [plans/archived/relational-correction.md](plans/archived/relational-correction.md) | 完了（不採用） | 2026年10月2日 |
| デバッグ機能の整備 | [plans/archived/debugging-tools.md](plans/archived/debugging-tools.md) | 完了（採用） | 2026年9月27日 |
| 探索部の不具合修正 | [plans/archived/search-bug-fixes.md](plans/archived/search-bug-fixes.md) | 完了（一部不採用） | 2026年9月29日 |
| 評価関数の候補と探索係数の共適応の検証 | [plans/archived/eval-search-coadaptation.md](plans/archived/eval-search-coadaptation.md) | 完了（一部不採用） | 2026年10月5日 |
| 補正1/4のFMの現行PSTへの再学習 | [plans/archived/fm-quarter-current-pst.md](plans/archived/fm-quarter-current-pst.md) | 完了（一部不採用） | 2026年10月7日 |
| 採用PSTの追加学習のエポック数の延長 | [plans/archived/pst-longer-training.md](plans/archived/pst-longer-training.md) | 完了（採用） | 2026年10月6日 |
| 世代3の教師データによるPSTの再学習とデータ半分割の診断 | [plans/archived/pst-gen3.md](plans/archived/pst-gen3.md) | 完了（採用） | 2026年10月3日 |
| 探索部と評価関数のモジュール再編 | [plans/archived/search-eval-layout.md](plans/archived/search-eval-layout.md) | 完了（採用） | 2026年9月26日 |
| 中核モジュールの再編 | [plans/archived/core-layout.md](plans/archived/core-layout.md) | 完了（採用） | 2026年9月27日 |
| 実行ファイルと対局ハーネスのモジュール再編 | [plans/archived/bin-harness-layout.md](plans/archived/bin-harness-layout.md) | 完了（採用） | 2026年9月27日 |
| 学習ツールの再編 | [plans/archived/train-tools-layout.md](plans/archived/train-tools-layout.md) | 完了（採用） | 2026年10月3日 |
| 勝率尺度の1定数化と教師の尺度補正係数の明示（Kの改名） | [plans/archived/win-rate-scale.md](plans/archived/win-rate-scale.md) | 完了（採用） | 2026年10月16日 |
| ライブラリとエンジンのcrate分割 | [plans/archived/crate-split.md](plans/archived/crate-split.md) | 完了（採用） | 2026年10月4日 |
| 補助ツールのサブコマンド化 | [plans/archived/cli-subcommands.md](plans/archived/cli-subcommands.md) | 完了（採用） | 2026年10月5日 |
| 測定の再開条件の簡素化 | [plans/archived/match-resume-simplification.md](plans/archived/match-resume-simplification.md) | 完了（採用） | 2026年10月5日 |
| PSTとFMの同時学習 | [plans/archived/pst-fm-joint-training.md](plans/archived/pst-fm-joint-training.md) | 完了（不採用） | 2026年10月8日 |
| FMの補正の倍率のSPSAによる調整 | [plans/archived/fm-scale-spsa.md](plans/archived/fm-scale-spsa.md) | 完了（採用） | 2026年10月8日 |
| 秒読みつき時計での持ち時間と秒読みの活用 | [plans/archived/byoyomi-time-usage.md](plans/archived/byoyomi-time-usage.md) | 完了（一部不採用） | 2026年10月23日 |
| NNUEの共通土台と初代のネットによるPST＋FMの完全代替 | [plans/archived/nnue-replacement.md](plans/archived/nnue-replacement.md) | 完了（採用） | 2026年10月12日 |
| 手の順序付けの改善 | [plans/archived/move-ordering.md](plans/archived/move-ordering.md) | 完了（採用） | 2026年10月10日 |
| 詰み探索（df-pn） | [plans/archived/mate-search.md](plans/archived/mate-search.md) | 完了（採用） | 2026年12月10日 |
| Rust製NNUE学習器（GPU） | [plans/archived/nnue-trainer-rust.md](plans/archived/nnue-trainer-rust.md) | 完了（採用） | 2026年10月12日 |
| NNUE学習器の学習率スケジュール | [plans/archived/nnue-lr-schedule.md](plans/archived/nnue-lr-schedule.md) | 完了（採用） | 2026年10月16日 |
| NNUEの隠れ層と位相補間の出力 | [plans/archived/nnue-hidden-layer.md](plans/archived/nnue-hidden-layer.md) | 完了（一部不採用） | 2026年10月16日 |
| Python学習器のRustへの移植と撤去 | [plans/archived/python-trainer-retirement.md](plans/archived/python-trainer-retirement.md) | 完了（採用） | 2026年10月13日 |
| ファイル形式の整理と形式の仕様の整備 | [plans/archived/file-format-consolidation.md](plans/archived/file-format-consolidation.md) | 完了（採用） | 2026年10月13日 |
| 教師データ形式の統一 | [plans/archived/unified-teacher-format.md](plans/archived/unified-teacher-format.md) | 完了（採用） | 2026年10月14日 |
| メモリより大きい教師データの一様シャッフル | [plans/archived/out-of-core-shuffle.md](plans/archived/out-of-core-shuffle.md) | 完了（採用） | 2026年10月17日 |
| 引き分けの評価値の設定（DrawValue） | [plans/archived/draw-value.md](plans/archived/draw-value.md) | 完了（採用） | 2026年10月23日 |
| vast.aiでの教師生成 | [plans/archived/vast-selfplay.md](plans/archived/vast-selfplay.md) | 中断 | 2026年11月14日 |
| 探索の関数形の見直しの統括 | [plans/archived/search-forms.md](plans/archived/search-forms.md) | 完了（採用） | 2026年10月23日 |
| 探索の枝刈りとLMRの関数形の見直し | [plans/archived/search-pruning-forms.md](plans/archived/search-pruning-forms.md) | 完了（採用） | 2026年10月18日 |
| 浅い前向き枝刈りの深さと対象の拡張 | [plans/archived/shallow-pruning-extensions.md](plans/archived/shallow-pruning-extensions.md) | 完了（採用） | 2026年10月19日 |
| historyの更新量の形とcontinuation history | [plans/archived/history-forms.md](plans/archived/history-forms.md) | 完了（採用） | 2026年10月20日 |
| correction historyの表の追加と持ち越し | [plans/archived/correction-history-tables.md](plans/archived/correction-history-tables.md) | 完了（採用） | 2026年10月21日 |
| 静止探索の補正と枝刈りの形の見直し | [plans/archived/qsearch-forms.md](plans/archived/qsearch-forms.md) | 完了（採用） | 2026年10月21日 |
| aspiration windowsの幅と窓の移し方の見直し | [plans/archived/aspiration-window-forms.md](plans/archived/aspiration-window-forms.md) | 完了（採用） | 2026年10月22日 |
| 探索の不安定さに応じた持ち時間の伸縮 | [plans/archived/time-instability-scaling.md](plans/archived/time-instability-scaling.md) | 完了（採用） | 2026年10月23日 |
| NNUEの検証損失が早く頭打ちになる原因の切り分け | [plans/archived/nnue-early-best-epoch.md](plans/archived/nnue-early-best-epoch.md) | 完了（採用） | 2026年10月17日 |
| 先読みなしの教師での対局単位と局面単位の間引きの比較 | [plans/archived/nnue-subsample-no-lookahead.md](plans/archived/nnue-subsample-no-lookahead.md) | 中断 | 2026年12月4日 |
| 教師生成で記録する局面を間引き、記録しない手を少ないノード数で指す | [plans/archived/sparse-teacher-recording.md](plans/archived/sparse-teacher-recording.md) | 完了（不採用） | 2026年12月4日 |
| 第1層の全再計算の差分化（Finny tables） | [plans/archived/nnue-finny-tables.md](plans/archived/nnue-finny-tables.md) | 完了（不採用） | 2026年11月27日 |
| 測定記録の再配置 | [plans/archived/measurements-layout.md](plans/archived/measurements-layout.md) | 完了（採用） | 2026年10月18日 |
| AlphaZero型探索のコードの配置と試験専用コードの整理 | [plans/archived/zero-code-layout.md](plans/archived/zero-code-layout.md) | 完了（採用） | 2026年11月2日 |
| 固定時間（movetime）の探索の締切と途中結果 | [plans/archived/movetime-deadline.md](plans/archived/movetime-deadline.md) | 完了（採用） | 2026年10月26日 |
| NNUEの線形経路を升によらない駒価値で初期化する学習 | [plans/archived/nnue-material-linear-init.md](plans/archived/nnue-material-linear-init.md) | 完了（採用） | 2026年10月26日 |
| 審判層の裁定が繰り返す合法手生成の削減 | [plans/archived/referee-adjudication-movegen.md](plans/archived/referee-adjudication-movegen.md) | 完了（採用） | 2026年10月28日 |
| NNUEの線形の経路の対局結果への回帰 | [plans/archived/nnue-outcome-regression.md](plans/archived/nnue-outcome-regression.md) | 完了（採用） | 2026年11月3日 |
| NNUEの教師局面を静止探索の末端へ置き換える比較 | [plans/archived/nnue-qsearch-leaf.md](plans/archived/nnue-qsearch-leaf.md) | 完了（不採用） | 2026年11月4日 |
| NNUEの世代反復をv0からやり直す | [plans/archived/nnue-generation-reset.md](plans/archived/nnue-generation-reset.md) | 中断 | 2026年11月6日 |
| NNUEに隠れ層を加えて第1層を広げ、整数化の精度を上げる | [plans/archived/nnue-architecture-revision.md](plans/archived/nnue-architecture-revision.md) | 完了（一部不採用） | 2026年11月4日 |
| NNUE教師生成を探索結果を変えずに速くする | [plans/archived/teacher-generation-speedup.md](plans/archived/teacher-generation-speedup.md) | 完了 | 2026年11月6日 |
| NNUEの標準レシピv1と、学習器および教師の生成器の変更 | [plans/archived/nnue-standard-recipe.md](plans/archived/nnue-standard-recipe.md) | 完了（採用） | 2026年11月15日 |
| 標準レシピv3でのA型のNNUEの世代反復のやり直し | [plans/archived/nnue-generation-iteration.md](plans/archived/nnue-generation-iteration.md) | 中断 | 2026年11月25日 |
| NNUEの学習で端数バッチを捨て、学習率を学習の終わりまでに下げきる | [plans/archived/nnue-decay-to-end.md](plans/archived/nnue-decay-to-end.md) | 完了（採用） | 2026年11月23日 |
| NNUEの学習機としてColab機も選べるようにする | [plans/nnue-training-on-colab.md](plans/nnue-training-on-colab.md) | 起案 | |
| 教師生成から王手の除外、開始局面の選別、および評価値による打ち切りを外したNNUEの比較 | [plans/archived/nnue-teacher-without-adjudication.md](plans/archived/nnue-teacher-without-adjudication.md) | 完了（不採用） | 2026年12月5日 |
| MCTSの葉での王駒の捕獲の判定と方策の温度 | [plans/archived/mcts-royal-capture-temperature.md](plans/archived/mcts-royal-capture-temperature.md) | 完了（採用） | 2026年11月9日 |
| 起動引数と診断ツールをUSIへ移す | [plans/archived/cli-to-usi.md](plans/archived/cli-to-usi.md) | 完了（採用） | 2026年11月12日 |
| NNUEの教師生成を中断の後に再開できるようにする | [plans/archived/resumable-nnue-teacher-generation.md](plans/archived/resumable-nnue-teacher-generation.md) | 完了（採用） | 2026年11月14日 |
| 中断可能な計算機での教師生成 | [plans/archived/interruptible-teacher-generation.md](plans/archived/interruptible-teacher-generation.md) | 完了（採用） | 2026年11月14日 |
| 複数の読み筋を同時に示すMultiPV | [plans/archived/multipv.md](plans/archived/multipv.md) | 完了（採用） | 2026年11月17日 |
| NNUEのネットを埋め込まず、USIのオプションEvalFileで外部のファイルから読む | [plans/archived/nnue-external-network-file.md](plans/archived/nnue-external-network-file.md) | 完了（採用） | 2026年11月17日 |
| NNUEをtataraに倣った枠組みへ載せ替え、HalfKP_vm（256x2-32-32）を加える | [plans/archived/nnue-tatara-framework-and-halfkp-vm.md](plans/archived/nnue-tatara-framework-and-halfkp-vm.md) | 完了（採用） | 2026年11月19日 |
| PV-MCTSのデバッグ道具（根の統計の表示、探索木の不変条件の検査、PV-MCTSのbench） | [plans/archived/mcts-debugging-tools.md](plans/archived/mcts-debugging-tools.md) | 完了（採用） | 2026年11月17日 |
| ブラウザ内で動く対局アプリ（minase-chushogi-wasm） | [plans/archived/browser-wasm-app.md](plans/archived/browser-wasm-app.md) | 完了（採用） | 2026年11月29日 |
| NNUE学習器のGPU高速化 | [plans/archived/nnue-trainer-gpu-speedup.md](plans/archived/nnue-trainer-gpu-speedup.md) | 完了（一部不採用） | 2026年11月29日 |
| AlphaZero型探索の学習器と自己対局生成のGPU実行の高速化 | [plans/archived/alphazero-rl-gpu-speedup.md](plans/archived/alphazero-rl-gpu-speedup.md) | 完了（一部不採用） | 2026年11月28日 |
| 対局用PV-MCTSの葉収集、バッチ推論、およびNNキャッシュの高速化 | [plans/archived/mcts-search-gpu-speedup.md](plans/archived/mcts-search-gpu-speedup.md) | 完了（一部不採用） | 2026年11月30日 |
| docs.rs 向け公開ドキュメントの全面改訂 | [plans/archived/docs-rs-documentation.md](plans/archived/docs-rs-documentation.md) | 完了（採用） | 2026年11月30日 |
| 規則コードの差を、規則の組どうしの関係として検査するテスト | [plans/archived/rule-code-relation-tests.md](plans/archived/rule-code-relation-tests.md) | 完了（採用） | 2026年12月3日 |
| 時刻と処理の進み具合をテストから与える | [plans/archived/deterministic-timing-tests.md](plans/archived/deterministic-timing-tests.md) | 完了（採用） | 2026年12月3日 |
| 判断の処理を切り出し、エラーに型を付けてテストできるようにする | [plans/archived/extract-decisions-and-type-errors.md](plans/archived/extract-decisions-and-type-errors.md) | 完了（採用） | 2026年12月3日 |
| テストの道具と実行環境を直す | [plans/archived/test-tooling-and-environments.md](plans/archived/test-tooling-and-environments.md) | 完了（採用） | 2026年12月9日 |
| テストを判断のある段で検査する形に直す | [plans/archived/test-granularity-fixes.md](plans/archived/test-granularity-fixes.md) | 完了（採用） | 2026年12月3日 |
| テストの方針を既定値と機械的な検査で強制する | [plans/archived/test-policy-enforcement.md](plans/archived/test-policy-enforcement.md) | 完了（採用） | 2026年12月10日 |
| A型のNNUEの損失、勝率尺度、およびLayerStack構造の見直し | [plans/archived/nnue-loss-and-layerstack-revision.md](plans/archived/nnue-loss-and-layerstack-revision.md) | 完了（不採用） | 2026年12月10日 |
| lintの抑制の理由、最小対応版、および学習器のunsafeの範囲を検査で強制する | [plans/archived/lint-reasons-msrv-and-trainer-unsafe.md](plans/archived/lint-reasons-msrv-and-trainer-unsafe.md) | 完了（採用） | 2026年12月9日 |
| 本番のコードからテスト専用の項目を取り除き、再発を検査で防ぐ | [plans/archived/remove-test-only-code-from-production.md](plans/archived/remove-test-only-code-from-production.md) | 完了（採用） | 2026年12月10日 |
| cargo-mutantsで変更の差分に変異を入れ、生き残った変異でCIを失敗させる | [plans/archived/mutation-testing-gate.md](plans/archived/mutation-testing-gate.md) | 中断 | 2026年12月9日 |
| MCTSの反復の近似による勝敗を証明として扱わない変更 | [plans/mcts-repetition-approximation.md](plans/mcts-repetition-approximation.md) | 起案 | |
| XBoardでの人間対局に向けたCECP機能追加と文書整備 | [plans/cecp-xboard-human-play.md](plans/cecp-xboard-human-play.md) | 起案 | |
| 旧30本学習ネットの対局診断と第3世代教師によるHalfKP_vmの棋力・寄せ評価 | [plans/nnue-halfkp-vm-gen3-evaluation.md](plans/nnue-halfkp-vm-gen3-evaluation.md) | 起案 | |
| 詰み探索の改良（閾値の余裕、手数の順の検証、王駒2枚の局面、検証結果の再利用） | [plans/archived/mate-search-dfpn-improvements.md](plans/archived/mate-search-dfpn-improvements.md) | 完了（採用） | 2026年12月11日 |
| 詰み探索の最短手数の確定と余詰の検査 | [plans/archived/mate-search-shortest-and-cooks.md](plans/archived/mate-search-shortest-and-cooks.md) | 完了（採用） | 2026年12月12日 |
| 規則コードの英語オプション表記への移行 | [plans/english-rule-options.md](plans/english-rule-options.md) | 起案 | |
| 詰み探索の本手順の復元で不詰の再検証を省く | [plans/archived/mate-search-line-from-disproof.md](plans/archived/mate-search-line-from-disproof.md) | 完了（採用） | 2026年12月13日 |
| 旧系列の評価関数2種を現行の探索で比べる | [plans/archived/direct-screlu-evaluation.md](plans/archived/direct-screlu-evaluation.md) | 完了（一部不採用） | 2026年12月14日 |
| 数千手の詰め中将棋を既定の置換表で解く詰み探索の改良 | [plans/archived/mate-search-long-mates.md](plans/archived/mate-search-long-mates.md) | 完了（採用） | 2026年12月14日 |
| 旧系列の評価関数でv2.6.0の探索係数を使う効果を測る | [plans/archived/direct-screlu-search-coefficients.md](plans/archived/direct-screlu-search-coefficients.md) | 完了（採用） | 2026年12月15日 |
| 詰み探索の既定の目標と上界の手順における受け方の応手選択の改良 | [plans/archived/mate-search-any-upper-bound-line.md](plans/archived/mate-search-any-upper-bound-line.md) | 完了（採用） | 2026年12月15日 |
| minaseを無人で改善するループ | [plans/unattended-improvement-loop.md](plans/unattended-improvement-loop.md) | 起案 | |
| 長手数の詰め中将棋で最短手数を確定できるようにする詰み探索の改修 | [plans/archived/mate-search-shortest-scaling.md](plans/archived/mate-search-shortest-scaling.md) | 完了（一部不採用） | 2026年12月16日 |
| 詰み探索の高速化と省メモリ化、長編の最短手順の証明 | [plans/archived/mate-search-defence-graphs.md](plans/archived/mate-search-defence-graphs.md) | 完了（一部不採用） | 2026年12月20日 |
| 反復規則R1で2回目と3回目の同一局面を勝ちと見込んだ手の応手を探索する | [plans/archived/r1-root-return.md](plans/archived/r1-root-return.md) | 完了（不採用） | 2026年12月17日 |
| 中将棋デスクトップアプリとクロスプラットフォーム配布の統括 | [plans/desktop-distribution.md](plans/desktop-distribution.md) | 起案 | |
| デスクトップアプリの技術構成の確定と事前検証（トラック0） | [plans/desktop-architecture-verification.md](plans/desktop-architecture-verification.md) | 起案 | |
| minase本体のクロスプラットフォーム配布バイナリ整備（トラック1） | [plans/cross-platform-binary-release.md](plans/cross-platform-binary-release.md) | 起案 | |
| デスクトップアプリ基盤と最初の公開版（トラック2） | [plans/desktop-app-mvp.md](plans/desktop-app-mvp.md) | 起案 | |
| デスクトップアプリの棋譜編集・検討・解析・対局操作の充実（トラック3） | [plans/desktop-app-study-and-play.md](plans/desktop-app-study-and-play.md) | 起案 | |
| デスクトップアプリのエンジン管理・連続対局・カスタマイズ（トラック4） | [plans/desktop-app-engines-and-customization.md](plans/desktop-app-engines-and-customization.md) | 起案 | |
| デスクトップアプリの定跡と外部棋譜連携（トラック5） | [plans/desktop-app-book-and-interchange.md](plans/desktop-app-book-and-interchange.md) | 起案 | |
| 自己対局の結果から駒位置表の補正量を再推定する | [plans/archived/nnue-fit-correction.md](plans/archived/nnue-fit-correction.md) | 完了（採用） | 2026年12月19日 |
| 通常対局でv2.6.0の時間配分を使う効果を測る | [plans/archived/direct-screlu-time-allocation.md](plans/archived/direct-screlu-time-allocation.md) | 完了（採用） | 2026年12月19日 |
| 長編の詰め中将棋で最短手数の下界を分岐ごとに証明し、証明書に残す道具の試作 | [plans/mate-search-branch-certificates.md](plans/mate-search-branch-certificates.md) | 進行中 | |

## 現在地

以下の計画に着手するかどうかと実施の順序は、いずれも利用者の指示で決める。
方式と測定の条件は各設計書にあるので、ここには内容、状態と次の判断、および前提だけを書く。
設計書のない候補は[提案](proposals/README.md)にあるので、ここには提案へのリンク、候補の概要、および起案の時期と前提だけを書く。

### NNUEと教師生成

NNUEは、着手ごとに差分で更新できる小さなニューラルネットの評価関数である。
以下では、ニューラルネットを単にネットと呼ぶ。
世代反復は、あるネットの自己対局で教師を作り、その教師で次のネットを学習させることの繰り返しである。
教師は、自己対局の局面に、その局面の探索値と対局結果を付けた学習データであり、学習の目標とする値を教師値と呼ぶ。
NNUEの作業は、まずNNUEの実装を直して、自玉の升ごとに別の重みを引く入力HalfKP_vmをいつでも使える状態にし、その後に、手書きの評価関数v0から王の位置を使わない入力A型の世代反復をやり直す順で進めてきた（2026年11月15日の利用者の決定）。
自己対局と世代ごとの強さの判定は、オンライン対局サイトlishogiの実装に近い規則セット`lishogi`で行う（[ADR](adr/play-self-play-and-judge-trained-networks-under-the-lishogi-rule-set.md)）。

A型の世代反復（[設計書](plans/archived/nnue-generation-iteration.md)）は、2026年11月25日に、利用者の決定により第3世代で中断して閉じた。
第3世代のネットはminase 3.0.0のリリースに合わせてHugging Face Hubで公開した。
2026年11月25日に[入力特徴集合の名前をP型からA型に改め](adr/rename-the-p-type-input-features-to-a.md)、内部の表記をA型に改めたネットをminase 3.0.1とともに公開し直した。
世代ごとの結果は[系列のページ](training/nnue-generation-iteration/README.md)にある。

ネットはgitに入れず、[USIのオプション`EvalFile`](plans/archived/nnue-external-network-file.md)で外部のファイルを指定する。
通常対局や探索の測定に使う標準のネットは、[評価関数の手引き](guides/evaluation-nnue.md#探索の測定に使う標準のネット)に従って用意する。

[現行の学習器](plans/archived/nnue-tatara-framework-and-halfkp-vm.md)で使える[入力特徴集合とネットの構造の組み合わせ](guides/evaluation-nnue.md#全体の構成)は、A型とLayerStack、HalfKP_vmとSimpleの2通りである。
通常対局や教師生成では、A型と[直接出力](adr/select-the-nnue-head-on-load-and-allow-direct-screlu-for-inference.md)を組み合わせた旧系列の重みも使える。

A型の世代反復を再開するときや、HalfKP_vmの世代反復を始めるときは、別の設計書として起案する。
学習は、[端数バッチの修正と学習率の下げきり](plans/archived/nnue-decay-to-end.md)で定めた標準レシピv4（端数バッチを捨てて約4エポック学習し、学習の終わりまでに学習率を下げきって最終時点の重みを使う条件）で行う。
[A型のNNUEの損失、勝率尺度、およびLayerStack構造の見直し](plans/archived/nnue-loss-and-layerstack-revision.md)を2026年12月10日に不採用として閉じた後、追加のクラウド費用を使わずに、旧30本教師から学習済みの既存ネットによる対局診断と第3世代教師129本によるHalfKP_vmの評価を先に行う計画を起案した（2026年12月11日の利用者の決定）。
また、この評価の結果を受けて数MiB規模のA型ネットをブラウザ版`minase-chushogi-wasm`向けに改修し直す場合は、tataraとの厳密なファイル互換を外して独自に拡張した形式を採る（2026年12月11日の利用者の決定）。
次の表の設計書は、学習と教師の生成を安くするためのものか、世代反復の結果を受けて次に試すものである。

| 設計書 | 内容 | 状態と次の判断 | 前提 |
|---|---|---|---|
| [NNUEの学習機にColab機](plans/nnue-training-on-colab.md) | NNUEの学習機として、vast.aiの機械に加えてColab機も実行のたびに選べるようにし、毎月付与されるColabのCUを学習に充てる。Colab機の操作は作業機側の一つのモジュールにまとめ、AlphaZero型探索の実行器もそれを使う。 | 起案の段階である。レビューの後に利用者の着手の指示を待つ。Colab機を試走で借りる前に、残高と見込みのCUを示して承認を得る。 | なし（学習機だけを借りる経路は、世代反復の中断の時点でmasterへ統合してある） |
| [旧30本学習ネットの対局診断と第3世代教師によるHalfKP_vmの棋力・寄せ評価](plans/nnue-halfkp-vm-gen3-evaluation.md) | 旧30本教師から学習済みの既存A型ネットの対局診断を行い、第3世代の既存129本教師から標準レシピv4でSimple構造のHalfKP_vm（256x2-32-32）を学習して、8ビット量子化誤差、対第3世代の棋力、HaChu戦の寄せの手数、およびv2.6.0との差を測る。 | 起案の段階である。利用者の着手の指示を待つ。 | なし。旧30本学習済みのA型ネットと第3世代の教師129本は作業機とNASにあり、追加のクラウド計算機は借りない。本学習の前に内蔵NVMeの空き容量が約361.34 GB以上あることを確かめ、不足時は不要な過去データを整理する承認を得る。 |

世代反復の最終候補は、[NNUEの構成の見直し](plans/archived/nnue-architecture-revision.md)をmasterへ統合する前のネットと比べる。
見直した構成は、統合前のネットより強いと判定されないまま、世代反復で使う構成として統合された。
このため、最終候補が決まるまで、masterのエンジンは統合前より弱いと見込まれる。

外部ファイル化は、αβ探索の`bench`の手順、対局の実行器へのネットの渡し方、およびPV-MCTSへの勝率尺度の渡し方を変えたので、その影響はNNUE以外の設計書にも及ぶ。
`bench`の前にはオプション`RuleSet`と`EvalFile`を設定して`isready`を送り、対局の実行器にはネットを`--candidate-option EvalFile=<パス>`と`--baseline-option EvalFile=<パス>`で渡す（[測定の手引き](guides/sprt.md)）。
PV-MCTSには、勝率尺度をオプション`NnCpPerLogit`で渡す。
影響を受ける各設計書での対応は、それぞれの「依存関係」の節にある。

設計書のない候補は、次の3本の提案にある。
どの候補も利用者の判断を待っており、利用者が選んだ候補から設計書を起案する。

| 提案 | 候補 | 起案の時期と前提 |
|---|---|---|
| [教師生成の高速化候補](proposals/nnue-teacher-generation-speedup.md) | 探索の結果を変えずに教師生成を速くする5候補を挙げる。 | 前提はない。提案の測定は`JCSA`で行ったので、`lishogi`での生成に適用する前に測り直す。 |
| [教師の局面と教師値を変える候補](proposals/nnue-teacher-content-candidates.md) | 教師の局面の出所と教師値を変える6候補を挙げる。最初の候補はAlphaZero型のネットの評価値による教師値の付け直しであり、そのネットの自己対局の局面を開始局面へ加える候補も含む。 | 世代反復の結果を見て起案する。付け直しはAlphaZero型の計画の後に起案し（2026年10月25日の利用者の決定）、開始局面への追加も、AlphaZero型のネットが十分に強くなることを前提とする。 |
| [構成と学習方法の残りの候補](proposals/nnue-architecture-and-training-candidates.md) | ネットの構成と学習方法を変える6候補を挙げる。 | 世代反復の結果を見て起案する。採用条件は、棋力が向上し、駒の配置の偏りが悪化しないことである（2026年11月3日の利用者の決定）。 |

### AlphaZero型探索

[統括計画](plans/alphazero.md)は、ゼロから強化学習で育てたネットを用いたMCTSを、αβ探索とNNUEの組合せと同等以上に強くすることを目標とする。
6本のサブタスクのうち5本は完了した。
最後のサブタスクである強化学習では、自己対局と学習を1サイクルとして繰り返す。
[1回目](plans/archived/alphazero-rl.md)はサイクル32で中断し、[2回目](plans/alphazero-rl-2.md)は20ブロック256チャネルのネットでサイクル100を終えた。
サイクル100で得たネットの追加学習は、2回目の学習効率を見直すための別実験として扱う。
経過と成果物は[2回目の実験記録](training/alphazero-rl-2/README.md)にある。

[3回目の強化学習](plans/alphazero-rl-3.md)は起案の段階である。
2回目のサイクル100に累計と同量の学習を追加したネットを出発点と比較基準にし、教師データも引き継ぐ。
学習率のコサイン減衰、バッチサイズ256、学習量4倍、および価値ヘッドと大域情報を扱う層の拡張を提案する。
学習対象の対局も直近4万局へ絞る。
追加学習の有効性は確認できたが、4倍という倍率とほかの設定変更の効果は未検証であり、損失だけで継続や採否を決めない。
途中の進捗は固定αβ探索との対局で測り、最終候補は引き継いだネットとの直接対局で採否を決める。
追加費用の上限は100米ドルとし、その範囲で棋力を高めることを優先する。
2026年12月15日の利用者の決定により、この設計書が提案する各変更は、[無人のループの提案](proposals/autonomous-strength-loop.md)が示すループが、共通の親のネットから枝分かれさせた短い学習の試行として1つずつ試し、費用の上限100米ドルを3回目の強化学習とループで共有する。
この設計書の位置づけは、無人のループの設計書を起案するときに改める。

2回目の実行と並行して進められる作業は、PUCTの係数の調整である。
[対局用MCTSのPUCTの係数と方策の温度のSPSAによる調整](plans/mcts-puct-spsa.md)は起案の段階で利用者の承認を待っており、本番の調整には、2回目の実行のネットのうち利用者が指定するものを使う。
3回目の強化学習で借りる機械の導入は、[学習器と自己対局生成のGPU実行の高速化](plans/archived/alphazero-rl-gpu-speedup.md)で作った、ONNX Runtimeの書庫をNASから送る起動スクリプトを使う。ONNX RuntimeのGitHubのリポジトリが2026年11月17日から全体で404を返し、2回目の起動スクリプトでは書庫を取得できずに導入が失敗するからである（[借りる機械の操作の手引き](guides/alphazero-machines.md)の7.1節）。
自己対局の探索はPUCTの係数を使わず、定例の測定はサイクル1を始めたときのバイナリに固定するので、調整しても2回目の学習の途中で条件は変わらない。
NNUEの世代反復は2026年11月25日に中断して閉じたので、2回目の実行と借りる計算機を取り合う作業はなく、作業機での対局の測定だけを、ほかの測定と重ならないように順番を調整する。
強さを測る相手のαβ探索はネットを埋め込んだコミット`45d5db54`に固定されているので、2回目の実行の測定はNNUEの変更の影響を受けない。

[3回目の強化学習](plans/alphazero-rl-3.md)の前に検討する計画として、[MCTSの反復の近似による勝敗を証明として扱わない変更](plans/mcts-repetition-approximation.md)を起案している。
この計画は、探索中に同一局面が2回目に出現したときの反復に関する規則R1の勝敗を探索木の証明として扱わないように改め、弱くならないかを確かめて採否を決める計画である。
起案の段階にあり、3回目の強化学習を始める前に実装と測定へ着手するかどうか、利用者の指示を待っている。
1回目の強化学習で得た既存のネットを作業機上でそのまま使えるため、着手の前提になる作業はない。

設計書のない候補のうち、Leela Chess Zeroから移せる工夫は[提案](proposals/lc0-transfer-candidates.md)にあり、利用者の判断を待っている。
1件ごとの効果が小さくても移せる調整を積み上げる方針で、対局用の探索ならびにネットと学習器の未決候補を挙げ、GPUを借りずに事前測定を先に行うよう勧める。

統括計画の完了の後には、AlphaZero型のネットの評価値でNNUEの教師値を付け直す設計書を起案する（[提案](proposals/nnue-teacher-content-candidates.md)の最初の候補）。
到達の判定でMCTSがαβ探索と同等以上とされた場合は、既定の探索方式の変更とlishogi Botへの配備も別の設計書で扱う。

### 探索

- [棋力向上の段階計画](plans/strength-stages.md)は、段階11（並列度、終盤処理）が未着手である。
- [長編の詰め中将棋で最短手数の下界を分岐ごとに証明し、証明書に残す道具の試作](plans/mate-search-branch-certificates.md)は進行中であり、2026年12月20日に着手した。この計画は製品の外に証明用の道具を作り、検証済みの詰みの手順から攻め方が外れる王手（分岐）ごとに、それより短い詰みがないこと（下界）を証明して、別のプロセスが検査し直せる証明書に残す。まず300手を超える長編作品の第12図と第20図で、局面のグラフと手数の上限を付けた探索の使い分けを測り、次に時間の制限を外して3,257手詰の作品「摩天楼」の全分岐を処理する。前提として、[詰み探索の高速化と省メモリ化、長編の最短手順の証明](plans/archived/mate-search-defence-graphs.md)で分岐ごとの証明を製品に入れないと決めており、本計画も製品のコードを変えない。

### 合法手生成と対局ハーネス

- [規則コードの英語オプション表記への移行](plans/english-rule-options.md)は起案の段階にあり、利用者の着手の指示を待っている。`L0`や`E0`のような番号つきの規則コードを廃止し、コロン区切りの`キー:値`で表す4つの排他群と任意の修飾フラグ7種を`+`で連結する英語オプション表記へ移行する。あわせて、旧`L4`を獅子規則の排他的な3択へ統合し、プリセット`hachu`を追加し、学習データ形式MNSDをヘッダ全長を152バイトに保ったまま二進規則表現（版4）へ改めて既存の教師データを非破壊で変換する手段を用意する（以上は2026年12月12日の利用者の決定）。また、同じ32バイト規則欄を持つ駒位置評価形式MNPTも版4へ更新し、XBoard 4.9.1で文字列オプションの保存領域を越えて書き込む不具合に対しては`-firstInitString`で指定する案内へ改める。着手時には、[HalfKP_vmの評価計画](plans/nnue-halfkp-vm-gen3-evaluation.md)が含む過去の版`v2.6.0`に対してプリセット以外の規則で行う対局診断、[3回目の強化学習](plans/alphazero-rl-3.md)が参照する既存のMNSD（版3）データを別パスへ変換する作業、および[XBoard人間対局計画](plans/cecp-xboard-human-play.md)（`Engine`の規則APIと`-firstInitString`の案内が重なる）との実施順序を調整する。
- [早期投了の導入判定](plans/match-early-resignation.md)は待機中である。校正群とは別に、仮想投了が3,000回以上発火する検証群を確保できる記録量に達しておらず、統計契約も確定していない。
- 規則実装の検証を強める候補は[提案](proposals/rules-formal-verification.md)にあり、利用者の判断を待っている。最初の候補は、規則書だけから書いた局面合法手の独立仕様と本番の合法手生成器を双方向に照合する検査である。前提として、条文から読みが一意に決まらない箇所のうち局面合法手に関わる2件（P2と最奥段の救済の併用、付け喰いの優先の範囲）について、規則書の読みを決める必要がある。
- 規則書の第17版で読みが一意に決まらない4つの箇所と詰みの定義について、勧める読みは[提案](proposals/rulebook-readings.md)にあり、利用者の判断を待っている。勧めを採ると、規則書の改訂に加えて、反復のキーと詰みの判定の2つで本番の挙動が変わる。

### テスト

- 起案済みで進行中のテストの設計書はない。[cargo-mutantsの設計書](plans/archived/mutation-testing-gate.md)は中断として閉じており、[フェーズ0の記録](measurements/mutation-testing-gate/mutation-testing-gate-phase0.md)が挙げた3点（評価関数の計算が壊れると失敗せずに止まらなくなる`minase`のテスト1件、学習の進行の判定が壊れると止まらなくなる`minase-trainer`のテスト1件、および獅子を取った駒の成りを導く関数の誤りを見つけるテストが、測定したコミットの時点の`minase-core`になかった点）を直す計画は、まだ起案していない。

### 配備

- [lishogi Bot接続](plans/lishogi-bot.md)は公開運用中であり、完了条件の達成状況の確認と配備方式の記述の見直しが残っている。Botと開発用GUIは2026年11月28日から、minase 3.1.1と、Hugging Face Hubから取得する世代反復の第3世代のA型のネットを使う。3.1.1は、探索と時間管理の係数をこのネットに合わせてSPSAで調整し直した3.1.0（[調整の記録](measurements/adhoc/nnue-gen3-search-retune.md)）を、探索の結果を変えずに速くした版である（[第3期の高速化](plans/archived/movegen-speedup-3.md)）。Botと開発用GUIのイメージはRust 1.98でビルドしており、bench深さ16のサイクル数で比べた3.1.0からの速度比は、Botの`target-cpu=native`のビルドで約1.11倍、開発用GUIの`x86-64`のビルドで約1.18倍であり、測定機のRust 1.100のビルドの1.160倍とは異なる。エンジンの起動引数`--rules`の削除と、規則セットとネットをUSIのオプションで必須にした変更（[起動引数と診断ツールをUSIへ移す計画](plans/archived/cli-to-usi.md)）への追従は、2026年11月24日にBotと開発用GUIの両方で終えた。ネットだけを替えるときは、エンジンの[リリース](guides/release.md)を要さず、Botの配備一式が指定するネットを替える。
- [XBoardでの人間対局に向けたCECP機能追加と文書整備](plans/cecp-xboard-human-play.md)は起案の段階であり、利用者の着手指示を待っている。Chess Engine Communication Protocol（CECP）アダプターの状態機械と駆動部を分離したうえで、2段階移動の1行`move`送信、`feature highlight=1`と同一升1レグ表記による「じっと」のマウス入力、開始局面と着手列の再生による手戻し（`undo`と`remove`）、および`post`と`nopost`による思考出力を実装し、操作手引き`docs/guides/cecp-xboard.md`を新設する。着手の前提になる作業はない。
- [中将棋デスクトップアプリとクロスプラットフォーム配布の統括計画](plans/desktop-distribution.md)および配下の6トラックは2026年12月18日に起案した段階であり、利用者の承認と着手指示を待っている。内訳は、[トラック0：技術構成の確定と事前検証](plans/desktop-architecture-verification.md)、[トラック1：クロスプラットフォーム配布バイナリ整備](plans/cross-platform-binary-release.md)、[トラック2：デスクトップアプリ基盤と最初の公開版](plans/desktop-app-mvp.md)、[トラック3：棋譜編集・検討・解析・対局操作の充実](plans/desktop-app-study-and-play.md)、[トラック4：エンジン管理・連続対局・カスタマイズ](plans/desktop-app-engines-and-customization.md)、および[トラック5：定跡と外部棋譜連携](plans/desktop-app-book-and-interchange.md)である。一般向けデスクトップアプリは、Rust＋WebView基盤のTauri v2と共通UI部品`minase-chushogi-ui`を用い、本リポジトリ内の`apps/desktop/`（ルートCargoワークスペースから分離した単一リポジトリ構成）に構築する。開発用の`minase-gui`は非公開のまま残す。エンジン単体バイナリは、やねうら王のリリース構成を参考にWindows、macOS、およびLinux向けの汎用64ビット、拡張命令AVX2、およびARM64を含む計9系統を自動生成して下書きリリースへ添付し、確認後に手動公開する手順を整備する。一方、アプリへ同梱する`minase`の組み込み方式（単一バイナリ内包か、外部実行ファイル同梱のTauri sidecarか）は、トラック0の実機検証とCI検証で確定する。トラック0とトラック1には着手の前提になる未完了の計画がない。

### 開発の進め方

- [minaseを無人で改善するループ](plans/unattended-improvement-loop.md)は2026年12月15日に起案した計画であり、利用者の承認と着手の指示を待っている。エージェントがminaseの改良案を自分で考えて実装し、新しいプログラムが測定、採否の判定、および記録を受け持つ仕組み（ループ）を作り、期限と予算で区切った最初の1回を走らせるまでを扱う。ループは設計書を1本ずつ進める流れの外に置く恒久の仕組みであり、改善の種類ごとの違い（変更してよいパス、選別、採用の関門）を定義のファイルに書いて、対象を足せるようにする。最初の版は、αβ探索の棋力、速度、挙動を変えない整理、およびAlphaZero型探索の学習系列の4つの種別を持ち、学習系列では時間単位で借りるGPUつきの計算機を使う。計算機を借りる金額の枠は開始時に利用者が渡し、[3回目の強化学習の設計書](plans/alphazero-rl-3.md)の費用の上限100米ドルを、3回目の強化学習とループで共有する。実行のたびの振り返りと記録は、新しく足す`docs/loop/`に残し、振り返りから起こす観点や定義の変更の適用と、`master`へのマージは、利用者が決める。既存の[手引き](guides/sprt.md)が定める採否の規則は変えない。着手の前提になる未完了の計画はない。

### 前提の見直しが要る計画

- [Athénanの計画](plans/athenan.md)は、PSTを既定の評価関数とする前提で書かれており、2026年10月12日にNNUEへ置き換わった後の扱いが決まっていない。対局用の探索UBFMsは評価関数によらない試みなので計画は残し（2026年11月3日の利用者の判断）、着手の前に前提を見直す。
