# AlphaZero型探索の深層強化学習を回す手引き

本書は、AlphaZero型探索のネットを育てる深層強化学習（RL）について、標準レシピ、セッションの起動から経過確認までの通常手順、停止と再開の操作、障害時の調査、および設定変更の進め方を定める。
定例の測定手順、各コマンドのオプション、ソースコードの固定値、標準レシピの根拠、および関連文書の置き場所は、[AlphaZero型探索の定例測定と設定リファレンス](alphazero-training-reference.md)にまとめた。
本書には、実行者（人間およびエージェント）が手順どおりに実行する作業だけを書く。
実行者が判断を仰ぐ相手と、対話できる端末で認証を行う人を、本書では利用者と呼ぶ。

費用、進捗の判定、および伸びが止まったときの学習率の引き下げといった進め方の規則と、学習の現在の状態は[強化学習の2回目の実行の設計書](../plans/alphazero-rl-2.md)（以下、設計書）にある。
本書の標準レシピと手順は、20ブロック256チャネルのネットで始める2回目の学習を対象とする。
2回目の学習で使う機械は、設計書のフェーズ2でvast.aiのRTX 4090を4枚積んだものに決めた。
この機械の起動スクリプトによる手順は、[セッションを起動する](#セッションを起動する)の節にある。

学習器と実行器は[複数GPU化の設計書](../plans/archived/alphazero-multi-gpu.md)の作業で改め、標準レシピの方法と値は[学習レシピを先行実装に揃える設計書](../plans/archived/zero-recipe-precedents.md)の作業で先行エンジンに揃えた。
学習は、借りた機械のGPUの枚数によらず全体のバッチ1,024で行い、実行器はColabの機械とvast.aiの機械を引数で選ぶ。
サイクル32で中断した1回目の学習（10ブロック128チャネル）の起動スクリプトと測定スクリプトは、測定記録の`docs/measurements/alphazero-rl/`に残っている。

| したいこと | 読む場所 |
|---|---|
| サイクルを回す | [標準レシピ](#標準レシピ)と[通常の手順](#通常の手順) |
| 10サイクルごとの定例測定を行う | [定例測定と設定リファレンス](alphazero-training-reference.md#定例の測定を行う) |
| 止めて再開する | [止めて再開する](#止めて再開する) |
| 止まった原因を調べる | [止まったときに調べる](#止まったときに調べる) |
| 探索回数、ネットの大きさ、学習率などを変える | [設定を変える](#設定を変える) |
| 引数、サブコマンド、固定値を調べる | [定例測定と設定リファレンス](alphazero-training-reference.md#オプション一覧) |
| 標準レシピの根拠を調べる | [定例測定と設定リファレンス](alphazero-training-reference.md#標準レシピの設定と根拠) |
| 記録の欄、式、方式の理由を調べる | [定例測定と設定リファレンス](alphazero-training-reference.md#詳細の置き場所) |

## 前提

- **設計書の確認**：学習を再開する前と設定を変える前に、設計書の「状態」の節を読む。再開の時期と、次に回すサイクルの設定はそこで決まる。
- **作業場所とNASのパス**：コマンドは、明記した箇所を除いて作業機のリポジトリのルートで実行する。本書の`$A`は作業機にNFSでマウントしたNASのパス`/mnt/synology_nas/minase/alphazero`であり、シェルで`A=/mnt/synology_nas/minase/alphazero`と設定してから使う。
- **サブコマンドの起動**：`minase_zero`のサブコマンド（実行器の`run-cycles`など）は、`tools/train/zero`を作業ディレクトリにして`uv run --frozen python -m minase_zero <サブコマンド>`で起動する。学習器の`train`だけは、`uv run --frozen torchrun --standalone --nproc-per-node <GPUの枚数> -m minase_zero train ...`で起動する。
- **Python環境の導入**：Pythonの環境がない作業ツリーでは、`bash tools/train/zero/setup.sh`で導入する。
- **関連する手引き**：機械を借りる操作は[借りる機械の操作の手引き](alphazero-machines.md)に、ネットの出力の照合は[出力の照合の手引き](alphazero-network-check.md)に、対局の測定の規約は[棋力測定の手引き](sprt.md)にある。

## サイクルの全体像

RLは、次の3つの工程を1サイクルとして繰り返す。

- **生成**：前のサイクルのネットを使い、訓練局面が目標の100万に届くまで自己対局する。
- **学習**：直近のサイクルのデータ（リプレイバッファ）から抽出した局面でネットを更新する。
- **照合**：学習したネットをminaseが正しく読めることを確かめる。

照合に通ったネットが、次のサイクルの生成に使われる。

### 系列とNASの置き場所

作業機で動く実行器が、借りたGPUの機械でサイクルを回し、出力をそのつどNASへ受け取る。
実行器は、出力の置き場所と記録を分けた学習の単位を**系列**と呼ぶ。
1回目の学習の`cycles/`、`cycles.jsonl`、および`nets/cycle-NNNN.onnx`を本線とし、それ以外を別系列とする。

2回目の学習の出力は別系列`cycles-rl2-az`として置き、本線は変更しない。
準備の作業で作った別系列`cycles-rl2`の初期ネットは、ネットの構成が異なるため使わない。
NASの`$A`の下にある主な置き場所は次のとおりである。

| 置き場所 | 内容 |
|---|---|
| `cycles-rl2-az/cycle-NNNN/` | サイクルの生成、学習、および照合の出力。`cycle-0000/`には初期ネットとそのチェックポイントを置く |
| `nets/cycles-rl2-az/cycle-NNNN.onnx` | 照合に通って確定したネット |
| `cycles-rl2-az.jsonl` | サイクルごとの記録 |
| `cycles-rl2-az-sessions.jsonl` | セッションで回したサイクルごとの開始と終了の時刻、および開始と終了の残高 |
| `rentals.jsonl` | 機械を借りた時刻と止めた時刻、および残高 |
| `seed-ledger.jsonl` | 生成に割り当てたシードの台帳。1回目の学習と共有する |
| `logs/runner-<セッション名>.log` | 起動スクリプトと実行器のログ |
| `external/cycles-rl2-az/` | 固定の検証用データによる診断の出力 |
| `validation/` | 固定の検証用データ`zero-validation-games.mnsd`、選別した棋譜`selected.ndjson`、選別の報告`selection.json`、および照合の報告`replay.json`。読み取り専用 |

### 1サイクルの時間と費用の目安

環境ごとの1サイクルの所要時間と費用は次のとおりである。
CUはColabの計算単位を指す。

| 環境と条件 | 1サイクルの時間 | 1サイクルの費用 | 根拠 |
|---|---|---|---|
| ColabのG4（20ブロック256チャネル） | 約1時間（見込み） | 約9 CU（見込み） | 設計書の「費用」の節 |
| vast.aiのRTX 4090を4枚（推論転送の削減前） | 約36分 | 約1.23米ドル | [vast.aiの測定](../measurements/alphazero-multi-gpu/alphazero-multi-gpu-vast.md) |
| vast.aiのRTX 4090を4枚（推論転送の削減後、サイクル1） | 31.4分 | 約1.00米ドル | [1サイクルの記録](../measurements/alphazero-inference-transfer/alphazero-inference-transfer-cycle.md) |
| vast.aiのRTX 4090を4枚（2回目学習サイクル100分岐、リプレイバッファ4万局、1時間1.76〜2.08米ドル） | 約10.5分（中央値629秒） | 約0.31〜0.36米ドル | [変更後の測定](../measurements/alphazero-rl-gpu-speedup/alphazero-rl-gpu-speedup-after.md) |
| ColabのL4（1回目の学習、10ブロック128チャネル） | 約1時間 | 約2 CU | 1回目の学習の実績 |

サイクル100から分岐した試験系列では、借りた機械で生成、学習、および照合のどのプロセスも動いていない工程の切れ目の時間が、実行器の受信と監視の改修により中央値143秒から72秒へ縮んだ。
残りの大半は、学習の後に照合を起動する前に学習の出力を受け取る約45秒である（[変更後の測定](../measurements/alphazero-rl-gpu-speedup/alphazero-rl-gpu-speedup-after.md)）。
また、自己対局の生成器の出力キャッシュは、1手64回の探索の生成を約17%速くする（[キャッシュの測定](../measurements/alphazero-rl-gpu-speedup/alphazero-rl-gpu-speedup-cache.md)）。

## 標準レシピ

以下は、2026年11月16日時点の2回目の学習の標準レシピである。
1回目の学習から変えた項目は、2026年11月15日の利用者の決定で先行するチェスと将棋のエンジンの方法と値に揃えたものであり（[学習レシピを先行実装に揃える設計書](../plans/archived/zero-recipe-precedents.md)）、その他の値は1回目のサイクル26〜32を回した設定と同じである。
各項目の設定根拠は[定例測定と設定リファレンス](alphazero-training-reference.md#標準レシピの設定と根拠)にまとめた。

### 実行器の標準コマンド

起動スクリプトは、実行器`minase_zero run-cycles`を次の引数で走らせる。

```sh
# tools/train/zeroで実行する
uv run --frozen python -m minase_zero run-cycles --machine colab --session <セッション名> \
  --cycle-cu <1サイクルの見込みのCU> --root "$A" \
  --cycles-dir cycles-rl2-az --base-cycles-dir cycles-rl2-az --branch-from 0 \
  --generation-commit <コミット> --trainer-commit <コミット> \
  --first-cycle <最初のサイクル> --last-cycle <最後のサイクル> \
  --deadline <終了期限> --cycle-minutes <1サイクルの見込みの分> \
  --start-position initial --generation-seed-offset 300000000 \
  --target-positions 1000000 --chunks 20 --simulations 32 --threads-per-gpu 4 --games-per-thread 128 \
  --replay-buffer-games 1500000 \
  --batch-size 1024 --lr 0.04 --momentum 0.9 --weight-decay 0.0001 --clip-grad-norm 10 \
  --value-lambda 0.333 --precision bf16 --checkpoint-steps 50 \
  --train-seed-base 20261100 --minase <作業ツリー>/target/release/minase --poll-seconds 60 \
  --nn-cp-per-logit 1072.6529541015625
# 最初のサイクルが1のセッションでは --cycle1-reference-summary <生成器の集計summary.json> を加える
# vast.aiの機械では、--machine colab --session ... --cycle-cu ... の代わりに --machine vast --vast-instance <インスタンスの番号> を渡す
```

セッションごとに値の変わる引数は、次の規則で決める。

| 引数 | 値 |
|---|---|
| `--lr` | 基準の学習率。0.04で始める。伸びが止まったと判定されて利用者が承認したら、次のサイクルから0.004、0.0004、0.00004の順に下げる。値を変えるサイクルの前でセッションを区切る（設計書の「伸びが止まったとき」の節） |
| `--cycle1-reference-summary` | サイクル1の対局数の上限を見積もるのに使う生成器の集計`summary.json`。最初のサイクルが1のセッションだけに与える。系列`cycles-rl2-az`のサイクル1には`$A/transfer-vast/cycle-0001/selfplay/summary.json`を与えた（設計書の「着手時に補った決定」の節） |
| `--machine`と機械ごとの引数 | Colabの機械では`--machine colab`、セッション名の`--session`、および1サイクルの見込みのCUの`--cycle-cu`を渡す。vast.aiの機械では`--machine vast`とインスタンス番号の`--vast-instance`を渡す |
| `--deadline`、`--cycle-minutes` | 借りた機械の終了期限と、その機械での1サイクルの見込みの時間（設計書の「系列の置き場所と起動」の節）。vast.aiの機械では、終了期限は起動スクリプトが決める |

### 実行器が自動起動する生成器と学習器

実行器は、各サイクルで借りた機械の生成器と学習器を次の引数で自動起動するため、実行者がこれらを手入力する必要はない。
山括弧の値は実行器がサイクルごとに決める。
各引数の正本は[定例測定と設定リファレンス](alphazero-training-reference.md#オプション一覧)にある。

```sh
# 生成
minase data zero-selfplay --output-dir cycles-rl2-az/cycle-NNNN/selfplay \
  --nn-model <前のサイクルのネット> --nn-backend tensorrt --generation-commit <コミット> \
  --start-position initial \
  --seed <サイクル番号×10⁹＋3×10⁸> --games <見積もった対局数> --chunk-games <対局数÷20の切り上げ> \
  --target-positions 1000000 --simulations 32 --resign-threshold <過去の生成の集計から較正した閾値> \
  --threads <4×GPUの枚数> --devices <GPUの枚数> --games-per-thread 128

# 学習
torchrun --standalone --nproc-per-node <GPUの枚数> -m minase_zero train --init <前のサイクルのcheckpoint.pt> \
  --data-list cycles-rl2-az/cycle-NNNN/train-data.json --latest-data <最新のサイクルのファイル...> \
  --out-dir cycles-rl2-az/cycle-NNNN/train --samples latest --cycle NNNN --seed <20261100＋サイクル番号> \
  --batch-size 1024 --micro-batch-size 256 --lr 0.04 --momentum 0.9 --weight-decay 0.0001 \
  --clip-grad-norm 10 --value-lambda 0.333 --precision bf16 --checkpoint-steps 50 \
  --device cuda --replay-threads <使えるCPUの数÷GPUの枚数の切り捨て> --trainer-commit <コミット>
```

### ネットの構成と初期ネット

ネットはAlphaZeroの形の20ブロック256チャネルのResNetであり、パラメータ数は25,182,204である。
ネットの大きさは、`minase_zero init`で初期ネットを作るときに決まる。

サイクル1は`cycles-rl2-az/cycle-0000/`の初期ネットから学習を始め、以後のサイクルは前のサイクルのチェックポイントから続ける。
初期ネットは`minase_zero init --blocks 20 --channels 256 --seed 20261116 --out-dir <出力先> --trainer-commit <コミット>`で作った（[初期ネットの照合の記録](../measurements/zero-recipe-precedents/zero-recipe-precedents-initial-net-check.md)）。

### 1回目の学習からの変更点

1回目の学習のサイクル26〜32の設定から、次の12項目を変更した。
これら以外の値は1回目のサイクル26〜32と同じである。

- ネットの構成と大きさ
- 開始局面と序盤の指し手
- 探索回数の乱択の有無
- 記録する価値
- 投了
- 手数の上限に達した対局の扱い
- 補助目標の有無
- 学習率の予定
- バッチ正規化の移動統計の扱い
- リプレイバッファと抽出
- 系列の置き場所
- 系列の基本シードの加算値

### 止まる条件と見直す条件

| 時点 | 条件 | 対応 |
|---|---|---|
| サイクルの開始前 | 終了期限までの残り時間が`--cycle-minutes`の分数に満たないか、Colabの機械で残高が`--cycle-cu`未満 | 実行器が次のサイクルを始めずに正常終了する |
| 生成の後 | 手数の上限で引き分けた対局が10%を超えた | 上限または投了の条件を見直す |
| 照合 | `check status=1` | 実行器が止まる。[止まったときに調べる](#止まったときに調べる)に従う |
| 定例の測定 | 設計書の「伸びが止まったとき」の節の判定で、伸びが止まった | 同じ節に従い、学習の記録に異常がなければ、利用者の承認を得て次のサイクルから`--lr`を1/10にする |

## 通常の手順

次の順に進める。

1. [起動の前に確かめる](#起動の前に確かめる)
2. [セッションを起動する](#セッションを起動する)
3. [経過を確かめる](#経過を確かめる)
4. [定例の測定への案内](#定例の測定への案内)

### 起動の前に確かめる

作業機でコミットの状態を確認し、各サイクルの集計に使う`minase`をビルドする。

```console
git status && git rev-parse HEAD              # 借りた機械へ送るコミットを確かめる
cargo build --release --bin minase            # 実行器が各サイクルの集計に使う
```

起動の前に、次の4点も確認する。

- **初回のみの準備**：最初の1回だけは、[借りる機械の操作の手引き](alphazero-machines.md)の1節の準備を行う。
- **コミットの確定**：借りた機械には指定したコミットの書庫を送るため、コミットしていない変更は使われない。
- **Colabの認証と残高**：Colabの機械を使う場合は、`colab usage`で認証と残高を確かめる。認証が切れていれば利用者が対話できる端末で実行して認証し直し、残高と料金が次に回すサイクルの見込みに足りない場合は設計書の「費用」の節に従う。
- **シード区間の重複確認（初回のみ）**：最初のセッションを起動する前に、シードの台帳`seed-ledger.jsonl`を調べ、サイクル1〜50で生成に使うシードの区間が既存のどの区間とも重ならないことを確かめる。各サイクルの区間は、基本シード（サイクル番号×10⁹＋3×10⁸）の次の値から対局数の上限の個数だけ続く。詳細は設計書の「系列の置き場所と起動」の節にある。

### セッションを起動する

借りる前に、出品の料金と回すサイクルの範囲の見込みを利用者へ示して承認を得る。
その後、作業機で実行器を走らせる作業ツリーの根（`$W`）へ移り、bashで起動スクリプトを実行してセッションを1つ起動する。

なお、ONNX RuntimeのGitHubリポジトリが2026年11月17日から404を返して書庫を取得できないため、下のコマンドの起動スクリプトのパスは、書庫をNASから送る`docs/measurements/alphazero-rl-gpu-speedup/alphazero-rl-gpu-speedup-before/launch-vast.py`に読み替える（[借りる機械の操作の手引き](alphazero-machines.md)の7.1節）。

```bash
A=/mnt/synology_nas/minase/alphazero
W=<実行器を走らせる作業ツリー>
C=$(git -C $W rev-parse HEAD)
L=<ラベル。例：rl2-c0001-0003>
cd $W
nohup setsid python3 docs/measurements/alphazero-rl-2/alphazero-rl-2-sessions/launch-vast.py \
  --offer <出品のID> --label minase-$L --image nvidia/cuda:13.0.3-base-ubuntu24.04 \
  --hours <自己停止までの時間> --commit $C --root $A --salvage-dir $A/salvage \
  -- --cycles-dir cycles-rl2-az --base-cycles-dir cycles-rl2-az --branch-from 0 \
  --generation-commit $C --trainer-commit $C \
  --first-cycle <最初のサイクル> --last-cycle <最後のサイクル> --cycle-minutes <1サイクルの見込みの分> \
  --start-position initial --generation-seed-offset 300000000 \
  --target-positions 1000000 --chunks 20 --simulations 32 --threads-per-gpu 4 --games-per-thread 128 \
  --replay-buffer-games 1500000 \
  --batch-size 1024 --lr 0.04 --momentum 0.9 --weight-decay 0.0001 --clip-grad-norm 10 \
  --value-lambda 0.333 --precision bf16 --checkpoint-steps 50 \
  --train-seed-base 20261100 --minase $W/target/release/minase --poll-seconds 60 \
  --nn-cp-per-logit 1072.6529541015625 \
  > $A/logs/runner-$L.log 2>&1 < /dev/null &
```

#### 起動スクリプトの役割と引数の決め方

2回目の学習の標準の起動スクリプトは、vast.aiの機械を借りる`docs/measurements/alphazero-rl-2/alphazero-rl-2-sessions/launch-vast.py`である。
このスクリプトは、機械を借りて環境を導入し、セッションの最初のサイクルの生成に使うネットをその機械で照合してから実行器を走らせ、最後にNASにないファイルを受け取って機械を削除する。
出品の選び方、照合の出力の置き場所、および終了時の処理は[借りる機械の操作の手引き](alphazero-machines.md)の7.1節にある。

引数と運用には次の規則がある。

- **サイクル1の参照集計**：最初のサイクルが1のセッションでは、`--`より後の引数に`--cycle1-reference-summary <生成器の集計summary.json>`を加える。
- **最初と最後のサイクル**：最初のサイクルには、`cycles-rl2-az.jsonl`の最後のサイクル番号（`tail -1 $A/cycles-rl2-az.jsonl | jq .cycle`で確かめる）に1を加えた番号を指定する。最後のサイクルには、次の測定を行うサイクルなど、止めたい番号を指定する。
- **セッション名の重複回避**：セッション名（vast.aiの機械ではラベルとログの名前に使う`$L`）は、`rentals.jsonl`と`logs/`にある過去のものと重ならないようにする。
- **自動終了の条件**：実行器は、終了期限までの残り時間が`--cycle-minutes`の分数に満たないとき、またはColabの機械で残高が`--cycle-cu`を下回るときに次のサイクルを始めず正常終了する。vast.aiの機械では残高を照会しない。
- **作業ツリーの保持と次セッション**：実行器が走っている作業ツリーは、セッションが終わるまで消さない。前のセッションが止まったら、次のセッションを同じ手順で起動する。

#### セッションを区切る時点

セッションは、次の3つの時点で必ず区切る。

- **サイクル3の後**：最初のセッションはサイクル3で区切り、学習が健全に始まったことと1サイクルの費用を確かめてからサイクル4へ進む（設計書のフェーズ2）。
- **10サイクルごとの定例の測定を行うサイクルの後**：測定の結果で次の設定が決まるため、測定を始める前にセッションを終了し、結果を待つ間は借りた機械を止める。
- **基準の学習率を下げるサイクルの前**：`--lr`の値が変わるため、その前で区切る。

### 経過を確かめる

実行器は、借りた機械の側でプロセスの終了か新しい塊の確定を待ち、待ち合わせから戻るたびに（長くても`--poll-seconds`の60秒ごとに）工程の状態をログへ書く。
ログと実行器の生存は次のコマンドで確認する。

```console
tail -f $A/logs/runner-<セッション名>.log
pgrep -af "[r]un-cycles"
```

`pgrep`のパターンには、自分のコマンド行に一致しないように角括弧を入れてある。
この形式を使わずに`kill $(pgrep -f ...)`を実行すると、自分のシェルを止めてしまう。

#### ログの読み方

| ログの行 | 意味 |
|---|---|
| `cycle=NNNN generation games=… chunk_games=… resign_threshold=…` | 生成の開始。`games`は対局数の上限、`chunk_games`は1塊の対局数、`resign_threshold`はこのサイクルの投了の閾値で、0なら投了は起きない |
| `cycle=NNNN selfplay status=<状態> received=…` | 生成の状態。`status=running`が生成中、`status=0`が生成の完了を示す |
| `cycle=NNNN train status=<状態>`、`cycle=NNNN check status=<状態>` | 学習と出力の照合の状態。`status=0`が完了であり、`check status=1`は照合の不合格である |
| `cycle=NNNN complete balance=…`（Colab）、`cycle=NNNN complete`（vast.ai） | サイクルの完了。Colabの機械では残高を併記する |
| `cycle=NNNN deadline does not allow another cycle` | 終了期限により、次のサイクルを始めずに終わる |
| `cycle=NNNN time or balance does not allow another cycle`（Colab） | 残り時間または残高の不足により、次のサイクルを始めずに終わる |
| `runner exit <コード>`（1回目学習の起動スクリプト） | 起動スクリプトが記録する実行器の終了コード。vast.aiの起動スクリプトでは`vast-instances.jsonl`の`runner_exited`に記録する |

#### サイクル完了後の健全性の確認

サイクルが終わったら、`cycles-rl2-az.jsonl`の最後の行で次の項目を見る。
どれも学習が健全に進んでいるかの目安であり、基準を外れたら設計書の該当する節に従う。

| 項目 | `cycles-rl2-az.jsonl`の欄 | 目安 |
|---|---|---|
| 開始局面の種類 | `generation.start_position` | `initial`である |
| 手数の上限で引き分けた対局 | `selfplay_summary.draw_reason_max_ply`÷`selfplay_summary.games` | 10%を超えたら、上限または投了の条件を見直す |
| 1局の手数と引き分け | `selfplay_summary.plies`÷`selfplay_summary.games`と`selfplay_summary.draws`÷`selfplay_summary.games` | 伸び続ける場合は、引き延ばしを疑う（[長い対局の集計](alphazero-training-reference.md#長い対局の集計)） |
| 投了の閾値 | `resign_calibration.threshold`と`resign_calibration.games` | 10局に1局の投了させない対局で、勝った側の記録する価値が候補の値以下になった割合の推定から決まる。最初の約15サイクルは0のままである（[投了の較正のADR](../adr/calibrate-the-zero-self-play-resignation-threshold-as-aobazero-does-and-record-the-gumbel-choice-value.md)） |
| 価値の損失 | `training_summary.diagnostics.validation.value_result` | ln 2（約0.693）より小さいのが正常である。`latest_training_sample`との差が広がったら、過学習を疑う |
| 合法手に乗る確率質量 | `training_summary.diagnostics.validation.legal_probability_mass` | 1に近い（1回目の学習のサイクル30前後で約0.996） |

サイクル間で検証集合が変わるため、損失の1サイクルごとの増減には学習の良し悪しのほかに生成した局面の分布の変化も影響する。
伸びの判断には、定例の測定での対局結果を使う。

### 定例の測定への案内

10サイクルごとに、作業機で出力の照合、固定した2つの相手（αβ探索とHaChu）との対局、固定の検証用データによる診断、および長い対局の集計を行い、測定記録と系列のページを更新する。
また、基準の学習率を下げる前と到達の判定の前には、短時間条件（STC）での対局を行う。

測定の結果で次のサイクルの設定が決まるため、測定を終えるまで次のセッションを起動しない。
具体的な手順とコマンドは、[AlphaZero型探索の定例測定と設定リファレンス](alphazero-training-reference.md#定例の測定を行う)に従う。

## 必要なときの操作

### 止めて再開する

#### 停止の手順

止めるだけなら、次のセッションを起動しなければよい。
セッションは終了期限か最後のサイクルで自動的に止まり、機械を返す。
全サイクルの出力はNASにあるため、止めても出力は失われない。

途中で止める場合は、起動スクリプトは止めずに、作業機の実行器だけを止める。
実行器が終了すると、起動スクリプトが続けて借りた機械を返す。

```console
kill -TERM $(pgrep -f "[.]venv/bin/python -m minase_zero run-cycles")
```

止めたら、理由を`rentals.jsonl`に1行追記する。
途中で止めたサイクルの消費は`cycles-rl2-az-sessions.jsonl`に入らないため、合計は`rentals.jsonl`の残高で確かめる。

#### 再開の手順とコード変更時の制約

再開は、[セッションを起動する](#セッションを起動する)の手順で止まったサイクルの番号から起動する。
同じコミットで起動すれば、受け取り済みの生成の塊と学習のチェックポイントから続きを行い、NASで完了した工程はやり直さない。

実行器のコードを変えて再開するときは、次の制約がある。

- **生成が完了している場合**：`selfplay/summary.json`がNASにあれば、生成時のコミットが異なっていてもそのまま受け入れる。
- **生成が途中の場合**：コミットが異なると実行器がエラーで止まり、開始局面の種類が保存済みの生成条件`selfplay/config.json`と異なると生成器がエラーで止まる。
- **学習が途中の場合**：学習器が同じ局面を同じ順に読むことを照合するため、リプレイバッファや学習の設定を変えると再開できない。基準の学習率`--lr`がチェックポイントの値と異なる場合も、学習器がエラーで止まる。

コードを切り替えるときは、生成が終わって学習が始まった直後に実行器を止めるのが最も無駄が少ない。
この方法で切り替えるときは、該当するサイクルの`train.started.json`や`train/`などの学習の出力を削除せず、`cycles-rl2-az/cycle-NNNN/rejected-<理由>/`へ移してから新しいコミットで同じサイクルから起動する。

### 止まったときに調べる

実行器が止まったら、ログの末尾のエラーと、該当サイクルの`cycles-rl2-az/cycle-NNNN/`にある状態ファイル（`*.started.json`、`*.exit`、`*.log`）を確認する。
機械は起動スクリプトが返しているため、調べている間に費用はかからない。

#### 出力の照合で止まった場合（`check status=1`）

`check/`の`*.compare.exit`と`*.compare.err`で不合格の組を確かめる。
照合は、PyTorchでの計算を基準に、同じネットをONNX RuntimeのCPUとTensorRTのFP16で計算した結果を288局面で比べる処理である。
目的はONNXへの書き出しの誤りや、minaseが別の手の出力を読む誤りを見つけることであり、誤りがあれば差は桁違いに大きくなると見込まれる。

CPUの照合が通っていてFP16の差だけが許容誤差をわずかに超えた場合は、FP16の丸めの累積とみられる。
ただし許容誤差は[照合のADR](../adr/compare-fp16-zero-network-probabilities-and-values-within-five-hundredths.md)の決定なので、実行者の判断では変えず、数値を添えて利用者に判断を仰ぐ。

やり直すときは、対象に応じて次の手順をとる。

- **学習をやり直す場合**：不合格の出力を[止めて再開する](#止めて再開する)と同じく`rejected-<理由>/`へ移してから再開する。
- **照合だけをやり直す場合**：照合の出力（`check/`、`check.exit`、`check.log`、`check.started.json`）を同じく`rejected-<理由>/`へ移し、学習に使った機械と同じCPUの機械で再開する。照合の最初の段の`fixture-eval`はチェックポイントからONNXを書き出し直して学習したときのONNXとバイト単位で比べるが、BatchNormの融合の丸めがCPUによって変わるため、この一致は同じCPUの機械でしか成り立たない（[出力の照合の手引き](alphazero-network-check.md)の4節）。

#### そのほかの止まり方（Colabの機械）

Colabの機械を使う場合の対応は次のとおりである。
ほかの機械の場合は[借りる機械の操作の手引き](alphazero-machines.md)に従う。

| 止まり方 | 対応 |
|---|---|
| 接続の切断 | 実行器は接続の終了コード255とHTTP 429を30秒間隔で5回まで再試行する。それでも切れた場合や、Colab側に機械を回収された場合は、同じコミットで再開する |
| 認証の切れ | `colab`が401か403を返したら、利用者が端末で`colab usage`を実行して認証し直す |
| 機械を借りられない | `colab new`が失敗してもCUは減らない。同じ日に3回続けて借りられなければ、利用者へ報告してGPU種別を決め直す |
| 残高の不足 | 実行器は正常に終了する。設計書の「費用」の節に従う |

計算を止めた後に判断を待つときは、借りた機械を返したことを確かめる。
Colabの機械では`colab sessions`で確かめる。

### 固定の検証用データを作り直す

固定の検証用データは、2026年11月15日にコミットb59eb37cで作り、NASの`$A/validation/`に置いた。
作り直すのは、NASのファイルが失われたときか、チェックサムが記録と一致しないときに限る。

作業ツリーに変更のない状態で同じコミットからビルドした`minase`を使い、lishogiの棋譜`data/lishogi/games.ndjson`（SHA-256 `58bbec58…4b5f`）から次のコマンドで生成する。

```console
python3 scripts/lishogi/select_validation_games.py --input data/lishogi/games.ndjson \
  --output <出力先>/selected.ndjson --report <出力先>/selection.json
target/release/minase data lishogi validation --input <出力先>/selected.ndjson \
  --output <出力先>/zero-validation-games.mnsd --report <出力先>/replay.json --seed 20261113
```

各コマンドの役割と出力は次のとおりである。

- **`select_validation_games.py`**：条件に合う対局を選んで入力の行のまま書き出す。
- **`minase data lishogi validation`**：選んだ対局を規則セット`lishogi`で再生して照合し、探索を行わない対局の記録として[ファイル形式の手引き](file-formats.md)のMNSDで書き出す。
- **再現性の確認**：出力の4つのファイル`selected.ndjson`、`selection.json`、`zero-validation-games.mnsd`、および`replay.json`は元と同じチェックサムになる。各ファイルのチェックサムは[基準の記録](../measurements/zero-validation-games/zero-validation-games-baseline.md)にある。

### 設定を変える

標準レシピの値は起動スクリプトの引数にある。
探索回数、ネットの大きさ、学習率などを変えるときは、まず設計書の規則に照らして変更を決め、次の順に進める。

1. 判断の理由をADRに書き、変えた時点を設計書の「状態」に書く。
2. まだ測っていない構成なら、`--cycles-dir`に本線以外の名前を指定した別系列で1サイクルの試走を行い、時間とCUを確かめる（[借りる機械の操作の手引き](alphazero-machines.md)の6節）。
3. コードの変更はブランチで行い、起動はそのブランチの作業ツリーの起動スクリプトから行ってよい。スクリプトは自分の置かれた作業ツリーの実行器を使う。

変更時には次の点も守る。

- **ネットの大きさを変える場合**：`init`で新しいネットを作り、[出力の照合の手引き](alphazero-network-check.md)で照合してから、その系列の`cycle-0000/`に置く。2回目の学習の初期ネットの先例は[初期ネットの照合の記録](../measurements/zero-recipe-precedents/zero-recipe-precedents-initial-net-check.md)である。
- **ブランチのマージ**：NASの記録はコミットのハッシュを参照するため、記録に現れたコミットのブランチはリベースせず、`--no-ff`でマージする。
- **系列ごとのシードの分離**：生成のシードは実行器がサイクル番号と`--generation-seed-offset`から決め、系列ごとに加算値を変えて区間を分ける。実行器は別系列の分も含めてシードの台帳`seed-ledger.jsonl`で重なりを検査し、加算値は1回目の学習の本線が0、2回目の学習が3×10⁸である。
