---
name: minase-loop
description: minaseを無人で改善するループ（scripts/loop/loop.py）の開始、状態確認、一時停止と再開、期限と予算の延長、終了、および完了後の振り返りと測定記録の取り込みの手順。利用者が「ループ回して」などループの運用や事後処理を求めたときに主エージェントが読む。改良案を提出する非対話セッションでは読まない。
---

# 無人で改善するループの運用

本スキルは、実行器 `scripts/loop/loop.py` による無人の改善ループについて、利用者と対話する主エージェントが開始前の調査、起動、進行管理、および完了後の記録取り込みを進める手順を定める。
コマンドライン引数と借用機の準備条件の正は [docs/guides/loop.md](../../../docs/guides/loop.md) に、完了後の記録配置と還元の規則の正は [docs/loop/README.md](../../../docs/loop/README.md) にあり、改善種別ごとの対象範囲と設定の正は `scripts/loop/kinds/*.toml` にある。

## 開始と起動

利用者が「ループを回して」のようにループの実行を求めたときは、環境から特定できる引数を利用者に尋ねず、次の3段階で進める。

1. 前提と実行環境を自分で調べる。[docs/guides/loop.md](../../../docs/guides/loop.md) を読み、`data/loop/` に `interrupted` または `needs_investigation` で止まっている既存実行がないか確かめる。次に `git status --porcelain --untracked-files=all -- .cargo/` が空であることと、`cargo-nextest`、`compute`、`omp`、`~/.cache/minase-clock-lint/bin/python`、および外部エンジン HaChu（`../hachu-debian/hachu` など）が実行できることを確かめる。続けて [進行中の測定を確認する教訓](../../../docs/lessons/check-running-measurements-before-cpu-load.md) に従い、`pgrep -af '[m]inase (match run|spsa)|[m]atch_runner|[s]psa_runner|scripts/loop/loop.py'` で並行負荷を調べ、`/sys/devices/cpu_core/cpus` の性能コア一覧から競合しない論理CPU番号を `--bench-cpu` に選ぶ。評価関数の重みファイルは、[docs/guides/evaluation-nnue.md](../../../docs/guides/evaluation-nnue.md) の「探索の測定に使う標準のネット」が定めるSHA-256と一致するファイルを `/mnt/synology_nas/minase/nnue/nets/` または `data/` から探し、見当たらなければ同節の復元スクリプトで `data/` 配下に生成できるか確かめる。学習系列（`training`）を含める依頼のときに限り、[docs/ROADMAP.md](../../../docs/ROADMAP.md) の「開発の進め方」に未解消の前提がないか、`tools/train/zero/env.sh` の推論環境、`--alphazero-root`、`--external-rl3-spent-usd`、`--notify-cmd`、および Colab または vast.ai の認証状態を追加で確認する。
2. 実行条件を組み立てて承認を確認する。既存の中断実行がある場合は再開か新規開始かを切り分け、新規開始では調査結果から一意な `--name`、タイムゾーン付きの `--deadline`、`--workstation-budget-hours`、種別ごとの `--kind-limit`、および `--session-budget-usd` を揃えた完全な `start` コマンドを組み立てる。学習系列の指定がない依頼では、借用機を使わない構成（`--colab-budget-cu 0 --vast-budget-usd 0 --external-rl3-spent-usd 0`）を既定案とする。依頼文で期限とすべての予算上限が明示されていればそのまま次の段階へ進み、未指定の項目がある場合は、特定した環境値と提案する期限・予算・`start` コマンドを簡潔に示して利用者の承認を得てから次の段階へ進む。
3. 初期化してバックグラウンドで起動する。リポジトリのルートで `python3 scripts/loop/loop.py start ...` を実行し、続けて対話セッションが終了しても停止しないよう標準入出力を切り離して `nohup python3 scripts/loop/loop.py run --name <名前> >data/loop/<名前>/runner.log 2>&1 </dev/null &` の形で `run` を起動する。起動直後にプロセスの生存、`data/loop/<名前>/runner.log` の末尾、および `python3 scripts/loop/loop.py status --name <名前>` を確認し、異常終了していないことを確かめてから、実行名、ログパス、状態確認コマンド、および一時停止方法を利用者へ報告する。

## 状態確認・一時停止・延長・終了

進行中または停止中の実行に対する操作は、[docs/guides/loop.md](../../../docs/guides/loop.md) の該当節に従い次のとおり行う。

1. 状態を確認するときは、`python3 scripts/loop/loop.py status --name <名前>` の出力と `pgrep -af "scripts/loop/loop.py run"` によるプロセスの稼働有無を突き合わせ、現在の状態、残り時間と残り予算、および各改良案と学習分岐の判定を要約して報告する。
2. 一時停止するときは、`touch data/loop/<名前>/STOP` を作成し、`status` が `interrupted` に遷移して実行プロセスが止まったことを確かめる。再開するときは `rm data/loop/<名前>/STOP` で印を消したうえで、開始時の第3段階と同じく標準入出力を切り離したバックグラウンド実行で `run` を起動し直す。
3. 期限や予算を足して再開するときは `extend` を実行してから `STOP` がないことを確かめて `run` を起動し、再開せずに未決着の案を不採用として閉じるときは `finish` を実行する。状態が `needs_investigation` で止まっている場合は、`status_reason` と台帳およびログから原因を特定して解消するまで `extend` も `finish` も完了しないため、先に原因を調査して利用者へ報告する。

## 完了後の取り込みと還元

実行の状態が `completed` になり `data/loop/<名前>/retrospective.md` が出力された後は、[docs/loop/README.md](../../../docs/loop/README.md) と [AGENTS.md](../../../AGENTS.md) に従い次の3段階で取り込む。

1. 記録を配置して推敲を通す。`docs/loop/<名前>/` を作成し、`data/loop/<名前>/retrospective.md` と `data/loop/<名前>/measurements/*.md`（出力されている場合）をコピーする。コミット前に `agent-delegation` スキルの推敲役へコピーした文書の推敲を依頼し、意味、数値、典拠、および用語の定義を変えない指摘だけを反映する。
2. 索引を更新してリンクを検査する。[docs/loop/README.md](../../../docs/loop/README.md) の「実行の索引」にその実行の行を追記し、`python3 scripts/ci/check_doc_links.py` がエラーなく通ることを確かめる。
3. 知見の還元案とマージ判断を利用者に仰ぐ。振り返り末尾の4つの集計表から、`scripts/loop/perspectives.md` への追記案、`scripts/loop/kinds/*.toml` の設定値更新案、`docs/lessons/` への教訓追加案、および `docs/proposals/` の提案起案候補を作成して利用者に示す。あわせて `loop/<名前>` ブランチ（整理の候補が残っていれば `loop/<名前>-cleanup` ブランチも）の差分を確認して `master` へのマージ可否を尋ね、利用者が承認した変更だけを適用する。
