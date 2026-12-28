# AlphaZero型探索の定例測定と設定リファレンス

本書は、[AlphaZero型探索の深層強化学習を回す手引き](alphazero-training.md)の補助リファレンスとして、10サイクルごとの定例の測定手順、主要コマンドとサブコマンドのオプション、引数で変えられない固定値、標準レシピの設定根拠、および詳細情報の置き場所を定める。
サイクルの起動、経過の確認、停止と再開、障害時の調査、および設定変更の進め方は[深層強化学習を回す手引き](alphazero-training.md)にある。
費用、進捗の判定、および伸びが止まったときの規則と学習の現在の状態は、[強化学習の2回目の実行の設計書](../plans/alphazero-rl-2.md)（以下、設計書）にある。

本書の`$A`は作業機にNFSでマウントしたNASのパス`/mnt/synology_nas/minase/alphazero`であり、コマンドは明記した箇所を除いて作業機のリポジトリのルートで実行する。
ただし、`minase_zero`の各サブコマンドは`tools/train/zero`を作業ディレクトリにして起動する（起動方法の詳細は[前提](alphazero-training.md#前提)）。

## 定例の測定を行う

10サイクルごとに、作業機で次の4つの処理を行い、測定記録と系列のページを更新する。
また、基準の学習率を下げる前と到達の判定の前には、短時間条件（STC）の対局を行う。

1. 作業機での出力の照合
2. 固定した2つの相手（αβ探索とHaChu）との対局と集計（サイクル10に限り、乱択エンジンとの対局も加える）
3. 固定の検証用データによる診断
4. 長い対局の集計

対局はシミュレーション回数、ノード数、または深さで思考を制限し、ほかの処理も思考時間に依存しない。
したがって、作業機でほかの処理が動いていても結果は変わらない。
測定の結果で次のサイクルの設定が決まるため、測定を終えるまで次のセッションを起動しない。

### 測定の前提と共通の準備

設計書の「進捗の測定」の節に従い、対局のモンテカルロ木探索（MCTS）はサイクル1を始めたときの`master`のコミットに固定する。
そのコミットの作業ツリーを`data/worktrees/`の下に作り、その作業ツリーで`cargo build --release --bin minase`を実行してビルドし、`tools/train/zero/setup.sh`で推論の環境を導入しておく。

以降の測定のコマンドは本体のリポジトリのルートで実行し、スクリプトと対局ハーネスはその作業ツリーのものを使う。
対局の保存先と命名の規則は次のとおりである。

- **実行ディレクトリとログ**：対局の実行ディレクトリは本体の`data/matches/<測定名>`にでき、ログは`data/matches/<測定名>.log`に追記される。
- **測定名**：`alphazero-rl-2-progress-cNNNN-<相手>`とし、相手の部分は`ab500`、`hachu3`、または`random`とする。
- **シード**：過去の測定で使っていない値を使う。

### 出力の照合と固定相手との対局

サイクル20の場合の実行コマンドは次のとおりである。

```bash
source tools/train/zero/env.sh   # bashで実行する
export XDG_CACHE_HOME=$HOME/.cache
A=/mnt/synology_nas/minase/alphazero
W=data/worktrees/<固定したコミットの作業ツリー>
M=<固定したコミットの40桁のハッシュ>
S=$W/docs/measurements/alphazero-rl-2/alphazero-rl-2-routine-scripts
F=$W/docs/measurements/mcts-fixed-opponents/mcts-fixed-opponents-scripts
C=$A/cycles-rl2-az/cycle-0020
N=$A/nets/cycles-rl2-az/cycle-0020.onnx
python3 -I $S/check_outputs.py --net $C/train/model.onnx --reference $C/check/pytorch.json \
  --out $C/check-workstation
python3 -I $F/run_match.py alphabeta --harness $W/target/release/minase --mcts-commit $M --net $N \
  --nodes 500 --name alphazero-rl-2-progress-c0020-ab500 --seed <シード> --pairs 400 --concurrency 4
python3 -I $F/run_match.py hachu --harness $W/target/release/minase --mcts-commit $M --net $N \
  --hachu ../hachu-debian/hachu --depth 3 --name alphazero-rl-2-progress-c0020-hachu3 \
  --seed <シード> --pairs 100 --concurrency 4
```

#### 出力の照合の注意点

- **ネットの対応**：`$N`は、照合に通った`$C/train/model.onnx`を実行器が確定したネットとして複写したものであり、内容は同じである。
- **照合の内容**：`check_outputs.py`は、学習した機械で`fixture-eval`が書いたPyTorchの出力を基準として、作業機のONNX RuntimeのCPUとTensorRTのFP16の出力を、バッチの大きさ1、7、および256で照合する（[出力の照合の手引き](alphazero-network-check.md)の3節と5節）。
- **`--nn-cp-per-logit`の扱い**：固定したコミットの`check_outputs.py`は`--nn-cp-per-logit`を受け付けないため、ここでは渡さない。この引数が要るのは、`NnCpPerLogit`を宣言する現行版のminaseに照合させる現行版の`check_outputs.py`だけである。
- **出力先と不合格時の対応**：`--out`には存在しないか空のディレクトリを指定する。6つの組の結果は`--out`の`summary.json`に書かれ、1つでも不合格なら終了コードが1になる。不合格の場合は[止まったときに調べる](alphazero-training.md#止まったときに調べる)に従う。

#### 固定相手との対局条件と所要時間

`alphabeta`と`hachu`の対局条件は[強さを測る固定の相手の設計書](../plans/archived/mcts-fixed-opponents.md)が定め、規則や思考制限などはスクリプトの定数に固定してある。
`random`と`versus`の条件は[設計書](../plans/alphazero-rl-2.md)で定めており、ペア数などはコマンドライン引数で与える。

| サブコマンドとスクリプト | 対戦カード | 規則と手数上限 | 同時対局数 | ペア数と用途 |
|---|---|---|---|---|
| `alphabeta`（`run_match.py`） | MCTSの1手800シミュレーション 対 コミット45d5db54のαβ探索の1手500ノード | 規則セット`lishogi`、上限4,096手 | 4 | 400ペア（10サイクルごとの定例測定） |
| `hachu`（`run_match.py`） | 同じMCTS 対 深さ3に固定したHaChu | HaChu既定の規則`lion-counter:unconditional-non-lion+per-step-protection+promotion:standard+deferred-pawn-last-rank-only+forced-last-rank-promotion+repetition:forbid-any+exhaustion:none+royal-capture-only`、上限1,900手 | 4 | 100ペア（10サイクルごとの定例測定） |
| `random`（`run_rl2_match.py`） | 探索なしのネット（MCTSの1手1シミュレーション） 対 乱択エンジン | 規則セット`lishogi`、上限4,096手 | 2 | 100ペア（サイクル10の初期確認） |
| `versus`（`run_rl2_match.py`） | 2つのネットのMCTSどうし（1手800シミュレーション） | 規則セット`lishogi`、上限4,096手 | 2 | 設計書のフェーズ2でサイクル3のネットと初期ネットを比較 |

同時対局数4は、1回目の学習のネットで基準を測ったときと同じ設定である。
中断した対局は、`python3 -I $F/run_match.py resume --harness $W/target/release/minase --name <測定名>`で再開する。

サイクル10では、学習の初期の確認として、探索なしのネットと乱択のエンジンの100ペアの対局も行う。

```bash
python3 -I $S/run_rl2_match.py random --harness $W/target/release/minase --mcts-commit $M \
  --net $A/nets/cycles-rl2-az/cycle-0010.onnx --name alphazero-rl-2-progress-c0010-random --seed <シード> --pairs 100
```

所要時間は、作業機の20ブロック256チャネルのネットで、αβ探索との400ペアが約3.7時間、HaChuとの100ペアが約1時間と見込む。
これは、設計書の「進捗の測定」の節が1回目の学習のネットの実測から推論した値である。
サイクル10の測定を始める前に、サイクル10のネットで所要時間を見積もり直して利用者へ示す。

#### 対局の集計とHaChuの反則分類

対局が終わったら、固定の相手のスクリプトの`summarize.py`で集計する。
HaChuとの対局の集計で、拒否着手`rejected_moves`か不正着手`illegal_moves`が0件でなければ、`check_hachu_forfeits.py`で分類する。
既知の2つの食い違いのどちらにも当たらない`unknown`があれば、原因を調べ、結果を添えて利用者に諮る（設計書の「検証」の節）。

```bash
python3 -I $F/summarize.py data/matches/alphazero-rl-2-progress-c0020-ab500 \
  data/matches/alphazero-rl-2-progress-c0020-hachu3 > <測定記録の付随ディレクトリ>/summary.json
python3 -I $F/check_hachu_forfeits.py data/matches/alphazero-rl-2-progress-c0020-hachu3 \
  --hachu ../hachu-debian/hachu --minase $W/target/release/minase
```

### 固定の検証用データによる診断

固定の検証用データによる診断は、前回の測定より後の各サイクルについて行う。
診断のJSONは、2回目の実行の系列のページ`docs/training/alphazero-rl-2/README.md`と一緒にgitで持つため、同じディレクトリの`validation/`へ書き出す。

```console
V=$PWD/docs/training/alphazero-rl-2/validation
mkdir -p $V
(cd tools/train/zero && uv run --frozen python -m minase_zero external-eval \
  --checkpoint $A/cycles-rl2-az/cycle-NNNN/train/checkpoint.pt \
  --data $A/validation/zero-validation-games.mnsd \
  --device cuda --out $V/cycle-NNNN.json)
```

検証用データはlishogiの人間同士の棋譜から選んだ811局であり、条件と用途は[検証用データのADR](../adr/diagnose-zero-networks-on-fixed-lishogi-human-games.md)にある。
出力には、対局結果に対する価値の損失`value_result`と、人間が指した手との一致率`policy_agreement`が、全体と手数の帯ごとに記録される。
これらの値は、同じデータで診断した1回目の学習のネットの結果（[基準の記録](../measurements/zero-validation-games/zero-validation-games-baseline.md)）と並べて読む。

### 長い対局の集計

引き延ばしの兆候は、`alphazero-rl-long-games/`のスクリプトで集計する。
800手以上の対局について、手数ごとの駒数と評価値、および600手目に有利な側が勝った割合を出力する。

```console
(cd docs/measurements/alphazero-rl/alphazero-rl-long-games && \
  uv run --frozen --project <リポジトリの場所>/tools/train/zero python long_trend.py $A/cycles-rl2-az/cycle-NNNN)
```

### 測定記録と系列ページの更新

結果は、`docs/measurements/alphazero-rl-2/alphazero-rl-2-progress-cNNNN.md`に記録する（1回目の先例は[30サイクル目の記録](../measurements/alphazero-rl/alphazero-rl-restart-progress-c0030.md)）。
固定したαβ探索との対局のEloの点推定が2回続けて前回の測定を上回らなかったら、設計書の「伸びが止まったとき」の節に従う。
ただし、その対局で試行した400ペアのうち手数の上限に達して破棄したペアが5%（20ペア）を超えた回の値は判定に使わず、原因を調べて利用者に諮る。

系列を通した推移は系列のページ`docs/training/alphazero-rl-2/README.md`に置くため、測定記録にはサイクルごとの値の表を書かない（[学習の系列の記録](../training/README.md)）。
最初の定例の測定では、更新の前に`docs/training/alphazero-rl-2/`へ、空の`series.toml`と、[1回目の系列のページ](../training/alphazero-rl-1/README.md)と同じ節を持つ`README.md`を置く。

測定記録を書いたら、次の順に系列のページを更新する。

1. 固定の相手との対局を集計スクリプト`summarize.py`で集計した`summary.json`を、測定記録の付随ディレクトリ`docs/measurements/alphazero-rl-2/<測定名>/`に置く。
2. `series.toml`に、固定の相手との対局1件ごとの`[[strength]]`（サイクル番号、`summary.json`のパス、測定名、測定条件の名前）を足す。あわせて診断したサイクルごとの`[[validation]]`（サイクル番号、診断のJSONのパス）も足す。測定条件の名前はMCTSのコミットと1手のシミュレーション回数を変えない間は同じ名前にし、新しい名前を使い始めたら系列のページの「測定の条件」の節にその意味を書く。
3. リポジトリの根で、`series.toml`と実行器の系列の記録`$A/cycles-rl2-az.jsonl`から3つのCSVを作り直し、1回目の系列を参照として重ねた進捗図`progress.png`を描く。作業ツリーに`tools/train/progress`のPythonの環境がなければ、先に`uv sync --frozen --project tools/train/progress`で導入する。

   ```console
   uv run --frozen --project tools/train/progress python tools/train/progress/series_progress.py collect \
     docs/training/alphazero-rl-2 --cycles-record $A/cycles-rl2-az.jsonl
   uv run --frozen --project tools/train/progress python tools/train/progress/series_progress.py plot \
     docs/training/alphazero-rl-2 --reference docs/training/alphazero-rl-1
   ```

4. 系列のページの「状態」「読み取れること」「費用」の節を上書きし、「測定記録」の節の表に今回の測定記録の行を足す。
5. `series.toml`、3つのCSV、`progress.png`、`validation/`の診断のJSON、および系列のページを、測定記録と同じコミットに入れる。

`series.toml`の欄、CSVの列、および`--cycles-record`に渡す記録のどの欄からどの列を作るかは、`tools/train/progress/series_progress.py`のdocstringにある。

### 学習率引き下げ前と到達判定前の短時間条件対局

基準の学習率を下げる前と、到達の判定を行う前には、最新のネットのMCTSとαβ探索を、[棋力測定の手引き](sprt.md)の短時間条件（STC）で200ペア対局させる。

```bash
python3 -I $S/run_rl2_match.py stc --harness $W/target/release/minase --mcts-commit $M --net $N \
  --name alphazero-rl-2-stc-cNNNN --seed <シード> --pairs 200
```

この対局の条件と注意点は次のとおりである。

- **対局条件**：αβ探索は固定の相手と同じコミット45d5db54とそのNNUEを使う。両エンジンの`Threads`は1、置換表は256 MB、同時対局数は1、時間制御は`time=10000+100`、規則は`lishogi`、手数の上限は4,096手である。
- **1回目の学習との違い**：1回目の学習の[サイクル32の対局](../measurements/alphazero-rl/alphazero-rl-restart-stc-c0032.md)とは、規則が`JCSA`から`lishogi`に変わったこと、およびMCTSのコミットが45d5db54から固定したコミットに変わったことが異なる。
- **実行時の注意と位置づけ**：時間制御の対局は負荷の影響を受けるため、対局の間は作業機で重い処理を動かさない。このSTCの対局は到達の判定そのものではなく、判定の手順は[統括計画](../plans/alphazero.md)の「到達の判定」の節が定める。

## オプション一覧

主要3コマンド（実行器、生成器、学習器）の引数はすべて必須で既定値を持たない。
個々の引数の定義はここに並べず、`--help`と下表の正本（docstringとdocコメント）で確認する。
標準レシピで渡す値は[深層強化学習を回す手引き](alphazero-training.md#標準レシピ)にある。
値域、実行器から生成器と学習器への受け渡し、および再開時の照合条件の正本は、下表のとおりである。

| コマンド | 起動方法と役割 | 引数と契約の正本 |
|---|---|---|
| `minase_zero run-cycles` | 作業機で起動する実行器。借りた機械（`--machine colab\|vast`）で生成、学習、および照合を実行し、出力をNASへ受け取る | `tools/train/zero/minase_zero/runner.py`のdocstring |
| `minase data zero-selfplay` | 借りた機械上で実行器が起動する自己対局生成器。投了閾値は過去の集計からAobaZeroの方式で実行器が較正して渡す | `crates/minase/src/bin/minase/zero_selfplay/mod.rs`のdocコメント |
| `minase_zero train` | 借りた機械上で実行器が`torchrun --standalone --nproc-per-node <GPUの枚数>`経由で起動する学習器。`torchrun`の外では起動できない | `tools/train/zero/minase_zero/train.py`のdocstring |

中断した学習を実行器に通さず学習器だけで再開するときは、`torchrun`の下で`-m minase_zero train --resume <出力先> --device <cuda|cpu> --replay-threads <N> --lr <基準の学習率>`を実行する。
再開時には、`--lr`、教師ファイルの大きさ、局面数、および抽出の検査和がチェックポイントと照合される。
なお、GPU枚数の異なる機械で再開した場合は、加算順の違いにより途中で止めない学習の結果とはバイト単位では一致しない。

### その他のサブコマンド

| コマンド | 引数 | 使うとき |
|---|---|---|
| `minase_zero init` | `--blocks`、`--channels`、`--seed`、`--out-dir`（存在しないか空のディレクトリ）、`--trainer-commit` | ランダムに初期化したネットを作るとき |
| `minase_zero fixture-eval` | `--checkpoint`、`--onnx`、`--fixture`、`--out` | 固定の局面集でPyTorchの出力を書き出し、照合の基準にするとき |
| `minase_zero export-onnx` | `--checkpoint`、`--out`（存在しないパス） | ONNXの入力と出力の型や形を変えた後に、チェックポイントからONNXだけを書き出し直すとき |
| `minase_zero external-eval` | `--checkpoint`、`--data`（教師の種類が探索なしの[MNSD](file-formats.md)で書いた固定の検証用データのファイル1つ）、`--device`、`--out` | 固定の検証用データで診断するとき |
| `minase_zero seed-ledger` | `--ledger`（既存の台帳）、`--name`、`--seed`、`--games` | 実行器を通さずに生成するシードを台帳に登録するとき |
| `minase_zero resign-calibration` | `--summary`（サイクル1から順に並べた生成器の集計`summary.json`。複数指定可） | 次のサイクルの投了の閾値と誤りの推定を手で確かめるとき |

### 引数で変えられない固定値

以下の項目を変えるにはソースの変更が必要である。
生成器の場所は`crates/minase/src/`から、学習器の場所は`tools/train/zero/minase_zero/`からの相対パスで示す。
DDPはPyTorchの分散データ並列（DistributedDataParallel）を指す。

| 項目 | 値 | 場所 |
|---|---|---|
| 規則 | プリセット`lishogi`（`lion-counter:unconditional-non-lion+kirin-promotion-recapture+promotion:standard+lance-last-rank-rescue+repetition:fourfold-draw+exhaustion:immediate-bare-king+royal-capture-only`）。学習器も、規則が`lishogi`と一致する教師データだけを訓練に受け付ける | `bin/minase/zero_selfplay/mod.rs`の`RULES`、`tools/train/zero/minase_zero/data.py`の`_training_file_info` |
| 手数の上限 | 3,000手。到達した対局は引き分け（MNSDの終局理由14）として学習に残す | `bin/minase/zero_selfplay/mod.rs`の`MAX_PLY` |
| 開始局面の作り方 | `initial`は標準の初期局面。`shuffled-setup`は歩兵と仲人を動かさず、1〜3段目の駒を段の中で並べ替え、2枚の角行を筋の偶奇の異なるマスに置き、後手を先手と点対称に置く | `bin/minase/zero_selfplay/game.rs`、`crates/minase-core/src/position/setup.rs`の`Position::shuffled_initial` |
| 序盤の抽選 | 初期局面からの手数が0〜29の局面では、根の各辺の訪問回数に比例して指す手を抽選する | `bin/minase/zero_selfplay/game.rs`の`explorative_action` |
| Gumbelの候補数の上限 | 16 | `search/mcts/gumbel.rs` |
| Qの変換の係数 | c_visit=50、c_scale=1.0 | `search/mcts/gumbel.rs`、`bin/minase/zero_selfplay/mod.rs`の`GUMBEL_VALUE_SCALE` |
| Gumbel乱数の倍率 | 候補の抽出、逐次半減、および最後の選択のすべてで1 | `bin/minase/zero_selfplay/game.rs` |
| 記録する価値と投了に使う値 | 最後の選択の手の値。その先が確定した勝ちなら1、負けなら0 | `bin/minase/zero_selfplay/game.rs`の`selected_value` |
| 3手以内の勝ちによる打ち切り | 王手だけを読む | `search/mate_in_three.rs` |
| 探索木の容量 | 1局あたり16 MiB | `bin/minase/zero_selfplay/mod.rs`の`TREE_CAPACITY` |
| 投了の条件 | 対局番号を10で割った余りが1の対局は投了させない。ほかの対局は、手数が10以上の局面で、記録する価値が閾値より小さく、根の部分木に同一局面の反復を近似して裁定した印がなければ投了する | `bin/minase/zero_selfplay/game.rs`の`should_resign` |
| 投了の閾値の較正 | 候補0.005×(u＋1)（u＝0〜63）、推定の初期値0.10、指数移動平均の分母5,000、誤りの目標0.05。どの推定も0.05を超えなければ0.32 | `rl.py`の`resign_calibration` |
| 抽出の数 | 最新のサイクルの訓練局面数と同じ数を重複なく抽出する | `data.py`の`read_replay_buffer` |
| 検証の分割 | 対局のハッシュを20で割った余りが0の対局（約5%） | `data.py` |
| 損失 | 方策の交差エントロピーと価値の2値交差エントロピーの和。重みはどちらも1 | `train.py`の`total_loss` |
| ミクロバッチ | 256局面 | `runner.py`の`MICRO_BATCH_SIZE` |
| 学習の順伝播のコンパイル | `torch.compile`の既定のモード、`fullgraph=True`、DDPの内側。Inductorの`emulate_precision_casts`と`deterministic`を有効にする | `train.py`の`compile_training` |
| サイクルの端数 | 抽出数を全体のバッチで割った余りの局面は、そのサイクルでは使わない | `train.py` |
| ウォームアップ | 初期化からの最適化器の更新の累計sについて、基準の学習率×min(1, (s＋1)/250) | `train.py`の`WARMUP_STEPS`と`learning_rate` |
| サイクル内の学習率の予定 | ウォームアップの後は基準の学習率のまま一定 | `train.py`の`learning_rate` |
| バッチ正規化の移動統計 | 学習の各順伝播で更新し、DDPの既定どおりランク0の統計を配る | `train.py`の`training_fabric` |
| 照合の許容誤差 | CPUは、FP16へ丸めた基準に対する方策のlogitが10⁻⁴にFP16の1目盛りを足した範囲、価値が10⁻⁴。TensorRTのFP16は方策の確率が5×10⁻²、価値が5×10⁻² | `runner.py` |

## 標準レシピの設定と根拠

標準レシピの値は、ADRと利用者の決定で定めたものである。
2026年11月15日に、利用者は先例のないminase独自の方式を破棄し、先行するチェスと将棋のエンジンの方法と値に揃えると決めた（[学習レシピを先行実装に揃える設計書](../plans/archived/zero-recipe-precedents.md)の「判定の基準」の節）。
対局の勝敗で比べて決めたのは、重みの移動平均を使わないこと（1回目の学習で2026年10月31日に学び直す前の、サイクル25の比較）だけである。

| 項目 | 値 | 根拠 |
|---|---|---|
| ネット | AlphaZeroの残差ブロック20個、256チャネル、入力159面、3×3畳み込み2層の方策ヘッド、1チャネルと全結合256の価値ヘッド | [ネットの構成のADR](../adr/shape-the-zero-network-as-the-alphazero-resnet-with-a-two-layer-policy-head-and-a-one-channel-value-head.md) |
| 開始局面と序盤の指し手 | 標準の初期局面から始め、最初の30手を根の訪問回数に比例して抽選する | [序盤の抽選のADR](../adr/start-zero-self-play-from-the-initial-position-and-sample-the-first-30-moves-by-root-visit-counts.md) |
| 探索 | Gumbel AlphaZero、全手番で32回、候補16、Qの尺度1.0、Gumbel乱数の倍率1 | 序盤の抽選のADR、[探索回数のADR](../adr/search-every-zero-self-play-move-with-32-simulations-and-train-on-every-searched-position.md) |
| 1サイクルの生成量 | 訓練局面100万。目標に届いた最初の塊で締める | Gumbel dlshogiと同じ量（[1回目の実行の設計書](../plans/archived/alphazero-rl.md)の「生成と学習を交互に行う」の節）、[塊のADR](../adr/commit-zero-self-play-in-fixed-game-chunks-and-close-the-cycle-at-the-target-positions.md) |
| 生成の並列 | GPUあたり4スレッド、スレッドごとに128局 | 1回目の学習の[試走](../measurements/alphazero-rl/alphazero-rl-trial.md)で比べた組のうち最も速かった（毎秒974局面）。4枚の4090ではGPUあたり8スレッドより速かった（[vast.aiの測定](../measurements/alphazero-multi-gpu/alphazero-multi-gpu-vast.md)） |
| 系列の基本シード | サイクル番号×10⁹＋3×10⁸ | [シードの加算値のADR](../adr/take-the-zero-series-seed-offset-as-a-required-runner-argument-within-one-cycle-interval.md) |
| リプレイバッファと抽出 | 直近150万局から、最新のサイクルの訓練局面数と同じ数を局面ごとに一様に抽出する | 150万局はAobaZeroの学習器の値である（[リプレイバッファのADR](../adr/sample-as-many-positions-as-generated-from-a-zero-replay-buffer-of-the-latest-1-5-million-games.md)） |
| 学習率 | 初期化から250更新は線形に上げ、その後は基準0.04をサイクルの中で一定に保つ。伸びが止まったら0.004、0.0004、0.00004と下げる | [学習率のADR](../adr/keep-the-zero-learning-rate-constant-after-a-250-update-warmup-and-cut-it-tenfold-on-stalls.md)。0.04は利用者の決定であり、AlphaZeroの全体のバッチ4,096での学習率0.2を全体のバッチ1,024へ比例させた0.05に近く、lc0の系列にも現れる。同じ全体のバッチ1,024での直接の値は、dlshogiの学習器の既定値0.01だけである |
| 最適化器 | ネステロフのモーメンタムつきSGD、係数0.9、重み減衰10⁻⁴、勾配のノルムの上限10 | dlshogiの学習器の既定値（[学習器の設計書](../plans/archived/alphazero-trainer.md)の「着手時に補った決定」の節） |
| 価値の教師 | λ=0.333 | [定数マスクと診断のADR](../adr/mask-impossible-policy-labels-and-diagnose-the-zero-trainer-on-final-weights.md) |
| 方策の損失 | 常に不可能なラベルを除く16,108ラベルの定数マスク。合法手だけでは正規化しない | 同じADR。調べた先行実装の多くが全出力のsoftmaxで学習する（1回目の実行の設計書の「学習が動いてから決める技法」の節） |
| 補助目標 | 持たない。損失は方策と価値だけ | [補助目標なしのADR](../adr/train-the-zero-network-on-the-policy-and-value-losses-without-auxiliary-targets.md) |
| バッチと精度 | 全体のバッチ1,024局面をミクロバッチ256局面の勾配累積で学ぶ。順伝播はbf16で行い、バッチ正規化の移動統計はPyTorchとDDPの既定とする | [学習器のDDPのADR](../adr/train-zero-cycles-with-fabric-ddp-over-a-fixed-global-batch-of-1024-and-default-batch-norm-statistics.md)。ミクロバッチの256は、[実現性の実測](../measurements/alphazero-environment/alphazero-feasibility.md)でL4が最も速かったバッチ |
| 重みの移動平均 | 使わない | 1回目の学習で学び直す前のサイクル25の比較で平均のネットが強いと言えなかった（[ADR](../adr/do-not-keep-a-moving-average-of-the-zero-network-weights.md)） |
| 記録する価値と投了 | 最後の選択の手の値を記録し、AobaZeroの方式で閾値を較正し、10局に1局は投了させない | [投了の較正のADR](../adr/calibrate-the-zero-self-play-resignation-threshold-as-aobazero-does-and-record-the-gumbel-choice-value.md) |
| 手数の上限 | 3,000手。到達した対局は引き分けとして学習に残す | [手数の上限のADR](../adr/draw-zero-self-play-games-at-3000-plies-and-keep-them-for-training.md)。上限に達した対局の大半は3,000手までに終わる（[長い対局の調査](../measurements/alphazero-rl/alphazero-rl-long-games.md)） |
| 3手以内の勝ちによる打ち切り | 王手だけを読む | [打ち切りのADR](../adr/stop-zero-self-play-at-check-only-wins-within-three-plies-found-under-the-search-module.md)。dlshogiの3手詰めに当たる |
| チェックポイントの間隔 | 50更新 | 監査対応で定めた暫定値の200更新（256局面ずつ）と同じ標本数ごとに保存する |
| ゲーティング | 行わない | AlphaZeroはゲーティングなしでも学習が進む（1回目の実行の設計書の「生成と学習を交互に行う」の節） |

## 詳細の置き場所

| 知りたいこと | 場所 |
|---|---|
| サイクルの標準レシピ、起動、経過確認、停止と再開、設定変更の手順 | [深層強化学習を回す手引き](alphazero-training.md) |
| 進め方の規則（費用、進捗の判定、伸びが止まったときの学習率）と現在の状態 | [強化学習の2回目の実行の設計書](../plans/alphazero-rl-2.md) |
| 借りる機械の操作、所要時間とCUの見積もり、レンタル機 | [借りる機械の操作の手引き](alphazero-machines.md) |
| ネットの出力の照合 | [出力の照合の手引き](alphazero-network-check.md) |
| 進捗測定の固定局数とEloの読み方 | [棋力測定の手引き](sprt.md) |
| 実行器の引数、記録の欄、機械をまたぐ再開の規則 | `tools/train/zero/minase_zero/runner.py`のdocstring |
| 学習の出力の欄、損失、抽出、学習率の式、再開 | `tools/train/zero/minase_zero/train.py`のdocstring |
| 生成の条件、開始局面、塊、投了、教師の記録 | `crates/minase/src/bin/minase/zero_selfplay/`の`mod.rs`、`game.rs`、`output.rs` |
| 対局用MCTSのUSIオプション（`NnBackend`、`NnCacheDir`、`NnBatchSize`、`PolicyTemperature`） | `crates/minase/src/search/mcts/engine.rs` |
| 系列のページの置き場と節 | [学習の系列の記録](../training/README.md) |
| 系列の定義、CSVの列、進捗図の描き方 | `tools/train/progress/series_progress.py`のdocstring |
| ファイル形式の一覧 | [ファイル形式の手引き](file-formats.md) |
