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
| lishogi Bot接続 | [plans/archived/lishogi-bot.md](plans/archived/lishogi-bot.md) | 中断 | 2026年12月21日 |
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
| 対局用MCTSのPUCTの係数と方策の温度のSPSAによる調整 | [plans/mcts-puct-spsa.md](plans/mcts-puct-spsa.md) | 待機中 | |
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
| MCTSの反復の近似による勝敗を証明として扱わない変更 | [plans/archived/mcts-repetition-approximation.md](plans/archived/mcts-repetition-approximation.md) | 完了（採用） | 2026年12月22日 |
| XBoardでの人間対局に向けたCECP機能追加と文書整備 | [plans/cecp-xboard-human-play.md](plans/cecp-xboard-human-play.md) | 起案 | |
| 旧30本学習ネットの対局診断と第3世代教師によるHalfKP_vmの棋力・寄せ評価 | [plans/nnue-halfkp-vm-gen3-evaluation.md](plans/nnue-halfkp-vm-gen3-evaluation.md) | 起案 | |
| 詰み探索の改良（閾値の余裕、手数の順の検証、王駒2枚の局面、検証結果の再利用） | [plans/archived/mate-search-dfpn-improvements.md](plans/archived/mate-search-dfpn-improvements.md) | 完了（採用） | 2026年12月11日 |
| 詰み探索の最短手数の確定と余詰の検査 | [plans/archived/mate-search-shortest-and-cooks.md](plans/archived/mate-search-shortest-and-cooks.md) | 完了（採用） | 2026年12月12日 |
| 規則コードの英語オプション表記への移行 | [plans/archived/english-rule-options.md](plans/archived/english-rule-options.md) | 完了（採用） | 2026年12月29日 |
| 規則セットの差分指定と規則ファイルによる入力 | [plans/archived/rule-set-input-forms.md](plans/archived/rule-set-input-forms.md) | 完了（採用） | 2026年12月29日 |
| 詰み探索の本手順の復元で不詰の再検証を省く | [plans/archived/mate-search-line-from-disproof.md](plans/archived/mate-search-line-from-disproof.md) | 完了（採用） | 2026年12月13日 |
| 旧系列の評価関数2種を現行の探索で比べる | [plans/archived/direct-screlu-evaluation.md](plans/archived/direct-screlu-evaluation.md) | 完了（一部不採用） | 2026年12月14日 |
| 数千手の詰め中将棋を既定の置換表で解く詰み探索の改良 | [plans/archived/mate-search-long-mates.md](plans/archived/mate-search-long-mates.md) | 完了（採用） | 2026年12月14日 |
| 旧系列の評価関数でv2.6.0の探索係数を使う効果を測る | [plans/archived/direct-screlu-search-coefficients.md](plans/archived/direct-screlu-search-coefficients.md) | 完了（採用） | 2026年12月15日 |
| 詰み探索の既定の目標と上界の手順における受け方の応手選択の改良 | [plans/archived/mate-search-any-upper-bound-line.md](plans/archived/mate-search-any-upper-bound-line.md) | 完了（採用） | 2026年12月15日 |
| minaseを無人で改善するループ | [plans/unattended-improvement-loop.md](plans/unattended-improvement-loop.md) | 進行中 | |
| 長手数の詰め中将棋で最短手数を確定できるようにする詰み探索の改修 | [plans/archived/mate-search-shortest-scaling.md](plans/archived/mate-search-shortest-scaling.md) | 完了（一部不採用） | 2026年12月16日 |
| 詰み探索の高速化と省メモリ化、長編の最短手順の証明 | [plans/archived/mate-search-defence-graphs.md](plans/archived/mate-search-defence-graphs.md) | 完了（一部不採用） | 2026年12月20日 |
| 反復規則R1で2回目と3回目の同一局面を勝ちと見込んだ手の応手を探索する | [plans/archived/r1-root-return.md](plans/archived/r1-root-return.md) | 完了（不採用） | 2026年12月17日 |
| 中将棋デスクトップアプリとクロスプラットフォーム配布の統括 | [plans/desktop-distribution.md](plans/desktop-distribution.md) | 進行中 | |
| デスクトップアプリの技術構成の確定と事前検証（トラック0） | [plans/archived/desktop-architecture-verification.md](plans/archived/desktop-architecture-verification.md) | 完了（採用） | 2027年1月1日 |
| minase本体のクロスプラットフォーム配布バイナリ整備（トラック1） | [plans/archived/cross-platform-binary-release.md](plans/archived/cross-platform-binary-release.md) | 完了（採用） | 2026年12月28日 |
| デスクトップアプリ基盤と最初の公開版（トラック2） | [plans/archived/desktop-app-mvp.md](plans/archived/desktop-app-mvp.md) | 完了（採用） | 2027年1月1日 |
| デスクトップアプリの棋譜編集・検討・解析・対局操作の充実（トラック3） | [plans/desktop-app-study-and-play.md](plans/desktop-app-study-and-play.md) | 起案 | |
| デスクトップアプリのエンジン管理・連続対局・カスタマイズ（トラック4） | [plans/desktop-app-engines-and-customization.md](plans/desktop-app-engines-and-customization.md) | 起案 | |
| デスクトップアプリの定跡と外部棋譜連携（トラック5） | [plans/desktop-app-book-and-interchange.md](plans/desktop-app-book-and-interchange.md) | 起案 | |
| 自己対局の結果から駒位置表の補正量を再推定する | [plans/archived/nnue-fit-correction.md](plans/archived/nnue-fit-correction.md) | 完了（採用） | 2026年12月19日 |
| 通常対局でv2.6.0の時間配分を使う効果を測る | [plans/archived/direct-screlu-time-allocation.md](plans/archived/direct-screlu-time-allocation.md) | 完了（採用） | 2026年12月19日 |
| 長編の詰め中将棋で最短手数の下界を分岐ごとに証明し、証明書に残す道具の試作 | [plans/archived/mate-search-branch-certificates.md](plans/archived/mate-search-branch-certificates.md) | 完了（一部不採用） | 2026年12月22日 |
| AlphaZero型探索のネットの学習に短期の価値とソフト方策の補助ヘッドを足して比べる | [plans/zero-short-term-value-head.md](plans/zero-short-term-value-head.md) | 起案 | |
| AlphaZero型探索のネットの学習に残り手数ヘッドを補助目標として足して比べる | [plans/zero-moves-left-head.md](plans/zero-moves-left-head.md) | 待機中 | |
| 対局用MCTSで、ネットが予測した価値の誤差に応じて葉の評価に重みを付ける | [plans/archived/mcts-uncertainty-weighting.md](plans/archived/mcts-uncertainty-weighting.md) | 完了（不採用） | 2026年12月23日 |
| lishogi Bot専用ブリッジの新規実装と単一リポジトリへの統合 | [plans/archived/lishogi-bot-bridge.md](plans/archived/lishogi-bot-bridge.md) | 完了（採用） | 2026年12月21日 |
| 詰み探索に未試作の定番手法10件を単独で測り、通ったものを重ねる | [plans/archived/mate-search-untried-techniques.md](plans/archived/mate-search-untried-techniques.md) | 完了（一部不採用） | 2026年12月23日 |
| テストの棚卸し監査が見つけた契約違反を修正する | [plans/archived/test-audit-contract-fixes.md](plans/archived/test-audit-contract-fixes.md) | 完了（採用） | 2026年12月28日 |
| テストが判断のある段を直接検査できるように本番コードの境界を整える | [plans/archived/test-audit-boundaries.md](plans/archived/test-audit-boundaries.md) | 完了（採用） | 2026年12月28日 |
| 詰み探索の検証器の候補の照会と重複した再生を削り、余詰検査と本手順復元を高速化する | [plans/archived/mate-search-verifier-lightening.md](plans/archived/mate-search-verifier-lightening.md) | 完了（一部不採用） | 2026年12月24日 |
| 詰み探索の反復の裁定を、同一局面の再出現を攻め方の失敗とする規則に固定する | [plans/archived/mate-search-tsume-repetition.md](plans/archived/mate-search-tsume-repetition.md) | 完了（一部不採用） | 2026年12月25日 |
| 詰み探索に、同手数の変化と余詰の全件の列挙、非限定の分類、詰上がりの4つの基準による本手順の選択、および王駒1枚への当たりを王手とする条件を加える | [plans/archived/mate-search-examination.md](plans/archived/mate-search-examination.md) | 完了（採用） | 2026年12月27日 |
| 詰み探索の最短手数の確定に、呼び出し側が渡す見込み手数を使えるようにする | [plans/mate-search-start-limit.md](plans/mate-search-start-limit.md) | 起案 | |
| 詰み探索の探索核を、置換表を共有する複数スレッドで並列化する | [plans/mate-search-parallel-core.md](plans/mate-search-parallel-core.md) | 起案 | |
| 現行標準のエンジンで教師を作り直して評価関数を1世代進め、探索係数を調整する | [plans/nnue-teacher-from-standard-net.md](plans/nnue-teacher-from-standard-net.md) | 起案 | |
| 共通UI部品とブラウザ版WASMのmonorepo統合 | [plans/monorepo-ui-and-wasm.md](plans/monorepo-ui-and-wasm.md) | 進行中 | |

