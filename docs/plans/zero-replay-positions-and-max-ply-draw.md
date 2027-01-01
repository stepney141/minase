# AlphaZero型探索のリプレイバッファ上限の採用局面数指定と3,000手上限の引き分け局の学習設定オプション

## 先に読む要約

本書は、中将棋エンジン `minase` のAlphaZero型探索の強化学習について、2つの変更を導入する設計書である。
AlphaZero型探索の強化学習では、ニューラルネットワーク（以下、ネット）を用いた自己対局で局面を生成し、直近の過去サイクルのデータをためたリプレイバッファから局面を抽出してネットを更新する1巡を**サイクル**と呼ぶ。
1つ目の変更は、リプレイバッファの範囲の上限を対局数（`replay_buffer_games`）ではなく、各サイクルの自己対局で生成・採用された局面数（`replay_buffer_positions`）で指定する方式への完全置換である。
無人の改善ループとは、AIエージェントが候補設定を提案し、時間単位の外部GPU計算機である借用機で短い分岐学習と対局評価を繰り返す仕組みである。
このループの比較基準となる対照設定では、直前の実行 `run-02` で1位となった分岐 `b0011` の直近13サイクルを再現する1,260万局面を上限とし、自己対局の平均手数が伸びてもバッファの実質的な局面数が意図せず増えないようにする。
2つ目の変更は、3,000手の上限に達して引き分けた対局（自己対局の教師データ形式であるMNSD版4の終局理由コード14、以下、理由14）の扱いを、必須設定 `max_ply_draw` として3通りから選べるようにするものである。
3通りは、現行どおり学習と検証に残して勝率予測（価値）の教師に対局結果 $z = 0.5$ と探索による評価値（探索値）$v$ を混ぜる `keep`、当該対局のみ結果を混ぜず探索値 $v$ だけで価値を学ぶ `search-only`、および学習と検証の抽出対象から当該対局を除外する `exclude` である。
標準の学習設定（標準レシピ）およびループの対照設定には現行挙動の `keep` を指定し続ける。
変更対象はRustのMNSD読み込み拡張 `mnsd_reader`（および内部の終局理由復号を共有する `crates/minase/src/training/records.rs`）、Pythonの学習器とサイクル実行器 `tools/train/zero/`、借用機操作とループ駆動部 `scripts/vast/zero/` と `scripts/loop/`、学習系列の進捗集計 `tools/train/progress/`、および関連する設計判断の記録（ADR）と手引きである。
自己対局生成器とMNSD版4の二進形式は変えない。
完了条件は、両変更の実装、処理の各判断段階での自動テスト、分岐元の親系列の実データを用いた件数照合、既存テスト一式と静的検査の通過、およびリプレイバッファADRの置き換えと手引きの更新を終えることである。

## 状態

起案。2027年1月2日に起案した。同日の[事前診断](../measurements/adhoc/run-02-resign-and-maxply-diagnostics.md)により、[提案](../proposals/archived/alphazero-replay-window-and-resign-calibration.md)が挙げた3候補のうち候補2（複数手連続の投了条件）を見送り、候補1（リプレイバッファ上限の採用局面数指定）と候補3（3,000手上限引き分け局の学習設定オプション）を本設計書へ引き継いだ。いま詰まっている点はなく、次の一手は専用ブランチとworktreeを作ってフェーズ1から実装に着手することである。

## 目的

無人の改善ループ [`run-02`](../loop/run-02/retrospective.md) では、2回目の強化学習のサイクル100に追加学習を行った親ネット（以下、親系列 `cycles-loop-rl3-base-v4` のサイクル100）から10サイクルずつ分岐させて学習設定を比較した。
その結果、リプレイバッファ上限を従来の150万局から24,000局へ縮め、価値の教師 $\lambda v + (1 - \lambda) z$ における探索値 $v \in [0, 1]$ の混合比 $\lambda$ を0.333から0.667へ引き上げ、最新サイクルの新規訓練局面数に対する1サイクルの抽出標本数の比（抽出倍率）を1から4へ増やした分岐 `b0011` が最高成績を収めた。
本書は、この設定の下で観測された2つの副作用を解消し、次のループ実行（`run-03` 相当）で検証できる基盤を整えることを目的とする。

第1に、各サイクルの自己対局は目標局面数（100万局面）に達した塊（一定局数ごとに保存するファイル単位）で停止するのに対し、リプレイバッファの上限だけが対局数で指定されていた。
そのため、$\lambda$ や棋力の変化によって1局の平均手数が伸びると1サイクルあたりの対局数が減り、同じ対局数上限でもバッファ内に含まれる総局面数が増えてしまう交絡が生じていた。
上限を採用局面数へ統一することで、平均手数の変化によるバッファの拡大を抑える。

