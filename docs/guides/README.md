# 手引きの一覧

本ディレクトリには、人間とエージェントが手順どおりに実行する操作の手引きを置く。
あわせて、本プロジェクトに固有の運用として、外部プロトコルやファイル形式の参照資料と、評価関数の技術解説もここで管理する。

操作の手引きの書き方と、コードのdocコメントとの分担は、`docs-driven-dev` スキルの `references/guides.md` に従う。
このスキルを導入していない環境では、公開リポジトリ [`docs-driven-dev`](https://github.com/stepney141/docs-driven-dev) の `references/guides.md` を参照する。
新しい文書を加えたときは、役割に応じて「操作手順」または「参照資料と技術解説」の表に行を足し、「読むとき」の列に具体的な作業の場面を書く。

リポジトリに依存しない汎用原則と、AIエージェントの実行環境（omp、Claude Code、Codex、agy）ごとに異なる手順は本ディレクトリには置かず、それぞれ独立のエージェントスキルで管理する。
別エージェントへの委任は `agent-delegation` スキル（公開リポジトリ [`agent-delegation`](https://github.com/stepney141/agent-delegation)）に、テスト設計と検出力確認の一般原則は `spec-first-testing` スキル（公開リポジトリ [`spec-first-testing`](https://github.com/stepney141/spec-first-testing)）に従う。

完了して凍結した設計書や監査報告が参照する旧手引きのうち、`codex-delegation.md` は委任手順を `agent-delegation` スキルへ移したときに削除した。
同様に、`testing-general-principles.md` はテストの一般原則と出典を `spec-first-testing` スキルへ移したときに削除した。
凍結文書内のリンクは、それぞれ削除直前のコミット `444a6eed` と `de5d9b58` のファイルを GitHub 上で指している。

## 操作手順

### 開発、検査、およびリリース

| 手引き | 内容 | 読むとき |
|---|---|---|
| [testing-minase-rules.md](testing-minase-rules.md) | minaseのテストを書く範囲、検証の層、期待値の根拠、決定性、および委任の規則 | テストを設計するとき、テストを書くとき |
| [testing-operations.md](testing-operations.md) | マージ前のローカル検査の全手順、テスト専用コードの配置、`#[ignore]`、変異による検出力確認、および棚卸しの運用 | マージの前、テスト運用や棚卸しを行うとき |
| [debugging.md](debugging.md) | 症状を再現し、原因の局面と処理まで絞り込み、修正を確かめる手順 | 不具合を調べるとき |
| [dev-container.md](dev-container.md) | 作業機のDockerコンテナの中でビルド、試験、およびGPUの確認を行う手順 | 借りる機械と同じOSとライブラリの下で確認するとき、イメージを作り直すとき |
| [release.md](release.md) | ブランチ運用、リリースの出口条件、クレートとデスクトップアプリの公開手順、および評価ネットの独立配布手順 | ライブラリ、エンジン、デスクトップアプリ、または評価ネットをリリースするとき |
| [lishogi-bot.md](lishogi-bot.md) | lishogi Bot用Dockerイメージのビルド、オフライン自己検査、コンテナの切り替えと切り戻し、および公開対局の事後照合の手順 | lishogiのBotを配備、更新、または切り戻すとき、公開対局を照合するとき |

### 棋力の測定と係数の調整

| 手引き | 内容 | 読むとき |
|---|---|---|
| [sprt.md](sprt.md) | 自己対局でエンジンの変更を測る原則、段階ゲート（STCとLTC）、非劣性、固定ノード診断、異常時の裁定、および測定記録の規約 | 探索、評価、または時間管理の変更を採否にかけるとき、評価関数のネットを同じ探索量で比べるとき |
| [sprt-reference.md](sprt-reference.md) | 外部エンジン比較、固定局数Elo、先読みや固定時間の条件、再開と圧縮、保存記録の集計、エンジン指定形式、および統計的手続きの詳細 | 特殊な条件で測定するとき、中断した測定を再開または集計するとき、統計仕様を確かめるとき |
| [spsa.md](spsa.md) | 探索と時間管理の係数をSPSAで調整する手順 | 係数を調整するとき |
| [loop.md](loop.md) | minaseを無人で改善するループについて、実行の開始、進行と状態の確認、一時停止と再開、期限と予算の延長、および終了の手順 | 無人で改善するループを開始、一時停止、延長、または終了するとき |
| [mate-search-measurement.md](mate-search-measurement.md) | 詰み探索の変更について、問題集での解答の維持、速度、およびメモリを基準と比べる手順と、最短手数の証明を証明書に残す手順 | 詰み探索を変更して採否を決めるとき、および長編の最短手数を証明するとき |

### 評価関数の学習とAlphaZero型探索

| 手引き | 内容 | 読むとき |
|---|---|---|
| [nnue-training.md](nnue-training.md) | NNUEの標準レシピと、ローカルでの準備、試走、学習、結果確認、診断、および採否測定の手順 | NNUEを学習するとき（最初に読む） |
| [nnue-training-operations.md](nnue-training-operations.md) | vast.aiでの教師生成、連続生成スクリプト、中断からの再開、大規模データの学習、学習器変更時の検査、オプション一覧、および標準レシピの根拠 | vast.aiで教師を生成するとき、世代反復を自動化するとき、学習器のコードを変えたとき、引数を調べるとき |
| [nnue-fit-correction.md](nnue-fit-correction.md) | 学習したA型NNUEの重みと自己対局の結果から駒位置表の補正量を求め、升ごとに補正した版と未成の龍馬の補正量をそろえた版の棋力を測る手順 | 学習済みの重みから補正量を推定するとき、過去の推定をやり直すとき |
| [pst-training.md](pst-training.md) | PSTとFMの学習手順 | PSTとFMを学習するとき |
| [alphazero-training.md](alphazero-training.md) | 深層強化学習の全体像、標準レシピ、セッションの起動と経過確認、および停止と再開や異常調査の手順 | 強化学習を実行するとき（最初に読む）、停止や再開を行うとき |
| [alphazero-training-reference.md](alphazero-training-reference.md) | 深層強化学習の定例の測定手順、オプション一覧、その他のサブコマンド、固定値、および標準レシピの設定と根拠 | 定例の測定を実行するとき、引数や設定の根拠を調べるとき |
| [alphazero-machines.md](alphazero-machines.md) | GPUの機械を借りて環境を導入し、計算を実行して返すまでの操作 | 機械を手動で操作するとき、新しいGPU種別やレンタル機を試すとき |
| [alphazero-network-check.md](alphazero-network-check.md) | PyTorch、ONNX RuntimeのCPU、およびTensorRTのFP16の出力を照合する手順 | ネットの大きさを変えたとき、照合が不合格になったとき |

## 参照資料と技術解説

| 文書 | 種別 | 内容 | 読むとき |
|---|---|---|---|
| [usi-extensions.md](usi-extensions.md) | 参照資料 | 中将棋の表記、対応コマンド一覧、USI原典と異なる標準コマンドの扱い、`go mate`、およびオプションの要点 | GUIや対局用のプログラムからminaseをUSIで動かすとき、オプションや`go mate`の仕様を調べるとき |
| [usi-commands.md](usi-commands.md) | 参照資料 | 独自の照会コマンド（`moves`、`state`、`d`、`eval`、`tt`）と診断コマンド（`perft`、`bench`、`nn-eval`、`nn-fixture`、`random-play`）の仕様 | 独自コマンドや診断コマンドの書式と出力形式を調べるとき |
| [extended-sfen.md](extended-sfen.md) | 参照資料 | minaseが使う4欄と5欄の拡張SFENの記法、各欄の制約、第5欄（成りの保留）の並び順、具体例、および含まれない状態 | 拡張SFENを読み書きするとき、局面を文字列で受け渡すとき、外部ツールと局面表記をやり取りするとき |
| [file-formats.md](file-formats.md) | 仕様索引 | ディスクに読み書きするファイル形式と、その仕様を定めるdocコメントの場所の一覧 | ファイル形式の仕様を探すとき、形式を追加または変更するとき |
| [evaluation-nnue.md](evaluation-nnue.md) | 技術解説 | 探索が使うNNUEの構造と推論の計算式、重みファイル形式、および測定で使う標準のネットの解説 | NNUEの構造や推論式、標準のネットを確かめるとき |
| [evaluation-nnue-objective.md](evaluation-nnue-objective.md) | 技術解説 | NNUEの学習の目的関数、勝率モデル、損失、初期値、最適化と制約、および学習器の使い方の解説 | NNUEの学習の式や最適化の制約を確かめるとき |
| [evaluation-pst-fm.md](evaluation-pst-fm.md) | 技術解説 | 比較用およびWeb版の選択肢として残すPSTおよびFMの構造と推論の計算式の解説 | PSTとFMの推論式やNNUEの基底特徴の前提を確かめるとき |
| [evaluation-pst-fm-objective.md](evaluation-pst-fm-objective.md) | 技術解説 | PSTおよびFMの学習の目的関数、先読み教師、駒除去差分の補助損失、および最適化の解説 | PSTとFMの学習の式や先読み教師の仕様を確かめるとき |