## 現在地

以下の計画に着手するかどうかと実施の順序は、いずれも利用者の指示で決める。
方式と測定の条件は各設計書にあるので、ここには内容、状態と次の判断、および前提だけを書く。
設計書のない候補は[提案](proposals/README.md)にあるので、ここには提案へのリンク、候補の概要、および起案の時期と前提だけを書く。

### NNUEと教師生成

NNUEは、着手ごとに差分で更新できる小さなニューラルネットの評価関数である。
以下では、ニューラルネットを単にネットと呼ぶ。
世代反復は、あるネットの自己対局で教師を作り、その教師で次のネットを学習させることの繰り返しである。
教師は、自己対局の局面に、その局面の探索値と対局結果を付けた学習データであり、学習の目標とする値を教師値と呼ぶ。
教師は、7,500局分をまとめた1つのファイルを1本と数える。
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
[A型のNNUEの損失、勝率尺度、およびLayerStack構造の見直し](plans/archived/nnue-loss-and-layerstack-revision.md)を2026年12月10日に不採用として閉じた後、追加のクラウド費用がかからない計画を起案した（2026年12月11日の利用者の決定）。
この計画では、旧30本の教師で学習した既存ネットの対局診断と、第3世代の学習に使った教師129本によるHalfKP_vmの評価を行う。
また、この評価の結果を受けて数MiB規模のA型ネットをブラウザ版`minase-chushogi-wasm`向けに改修し直す場合は、tataraとの厳密なファイル互換を外して独自に拡張した形式を採る（2026年12月11日の利用者の決定）。
その後、いまの標準のネットと探索係数を使うエンジンで教師を作り直す計画を、この診断と評価の計画より先に進めることにした（2026年12月31日の利用者の決定）。
次の表の設計書は、学習と教師の生成を安くするためのものか、世代反復の結果を受けて次に試すものである。