第2に、[事前診断](../measurements/adhoc/run-02-resign-and-maxply-diagnostics.md)により、`b0011` で3,000手上限に達して引き分けた対局（全訓練局面の3.71%）のうち89.7%（有利側勝率0.80以上の大差に限っても79.4%）が、後半1,000手を通じて一方的な優劣がついたまま寄せきれずに引き分け結果 $z = 0.5$ を貼られていると分かった。
この影響を `run-03` で対照（`keep`）と直接比較できるよう、学習器とループへ `max_ply_draw` の3モードを導入する。

## 適用範囲

本書の対象は次のコンポーネントである。

- 終局理由の復号の内部共有：`crates/minase/src/training/records.rs`（`#[doc(hidden)]` モジュール内で `Outcome::decode` を `mnsd_reader` から呼べるように可視性を広げるのみ。公開APIや探索の挙動は変えない）
- RustのMNSD読み込み拡張：`tools/train/zero/mnsd_reader/`（`scan.rs`、`lib.rs`、`python.rs`、`tests.rs`）
- PythonのAlphaZero型学習器とサイクル実行器：`tools/train/zero/minase_zero/`（`data.py`、`train.py`、`external.py`、`runner.py`、`__main__.py`）、現行の勾配比較スクリプトの配置先 `tools/train/zero/compile_gradients.py`、およびテスト `tools/train/zero/tests/`
- 借用機操作と無人の改善ループ：`scripts/vast/zero/`（`zero_vast.py`、`rental.py`、`test_vast_zero.py`）、`scripts/loop/`（`kinds.py`、`kinds/training.toml`、`training_output_schema.json`、`session.py`、`training.py`、`runner.py`、`colab_rental.py`、および各フェーズテスト）
- 学習系列の進捗集計：`tools/train/progress/series_progress.py` および `test_series_progress.py`
- 関連文書：リプレイバッファに関するADRの置き換え、[強化学習を回す手引き](../guides/alphazero-training.md)、[定例測定と設定リファレンス](../guides/alphazero-training-reference.md)、および[無人の改善ループの操作の手引き](../guides/loop.md)

次は対象外とする。

- `crates/minase` の自己対局生成器 `minase data zero-selfplay` の挙動と、MNSD版4の二進形式（理由14はすでに記録されている）。
- 投了条件の変更（候補2は事前診断で見送りとした）。
- 候補3の各モードの実際の棋力比較（`run-03` 以降の無人の改善ループ運用で評価する）。
- 凍結済みの過去記録（`docs/measurements/alphazero-multi-gpu/compile-gradients.py`、`docs/training/alphazero-rl-2/cycles.csv`、および `data/loop/run-01/`・`run-02/` の台帳）の書き換え。
- 3,000手引き分けに関する既存の[ADR](../adr/draw-zero-self-play-games-at-3000-plies-and-keep-them-for-training.md)の置き換え（本書では標準設定および対照設定を `keep` のまま維持するため、既定を変える採否決定の時点で置き換える）。

## 依存関係

- 根拠となる[提案](../proposals/archived/alphazero-replay-window-and-resign-calibration.md)と[事前診断の測定記録](../measurements/adhoc/run-02-resign-and-maxply-diagnostics.md)。
- 置き換え対象の[リプレイバッファのADR](../adr/sample-as-many-positions-as-generated-from-a-zero-replay-buffer-of-the-latest-1-5-million-games.md)、および関係する[3,000手引き分けのADR](../adr/draw-zero-self-play-games-at-3000-plies-and-keep-them-for-training.md)と[最終診断のADR](../adr/mask-impossible-policy-labels-and-diagnose-the-zero-trainer-on-final-weights.md)。
- 親系列データ `cycles-loop-rl3-base-v4`（サイクル1〜100）。ネットワーク接続ストレージ（NAS）上の全100サイクルについて、`selfplay/summary.json` に正の整数の `training_positions`（654,353〜1,090,730局面）と空でない `training_files` が存在する。また、`b0011`（旧上限24,000局）のサイクル101〜110はいずれも直近13サイクルを使っており、13サイクルの和は11,799,388〜12,400,776局面、14サイクルの和は12,688,618〜13,262,870局面であった。これらの集計と実データ照合の記録は完了時に `docs/measurements/zero-replay-positions-and-max-ply-draw/` へ残す。
- テストの設計と運用は[テストの手引き](../guides/testing-minase-rules.md)と[テスト運用の手引き](../guides/testing-operations.md)に従う。

## 設計判断

利用者は2027年1月2日に、候補2を見送り、候補1（リプレイバッファ上限の採用局面数指定）と候補3（3,000手上限引き分け局の学習設定オプションを `run-03` で比較可能にする構成）を本設計書として起案し、実装と検証の完了まで進めることを決定した。
後方互換を残さない破壊的変更と fail fast（不正入力や欠落を暗黙に補わず直ちにエラーにする原則）はリポジトリの共通方針である。
以下の設計詳細は準備調査と議論を経て確定した。

