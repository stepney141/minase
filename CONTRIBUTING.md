# 開発の規約

## 開発ドキュメント

- `docs/` の文書構成、設計書、ADR（設計判断の記録）、提案、調査メモ、監査報告、測定記録、教訓、手引き、および ROADMAP の汎用的な書式とライフサイクルは `docs-driven-dev` スキルに従い、minase に固有の規則と索引は [docs/README.md](docs/README.md) と各ディレクトリの `README.md` で定める。このスキルを導入していない環境では、公開リポジトリ [`docs-driven-dev`](https://github.com/stepney141/docs-driven-dev) を参照する。
- 調査と議論、設計書のレビュー、実装、および文書の推敲を別のエージェントへ任せる分担と手順は `agent-delegation` スキルに従い、minase に固有の規則は `.omp/rules/minase-delegation.md` で定める。このスキルは omp 用の agent 定義（`lead`、`implementer` など）を同梱しており、導入していない環境では、公開リポジトリ [`agent-delegation`](https://github.com/stepney141/agent-delegation) の手順で導入する。
- 公開クレート（`minase-core` と `minase`）の非 `#[doc(hidden)]` な公開 API の `//!` と `///` は、docs.rs の読者向けに英語で記述し、リポジトリ内部の相対パス（`docs/adr/` 等）や内部開発手順を含めない。内部共有モジュールは互換性を保ったまま `#[doc(hidden)]` とし、開発者向けの日本語仕様コメントを残してよい。
- 学習の系列が進むたびに書き換える記録は `docs/training/<系列名>/` に、1回の測定で凍結する記録は `docs/measurements/` に置く。ただし、minaseを無人で改善するループの実行で作った振り返りと測定記録は `docs/loop/<実行の名前>/` に置く。系列のページの節と道具は [docs/training/README.md](docs/training/README.md) に、ループの記録の規則と索引は [docs/loop/README.md](docs/loop/README.md) に従う。
- テストの設計、期待値の導出、および検出力の確認に関する汎用原則は `spec-first-testing` スキルに従い、テストを書く範囲、検証の層、および決定性の規則は [docs/guides/testing-minase-rules.md](docs/guides/testing-minase-rules.md) で、マージ前のローカル検査とテスト運用は [docs/guides/testing-operations.md](docs/guides/testing-operations.md) で定める。このスキルを導入していない環境では、公開リポジトリ [`spec-first-testing`](https://github.com/stepney141/spec-first-testing) を参照する。
- Markdown の文書を移すか名前を変えたときは、その文書を指すリンクと、その文書の中の相対リンクを同じコミットで直す。リンク先の Markdown の文書が存在するかは `python3 scripts/ci/check_doc_links.py` で検査でき、CI と push 前の git のフック（`.githooks/pre-push`）も同じ検査を行う。このフックは、クローンごとに一度 `git config core.hooksPath .githooks` を実行して有効にする。
- 現役の調査メモにプロジェクト固有の節が混在していないか、当時の前提と切り離せない旧メモが決着時に `docs/research/archived/` へ移されているか、および [docs/research/README.md](docs/research/README.md) の索引と整合しているかは `python3 scripts/ci/check_research_archive.py` で検査でき、CI も同じ検査を行う。

## コミットとリリース

- コミットメッセージは Conventional Commits 1.0.0 に従い、件名を `<type>(<scope>): <summary>` の形の英語の命令形で書く。scopeは変更したモジュール名（`search`、`eval`、`movegen`、`usi`、`match` など）とし、省略してもよい。
- typeは次のとおり使い分ける。`feat`は利用者から見える機能の追加と、探索・評価・時間管理のうち棋力に影響する変更に使う。`fix`は不具合の修正、`perf`は探索結果を変えない速度改善、`refactor`は挙動を変えない構造変更、`test`はテストだけの変更、`docs`は docs/、chu-shogi.md および測定記録の変更、`build`は依存関係とビルド設定の変更、`ci`は .github/workflows/ と scripts/ci/ の変更、`revert`は過去のコミットの取り消し、`chore`はそれ以外に使う。探索木を変える速度改善は`perf`ではなく`feat`と書き、SPRTにかける。
- typeは、そのコミットが探索結果を変えるかどうかの申告でもある。`feat`と`fix`は探索結果を変えてよいという申告であり、`revert`を除くそれ以外のtypeは、探索結果を変えないという申告である。CIと`scripts/bench/check_bench_unchanged.py`は、探索結果を変えないと申告したコミットが続く並びについて、並びの直前のコミットと並びの最後のコミットで、固定の局面を探索するコマンド`bench`の探索結果が一致することを検査する。typeの直後の`!`は、この申告を変えない。`bench`の出力の形式や局面集を変えるコミットと、テスト用の固定ネットを変えるコミットは、比べる前提が変わるので`feat`と書く。
- 過去のコミットを取り消すときは、git の既定の件名`Revert "<元の件名>"`を使わず、`revert(<scope>): <summary>`の形で書く（scopeは省略してもよい）。本文には、`This reverts commit <完全なハッシュ>.`の行を1行だけ書く。`revert`の申告は、取り消すコミットの申告と同じとして扱う。取り消すコミットがマージなら、探索結果を変えてよいコミットとして扱う。
- 探索結果を変えないと申告したコミットが実際には探索結果を変えていたときは、そのコミットの件名を書き直さず、後のコミットのメッセージの本文に`Changes-search-results: <完全なハッシュ>`の行を書いて申告を訂正する。この行で指定できるのは、その行を書いたコミットの祖先にある、`feat`、`fix`、および`revert`以外のtypeの、マージでないコミットだけである。
- マージコミットを除き、件名の形が上の規則に合わないコミット、`This reverts commit`の行が上の規則に合わない`revert`、および上の規則に合わない訂正の行は、この検査で失敗する。
- USIオプション、エンジンの起動引数（`--protocol`、`--search`、`--io-log`）、規則オプションまたはライブラリの公開APIの互換性を壊す変更は、typeの直後に`!`を付け、本文に`BREAKING CHANGE:`フッターを書く。補助ツールのサブコマンド（`minase match run`など）とその引数は開発者向けであり、互換性の対象としない。
- リリースノートは git-cliff（cliff.toml）がコミット履歴から CHANGELOG.md へ生成し、`feat`、`fix`、`perf`、`refactor`と互換性を壊す変更だけを載せる。マージコミットの件名は既定の`Merge branch '<名前>'`のままでよい。
- 日常の開発は`master`へのトランクベース開発とし、既公開版のパッチ保守や次期版の安定化が必要な場合だけ`release/*`ブランチを切る。評価ネットはエンジン本体から分離してHugging Face Hubのモデルリポジトリで配布し、クレートのタグのpush時にGitHub Actionsが検査と下書きリリースを作る。出口条件、手動確認一覧、および公開手順は [docs/guides/release.md](docs/guides/release.md) に従う。
- 設計書の内容を実装するときは `master` から設計書ごとのブランチを切り、`data/worktrees/<ブランチ名>/` に worktree を作って作業する。ブランチを `master` へマージするとき、早送り（fast-forward）でマージできなければ、リベースせずにマージコミットを作る。測定記録や設計書がブランチのコミットハッシュを参照していることがあり、リベースするとその参照が切れるからである。
- 複数の作業が同じ作業ツリーを共有しているときは、`git add`にファイルのパスを1つずつ指定し、globや`-A`を使わない。コミットの前に`git diff --cached --stat`で、インデックスに載った変更を確かめる。

## 棋力測定

- 探索・評価・時間管理など棋力に影響し得る変更の採否は、SPRTによる自己対局測定で判定する。
    - SPRT測定はコミット対コミットの対局で行い、ハーネスに機能比較のスイッチを追加してはならない。
    - 測定手順、標準コマンド、統計的契約、および記録項目は [docs/guides/sprt.md](docs/guides/sprt.md) を、拡張測定条件、再開と集計、エンジン指定形式、および統計手続きの詳細は [docs/guides/sprt-reference.md](docs/guides/sprt-reference.md) を参照。