| 設計書 | 内容 | 状態と次の判断 | 前提 |
|---|---|---|---|
| [現行標準のエンジンで教師を作り直して評価関数を1世代進め、探索係数を調整する](plans/nnue-teacher-from-standard-net.md) | いまの標準のネットと探索係数を使うエンジンで教師43本を作り、新しいネットを学習させる。標準のネットと互角に戦えると判定できれば、教師を129本に増やして学習し直し、採否を測る。その後、採用するネットが決まってから、そのネットに合わせて、探索と時間配分の103個の係数を同時摂動確率近似（SPSA）で調整する。 | 起案の段階である。利用者の着手の指示を待つ。 | 着手の前提になる作業はない。129本へ進む前に、計算機を借りるvast.aiの残高の補充が要る見込みである。 |
| [NNUEの学習機にColab機](plans/nnue-training-on-colab.md) | NNUEの学習機として、vast.aiの機械に加えてColab機も実行のたびに選べるようにし、毎月付与されるColabのCUを学習に充てる。Colab機の操作は作業機側の一つのモジュールにまとめ、AlphaZero型探索の実行器もそれを使う。 | 起案の段階である。レビューの後に利用者の着手の指示を待つ。Colab機を試走で借りる前に、残高と見込みのCUを示して承認を得る。 | なし（学習機だけを借りる経路は、世代反復の中断の時点でmasterへ統合してある） |
| [旧30本学習ネットの対局診断と第3世代教師によるHalfKP_vmの棋力・寄せ評価](plans/nnue-halfkp-vm-gen3-evaluation.md) | 旧30本教師から学習済みの既存A型ネットの対局診断を行い、第3世代の既存129本教師から標準レシピv4でSimple構造のHalfKP_vm（256x2-32-32）を学習して、8ビット量子化誤差、対第3世代の棋力、HaChu戦の寄せの手数、およびv2.6.0との差を測る。 | 起案の段階である。利用者の着手の指示を待つ。 | なし。旧30本学習済みのA型ネットと第3世代の教師129本は作業機とNASにあり、追加のクラウド計算機は借りない。本学習の前に内蔵NVMeの空き容量が約361.34 GB以上あることを確かめ、不足時は不要な過去データを整理する承認を得る。 |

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

AlphaZero型探索は、各合法手を選ぶ確率である方策と、手番側の勝率である価値を出力するネットで、モンテカルロ木探索（以下ではMCTSと呼ぶ）を導く探索方式である。
ネットはαβ探索の自己対局から学ぶ教師あり学習では初期化せず、ランダムな初期値から、MCTS自身の自己対局による教師生成と学習を1サイクルとして繰り返す強化学習だけで育てる。
[統括計画](plans/alphazero.md)が束ねる6本のサブタスクのうち基盤の5本（実行環境、ネットの入出力と推論、MCTS、自己対局生成器、および学習器）は完了して`master`へ統合済みであり、残る1本である強化学習は[1回目](plans/archived/alphazero-rl.md)をサイクル32で中断して閉じた。
未完了の設計書は、進行中の2本、待機中の2本、および起案の段階にある2本の計6本である。