| 論点 | 採る方式 | 棄却した代案 |
|---|---|---|
| リプレイバッファ上限の指定 | `replay_buffer_games` / `--replay-buffer-games` を残さず `replay_buffer_positions` / `--replay-buffer-positions` へ完全置換し、各サイクルの `selfplay/summary.json` の `training_positions`（検証対局および理由14を含む生成時の採用局面数）の和が上限を超えない直近の連続サイクルを採用する。 | 対局数指定と併用する案（設定が二重化し保守が増える）、`exclude` 時にMNSDを走査して上限を数える案（実行器の責務が肥大化し、除外率で参照サイクル数まで動いて比較が交絡する）。`exclude` では理由14の分（`b0011` で平均3.7%）だけ学習対象局面が減るが、生成時の採用局面数でサイクル範囲を固定するほうが範囲選択と除外効果を切り分けられる。 |
| ループ対照の局面数上限 | `scripts/loop/kinds/training.toml` の対照値を `replay_buffer_positions = 12600000` とする。`b0011`（旧上限24,000局）の全10サイクルで直近13サイクルを再現する範囲（12,400,776〜12,688,617局面）に収まり、`run-02` 全10分岐96サイクルでも96サイクル中94サイクルで13サイクルに揃うためである。 | `13000000`（`b0011` の前半5サイクルが14サイクルへ広がる）、`12500000`（全分岐で96サイクル中90サイクルにとどまる）。なお1,260万局面は `b0011` の範囲を再現する対照値であり、棋力上の最適値ではない。 |
| ループの事前上限検査 | `scripts/loop/kinds.py` の `validate_training_settings` で `replay_buffer_positions >= target_positions` を検査し、局数単位（例：`24000`）の誤指定を借用前に拒否する。実際の生成量は目標の100万局面を塊の端数ぶん超え得るため（親系列の最大は1,090,730局面）、サイクル実行器側の実際の生成局面数による最新サイクル超過検査はそのまま残す。 | 事前検査を置かない案（旧習慣の誤入力で借用機を起動してから失敗する）、汎用サイクル実行器 `runner.py` にまで `target_positions` との大小制約を強制する案（小規模テストや任意上限の自由度を狭める）。 |
| 候補3のオプション名と標準設定 | コマンドライン引数および設定ファイル上で必須の列挙設定 `max_ply_draw` / `--max-ply-draw` とし、値は `keep`、`search-only`、`exclude` の3通りとする。標準レシピおよびループの対照設定には現行挙動の `keep` を明示する。自己対局生成器には効かず学習器の読み込みと損失だけに効く旨をdocstringと手引きに明記する。 | 2つの真偽値フラグに分ける案（`exclude` と `search-only` の矛盾した組合せが生じる）、省略時に `keep` へフォールバックする案（暗黙の既定値を禁じる規則に反する）。 |
| `exclude` の除外範囲と基準件数 $L$ | `mnsd_reader` の適格判定（価値と方策候補を持ち除外フラグがない局面を選ぶ処理）で理由14の対局を訓練と検証の双方から除外する。`--samples latest` の基準となる最新サイクル訓練局面数 $L$、リプレイバッファ全体の訓練局面数 $T$、および抽出数 $S = L \times \text{sample\_multiplier}$ はすべて除外後の件数を使う。除外された対局も `FileInfo.game_numbers` へ残し、重複対局検査と `read_selected` での全手順再生による形式検査は省略しない。 | 訓練のみ除外して検証集合（20局に1局をハッシュで分けた対局群）に残す案（検証集合にのみ大差局の $z = 0.5$ が残り、過学習の監視に使う「検証 − 訓練標本」の対局結果に対する価値損失 `value_result` の差が、`run-02` で観測された理由14比率5%前後において理由14の損失約1.09と通常局約0.45の差により約+0.03も人為的に膨らむ）、除外前の $L$ を使う案（残存局面の実効抽出倍率が上がり別変更が混ざるうえ件数欄が二重化する）。 |
| `search-only` のデータ表現と損失 | `mnsd_reader` は局面ごとの8ビット符号なし整数（u8）配列 `max_ply_draws`（理由14なら1、それ以外は0）を返す。Python側の読み込み境界（`_dataset`）で `Dataset.search_only`（`max_ply_draw == "search-only"` のときだけ理由14が真、それ以外は全偽のbool配列）を作る。損失計算関数 `compute_losses`（訓練と診断から `compute_training_losses` 経由で呼ばれる）は、16ビット整数 `values`（0〜65,535）を単精度浮動小数点数（float32）で正規化して通常教師 `target = (1 - λ) * results + λ * (values / 65_535)` を求めた後に `torch.where(search_only, values / 65_535, target)` を適用する。`_batch` の4要素の返り値は変えない。 | 終局理由コード全体をPythonへ渡す案（コード14の知識がPython側へ重複する）、既存の対局結果配列 `outcomes`（先手勝ち0、後手勝ち1、引き分け2）に値3を足す案（`results` 計算と `external.py` を壊す）、`_batch` の返り値を5要素に増やす案（`external.py` や凍結済み `compare-validation.py` の4要素展開を壊す）、$\lambda$ を局面ごとのテンソルにする案（`keep` 時でも浮動小数点丸めが変わり得る）。 |
| 診断指標と理由14件数の記録 | 学習後の最終診断 `diagnose()` は訓練と同じ `compute_training_losses` を共用し、`value` は選択モードの実効教師に対する損失、`value_result` は全モードで元の対局結果 $z$ に対する損失とする。`FileInfo` には全モード共通で、ファイル内の適格な理由14の局面数（除外前の件数）を `max_ply_draw_training_count` と `max_ply_draw_validation_count` として持たせ、`summary.json` に記録する。 | 診断の `value` だけ `keep` と同じ混合教師で計算する案（訓練と診断で損失関数の定義が分岐する）、`value_result` から理由14を除く案（1更新を構成する分割単位であるミクロバッチごとの平均×局面数という累計の分母が崩れる）。 |
| 初期化・再開・完了照合 | `--init` では親チェックポイントに `max_ply_draw` を要求しない（既存の親 `cycles-loop-rl3-base-v4/cycle-0100` をそのまま使える）。`--resume` では `--max-ply-draw`、`--data-list`、および `--latest-data` を必須の照合専用引数とし、チェックポイント内の `config`（`max_ply_draw`、`data`、`latest_data`）と一致しなければ分散学習基盤の起動前に拒否する。サイクル実行器の学習集計照合と `zero_vast.completed_branch_cycles` にも `max_ply_draw`、`train_summary["config"]["value_lambda"]`、およびサイクル番号の昇順（古い順）のファイル列照合を加える。 | 再開時にモードやファイル列の照合を省く案（`keep` と `search-only` は抽出列の検査和が一致するため手動再開時の取り違えを即時検出できず、上限変更によるファイル列変化も再開時にすり抜ける）。 |
| 凍結済み勾配比較スクリプトの扱い | `read_replay_buffer` の引数変更の影響を受ける凍結済みの `docs/measurements/alphazero-multi-gpu/compile-gradients.py` は書き換えず、[テスト運用の手引き](../guides/testing-operations.md)に従い、現行の勾配比較スクリプトを `tools/train/zero/compile_gradients.py` として新設し、`test_compile.py` の参照先をそちらへ移す。 | 凍結済みの測定記録配下のスクリプトを直接書き換える案（測定記録の凍結規則に反する）、`read_replay_buffer` に暗黙のデフォルト引数を入れる案（フォールバック禁止の方針に反する）。 |
| ADRの扱い | 候補1は[旧リプレイバッファADR](../adr/sample-as-many-positions-as-generated-from-a-zero-replay-buffer-of-the-latest-1-5-million-games.md)を新しいADRで置き換えて `docs/adr/archive/` へ移す。候補3は標準設定および対照設定が `keep` のままなので[3,000手引き分けADR](../adr/draw-zero-self-play-games-at-3000-plies-and-keep-them-for-training.md)は置き換えず、実験設定の例外の位置づけと3モードの仕様を学習器のdocstringと手引きに残す。 | 候補3でも既存ADRを今すぐ置き換える案（標準レシピの既定変更が未確定のままADRを書き換えることになる）。 |

