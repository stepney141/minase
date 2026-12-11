---
alwaysApply: true
agents: main
---
このリポジトリでの委任は、`agent-delegation` スキルが定める分担と、その `references/delegation-omp.md` の手順に従い、omp の `task` で実行する。この規則は、スキルと、スキルに同梱された agent 定義（`lead`、`implementer`、`plan-reader` など）が導入済みであることを前提にする。導入していない環境では、`CONTRIBUTING.md` が示す公開リポジトリの手順で導入する。このリポジトリでは、omp 既定プロンプトにある委任の指針（「Prefer one agent to investigate + edit」「read known files yourself」「Read-only research MUST use scout」）より、この規則とスキルを優先する。

委任が必須になるのは次の三つの場面である。

- 計画書を新しく起案する前の調査は、`lead` に調査範囲と判断すべき問いを渡して依頼する。親はその結論を自分で確かめてから設計を確定する。同じセッションで `lead` を起動しないまま `docs/plans/` に新しい計画書を書こうとすると、フックが拒否する。
- 起案済みの計画書に基づく実装は `implementer` に委任する。`docs/` は親が編集するので、指示書の編集範囲に含めない。親が計画用 worktree（`data/worktrees/<名前>/`）の `docs/` 以外を編集しようとするとフックが拒否するが、bash や eval で書き換えて迂回してはならない。
- 計画書を作成または大きく改訂したときは、docs-driven-dev スキルの `references/plans.md` と `docs/plans/README.md` の「レビュー」節に従い、可読性のレビューをスキルの「初見の読者」に、内容のレビューを「議論の相手」に依頼する。

計画書に属さない質問への回答、小さな修正、デバッグは、親が自分で行ってよい。