| 設計書 | 内容 | 状態と次の判断 | 前提 |
|---|---|---|---|
| [AlphaZero型探索と深層強化学習の統括](plans/alphazero.md) | ゼロから育てたMCTSを、作業機の長時間条件の対局で同じコミットのαβ探索とNNUEの組み合わせと同等以上（許容幅約10 Eloの非劣性）に強くし、到達の判定を行う。到達と判定された後の既定の探索方式の変更とlishogi Botへの配備は別の設計書で扱う。 | 進行中である。最後のサブタスクである強化学習を進めており、利用者が判定すると決めたとき、または基準の学習率を0.00004まで下げた後に伸びが止まったときに到達の判定を行う。 | 下の強化学習の進行と、対局用MCTSが手を選ぶ式PUCTを合わせる[PUCTの係数と方策の温度の調整](plans/mcts-puct-spsa.md)の完了が要る。[NNUEの外部ファイル化](plans/archived/nnue-external-network-file.md)に伴い、判定ではαβ探索へ比較用のNNUEを`EvalFile`で渡し、MCTSへ勝率尺度を`NnCpPerLogit`で渡す。作業機のGPUとCPUを使うため、同機でのほかの測定や学習と重ならないように順番を調整する。 |
| [強化学習の2回目の実行](plans/alphazero-rl-2.md) | 20ブロック256チャネルの初期ネットから規則セット`lishogi`でサイクルを回し、コミット`45d5db54`に固定した1手500ノードのαβ探索と深さ3の外部エンジンHaChuを相手に強さの推移を測る。 | 進行中であり、統括計画と同時に閉じる位置づけにある。サイクル100までの実行を終え、学習用に保持する過去の自己対局データ（以下ではリプレイバッファと呼ぶ）を使ってそれまでの累計と同量の学習を追加すると、棋力が大きく上がることも確かめた。経過と成果物は[2回目の系列のページ](training/alphazero-rl-2/README.md)にある。追加学習の結果を受け、サイクル101以降の学習設定と、[3回目の強化学習](plans/alphazero-rl-3.md)や[minaseを無人で改善するループ](plans/unattended-improvement-loop.md)への引き継ぎ方について利用者の判断を待つ。 | サイクル101以降をvast.aiで回す場合は口座への追加入金が要る。定例の測定に使うMCTSはサイクル1の時点のバイナリに、相手のαβ探索はネットを埋め込んだコミット`45d5db54`に固定されているため、その後の本体やNNUEの変更の影響を受けない。 |
| [学習済みネットを拡張して行う3回目の強化学習](plans/alphazero-rl-3.md) | 2回目のサイクル100に追加学習を行ったネットと教師データを引き継ぎ、追加費用の上限100米ドルで、学習と自己対局の設定変更およびネット構造の拡張を試す。設定変更はサイクル内の学習率のコサイン減衰、重み減衰の対象の限定、バッチサイズ256、新しく生成した学習用の局面数の4倍をリプレイバッファから抽出する変更、リプレイバッファの直近4万局への短縮、自己対局での1手64回の探索、監視項目の追加、および勾配のクリップの上限とウォームアップの長さを学習の記録から判定する規則の追加であり、ネット構造の拡張は勝率を出す出力部（価値ヘッド）の拡張と大域情報を扱う層の追加である。途中の進捗は固定したαβ探索との対局で測り、最終候補は引き継いだネットとの直接対局で採否を決める。 | 起案の段階である。2026年12月15日の利用者の決定により、ネット構造の拡張を除く学習設定の変更は[minaseを無人で改善するループ](plans/unattended-improvement-loop.md)が共通の親ネットから枝分かれさせた短い試行として試し、費用の上限100米ドルも同ループと共有する。2027年1月1日に完走した同ループの[`run-02`](loop/run-02/retrospective.md)では、リプレイバッファの上限24,000局、価値の教師で対局結果と混ぜる探索値の比率0.667、および新規局面数に対する抽出倍率4の組み合わせが、固定したαβ探索との先後入れ替え400ペアの対局で得点率を比較基準（対照）の17.3%から64.7%へ引き上げ、ループの対照設定も同構成へ更新した。共有の100米ドル枠のうち通しの確認と`run-01`および`run-02`で計25.23米ドルを消費して残額は74.77米ドルであり、未試行の設定変更（1手64回の探索、バッチサイズ256、重み減衰の対象の限定）を追加のループ実行で試すか、2026年12月22日の決定に基づき保留していたネット構造の拡張を含めて本計画へ着手するかについて利用者の判断を待つ。 | 前提である[反復の近似を証明として扱わない変更](plans/archived/mcts-repetition-approximation.md)は採用済みである。ONNX RuntimeのGitHubリポジトリが2026年11月17日からHTTP 404を返して直接取得できないため、借りる機械への環境導入には、[GPU実行の高速化](plans/archived/alphazero-rl-gpu-speedup.md)で作った起動スクリプトを[借りる機械の操作の手引き](guides/alphazero-machines.md)の7.1節に従って使い、ネットワーク接続ストレージ（NAS）に保存済みの配布書庫を転送する。[規則コードの英語オプション表記への移行](plans/archived/english-rule-options.md)より後のコミットで実行する場合は、版4へ変換した`cycles-rl2-az-v4`の教師を参照元に配置する（設計書の「系列と費用」節）。 |
| [対局用MCTSのPUCTの係数と方策の温度のSPSAによる調整](plans/mcts-puct-spsa.md) | 対局用のMCTSが手を選ぶ式PUCTの3つの係数、方策の確率分布をならす温度、および最終手を価値の信頼下限（LCB）で選ぶときの訪問比の下限が調整の対象である。この5つを、設定を揺らしたエンジン同士の対局による同時摂動確率近似（SPSA）で同時に調整する。調整の前に、未訪問手の初期価値の計算に使う「訪問済みの方策の和」の定義変更とLCBによる最終手の選択を実装する。採否は、2つの変更を入れる前のコミットを相手に、短時間と長時間の対局で順に検定する段階ゲートで、調整値と2つの変更をまとめた組（以下、束）について一括して決める。 | 待機中である。2026年12月21日の利用者の決定でLCBによる最終手の選択と方策の和の定義変更を調整の束へ加え、2回目の強化学習のサイクル100に追加学習を行ったネットを対象として2026年12月23日にフェーズ1を終えた。[回数測定](measurements/mcts-puct-spsa/mcts-puct-spsa-stc-nodes.md)で固定する1手の探索回数を`N = 764`とし、[実装前の診断](measurements/mcts-puct-spsa/mcts-puct-spsa-activation.md)でLCBと、評価待ちの子を含めて各子1回足す方策の和の定義変更の双方を束へ含め、未訪問手の初期価値の割引係数（100倍の整数で表すオプション`PuctFpuReduction`）の範囲を`0〜80`、開始値を`47`と決めた。2026年12月26日に終えたフェーズ2では、ブランチ`mcts-puct-spsa`のコミット`7bc84bd7`で2つの探索の変更、MCTSの係数表、および調整用ビルドで係数の変更を受け付けるUSIオプションの宣言を実装し、エンジンの起動引数を渡す`--engine-args`を`minase spsa`へ加えて、[スモークテスト](measurements/mcts-puct-spsa/mcts-puct-spsa-smoke.md)で調整の道具の動作を確かめた。同じ日の利用者の決定で、このブランチは探索の変更を含めてそのまま`master`へマージした。あわせて、調整の対象にするネットが決まるまで、フェーズ3（速度差の確認、探索の変更の前後を比べる対局、およびSPSAの試走）以降を始めないことにした。SPSAは係数をネットに合わせて調整するものであり、いま実行するのは早すぎるからである。`master`の対局用MCTSは、探索への2つの変更を取り込んだ状態で動いており、変更前に対する棋力は確かめていない。利用者がネットを指定して再開を指示したら、フェーズ3から進める。 | 前提である[反復の近似を証明として扱わない変更](plans/archived/mcts-repetition-approximation.md)は採用済みである。強化学習の自己対局はPUCTを使わず、2回目の定例測定もバイナリを固定しているため、強化学習の系列と並行して進められる。本番調整は[統括計画](plans/alphazero.md)の到達の判定より前に終える。 |
| [短期の価値とソフト方策の補助ヘッドの比較](plans/zero-short-term-value-head.md) | 自己対局が記録した探索の価値を数手先まで平均した短期の価値と、方策の教師を平らにしたソフト方策を、対局には使わない補助の出力に学ばせ、補助なしの学習と比べる。保存済みの教師データだけの学習を固定の相手との対局で選別し、通った候補だけを自己対局つきの10サイクルと段階ゲートで判定する。 | 起案の段階である。2026年12月22日の[事前測定](measurements/adhoc/zero-rl2-c0100-auxiliary-targets.md)で、短期の価値が記録した価値や対局結果と整合することと、ソフト方策で未訪問の手に載る確率質量（4.17%）が50%未満の関門を通ることを確かめた。学習器へ比較用の学習設定の引数を追加し、残りの予算を確認した後に着手する。 | [3回目の強化学習](plans/alphazero-rl-3.md)のネット構造の拡張を保留している間は、2回目のサイクル100に追加学習を行ったネットから重みとバッチ正規化の統計だけを写したものを出発点に使える。比較に使う学習設定の引数は[minaseを無人で改善するループ](plans/unattended-improvement-loop.md)のフェーズ4で学習器へ足す。借りる機械の費用は、3回目の強化学習と同ループが共有する100米ドルの上限に含める。 |
| [残り手数ヘッドの補助目標としての比較](plans/zero-moves-left-head.md) | 終局までの残り手数を予測する補助の出力を、投了を禁じた自己対局のうち手数の上限に達せずに終局したものだけを教師にして学ばせ、補助なしの学習と比べる。比較の組み方と補助なしの対照は、短期の価値の設計書と共用する。予測した残り手数を探索で使う変更は含めない。 | 待機中である。2026年12月22日の[事前測定](measurements/adhoc/zero-rl2-c0100-auxiliary-targets.md)で残り手数を割る損失の尺度は`S = 60`に決まったが、盤上の駒数の区分ごとに残り手数を予測する5分割の交差検証では、訓練データの中央値を常に返す定数予測を基準とした平均絶対誤差の差が−9.10手にとどまり、その95%信頼区間［−18.68, +1.48］手が0をまたいだため、区間全体が負になる通過条件を満たさなかった。このまま比較へ進むか、条件を変えるか、あるいは中断するかについて利用者の判断を待つ。 | 出発点、学習器の設定引数、および100米ドルの費用上限の共有は、短期の価値の設計書と同じである。 |

