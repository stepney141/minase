# 無人で改善するループの実行の記録

本ディレクトリには、minaseを無人で改善するループ（以下、**ループ**）について、1回の実行ごとの測定記録と結果のまとめを置く。
ループでは、実行器 `scripts/loop/loop.py` がAIエージェントを起動して改良案を作らせ、測定と採否の判定を進めて、終了時に結果のまとめである**振り返り**（`retrospective.md`）を出力する。
開始、一時停止、延長、および終了の手順は [操作の手引き](../guides/loop.md) にあり、次の実行の予定と判断は [ROADMAP.md](../ROADMAP.md) の「現在地」に書く。

## 配置と反映の規則

実行ごとの振り返りと測定記録は、`docs/loop/<実行の名前>/` を作ってその下に収める。
開発者（以下、利用者）と対話して作業を進める主エージェントは、実行が終了した後に、`AGENTS.md` が定める手順で振り返りを別のエージェントに推敲させてから測定記録とあわせてこのディレクトリへ置き、下の索引に行を足してコミットする。
一度コミットした文書は凍結し、後から書き換えない。

振り返りには、次の実行へ知見を戻すための4つの集計表が含まれる。
主エージェントはこの集計表をもとに、着眼点の一覧 `scripts/loop/perspectives.md` への追記、改善の種別の定義 `scripts/loop/kinds/` の値の更新、[教訓](../lessons/README.md) の追加、および [提案](../proposals/README.md) の案を作成して利用者に示す。
これらの変更は無人で適用せず、利用者が承認した案だけを反映する。
採否の判定の手段や [棋力測定の手引き](../guides/sprt.md) が定める段階ゲートを変える決定は、設計判断の記録（[ADR](../adr/README.md)）に残す。

## 実行の索引

実行を終えて記録をコミットするたびに、この表へ1行足す。

| 名前 | 期間 | 採用の件数 | その実行の後に変えた観点と定義 | 振り返り |
|---|---|---:|---|---|
| `run-01` | 2026年12月26日 | 0 | `training.toml`の`estimated_branch_hours`を3.0から9.0へ引き上げ、vast.aiの出品条件に`gpu_ram>=16`（16,000 MB以上）、`compute_cap>=800`、および`dlperf>=64`を追加 | [retrospective.md](run-01/retrospective.md) |
| `run-02` | 2026年12月26日〜2027年1月1日 | 0 | `training.toml`の`estimated_branch_hours`を9.0から10.0へ引き上げ、`control_settings`のうち`replay_buffer_games=24000`、`value_lambda=0.667`、および`sample_multiplier=4`を更新し、`perspectives.md`に短期分岐での新規教師の抽出割合と対局内で一定な対局結果の暗記に関する観点6を追加（実行中にvast.aiの出品条件へMbps単位の回線速度下限`inet_down>=500`と`inet_up>=200`も追加） | [retrospective.md](run-02/retrospective.md) |