## リプレイバッファの採用局面数上限

### 選択規則と境界条件

サイクル実行器 `tools/train/zero/minase_zero/runner.py` の `replay_buffer(options, cycle, replay_buffer_positions)` と借用機管理 `scripts/vast/zero/zero_vast.py` の `_replay_files(root, folders, replay_buffer_positions)` は、最新のサイクルから過去へさかのぼり、各サイクルの `selfplay/summary.json` にある `training_positions` を加算する。
なお、`selfplay/summary.json` の `training_positions` は自己対局生成器が検証対局を含めて採用した局面数（`counts.positions`）であり、学習器が検証対局を除いて数える `training_count` とは区別する。

- `training_positions` が欠落している、整数でない（`bool` を含む）、または1未満の場合は明示的な `ValueError` で失敗させる。
- 累計に当該サイクルの `training_positions` を足した値が `replay_buffer_positions` を超える場合、最新サイクル単体での超過なら `ValueError` とし、それ以外は当該サイクルを含めずに打ち切る（さらに古いサイクルを飛ばして追加しない）。
- 累計がちょうど `replay_buffer_positions` と等しくなった時点で打ち切る。
- 借用機への転送見積もり（`zero_vast.estimate_transfer_bytes` および `branch_replay_upload_files`）は、当該サイクルの `selfplay/summary.json` が既に存在すればそのサイクルから、未生成なら直前の完了サイクルから同じ規則で過去へさかのぼる。

### 影響範囲と進捗集計

次の箇所から `replay_buffer_games` / `--replay-buffer-games` を完全に取り除き、`replay_buffer_positions` / `--replay-buffer-positions` へ置き換える。