設計書のない候補は、次の6本の提案にある。
どの候補も利用者の判断を待っており、利用者が選んだ候補から設計書を起案する。
このほか、上の「NNUEと教師生成」節に挙げた[教師の局面と教師値を変える候補](proposals/nnue-teacher-content-candidates.md)のうち、AlphaZero型のネットの評価値でNNUEの教師値を付け直す最初の候補は、統括計画が完了してネットが十分に強くなった後に設計書を起案する。

| 提案 | 候補 | 起案の時期と前提 |
|---|---|---|
| [Leela Chess Zeroから移せる工夫の候補](proposals/lc0-transfer-candidates.md) | チェスのAlphaZero型エンジンから、1件ごとの効果が小さくても改善を積み上げる方針で挙げた42候補のうち、対局用の探索の1候補（相手番の局面の先読み）だけが未決で残っている。もう1つ残っていた「合法手が1つのときの即指し」は、2026年12月22日の[事前計数](measurements/adhoc/mcts-forced-move-and-ponder-census.md)で対局記録4組のMCTSの手番1,846,431件に該当が0件と分かったため取り下げた。 | 既存のネットで試せる。同じ[事前計数](measurements/adhoc/mcts-forced-move-and-ponder-census.md)では、試行した4条件すべてで次の探索へ引き継ぐ平均訪問数が、予想した応手の後の局面を先読みする現行の方式を25.6〜894.3回下回った。一方、探索方式の異なるエンジンとの対局で訪問を1回以上引き継げた手番の割合は11.9〜15.2%から68.6〜80.6%へ増えたため、不採用とするか設計書を起案するかを利用者が決める。 |
| [大敗の原因とDL系将棋ソフトから移せる点の調査](proposals/alphazero-strength-gap.md) | 1回目の強化学習がαβ探索に大敗した原因と深層学習（DL）系の将棋ソフトの調査から挙げた候補のうち、既存の設計書や[自己対局の分布の提案](proposals/alphazero-selfplay-distribution.md)へ移したものを除く4候補が未決で残っている。内訳は、対局用の探索における王手と駒を取る手の優先探索、葉での詰み探索、および根と読み筋での証明数と反証数による詰み探索（df-pn）の3候補と、学習時にリプレイバッファを累計局面数のべき乗で広げる分岐比較の1候補である。 | 対局用の探索の3候補は既存のネットで試せるため前提はない。リプレイバッファの分岐比較は、学習系列を回す機会に予算とあわせて判断する。 |
| [自己対局の局面の分布を広げる対策の候補](proposals/alphazero-selfplay-distribution.md) | 自己対局に現れにくい局面での価値の読み違えを減らすため、6候補が未決で残っている。内訳は、組み替えた初期配置から始めて途中で標準配置へ切り替える方式、組み替えた初期配置を一定割合で混ぜる方式、学習データの左右反転による水増し、深い探索と浅い探索で評価が割れる局面の開始局面への採用、探索回数に差をつけた自己対局の混合、および棋風の異なる自己対局の棋譜の混合である。 | 自己対局の生成条件を変えてネットを学習し直す費用がかかるため、新しい学習系列の条件を決める機会に検討する。初期配置を組み替えた局面の生成処理自体は[2回目の実行の準備](plans/archived/alphazero-rl-2-prep.md)で実装済みである。 |
| [ネットの入力に足す情報の候補](proposals/zero-network-input-candidates.md) | 現在の局面だけから決まる159面（盤と同じ大きさの平面159枚）の入力に対し、過去の局面、直前の着手、反復の回数、手数、取れる相手の獅子、および遮る駒を貫く利きなどの10候補を挙げる。 | 入力に面を足すと学習済みのネットを引き継げないため、次にネットを最初から作り直す機会に検討する。起案の前に、獅子の捕獲制限と反復が絡む誤りの頻度を測る。 |
| [千日手を減らす手段の候補](proposals/repetition-draw-reduction.md) | 自己対局と実戦の千日手（同一局面の反復による引き分け）を減らすため、8候補が未決で残っている。内訳は、引き分けの価値や評価値の引き下げ、指した手が反復になる局面の除外、2回目の出現での引き分け近似の廃止、反復を禁じる規則や連盟の千日手規則の導入、ならびに価値の3分類化と残り手数の出力である。 | 実際の対局での引き分けの評価値の引き下げと2回目の出現での近似の見直しは、再学習なしで試せる。自己対局の規則や価値を変える候補は新しい学習系列を始めるときに、ネットの出力を変える候補はネットを作り直す機会に検討し、連盟規則（規則コードR0）の導入は[R0の補充規定の提案](proposals/r0-repetition-adjudication.md)の確定を前提とする。 |
| [探索値の混合比を上げたときのリプレイバッファの局面数上限と投了および手数上限の候補](proposals/alphazero-replay-window-and-resign-calibration.md) | [`run-02`](loop/run-02/retrospective.md)では、価値の教師で探索値の混合比を0.667へ上げた分岐の平均手数が伸び、対局数上限のリプレイバッファが局面数で見ると広がったことと、3,000手上限の引き分け対局が採用局面数の最大約1割を占めたことを受け、3候補が未決で残っている。内訳は、リプレイバッファ上限の採用局面数指定、複数手連続の閾値割れによる投了条件、および3,000手上限で引き分けた対局の抽出除外または結果混合なしでの学習である。 | NASに保存済みの`run-02`の自己対局教師ファイル（MNSD形式）を用いた事前診断は、追加のGPU費用なしで行える。リプレイバッファ上限の採用局面数指定は過去の教師ファイルの変換なしに導入でき、残る2候補はその事前診断で連続回数による勝者と敗者の価値推移の分離と、3,000手に達した対局での優劣の分布を確かめてから判断する。 |

