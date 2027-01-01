# 無人で改善するループの操作の手引き

本書は、AIエージェントに改良案を作らせて測定と採否の判定を自動で繰り返す実行器 `scripts/loop/loop.py`（無人で改善するループ）について、実行の開始、進行と状態の確認、一時停止と再開、期限と予算の延長、および中断した実行の終了の手順を定める。
実行の状態や採否を記録する台帳の項目、状態の遷移、保護の検査、および終了時の確認の仕様は `scripts/loop/` 配下の各モジュールのdocstringが定め、改善の種別（`strength` など）ごとの設定項目と対象範囲は `scripts/loop/kinds/` の定義ファイルが定める。
実行が終わった後の振り返りと測定記録を置く規則は、[docs/loop/README.md](../loop/README.md) に従う。

## 開始前の準備

以下のコマンドはすべてリポジトリのルートで実行する。
`start` を実行する前に、手元の計算機（以下、作業機）で次の4点を整える。

- リポジトリの `.cargo/` に未コミットの変更を残さない。
- [テスト運用の手引き](testing-operations.md#マージ前の検査) にある `cargo-nextest` と、`~/.cache/minase-clock-lint/bin/python` の仮想環境を導入しておく。
- メモリを制限してコマンドを起動する `compute`、AIエージェントを対話なしで起動する `omp`（1回の起動を以下では**セッション**と呼ぶ）、および終了時の確認で行う対局に使う外部の中将棋エンジン HaChu が実行できることを確かめる。
- 対局と速度測定に使う [標準の評価関数のネットワーク](evaluation-nnue.md) を手元のディスクまたはネットワーク接続ストレージ（NAS）に置き、速度測定を実行する論理CPU番号（`--bench-cpu` に渡す番号）には `/sys/devices/cpu_core/cpus` に含まれる性能コアの番号を選ぶ。

AlphaZero型探索の学習設定を比較する学習系列（種別 `training`）で時間単位の外部GPU計算機である借用機を使う実行、すなわち `--colab-budget-cu` または `--vast-budget-usd` に0より大きい値を渡す実行では、さらに次の準備を行う。

1. 学習後のネットの対局測定に備え、作業機で `tools/train/zero/setup.sh` を実行し、`tools/train/zero/.runtime/` と `tools/train/zero/.venv/` の推論環境を導入しておく。`start` は `tools/train/zero/env.sh` から `ORT_DYLIB_PATH` と3ディレクトリの `LD_LIBRARY_PATH` を抽出して実在を確かめ、実行の設定ファイルへ保存して測定時の子プロセスへ自動で渡す。
2. 借用機で異常が起きたときや、停止または削除を確認できない状態になったときに利用者へ知らせる通知コマンドを、`--notify-cmd` に渡せるよう用意する。
3. 各分岐の出発点になる親のネットワークを置いた、[強化学習の手引き](alphazero-training.md) が定める構成の作業ディレクトリを `--alphazero-root` に渡せるよう用意する。
4. Google Colab（以下ではColabと呼び、`--colab-budget-cu > 0` で有効化する）を使う場合は、[AlphaZero型探索で借りる機械の操作の手引き](alphazero-machines.md) の手順で公式コマンドラインツール `colab` 0.7.5 の認証を更新して有効であることを確かめ、`start` 時に `--colab-gpu` で `G4`、`A100`、または `L4` を指定する。あわせて `scripts/loop/kinds/training.toml` の `colab_profiles` にある1サイクルの見込み分数 `cycle_minutes` が、比較基準である対照設定 `control_settings` の学習量と合っていることを確かめる。現行の `cycle_minutes` は新規局面数に対する抽出倍率 `sample_multiplier = 1` の時点の値のままなので、`sample_multiplier = 4` の現在の対照設定でColabを使う前には、Colab機で1サイクルの所要時間を測り直し、利用者の承認を得て種別定義の値を更新してから `start` を実行する。実行中は、同じGoogleアカウントでほかのColab機を同時に使用しない。
5. vast.ai（`--vast-budget-usd > 0`）を使う場合は、口座に自動の残高補充と支払い用のカードを設定せず、口座の残高を `--vast-budget-usd` に渡す金額以下に保ち、`start` の直前に `vastai` コマンドの認証を更新する。

## 実行の開始と進行（`start`、`run`、`status`）

`start` は、実行のディレクトリ `data/loop/<名前>/` を作り、開始時点の `master` からビルドした判定用の `minase` 実行ファイルと速度測定のスクリプトをそこに固定する。
あわせて実行の設定と、固定した `minase` 実行ファイルおよび評価関数ファイルのSHA-256検査和を保存し、採用された変更を積むブランチ `loop/<名前>` を開始時点の `master` の先頭から作成する。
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
  --colab-budget-cu 0 \
  --vast-budget-usd 0 \
  --external-rl3-spent-usd 0 \
  --session-budget-usd 20 \
  --eval-file /mnt/synology_nas/minase/nnue/nets/<ネット>.bin \
  --hachu-bin ../hachu-debian/hachu
```

借用機を使う実行では、上の引数に加えて `--kind-limit training=<時間>`、`--notify-cmd`、および `--alphazero-root` を渡す。
Colabの枠は `--colab-budget-cu` に計算単位（CU）で指定し、`--colab-gpu` にGPU種別を渡す。
vast.aiの枠は `--vast-budget-usd` に米ドル単位で指定し、`--external-rl3-spent-usd` には3回目の強化学習と共有する上限100米ドルのうち、ループの外で使った累計額を渡す。
`--colab-budget-cu` と `--vast-budget-usd` の両方に正の値を渡した場合はColabを先に使い、CU枠の不足、作成前の認証失効、または同日3回連続の割当失敗が起きたときにvast.aiへ切り替える。
片方を0にすれば単独でも運用できる（`--colab-budget-cu 0` のときは `--colab-gpu` を省略する）。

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
  --colab-budget-cu 300 \
  --colab-gpu G4 \
  --vast-budget-usd 40 \
  --external-rl3-spent-usd 0 \
  --session-budget-usd 30 \
  --notify-cmd "<通知コマンド>" \
  --alphazero-root /mnt/synology_nas/minase/alphazero \
  --eval-file /mnt/synology_nas/minase/nnue/nets/<ネット>.bin \
  --hachu-bin ../hachu-debian/hachu
```

`start` が完了したら、`run` でループを実行する。
`run` は、期限や予算の上限に達するか全種別が終わるまで、セッションの起動と採否の測定を繰り返す。
全種別が完了したとき、または未決着の測定がない状態で上限に達したときは、終了時の確認と振り返りの生成まで行って終了する。

```console
python3 scripts/loop/loop.py run --name <名前>
```

実行の状態、残りの時間と予算、および各改良案と学習系列の分岐に対する判定は、`status` でJSONとして確認できる。

```console
python3 scripts/loop/loop.py status --name <名前>
```

## 一時停止と再開

進行中の `run` を続きから再開できる形で止めたいときは、その実行のディレクトリに空ファイル `STOP` を置く。

```console
touch data/loop/<名前>/STOP
```

実行器は `STOP` を検知すると新しいセッションと測定の開始を止め、実行中の測定を中断する。
借用機が動いていれば成果物を回収して停止および削除し、実行を中断の状態（`interrupted`）にして止まる。

続きから再開するときは、`STOP` を削除してから再び `run` を起動する。
実行器は台帳から中断前の状態と測定の実行ディレクトリを読み直し、途中の対局を同じシードのまま再開する。

```console
rm data/loop/<名前>/STOP
python3 scripts/loop/loop.py run --name <名前>
```

## 期限と予算の延長（`extend`）

期限や予算の上限に達した時点で未決着の測定が残っていた場合、実行は中断の状態（`interrupted`）になる。
また、エンジンの異常、検査和の不一致、借用機の停止や削除を確認できない状態などが起きた場合は、調査待ちの状態（`needs_investigation`）で止まる。
中断した実行や、原因を解消した調査待ちの実行を続けるときは、`extend` で期限の延長や予算の追加を行う。
`--deadline` を渡す場合は現在の期限より後の時刻を指定し、各予算の追加分には0以上の値を指定する。
ただし、`start` 時に `--colab-budget-cu` と `--vast-budget-usd` を両方0にした実行へ後から学習予算を足すこと、および `--colab-gpu` を指定せずに開始した実行へ `--add-colab-budget-cu` で正の値を足すことはエラーになる。

`extend` はまず、未処理の成果物の回収、Colabの割当解除またはvast.aiの機械の削除、および借用機の予約の精算を行い、未解決の予約が残れば設定を変えずに失敗する。
これらがすべて完了したときに限り、無効化されていたColabまたはvast.aiのうち予算枠が正のものを再び有効化する。
同様に、セッションの連続失敗で無効化されていた種別についても、未完了で、改良案が尽きておらず、かつ時間上限が正であれば再び有効化し、連続失敗の回数を0へ戻す。
学習系列では、設定を変えずに回す比較基準の分岐を**対照**、設定を変えて試す分岐を**候補**と呼ぶ。
各分岐は学習後に強さを測る選別の対局を行い、種別の最後には対照との追加対局で上位の候補を順位づけする。
学習系列の種別を再び有効化できるのは候補の順位づけが始まる前に限るため、連続失敗で無効化された学習系列を再開したい場合は、種別が完了する前、かつ候補の順位づけが始まる前に `STOP` で中断する。

`extend` は、予算枠の不足や異常などで保留になった学習系列の分岐についても、回収と精算がすべて済んだ段階で、条件を満たすものを待機の状態へ戻す。
対照の分岐は、選別の対局へ入る前に保留となっていれば、学習が途中であっても待機の状態へ戻す。
候補の分岐を待機の状態へ戻すのは、学習系列が未完了であり、かつ順位づけを行う上位の枠のうち、追加対局がまだ始まっていない枠が残っているあいだに限る。
この条件を満たす場合でも、待機の状態へ戻すのは、サイクル（自己対局と学習の1巡）をすべて完了して最終サイクルのネットワークが保存された状態で、選別の対局へ入る前に保留となっていた候補だけである。
全サイクルを終えていない候補は保留のまま残す。
予算の追加分をすべて0にして `extend` を実行した場合でも、実行器はこれらの分岐の再開を承認する操作として扱う。
続いて起動する `run` は、待機へ戻した分岐についてNAS上の完了済みのサイクルを照合したうえで、学習が途中の対照は残りの学習を再開し、全サイクルが完了している分岐は借用機を借り直さずに選別の対局へ進める。

```console
python3 scripts/loop/loop.py extend \
  --name <名前> \
  --deadline 2026-12-31T09:00:00+09:00 \
  --add-workstation-budget-hours 24 \
  --add-session-budget-usd 10 \
  --add-colab-budget-cu 0 \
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

`finish` は、借用機の削除と借用機予算の予約分の精算、および `loop/<名前>` ブランチのコミット列が台帳の採用記録と一致することを先に確かめる。
これらがすべて確認できたら、未決着の改良案を終了時の不採用（`unadopted_on_finish`）として記録し、`data/loop/<名前>/retrospective.md` に振り返りを出力して終了の状態（`completed`）にする。
借用機の削除や予約分の精算を確認できない場合、またはブランチのコミット列が台帳と一致しない場合は、未決着の改良案の状態を変えずに調査待ちの状態（`needs_investigation`）で止まるため、原因を解消してから改めて `extend` または `finish` を選ぶ。
