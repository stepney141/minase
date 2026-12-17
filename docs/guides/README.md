# 手引きの一覧

本ディレクトリには、人間とエージェントが手順どおりに実行する操作の手引きに加え、本プロジェクトに固有の運用として、外部プロトコルやファイル形式の参照資料と評価関数の技術解説を置く。
操作の手引きの書き方とコードのdocコメントとの分担は、`docs-driven-dev` スキルの `references/guides.md` に従う。
このスキルを導入していない環境では、公開リポジトリ [`docs-driven-dev`](https://github.com/stepney141/docs-driven-dev) の `references/guides.md` を参照する。
新しい文書を加えたときは、役割に応じて「操作手順」または「参照資料と技術解説」の表に行を足し、「読むとき」の列に具体的な作業の場面を書く。

リポジトリに依存しない汎用原則と、AIエージェントの実行環境（omp、Claude Code、Codex、agy）ごとに異なる手順は本ディレクトリには置かず、それぞれ独立のエージェントスキルで管理する。
別エージェントへの委任は `agent-delegation` スキル（公開リポジトリ [`agent-delegation`](https://github.com/stepney141/agent-delegation)）に、テスト設計と検出力確認の一般原則は `spec-first-testing` スキル（公開リポジトリ [`spec-first-testing`](https://github.com/stepney141/spec-first-testing)）に従う。
完了して凍結した設計書や監査報告が参照する旧手引きのうち、`codex-delegation.md` は委任手順を `agent-delegation` スキルへ移したときに削除し、凍結文書内のリンクは削除直前のコミット `444a6eed` のファイルを GitHub 上で指している。
同様に、`testing-general-principles.md` はテストの一般原則と出典を `spec-first-testing` スキルへ移したときに削除し、凍結文書内のリンクは削除直前のコミット `de5d9b58` のファイルを GitHub 上で指している。

## 操作手順

### 開発、検査、およびリリース

| 手引き | 内容 | 読むとき |
|---|---|---|
| [testing-minase-rules.md](testing-minase-rules.md) | minaseのテストを書く範囲、検証の層、期待値の根拠、決定性、およびマージ前の検査 | テストを書くとき、マージの前 |
| [debugging.md](debugging.md) | 症状を再現し、原因の局面と処理まで絞り込み、修正を確かめる手順 | 不具合を調べるとき |
| [dev-container.md](dev-container.md) | 作業機のDockerコンテナの中でビルド、試験、およびGPUの確認を行う手順 | 借りる機械と同じOSとライブラリの下で確認するとき、イメージを作り直すとき |
| [release.md](release.md) | ブランチ運用、リリースの出口条件、クレートの公開手順、および評価ネットの独立配布手順 | ライブラリ、エンジン、または評価ネットをリリースするとき |

### 棋力の測定と係数の調整

| 手引き | 内容 | 読むとき |
|---|---|---|
| [sprt.md](sprt.md) | 自己対局でエンジンの変更を測る標準手順と、測定記録の規約 | 探索、評価、または時間管理の変更を採否にかけるとき、評価関数のネットを同じ探索量で比べるとき |
| [spsa.md](spsa.md) | 探索と時間管理の係数をSPSAで調整する手順 | 係数を調整するとき |

### 評価関数の学習とAlphaZero型探索

| 手引き | 内容 | 読むとき |
|---|---|---|
| [nnue-training.md](nnue-training.md) | NNUEの標準学習レシピ、ならびに学習、検査、および診断の手順 | NNUEを学習するとき、学習器のコードを変えたとき |
| [pst-training.md](pst-training.md) | PSTとFMの学習手順 | PSTとFMを学習するとき |
| [alphazero-training.md](alphazero-training.md) | 深層強化学習の標準レシピ、サイクルの起動、経過の確認、定例の測定、および停止と再開の手順 | 強化学習を実行するとき（最初に読む）、設定を変えるとき |
| [alphazero-machines.md](alphazero-machines.md) | GPUの機械を借りて環境を導入し、計算を実行して返すまでの操作 | 機械を手動で操作するとき、新しいGPU種別やレンタル機を試すとき |
| [alphazero-network-check.md](alphazero-network-check.md) | PyTorch、ONNX RuntimeのCPU、およびTensorRTのFP16の出力を照合する手順 | ネットの大きさを変えたとき、照合が不合格になったとき |

## 参照資料と技術解説

| 文書 | 種別 | 内容 | 読むとき |
|---|---|---|---|
| [usi-extensions.md](usi-extensions.md) | 参照資料 | USI原典と異なるコマンドの扱い、中将棋の表記、オプション、および独自の照会コマンドと診断コマンドの要点 | GUIや対局用のプログラムからminaseをUSIで動かすとき、独自コマンドの書式を調べるとき |
| [file-formats.md](file-formats.md) | 仕様索引 | ディスクに読み書きするファイル形式と、その仕様を定めるdocコメントの場所の一覧 | ファイル形式の仕様を探すとき、形式を追加または変更するとき |
| [evaluation-nnue.md](evaluation-nnue.md) | 技術解説 | 探索が使うNNUEの計算式、学習の目的関数、および測定で使う標準ネットの解説 | NNUEの式や標準ネットを確かめるとき |
| [evaluation-pst-fm.md](evaluation-pst-fm.md) | 技術解説 | 比較用およびWeb版の選択肢として残すPSTおよびFMの計算式と、学習の目的関数の解説 | PSTとFMの式やNNUEの基底特徴の前提を確かめるとき |