### 探索

- [棋力向上の段階計画](plans/strength-stages.md)は、段階11（並列度、終盤処理）が未着手である。
- [詰み探索に見込み手数を渡せるようにする設計書](plans/mate-search-start-limit.md)は起案の段階であり、利用者の着手の指示を待っている。詰め中将棋の創作のように最短手数の見当がついている図で、見込みの手数以内に詰むかを1回調べ、その結果を使って最短手数の確定を速くする。この1回の探索を置く位置には2つの案があり、フェーズ0で両方を試作して測り、1つを選ぶ。着手の前に、選択規則の閾値（1.5倍）と、創作中の途中図を測定の入力に使うかどうかを利用者が決める必要がある。公開APIの`MateGoal`に欄を足すので、互換性を壊す変更になる。
- [詰み探索の探索核を複数スレッドで並列化する設計書](plans/mate-search-parallel-core.md)は起案の段階であり、利用者の着手の指示を待っている。設計書の案では、探索核の1回の呼び出しが65,536訪問で終わらないときに、複数のスレッドが置換表だけを共有して、同じ局面から探索をやり直す。先行する実装（やねうら王の詰将棋ソルバとrshogi）が採る構成であり、minaseでの効果は測られていないので、1スレッドの版の診断、本体へ取り込まない試作、および測る前に固定した基準による判定を経て、基準を満たしたときだけ本体へ実装する。着手の前に、診断の結果から計画を見送る3つの閾値、1スレッドの版と比べる採否の基準（重い問題の時間が3分の2以下、訪問数が1.5倍以下）、および並列へ切り替える訪問数（案は65,536）を利用者が決める必要がある。スレッド数が2以上のときは訪問数と手順が実行ごとに変わる。Rustの公開の型である、USIの詰み探索の要求`MateRequest`に欄を足すので、互換性を壊す変更になる。[見込み手数の設計書](plans/mate-search-start-limit.md)も最短手数を確定する処理を変えるので、着手の順序を利用者が決める。

### 合法手生成と対局ハーネス

