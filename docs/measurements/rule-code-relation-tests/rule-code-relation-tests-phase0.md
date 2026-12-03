# 規則の組どうしの関係の検査基準の固定と、既存のテストに変異を当てた結果(フェーズ0)

## 目的

[規則コードの差を、規則の組どうしの関係として検査するテストの設計書](../../plans/archived/rule-code-relation-tests.md)のフェーズ0として、テストを実装する前に、検査する関係、除外、入力の領域、証人局面と対照局面、着手の列、変異、および変異ごとの担当のテストを固定する。
あわせて、固定した変異と、2026年12月1日の測定([規則コードの分岐に入れた66個の変異](../adhoc/rule-branch-mutation-check-20261201.md))の変異を、いまのテストに当てた結果を記録する。
設計書は、この時点で固定したものを以後変えないと定めている。期待値をテストの実装と同時に決めると、実装の出力に合わせて期待値を選べてしまうからである。

## 手順とコマンドライン

固定と測定は2026年12月3日に行った。
固定した内容と再現用のスクリプトは、本記録と同じディレクトリの[rule-code-relation-tests-phase0/](rule-code-relation-tests-phase0/)にある。

| ファイル | 内容 |
|---|---|
| [relations.md](rule-code-relation-tests-phase0/relations.md) | 関係ごとの規則の組の対、根拠の条文、入力、主張、およびテストの名前。成りの判定の層の入力の表と件数 |
| [witnesses.md](rule-code-relation-tests-phase0/witnesses.md) | 証人局面と対照局面の表。名指しの着手と、規則の組ごとの絶対の期待 |
| [trajectories.md](rule-code-relation-tests-phase0/trajectories.md) | T-A、T-B、およびT-Cの着手の列 |
| [mutations.md](rule-code-relation-tests-phase0/mutations.md) | 規則の組合せに入れる変異14個と陰性対照1個の置き換え、担当のテスト、および失敗を要求する検査 |
| [baseline-results.md](rule-code-relation-tests-phase0/baseline-results.md) | 変異をいまのテストに当てた結果 |
| [discrepancies.md](rule-code-relation-tests-phase0/discrepancies.md) | 条文から導いた期待と、変異のない実装の出力の照合 |

条文から導いた期待が変異のない実装と食い違わないことは、リポジトリのルートで次を実行して確かめた。
このスクリプトは、`git archive HEAD`を一時ディレクトリへ展開し、[scratch/](rule-code-relation-tests-phase0/scratch/)の一時的な確認用のテストを足して実行する。確認用のテストは、フェーズ1以降で書くテストとは別のものであり、リポジトリには入れない。

```console
docs/measurements/rule-code-relation-tests/rule-code-relation-tests-phase0/run_witnesses.sh --qa
```

変異をいまのテストに当てる測定は、次で行った。
[run_baseline.py](rule-code-relation-tests-phase0/run_baseline.py)は、展開先に変異を1個ずつ適用し、`minase-core`のライブラリのテストと統合テストを実行して、適用を戻す。

```console
PYTHONDONTWRITEBYTECODE=1 python3 docs/measurements/rule-code-relation-tests/rule-code-relation-tests-phase0/run_baseline.py
```

固定の前に、議論の相手(`analyst`)が設計書と規則書に照らして下書きを2回レビューした。
1回目は、P-CとP-Eの入力の範囲、待機中の歩兵以外の駒へのP-AとP-B前半、到達可能性と課す主張の分離、F1の絶対の期待を課す規則の組、T-Bの3つ目の手順の開始局面、およびL-Hの対照の7件を重大な指摘として挙げた。
2回目は、直した版で7件がすべて解消し、入力の表の件数と関係ごとの検査数が表の定義から再計算した値と一致することを確かめた。

## 対象

対象は、masterのコミット`e473d335`の`minase-core`である。
規則書は[chu-shogi.md](../../rules/chu-shogi.md)の第17版である。

## 結果

条文から導いた期待と変異のない実装の出力は、先手と後手の両方で食い違わなかった。
名指しの着手は表の82行について先後それぞれ17,665組を、T-Aの手順は先後それぞれ576組を確かめた。
成りの判定の層は、15,560入力について、関数の呼び出し717,408回の出力で各関係を確かめた。主エージェントが同じスクリプトを実行し直し、同じ結果を得た([出力](rule-code-relation-tests-phase0/logs/witnesses.log))。

変異をいまのテストに当てた結果は次のとおりである。

| 群 | 検出 | 生存 | 適用不可 |
|---|---:|---:|---:|
| 規則の組合せに入れる変異14個 | 1 | 13 | 0 |
| 陰性対照1個 | 1 | 0 | 0 |
| 2026年12月1日の変異66個 | 62 | 0 | 4 |

適用不可の4個(`L2-off`、`L2-any-square`、`L2-unpromoted`、および`kirin-flag`)は、先獅子の記録を捕獲した升だけにした後のコードに、元の置き換えの対象がない。
陰性対照は、比べる2つの規則の組に共通する誤りであり、新しい関係のテストは検出しないと見込む。いまのテストは、これを検出した。

## 結論

関係、除外、入力の領域、証人局面と対照局面、着手の列、変異、および担当のテストを、[rule-code-relation-tests-phase0/](rule-code-relation-tests-phase0/)の内容で固定した。
規則の組合せに入れる変異14個のうち13個は、いまのテストでは検出できない。フェーズ1以降のテストは、これらを担当のテストが単独で検出することを目標にする。