- サイクル実行器：`tools/train/zero/minase_zero/runner.py` および `__main__.py`（`Options`、引数定義、`replay_buffer()`、サイクル台帳の `replay_buffer_positions` 欄、docstring）。
- 借用機とループ駆動部：`scripts/vast/zero/zero_vast.py`、`rental.py`、`scripts/loop/colab_rental.py`、`scripts/loop/training.py`、`scripts/loop/runner.py`（転送ファイル選択、転送量見積もり、完了照合）。
- ループ種別定義とセッション：`scripts/loop/kinds.py`、`scripts/loop/kinds/training.toml`、`scripts/loop/training_output_schema.json`、`scripts/loop/session.py`（変更可能な整数設定の集合 `TRAINING_INTS` と候補設定の上書き許可集合 `TRAINING_TUNABLES`、`replay_buffer_positions >= target_positions` の検査、対照値 `12600000`、出力JSONスキーマ、プロンプトへの単位および `max_ply_draw` の意味の明記）。
- 学習系列の進捗集計：`tools/train/progress/series_progress.py` の `CYCLE_RECORD_FIELDS` と仕様表から旧列 `setting_replay_buffer_games` を削除し、サイクル台帳の `replay_buffer_positions` を読む `setting_replay_buffer_positions` と、`training_summary.config.max_ply_draw` を読む `setting_max_ply_draw` を追加する。

既存の `data/loop/shared-ledger.jsonl` には `replay_buffer_games` が含まれないため移行は不要である。
一方、旧キーのみを持つ完了済みの `data/loop/run-01/`・`run-02/` の保存済み種別定義や旧系列（`alphazero-rl-2` 等）のサイクル台帳は意図した破壊的変更により新コードでは再読み込み・再集計できない。旧記録は書き換えず、過去の実行や旧台帳の参照には当時のコミットを使う旨を手引きへ明記する。

## 3,000手上限引き分け局の扱い

### 読み込み拡張 `mnsd_reader` と復号の契約

`crates/minase/src/training/records.rs` および `tools/train/zero/mnsd_reader/src/`（`scan.rs`、`lib.rs`、`python.rs`）を次のように変更する。

- `crates/minase/src/training/records.rs`（`#[doc(hidden)]` モジュール内）の `Outcome::decode(result: u8, reason: u8)` を `pub fn decode` として公開し、`scan.rs` が対局ヘッダの結果バイトと終局理由バイトの組を `Outcome::decode` で検証・復号できるようにする。これにより、理由14に勝敗結果（0または1）を組み合わせた不正入力や未知の終局理由も `scan` で `read_selected` と同じ契約で拒否する。
- `scan_file(path, exclude_max_ply_draws: bool)` と `read_selected(path, training_indices, diagnostic_indices, include_validation, exclude_max_ply_draws: bool)` に必須の真偽値引数を追加する。`read` は全件を返す参照経路として維持し、`read_validation`（探索なしの人間棋譜専用）は従来の抽出対象のまま、共有の `Records` に全0の `max_ply_draws` 列を付けて返す。
- 共通の適格判定により、`exclude_max_ply_draws` が真かつ `Outcome::MaxPlyDraw`（理由14）の対局に属する項目は、訓練（`training_count`）および検証（`validation_count`）の双方の計数と保持から除外する。
- 除外された対局も `FileInfo.game_numbers` へ登録し、`read_selected` での全手順再生と形式検査（不正な着手・候補・確率和の検出）は省略しない。
- `FileInfo` に全モード共通でファイル内の適格な理由14の局面数（除外前の件数）を表す `max_ply_draw_training_count: u64` と `max_ply_draw_validation_count: u64` を持たせ、Pythonの `info_dict` でも同名の整数キーとして返す。`_read_selected` の `scan` と再生の `FileInfo` 一致検査が、これら2欄の一致も自動的に検証する。
- `Records` とPythonの `record_dict` に局面ごとの8ビット符号なし整数（u8）配列 `max_ply_draws`（`Outcome::MaxPlyDraw` の対局に属する局面なら1、それ以外は0）を追加する。

### 学習器 `data.py`・`train.py`・`external.py` の契約