- [規則コードの英語オプション表記への移行](plans/archived/english-rule-options.md)と[規則セットの差分指定と規則ファイルによる入力](plans/archived/rule-set-input-forms.md)は、どちらも完了し、2026年12月29日に`master`へマージした。マージの後に残る点は2つある。第1は、[HalfKP_vmの評価計画](plans/nnue-halfkp-vm-gen3-evaluation.md)で予定している、過去の版`v2.6.0`を相手にした対局診断である。同計画は、対局ハーネスと評価対象のエンジンを移行直前のコミットに固定してこの診断を行うと定めているので、マージの後もその条件で実行する。第2は、関連コンポーネントとBotの配備をこの移行へ対応させる作業である。このうち、`minase-chushogi-ui`と`minase-chushogi-wasm`の追従および`minase-gui`の廃止は、2027年1月1日に起案した[共通UI部品とブラウザ版WASMのmonorepo統合](plans/monorepo-ui-and-wasm.md)へ引き継ぎ、単一リポジトリ内で`crates/minase-core`の解析器を唯一の正として英語規則オプションへ対応させる方針へ切り替えた。独立して残るのは本リポジトリの`tools/lishogi-bot/`の配備の対応であり、crates.ioへの公開は取り消せないため、`minase-core 0.7.0`と`minase 4.0.0`の公開前にリリース候補のバイナリで疎通を確かめる。[minaseを無人で改善するループ](plans/unattended-improvement-loop.md)の学習系列が出発点に使うNAS上のデータは、移行後の学習器で読めるように、教師ファイルの版が4の`cycles-loop-rl3-base-v4`へ2026年12月29日に切り替えてある。
- [早期投了の導入判定](plans/match-early-resignation.md)は待機中である。校正群とは別に、仮想投了が3,000回以上発火する検証群を確保できる記録量に達しておらず、統計契約も確定していない。
- 規則実装の検証を強める候補は[提案](proposals/rules-formal-verification.md)にあり、利用者の判断を待っている。最初の候補は、規則書だけから書いた局面合法手の独立仕様と本番の合法手生成器を双方向に照合する検査である。前提として、条文から読みが一意に決まらない箇所のうち局面合法手に関わる2件（P2と最奥段の救済の併用、付け喰いの優先の範囲）について、規則書の読みを決める必要がある。
- 規則書の第17版で読みが一意に決まらない4つの箇所と詰みの定義について、勧める読みは[提案](proposals/rulebook-readings.md)にあり、利用者の判断を待っている。勧めを採ると、規則書の改訂に加えて、反復のキーと詰みの判定の2つで本番の挙動が変わる。

### テスト

- [cargo-mutantsの設計書](plans/archived/mutation-testing-gate.md)は中断として閉じており、[フェーズ0の記録](measurements/mutation-testing-gate/mutation-testing-gate-phase0.md)が挙げた3点（評価関数の計算が壊れると失敗せずに止まらなくなる`minase`のテスト1件、学習の進行の判定が壊れると止まらなくなる`minase-trainer`のテスト1件、および獅子を取った駒の成りを導く関数の誤りを見つけるテストが、測定したコミットの時点の`minase-core`になかった点）を直す計画は、まだ起案していない。

### 配備

