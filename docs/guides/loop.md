# 無人で改善するループの操作の手引き

本書は、minaseを無人で改善するループの実行器 `scripts/loop/loop.py` について、実行の開始、進行と状態の確認、一時停止と再開、期限と予算の延長、および中断した実行の終了の手順を定める。
台帳の項目、状態の遷移、保護の検査、および終了時の確認の仕様は `scripts/loop/` 配下の各モジュールのdocstringが定め、改善の種別ごとの設定項目と対象範囲は `scripts/loop/kinds/` の定義ファイルが定める。
実行が終わった後の振り返りと測定記録を置く規則は、[docs/loop/README.md](../loop/README.md) に従う。

## 開始前の準備

以下のコマンドはすべてリポジトリのルートで実行する。
`start` を実行する前に、手元の計算機（以下、作業機）で次の4点を整える。

- リポジトリの `.cargo/` に未コミットの変更を残さない。
- [テスト運用の手引き](testing-operations.md#マージ前の検査) にある `cargo-nextest` と、`~/.cache/minase-clock-lint/bin/python` の仮想環境を導入しておく。
- メモリを制限してコマンドを起動する `compute`、AIエージェントを対話なしで起動する `omp`（1回の起動を以下ではセッションと呼ぶ）、および終了時の確認の対局に使う外部の中将棋エンジン HaChu が実行できることを確かめる。
- 対局と速度測定に使う [標準の評価関数のネットワーク](evaluation-nnue.md) を手元のディスクまたはネットワーク接続ストレージ（NAS）に置き、速度測定を固定する論理CPU番号には `/sys/devices/cpu_core/cpus` に含まれる性能コアを選ぶ。

vast.aiで時間単位で借りるGPU計算機（以下、借用機）を使う実行、すなわち `--vast-budget-usd` に0より大きい値を渡す実行では、さらに次の準備を行う。

1. vast.aiの口座に自動の残高補充と支払い用のカードを設定せず、口座の残高を `--vast-budget-usd` に渡す金額以下に保つ。
2. `start` の直前に `vastai` コマンドの認証を更新し、有効であることを確かめる。
3. 借用機の異常や削除を確認できない状態を利用者へ知らせる通知コマンドを `--notify-cmd` に渡せるよう用意する。
4. 分岐の元になる親のネットワークを置いた、[強化学習の手引き](alphazero-training.md) の作業ディレクトリを `--alphazero-root` に渡せるよう用意する。

## 実行の開始と進行（`start`、`run`、`status`）

`start` は、実行のディレクトリ `data/loop/<名前>/` を作り、開始時点の `master` からビルドした判定用の `minase` 実行ファイルと速度測定のスクリプトをそこに固定する。
あわせて設定とSHA-256の検査和を保存し、採用された変更を積むブランチ `loop/<名前>` を開始時点の `master` の先頭から作成する。
期限の `--deadline` は、`2026-12-28T09:00:00+09:00` のようにタイムゾーン付きのISO 8601形式で指定する。
作業機を測定に使う時間の枠は `--workstation-budget-hours` に、種別ごとの時間の上限は `--kind-limit <種別>=<時間>` にそれぞれ時間単位で渡し、セッションの費用の枠は `--session-budget-usd` に米ドル単位で渡す。

借用機を使わない実行の開始コマンドは次のとおりである。

```console
python3 scripts/loop/loop.py start \
  --name <名前> \
  --deadline 2026-12-28T09:00:00+09:00 \
  --workstation-budget-hours 48 \
  --kind-limit strength=36 \
  --kind-limit speed=8 \
  --kind-limit cleanup=4 \
  --bench-cpu 0 \
  --vast-budget-usd 0 \
  --external-rl3-spent-usd 0 \
  --session-budget-usd 20 \
  --eval-file /mnt/synology_nas/minase/nnue/nets/<ネット>.bin \
  --hachu-bin ../hachu-debian/hachu
```

借用機を使う実行では、`--vast-budget-usd` に借用機の予算（米ドル）を、`--external-rl3-spent-usd` に3回目の強化学習と共有する上限100米ドルのうちループの外で使った累計額を渡し、`--kind-limit training=<時間>`、`--notify-cmd`、および `--alphazero-root` を追加する。

```console
python3 scripts/loop/loop.py start \
  --name <名前> \
  --deadline 2026-12-30T09:00:00+09:00 \
  --workstation-budget-hours 72 \
  --kind-limit strength=36 \
  --kind-limit speed=8 \
  --kind-limit cleanup=4 \
  --kind-limit training=24 \
  --bench-cpu 0 \
  --vast-budget-usd 40 \
  --external-rl3-spent-usd 0 \
  --session-budget-usd 30 \
  --notify-cmd "<通知コマンド>" \
  --alphazero-root /mnt/synology_nas/minase/alphazero \
  --eval-file /mnt/synology_nas/minase/nnue/nets/<ネット>.bin \
  --hachu-bin ../hachu-debian/hachu
```

`start` が完了したら、`run` でループの進行を始める。
`run` は、期限や予算の上限に達するか全種別が終わるまで、セッションの起動と採否の測定を繰り返す。
全種別が完了したとき、または未決着の測定がない状態で上限に達したときは、終了時の確認と振り返りの生成まで行って終了する。

```console
python3 scripts/loop/loop.py run --name <名前>
```

実行の状態、残りの時間と予算、および各改良案や学習系列の分岐の判定は、`status` でJSONとして確認できる。

```console
python3 scripts/loop/loop.py status --name <名前>
```

## 一時停止と再開

進行中の `run` を続きから再開できる形で止めたいときは、その実行のディレクトリに空ファイル `STOP` を置く。

```console
touch data/loop/<名前>/STOP
```

実行器は `STOP` を検知すると新しいセッションと測定の開始を止め、実行中の測定を中断する。
借用機が動いていれば成果物を回収して機械を停止および削除し、実行を中断の状態（`interrupted`）にして止まる。

続きから再開するときは、`STOP` を削除してから再び `run` を起動する。
実行器は台帳から中断前の状態と測定の実行ディレクトリを読み直し、途中の対局を同じシードのまま再開する。

```console
rm data/loop/<名前>/STOP
python3 scripts/loop/loop.py run --name <名前>
```

## 期限と予算の延長（`extend`）

期限や予算の上限に達した時点で未決着の測定が残っていた場合、実行は中断の状態（`interrupted`）になる。
また、エンジンの異常や検査和の不一致が起きた場合は、調査待ちの状態（`needs_investigation`）で止まる。
中断した実行や、原因を解消した調査待ちの実行を続けるときは、`extend` で期限の延長や予算の追加を行う。
`--deadline` を渡す場合は現在の期限より後の時刻を指定し、各予算の追加分には0以上の値を指定する。

```console
python3 scripts/loop/loop.py extend \
  --name <名前> \
  --deadline 2026-12-31T09:00:00+09:00 \
  --add-workstation-budget-hours 24 \
  --add-session-budget-usd 10 \
  --add-vast-budget-usd 0
```

`extend` が完了したら、`STOP` が残っていないことを確かめたうえで `run` を起動して再開する。

```console
python3 scripts/loop/loop.py run --name <名前>
```

## 中断した実行の終了（`finish`）

中断または調査待ちで止まっている実行を再開せず、未決着の改良案を不採用として閉じるときは、`finish` を実行する。

```console
python3 scripts/loop/loop.py finish --name <名前>
```

`finish` は、借用機の削除と金額の予約の精算、および `loop/<名前>` ブランチのコミット列と台帳にある採用の記録の一致を先に確かめる。
これらがすべて確認できたら、未決着の改良案を終了時の不採用（`unadopted_on_finish`）として記録し、`data/loop/<名前>/retrospective.md` に振り返りを出力して終了の状態 `completed` にする。
借用機の削除や金額の予約の精算を確認できない場合、またはブランチのコミット列が台帳と一致しない場合は、未決着の改良案の状態を変えずに調査待ちのまま止まるため、原因を解消してから改めて `extend` または `finish` を選ぶ。