- `data.py` の `Dataset` に `search_only: NDArray[np.bool_]` を追加する。`_dataset(raw, info, *, max_ply_draw: str)` は `max_ply_draw == "search-only"` のときだけ `max_ply_draws != 0` を真とし、`keep` と `exclude` では全要素を偽にする。参照用の `read_file(path)` には暗黙の既定値を持つ引数を足さず、既存呼び出し（`compare-validation.py` 等）を保つため常に全要素が偽（`keep` 相当）の参照読み込みとする。損失試験で `search-only` を扱う場合は `Dataset` を直接組み立て、学習データの読み込み口である `read_replay_buffer` は必須のキーワード引数 `max_ply_draw: str` を受け取る形に統一する。
- `read_replay_buffer` は `max_ply_draw` が `("keep", "search-only", "exclude")` のいずれかであることを検査し、`exclude_max_ply_draws = (max_ply_draw == "exclude")` を `mnsd_reader.scan` と `read_selected` へ渡す。
- `exclude` のとき、`training_count`、`file_training_counts`、`replay_buffer_training_count`、通し番号、`--samples latest` の基準数 $L$、および整数指定の `--samples` 上限はすべて除外後の値で一貫させる。除外後に最新サイクルの訓練局面、検証集合、または訓練診断標本が空になれば、既存の空集合検査でエラーにする。
- `train.py` の `_batch` は既存の4要素 `(logits, policy, results, values)` のまま維持する（`external.py` や `compare-validation.py` の展開を変えない）。訓練ループと `diagnose()` では `search_only = torch.from_numpy(data.search_only[indices]).to(device)` を作り、`compute_training_losses` から `compute_losses` へ渡す。
- `compute_losses` は単精度浮動小数点数（float32）で通常教師 `target = (1 - value_lambda) * results + value_lambda * (values / 65_535)` を計算した後、`target = torch.where(search_only, values / 65_535, target)` を適用する。`value_result` は全モードで元の `results` に対する二値交差エントロピーのままとする。`torch.compile` の対象である `TrainingModule` は変更しない。
- `external.py` は `compute_losses` を呼ばず自前で検証損失を計算しており、`_batch` の4要素契約も変わらないため、`_dataset` 呼び出しに `max_ply_draw="keep"` を明示する以外の挙動変更はない。
- `train.py` の `summary.json` と `config` に `max_ply_draw`、リプレイバッファ全体の適格な理由14の訓練局面数 `max_ply_draw_training_count`、最新サイクル分の `latest_max_ply_draw_training_count`、および最新サイクル検証側の `latest_max_ply_draw_validation_count` を記録する。`exclude` では検証集合からも理由14が除かれるため、検証の `value_result` の絶対水準を他モードと直接比べず、同一分岐内の過学習診断および固定のαβ探索との対局で評価する旨をdocstringと手引きに記す。

### 初期化・再開・実行器・ループの照合

- `minase_zero train --init` は、親チェックポイントの `config` に `max_ply_draw` が存在しなくてもそのまま開始できる（既存の親 `cycles-loop-rl3-base-v4/cycle-0100/train/checkpoint.pt` からの分岐を保証する）。
- `minase_zero train --resume` は、`--lr` に加えて `--max-ply-draw`、`--data-list`、および `--latest-data` を必須の照合専用引数として受け取る。`resume()` は分散学習基盤（Lightning Fabric）の起動前に、チェックポイントの `config["max_ply_draw"]` の存在・妥当性・引数との一致、ならびに `--data-list` の内容と `config["data"]`、`--latest-data` と `config["latest_data"]` の完全一致を検査し、1つでも食い違えば即座に失敗させる。
- `runner.py` の `training_command` は、新規開始でも再開でも今回選択した `files` を書いた `train-data.json` と `current_files`、および `--max-ply-draw` を学習器へ渡す（再開時に `train-data.json` が欠落していればエラーにする）。
- `runner.py` の `_validate_training_summary_settings` に `max_ply_draw`、`value_lambda`、`data`、および `latest_data` の一致検査を追加する。サイクル台帳の `settings` にも `max_ply_draw` を記録する。
- `scripts/vast/zero/zero_vast.py` の `completed_branch_cycles` で、`replay_buffer_positions` と `max_ply_draw` を台帳行から、`max_ply_draw` と `value_lambda` を `train_summary["config"]` から照合する。あわせて、各サイクルの `replay_buffer_positions` からサイクル番号の昇順（各サイクル内は `training_files` 順）の相対パス列を再構成し、台帳の `training_files` および `train_summary["config"]["data"]` と一致することを照合する。
- `scripts/vast/zero/rental.py` と `scripts/loop/colab_rental.py` では、サイクル実行器へのコマンド引数が `branch.settings` から自動展開されるため `max_ply_draw` の個別配線は不要であり、転送対象の選択に `replay_buffer_positions` を渡す変更と、分岐完了時の成果物照合で `completed_branch_cycles` と整合する検査を通す変更を行う。
- `scripts/loop/kinds.py` の `TRAINING_ENUMS`（`TRAINING_TUNABLES` の構成要素）に `"max_ply_draw": ("keep", "search-only", "exclude")` を追加し、`scripts/loop/kinds/training.toml` の `control_settings` に `max_ply_draw = "keep"` を設定する。`scripts/loop/training_output_schema.json` と `scripts/loop/session.py` のプロンプトにも同項目と意味を追加する。

## 実装フェーズ