- [XBoardでの人間対局に向けたCECP機能追加と文書整備](plans/cecp-xboard-human-play.md)は起案の段階であり、利用者の着手指示を待っている。Chess Engine Communication Protocol（CECP）アダプターの状態機械と駆動部を分離したうえで、2段階移動の1行`move`送信、`feature highlight=1`と同一升1レグ表記による「じっと」のマウス入力、開始局面と着手列の再生による手戻し（`undo`と`remove`）、および`post`と`nopost`による思考出力を実装し、操作手引き`docs/guides/cecp-xboard.md`を新設する。着手の前提になる作業はない。
- [中将棋デスクトップアプリとクロスプラットフォーム配布の統括計画](plans/desktop-distribution.md)は2026年12月18日に配下の6トラックとともに起案し、現在進行中である。このうち[トラック1：クロスプラットフォーム配布バイナリ整備](plans/archived/cross-platform-binary-release.md)を2026年12月28日に、[トラック0：技術構成の確定と事前検証](plans/archived/desktop-architecture-verification.md)および[トラック2：デスクトップアプリ基盤と最初の公開版](plans/archived/desktop-app-mvp.md)を2027年1月1日に完了して`master`へマージした。後続の3トラックである[トラック3：棋譜編集・検討・解析・対局操作の充実](plans/desktop-app-study-and-play.md)、[トラック4：エンジン管理・連続対局・カスタマイズ](plans/desktop-app-engines-and-customization.md)、および[トラック5：定跡と外部棋譜連携](plans/desktop-app-book-and-interchange.md)は起案の段階にあり、[共通UI部品とブラウザ版WASMのmonorepo統合](plans/monorepo-ui-and-wasm.md)を先に完了してからトラック3へ進む予定であり、現在は利用者の着手指示を待っている。一般向けデスクトップアプリ（表示名`Minase`、実行ファイル名`minase-desktop`、OS上の識別子であるバンドルID`net.stepney141.minase`）は、エンジン本体のCargoワークスペースから分離した`apps/desktop/`にRust `1.97`以降と長期サポート（LTS）版のNode.js 24を前提として構築している。画面にはOS標準のブラウザ描画部品であるWebViewを使う基盤のTauri v2と、共通の画面部品である`@stepney141/minase-chushogi-ui`を用いる。エンジン単体のバイナリはWindows、macOS、およびLinux向けの計9系統を`vX.Y.Z`タグで自動生成してGitHub Releaseの下書きへ添付している（[リリースの手引き](guides/release.md#ビルド済みバイナリの生成と確認)）。[リリースの手引き](guides/release.md#デスクトップアプリappsdesktopのリリース手順)に従い、デスクトップアプリの配布物は独立タグ`desktop-vX.Y.Z`で自動生成する各OSのx86_64版とARM64版のCPU別`.zip`計6系統（macOSは有償証明書を使わないアドホック署名つき`.dmg`を収めた`.zip`、LinuxはGNU Cライブラリであるglibc 2.39以降とWebView部品であるWebKitGTK 4.1を必須とする構成）とし、外部バイナリとして組み込むTauriのsidecar方式による標準の`minase`、別ファイルで置くNNUEの標準評価ネット、および許諾文書を同梱している。アプリ標準の正準棋譜には分岐を平坦なノード配列で表す`.json`形式を採用してOS全体のファイル関連付けは登録せず、設定と対局履歴の索引には実行ファイルと同じフォルダへ書き込むポータブルモードを設けずOS標準のアプリデータ領域に置く版番号つきJSONを用いる。
- [共通UI部品とブラウザ版WASMのmonorepo統合](plans/monorepo-ui-and-wasm.md)は2027年1月1日に起案して同日に着手し、現在進行中である。非公開の開発用ブラウザGUI`minase-gui`を廃止し、`minase-chushogi-ui`を`packages/chushogi-ui/`へ、`minase-chushogi-wasm`を`apps/wasm/`へ統合する。フロントエンドはルートのnpm workspacesで、ブラウザ版のRustコードは独立したCargoワークスペースで構成し、デスクトップ版とブラウザ版を共通UIとエンジン本体ごと単一リポジトリで同期保守する計画である。ブラウザ版では`crates/minase`と`crates/minase-core`をパス依存へ切り替えると同時に英語規則オプションへ追従させ、共通UIの規則設定も自然言語による説明とJCSA標準からの差分を色分け表示する方式へ統一する。ブラウザ版の公開URLは`minase`リポジトリのGitHub Pagesで配信する`https://stepney141.net/minase/wasm/`へ移し、旧URL`https://stepney141.net/minase-chushogi-wasm/`には転送ページを1回だけ配備して、旧3リポジトリ（`minase-chushogi-ui`、`minase-chushogi-wasm`、`minase-gui`）をアーカイブする。トラック3以降のデスクトップ版UIの拡充とブラウザ版の同期を進める前提として、トラック3より先に完了させる想定である。

### 開発の進め方

- [minaseを無人で改善するループ](plans/unattended-improvement-loop.md)は進行中である。AIエージェントがminaseの改良案を自分で考えて実装し、専用の実行器が測定、採否の判定、および記録を受け持つ仕組み（ループ）を作って、期限と予算で区切った最初の1回を走らせるまでを扱う。ループは設計書を1本ずつ進める流れの外に置く恒久の仕組みであり、改善の種類ごとの違い（変更してよいパス、選別、採用の関門）を定義のファイルに書いて対象を足せるようにする。最初の版は、αβ探索の棋力、速度、挙動を変えない整理、およびAlphaZero型探索の学習系列の4つの種別を持ち、学習系列では時間単位で借りるGPUつきの計算機（借用機）を使う。借用機の金額の枠は開始時に利用者が渡し、[3回目の強化学習の設計書](plans/alphazero-rl-3.md)が定める費用の上限100米ドルを同計画とループで共有する。実行ごとの結果のまとめ（振り返り）と測定記録は`docs/loop/`に残し、振り返りをもとに作る着眼点や種別の定義の変更案の適用と、`master`へのマージは利用者が決める。既存の[棋力測定の手引き](guides/sprt.md)が定める採否の規則は変えない。フェーズ1から7bの実装とフェーズ8の通しの確認（[作業機の測定記録](measurements/unattended-improvement-loop/unattended-improvement-loop-local-verification.md)、[借用機の測定記録](measurements/unattended-improvement-loop/unattended-improvement-loop-rented-verification.md)）および途中で閉じた[`run-01`](loop/run-01/retrospective.md)を経て、学習系列を対象とした[`run-02`](loop/run-02/retrospective.md)が2027年1月1日に通常の終了で完走した。通しの確認では共有の100米ドル枠のうち0.2187米ドルをループの外で使っており、以後の開始でも`--external-rl3-spent-usd 0.2187`を渡す（通しの確認の0.2187米ドルと、共有の台帳に記録された`run-01`の0.51米ドルおよび`run-02`の24.50米ドルを合わせた消費累計は25.23米ドル）。2027年1月1日の利用者の決定により、学習系列の定義ファイル（`scripts/loop/kinds/training.toml`）で分岐1本の見込み時間を10.0時間へ引き上げ、設定を変えない比較基準（対照）の設定を`run-02`で1位となった`b0011`の構成（`replay_buffer_games=24000`、`value_lambda=0.667`、`sample_multiplier=4`）へ更新するとともに、着眼点の一覧（`scripts/loop/perspectives.md`）に短期分岐での新規教師の抽出割合と対局結果の暗記に関する観点6を追加した。なお、`colab_profiles`の1サイクルの見込み分数は抽出倍率1の時点の値のままなので、ColabのCU枠を正にする実行の前にはColab機での実測見直しを要する。設計書の完了条件は4項目中3項目まで満たしており、次は残る完了条件4として恒久の仕様と設計判断を手引き、コードコメント、および設計判断の記録（ADR）へ移して設計書を凍結する。以後のループの実行（`run-03`以降）は、対象種別と予算を利用者が指定した時点で随時開始できる。

### 前提の見直しが要る計画

- [Athénanの計画](plans/athenan.md)は、PSTを既定の評価関数とする前提で書かれており、2026年10月12日にNNUEへ置き換わった後の扱いが決まっていない。対局用の探索UBFMsは評価関数によらない試みなので計画は残し（2026年11月3日の利用者の判断）、着手の前に前提を見直す。
