# 対局条件に合う集計手順を保存済みの対局記録で確かめる

## 症状

1手2万ノードでの測定結果をまとめた文書に従い、`minase match report` を実行したところ、持ち時間の条件を満たさず集計できなかった。
作業機の再起動を挟んだ持ち時間付きの対局でも、再開前後で記録された物理メモリの総量が8 KiB異なり、別の測定機と判定されて集計できなかった。

## 原因

`minase match report` は[測定条件の校正に使うコマンド](../guides/sprt-reference.md#保存記録の集計)で、`minase match run` が完走した対局でも集計できない場合がある。
コマンドの構文を検査するだけでは、対局の思考制限や再開履歴が集計の条件に合うかどうかは分からない。

## 以後の規則

測定結果を文書にまとめるときは、思考制限や再開履歴が異なる条件ごとに保存済みの対局記録で集計コマンドを実行し、勝敗と得点分布を対局実行時の出力と照合する。

## 出典

[1手2万ノードでの世代比較](../measurements/adhoc/gen3-vs-gen2-fixed-nodes20000.md)と[再起動を挟んだ対局](../measurements/adhoc/direct-screlu-except-pawns-repeat-vs-corrected-stc.md)でそれぞれの症状を確認した。
[集計処理のテスト](../../crates/minase/src/bin/minase/match_report/report.rs)では、思考制限に関する条件を `report_rejects_movetime_and_fixed_limits` で、測定機に関する条件を `report_rejects_mixed_machines_across_invocations` で検査している。
