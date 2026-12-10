---
alwaysApply: true
agents: main
---
`AGENTS.md` の分業を omp の `task` で実行する。このリポジトリでは、omp 既定プロンプトにある委任の指針（「Prefer one agent to investigate + edit」「read known files yourself」「Read-only research MUST use scout」）より、この規則を優先する。

委任が必須になるのは次の三つの場面である。

- 計画書を新しく起案する前の調査は、`lead` に調査範囲と判断すべき問いを渡し、分析者との議論を依頼する。`lead` は、先行文献と先行エンジンの収集を `researcher` に任せ、その報告を、三つの分析者（`fable-analyst`、`astra-analyst`、`carbon-analyst`）のうち自分とモデルの系統が異なる二つに渡して議論する。親はその結論を自分で確かめてから設計を確定する。同じセッションで `lead` を起動しないまま `docs/plans/` に新しい計画書を書こうとすると、フックが拒否する。
- 起案済みの計画書に基づく実装は `implementer` に委任する。実装指示書は agent-delegation スキルの「委任の指示」節と `references/delegation-omp.md` に従い、ファイル単位の編集範囲と検証条件を明記する。`docs/` は親が編集するので、編集範囲に含めない。Claude Code と Codex の手引きの手順は使わない。親が計画用 worktree（`data/worktrees/<名前>/`）の `docs/` 以外を編集しようとするとフックが拒否するが、bash や eval で書き換えて迂回してはならない。
- 計画書を作成または大きく改訂したときは、docs-driven-dev スキルの `references/plans.md` と `docs/plans/README.md` の「レビュー」節のうち、初見の読者による可読性のレビューを `plan-reader` に、議論の相手による内容のレビューを、三つの分析者のうち自分とモデルの系統が異なる二つに依頼する。二つの分析者には同じ依頼を並列に出し、二つの指摘を親が照合する。`plan-reader` に要約の段階を依頼するときは、読む範囲として「先に読む要約」の節を指定する。

計画書に属さない質問への回答、小さな修正、デバッグは、親が自分で行ってよい。先行文献または先行エンジンのソースの事実収集だけが必要な場合は `researcher` に直接依頼する。計画書や差分の独立レビューだけが必要な場合は、同じ選び方の二つの分析者に直接依頼する。分析者には先行文献と先行エンジンの収集を依頼せず、外部の事実が必要なら `researcher` の報告を添える。`AGENTS.md` が求める文書の推敲は、`agy` を呼び出さず `proofreader` に依頼する。

`task` の各項目には `agent` を指定し、`model` は渡さない。この規則が使う agent（`lead`、`fable-analyst`、`astra-analyst`、`carbon-analyst`、`researcher`、`implementer`、`plan-reader`、`proofreader`）の定義とモデルの設定は、このリポジトリではなく利用者の omp 設定に置く。定義は `~/.omp/agent/agents/` にあり、各 agent のモデルは、frontmatter に書かれたロールを `~/.omp/agent/config.yml` の `modelRoles` で解決して決まる。議論や実装の委任は Plan mode の外で行う。