1. **フェーズ1：リプレイバッファの採用局面数上限への置換（候補1）**
   - `runner.py`、`__main__.py`、`zero_vast.py`、`rental.py`、`colab_rental.py`、`loop/kinds.py`、`kinds/training.toml`、`training_output_schema.json`、`loop/training.py`、`loop/runner.py`、`loop/session.py`、`series_progress.py`、および各テストを `replay_buffer_positions` へ完全置換する。
   - 完了条件：候補1の単体テストと、`scripts/vast/zero/`、`scripts/loop/`、`tools/train/progress/`、および `tools/train/zero/` の既存テスト一式が通ること。
2. **フェーズ2：MNSD拡張と学習器・サイクル実行器への `max_ply_draw` 導入（候補3の核）**
   - `crates/minase/src/training/records.rs`（`Outcome::decode` の内部公開）、`tools/train/zero/mnsd_reader/`（`scan.rs`、`lib.rs`、`python.rs`、`tests.rs`）、`tools/train/zero/minase_zero/`（`data.py`、`train.py`、`external.py`、`runner.py`、`__main__.py`）、および `tools/train/zero/compile_gradients.py`・`tests/` を実装する。フェーズ2の時点でサイクル実行器と学習器の引数契約を整合させる。
   - 完了条件：`mnsd_reader` のRustテストとビルド、`tools/train/zero` の新規・既存テスト（`tests.strict_run`）、および `minase` ワークスペースの標準検査が通ること。
3. **フェーズ3：借用機・ループ・進捗集計への配線、実データ照合、および文書更新**
   - `zero_vast.py`、`rental.py`、`colab_rental.py`、`scripts/loop/`、`series_progress.py` へ `max_ply_draw` と強化した完了照合を接続し、テストを追加する。
   - NAS上の親系列実データ（`cycles-loop-rl3-base-v4/cycle-0094/selfplay/chunk-00003.mnsd`）で `mnsd_reader.scan` の実測値が独立に算出した期待値（訓練は除外前61,103局面、理由14が3,000局面、除外後58,103局面、検証は除外前8,996局面、理由14が3,000局面、除外後5,996局面）と一致することを確認し、対照値1,260万局面の集計とあわせて `docs/measurements/zero-replay-positions-and-max-ply-draw/` へ記録する。
   - 新しいリプレイバッファADRの作成と旧ADRの `archive/` 移動、[alphazero-training.md](../guides/alphazero-training.md)・[alphazero-training-reference.md](../guides/alphazero-training-reference.md)・[loop.md](../guides/loop.md) の更新（既存のコマンド例に未反映だった引数もあわせて更新する）、および本設計書の凍結を行う。
   - 完了条件：すべてのテスト、静的検査、リンク検査、および文書推敲を通過すること。

## 検証

[テストの手引き](../guides/testing-minase-rules.md)の「判断のある段で検査する」に従い、各判断の境界値を最小の資源と層で検証する。

- **リプレイバッファ範囲選択（`test_runner.py`、`test_vast_zero.py`）**：`replay_buffer()` と `_replay_files()` を直接呼び、対局数基準と採用局面数基準で選択サイクルが変わる入力、累計が上限とちょうど一致する場合、1局面超過する場合、最新サイクル単体で超過する場合、`training_positions` 欠落・真偽値・0以下の拒否、分岐境界をまたぐ選択を検証する。
- **ループ事前検査とスキーマ（`test_loop_phase5.py`、`test_loop_phase7b.py`）**：`replay_buffer_positions < target_positions` の拒否、`max_ply_draw` の3値受理と不正値拒否、現行出力スキーマと許可キー集合 `TRAINING_TUNABLES` の一致を検証する（破壊的変更前の旧仕様が通らないこと専用のテストは追加しない）。
- **MNSD読み込み拡張（`mnsd_reader/src/tests.rs`）**：既存の `max_ply_draw_keeps_all_policy_positions_with_draw_outcomes` を活かしつつ、通常の引き分け（千日手等）と理由14を混在させた版4データで、正常系として `exclude_max_ply_draws=false/true` の双方について `scan` と `read_selected` の件数一致、理由14の除外前の件数欄、除外後の通し番号の連続性、訓練と検証の双方からの除外、`max_ply_draws` 列の正確性、および `game_numbers` への除外対局の保持を検証する。異常系として、理由14に勝敗結果を組み合わせた不正入力の `scan` での拒否と、除外対局内の不正着手・破損の `read_selected` での検出を検証する。
- **抽出とデータ変換（`tools/train/zero/tests/`）**：`read_replay_buffer`、`counts`、および `_dataset` を直接呼び、`exclude` 時の $L, T, S$ と複数巡、端数切り捨て、除外後の最新空集合や検証空集合でのエラー、重複対局検出、および `keep`/`search-only`/`exclude` による `Dataset.search_only` の生成を検証する。
- **損失と勾配（`tools/train/zero/tests/`）**：小さなテンソルで `compute_losses` を直接呼び、通常の引き分けと理由14を同じバッチに含め、$v \ne 0.5$ かつ非ゼロのlogitで `keep` と `search-only` の損失値・勾配を手計算と照合する。`search-only` で理由14の勾配が結果 $z$ に依存しないこと、`keep` が全偽マスクと一致すること、および `value_result` が元の $z$ に対する損失を保つことを検証する。
- **初期化・再開・照合（`test_training_options.py`、`test_runner.py`、`test_vast_zero.py`）**：`max_ply_draw` 欄を持たない親チェックポイントからの `--init` 成功、`resume()` 冒頭での `max_ply_draw` 不一致（特に `keep` と `search-only` の取り違え）・キー欠落・`data`/`latest_data` 不一致の拒否を検証する。あわせて `runner.py` と `zero_vast.py` について、テスト用の擬似接続と台帳ファイルを使い、`max_ply_draw`、`value_lambda`、およびサイクル番号昇順のファイル列の不一致が拒否されることを検証する。中断前後の重みと学習曲線の一致は既存の `test_training_options.py` の小規模学習・再開試験を活用し、理由14を含む代表例で通す。
- **親系列の実データ確認（CPU）**：`cycles-loop-rl3-base-v4/cycle-0094/selfplay/chunk-00003.mnsd` で `mnsd_reader.scan` が独立に算出した期待値（訓練は除外前61,103局面、理由14が3,000局面、除外後58,103局面、検証は除外前8,996局面、理由14が3,000局面、除外後5,996局面）と一致することを確かめる。
- **GPU上のbf16（16ビット浮動小数点形式）数値検証の要否**：今回の変更は読み込み層と `torch.compile` の外側にある単精度損失計算のみであり、コンパイル対象（`TrainingModule`）と自動混合精度の範囲を変えないため、[コンパイルした学習の数値の教訓](../lessons/check-compiled-training-numerics-on-the-gpu-in-bf16.md)に基づくGPU上のbf16検証は不要とする。
- **全体の回帰確認**：[テスト運用の手引き](../guides/testing-operations.md)に従い、`tools/train/zero`（`tests.strict_run`、失敗・スキップ0件）、`tools/train/progress`（`test_series_progress`）、`scripts/vast/zero`（`test_vast_zero.py`、Python 3.11含む）、`scripts/loop`（全フェーズテスト、Python 3.11含む）、`mnsd_reader` の `cargo test` と `cargo clippy`、`minase` ワークスペースの標準検査、および `python3 scripts/ci/check_doc_links.py` をすべて通過させる。

## 完了条件

次のすべてを満たし、有効な仕様をdocコメント・ADR・手引きへ移して本書を凍結したときに完了とする。

1. `replay_buffer_games` / `--replay-buffer-games` が対象コードベースと現役手引きから除去され、`replay_buffer_positions` / `--replay-buffer-positions` による採用局面数上限がサイクル実行器、借用機転送、ループ（対照値 `12600000`）、および進捗集計で一貫して動作する。
2. 必須設定 `max_ply_draw` / `--max-ply-draw`（`keep`、`search-only`、`exclude`）が `mnsd_reader`、学習器、サイクル実行器、借用機、ループ（対照値 `keep`）、および進捗集計へ接続され、既存の親チェックポイントからの初期化、同一設定での再開、および設定・ファイル列不一致の拒否が動作する。
3. 「検証」節に挙げたすべての新規テスト、実データ件数照合の記録、既存テスト一式、静的検査、およびリンク検査が[テスト運用の手引き](../guides/testing-operations.md)の基準で通過する。
4. 旧リプレイバッファADRが新ADRへ置き換えられ、手引きの記述とコマンド例が最新仕様と整合し、本文を編集したすべての文書が推敲を通過している。

## 参考資料

- 先行実装の局面数上限管理：KataGo `python/shuffle.py`（コミット `d91ea855`、`docs/research/alphazero-training-sample-selection.md` で確認済み）。
- 関連提案と事前診断：[提案](../proposals/archived/alphazero-replay-window-and-resign-calibration.md)、[run-02事前診断](../measurements/adhoc/run-02-resign-and-maxply-diagnostics.md)、[`run-02`振り返り](../loop/run-02/retrospective.md)。
- 関連ADR：[リプレイバッファのADR](../adr/sample-as-many-positions-as-generated-from-a-zero-replay-buffer-of-the-latest-1-5-million-games.md)、[3,000手引き分けのADR](../adr/draw-zero-self-play-games-at-3000-plies-and-keep-them-for-training.md)、[最終診断のADR](../adr/mask-impossible-policy-labels-and-diagnose-the-zero-trainer-on-final-weights.md)。
- 現行コード（コミット `6022d1c5`）：`crates/minase/src/training/records.rs`、`tools/train/zero/minase_zero/{runner,data,train,external,__main__}.py`、`tools/train/zero/mnsd_reader/src/{scan,lib,python}.rs`、`scripts/vast/zero/{zero_vast,rental}.py`、`scripts/loop/{kinds,session,training,runner,colab_rental}.py`、`scripts/loop/kinds/training.toml`、`scripts/loop/training_output_schema.json`、`tools/train/progress/series_progress.py`。
