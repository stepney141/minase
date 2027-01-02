# minaseのテスト運用の手引き

本書は、minaseのマージ前に手元で実行する検査の手順と、テストの日常運用（`master`の復旧、テスト専用コードの配置、`#[ignore]`、不安定なテスト、回帰テスト、変異による検出力の確認、棚卸し、方針変更時の扱い）を定める。
テストを書く範囲、検証の層、期待値の根拠、決定性、および委任の規則は、[テストの手引き](testing-minase-rules.md)にある。
テスト一般の原則（`spec-first-testing`スキル）と本書またはテストの手引きの記述が食い違う場合は、本書およびテストの手引きが優先する。

| したいこと | 読む場所 |
|---|---|
| マージ前のローカル検査コマンドと実行条件を確かめる | [マージ前の検査](#マージ前の検査) |
| `master`のテストが落ちたときの優先順位と責任者を確かめる | [masterが赤くなったとき](#masterが赤くなったとき) |
| テスト専用コードや`#[cfg(test)]`の配置規則を確かめる | [テスト専用のコードの置き場所](#テスト専用のコードの置き場所) |
| `#[ignore]`を付ける条件と既存の除外テストの実行手順を確かめる | [`#[ignore]`で除外するテスト](#ignoreで除外するテスト) |
| 不安定なテストや回帰テストのレビュー手順を確かめる | [不安定なテスト](#不安定なテスト)と[回帰テストとレビュー](#回帰テストとレビュー) |
| 変異による検出力の確認、棚卸し、方針変更時の手順を確かめる | [変異による検出力の確認](#変異による検出力の確認)、[棚卸し](#棚卸し)、[方針を変えたとき](#方針を変えたとき) |

## マージ前の検査

GitHub Actionsの継続的インテグレーション（Continuous Integration、以下CI）が、[.github/workflows/ci.yml](../../.github/workflows/ci.yml)に従って`master`および`release/*`へのpushとプルリクエストで自動検査を実行する。
ローカルのgitフック（`.githooks/pre-push`）が強制するのはMarkdown文書へのリンクの検査だけであるため、マージする人間またはエージェントは、マージの前に手元でも以下の検査を通す。

Rustのテストのうち、文書のコード例（doctest）と`#[ignore]`で除外したテストを除くものは、テストランナーcargo-nextestで実行する。
CIと同じ版を、次のコマンドで導入する。

```console
curl -LsSf https://get.nexte.st/0.9.152/linux | tar zxf - -C "${CARGO_HOME:-$HOME/.cargo}/bin"
```

時計と待機の例外を検査する`scripts/ci/check_clock_exceptions.py`は、Rustソースの構文解析にPythonパッケージのtree-sitterを使う。
CIと同じ版を入れた仮想環境を、あらかじめ次のコマンドで作っておく。

```console
python3 -m venv ~/.cache/minase-clock-lint
~/.cache/minase-clock-lint/bin/python -m pip install tree-sitter==0.25.2 tree-sitter-rust==0.24.0
```

### 標準の検査コマンド一覧

マージの前に通す標準の検査は、次のコマンド一式である。

```console
cargo fmt --all --check
~/.cache/minase-clock-lint/bin/python scripts/ci/check_clock_exceptions.py
cargo nextest run --workspace
scripts/ci/run_feature_only_tests.sh
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps -p minase-core
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps -p minase
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps -p minase --lib --no-default-features
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps -p minase --lib --no-default-features --features embedded-pst-search
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps -p minase --features embedded-pst-search,search-stats
cargo test --workspace --doc
cargo test --doc -p minase --no-default-features
cargo test --doc -p minase --no-default-features --features embedded-pst-search
cargo test --doc -p minase --features embedded-pst-search,search-stats
scripts/ci/check_msrv.sh minase-core
scripts/ci/check_msrv.sh minase
python3 scripts/ci/check_workflow_tests.py
python3 scripts/ci/check_engine_launches.py
python3 scripts/ci/check_cfg_test.py
```

複数のworktreeのブランチを順に`master`へマージすると、それぞれのブランチでは通った変更どうしが干渉し得るので、マージ後の状態でも`cargo nextest run --workspace`を再実行する。

各コマンドの役割は、次の表のとおりである。

| コマンド | 検証内容 |
|---|---|
| `cargo fmt --all --check` | ワークスペース全体の書式を検査する。 |
| `scripts/ci/check_clock_exceptions.py` | 4構成のclippyを`-D warnings`付きで実行し、時計と待機の例外を一覧と照合する。 |
| `cargo nextest run --workspace` | 既定の構成で全crateのユニットテストと統合テストを実行する。 |
| `scripts/ci/run_feature_only_tests.sh` | フィーチャ`search-stats`と`tuning`を有効にしたときだけコンパイルされるテストを実行する。 |
| `cargo doc`（5構成） | 公開crateである`minase-core`と`minase`のrustdoc警告（壊れたリンクや未文書化項目）を検証する。 |
| `cargo test --doc`（4構成） | ワークスペースの既定構成と`minase`の既定外フィーチャ構成でdoctestを実行する。 |
| `scripts/ci/check_msrv.sh` | 指定したcrateの最小対応Rust版（MSRV）でのビルドとwasm32構成を検証する。 |
| `scripts/ci/check_workflow_tests.py` | CIとリリースワークフローの時間上限、テストランナー、およびnextest上限を検証する。 |
| `scripts/ci/check_engine_launches.py` | 統合テストが共有補助の外で`minase`実行ファイルのパスを参照していないことを検証する。 |
| `scripts/ci/check_cfg_test.py` | `crates/`配下の`cfg(test)`類の配置規則を検証する。 |

### clippyの4構成と時計および待機の例外検査

`scripts/ci/check_clock_exceptions.py`は、内部で次の4つの構成のclippyを`-D warnings`付きで実行し、続けて時計と待機の例外を`scripts/ci/clock_exceptions.tsv`と照合する（[テストの手引きの「決定性」節](testing-minase-rules.md#決定性)）。

```console
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --workspace --lib --bins -- -D warnings
cargo clippy -p minase --all-targets --features search-stats,tuning -- -D warnings
cargo clippy -p minase --all-targets --features embedded-pst-search -- -D warnings
```

clippyを4つの構成で実行するのは、構成によってコンパイルされるコードが違うからである。
`--workspace --all-targets`はテストのビルドを含み、`cargo test`と同じくフィーチャ`invariants`を有効にするため、`#[cfg(not(feature = "invariants"))]`側のコードは`--workspace --lib --bins`でしか検査されない。
既定でないフィーチャ（`search-stats`、`tuning`、`embedded-pst-search`）でだけコンパイルされるコードは、残りの2つの構成でしか検査されない。

lintの抑制には、理由を書いた`#[expect(…, reason = "…")]`を使う。
理由のない抑制はclippyの`allow_attributes_without_reason`で拒否され、項目の前に書く`#[allow]`は`allow_attributes`で拒否され、抑える対象のlintが発火しなくなった`#[expect]`は`unfulfilled_lint_expectations`で検出される。
構成によって発火が変わる抑制の書き方は、ルートの`Cargo.toml`の`[workspace.lints.clippy]`のコメントにある。

### cargo-nextestとフィーチャ限定テスト

`cargo nextest run`は、テストを1件ずつ別のプロセスで実行し、`.config/nextest.toml`の設定に従って、60秒を超えたテストを`SLOW`と報告し、120秒を超えたテストを打ち切って失敗（`TIMEOUT`）にする。
終わらないテストは、CIのジョブ全体の時間の上限（後述の`timeout-minutes`）を待たずに、そのテストの名前を示して失敗する。

60秒は、CIで最も遅かったテストの時間（約25秒）の2倍を1分単位に切り上げた値であり、正常なテストが`SLOW`と報告されるようになったら、上限を延ばす前に遅くなった理由を調べる。
`#[ignore]`で通常の実行から外したテストを名指しで実行する手順では引き続き`cargo test`を使うので、この上限は掛からない（詳細は[`#[ignore]`で除外するテスト](#ignoreで除外するテスト)）。

`scripts/ci/run_feature_only_tests.sh`は、フィーチャ`search-stats`と`tuning`を有効にしたときだけコンパイルされるテストを実行する。
これらのテストは既定のビルドに含まれないため、`cargo nextest run --workspace`では走らない。
このスクリプトは、両フィーチャを有効にしたビルドと既定のビルドとで`minase` crateのライブラリテストの一覧を比べ、両方にあるテストは`cargo nextest run --workspace`で実行済みなので前者にしかないテストだけを`cargo nextest run`で実行し、実行済みのテストを繰り返さない。

### rustdoc、doctest、MSRV、および静的検査スクリプト

`cargo doc`は、公開するcrateである`minase-core`と`minase`のrustdoc警告（壊れたリンクや未文書化項目）を各フィーチャ構成で検証する。
cargo-nextestはdoctestを実行しないので、`cargo test --workspace --doc`で既定の構成の全crateのdoctestを実行し、続く3つのコマンドで`minase`の既定でないフィーチャ構成のdoctestを実行する。

`scripts/ci/check_msrv.sh`は、引数で指定したcrateが`Cargo.toml`の`rust-version`に宣言している最小対応版（MSRV）を検査する。
その版のツールチェーンとwasm32のターゲットが手元になければ`rustup`で導入し、`Cargo.lock`に固定された依存の版のまま、ライブラリと実行ファイルだけの構成、テストを含む全ターゲットの構成、およびwasm32向けの構成を`cargo check --locked`で検査する。
構成ごとの成否を最後にまとめて表示し、1つでも失敗があれば0でない終了コードで終わる。
CIでは、ジョブ`msrv-minase-core`と`msrv-minase`が同じスクリプトを実行する。

`scripts/ci/check_workflow_tests.py`は、次の6点を検査する。

- CI、リリース、および配備のワークフロー（`.github/workflows/`の`ci.yml`、`_release-verify.yml`、`release-minase.yml`、`release-minase-core.yml`、`ci-desktop.yml`、`release-desktop.yml`、`ci-wasm.yml`、`deploy-wasm.yml`、および`_wasm-build.yml`）で、再利用ワークフローを呼び出すジョブを除く全ジョブに時間の上限`timeout-minutes`があること。
- `release-minase.yml`と`release-minase-core.yml`が共通の再利用ワークフロー`_release-verify.yml`を呼び出しており、`ci.yml`と`_release-verify.yml`がルートワークスペースのテストとフィーチャ限定のテストを、`ci-desktop.yml`と`release-desktop.yml`が`apps/desktop/src-tauri/Cargo.toml`のワークスペースのテストを、それぞれ`cargo nextest run`で実行していること。
- `ci-wasm.yml`と`deploy-wasm.yml`が共通の再利用ワークフロー`_wasm-build.yml`を呼び出しており、`_wasm-build.yml`が`apps/wasm/Cargo.toml`のワークスペースのテストを`--locked`を付けた`cargo nextest run`で実行していること。
- `ci.yml`が、オンライン対局サイトlishogiのBot用ブリッジ（`tools/lishogi-bot/`）のユニットテスト（`python3 tools/lishogi-bot/tests/strict_run.py unit`）と、実際の`minase`を起動する統合テスト（`python3 tools/lishogi-bot/tests/strict_run.py integration`）を実行していること。
- ワークフローと`scripts/ci/`のスクリプトがdoctest以外のテストを`cargo test`で実行していないこと。
- `.config/nextest.toml`、`apps/desktop/src-tauri/.config/nextest.toml`、および`apps/wasm/.config/nextest.toml`のいずれでも、`SLOW`の上限が60秒、`TIMEOUT`の上限が120秒であること。

CIにジョブを足すときは`timeout-minutes`を付け、Rustのテストを実行するステップを足すときは`cargo nextest run`を使う。
ジョブの上限は、キャッシュが効かない実行を含む正常な実行の最大所要時間の2倍を5分単位に切り上げて決め、ジョブにステップを足したら測り直す。

`scripts/ci/check_engine_launches.py`は、統合テストが共有の補助の外で`minase`の実行ファイルのパスを参照していないことを確かめる。
`scripts/ci/check_cfg_test.py`は、`crates/`の下のRustソースで、`test`を条件に含む`cfg`、`cfg_attr`、および`cfg!`が、テスト用の子モジュールの宣言のほかに現れないことを確かめる（詳細は[テスト専用のコードの置き場所](#テスト専用のコードの置き場所)）。

### 変更対象に応じて実行するPythonスクリプトと学習器のテスト

`scripts/`と`tools/`のPythonテストは標準の検査に含まれないため、変更対象に応じてマージの前にリポジトリのルートで該当するテストを実行する。

| 変更したファイルや領域 | マージ前に実行するコマンドと注意点 |
|---|---|
| `scripts/lishogi/fetch_lishogi_games.py` | `python3 scripts/lishogi/test_fetch_lishogi_games.py` |
| `scripts/vast/`（vast.aiの計算機を操作するスクリプト群） | `python3 scripts/vast/common/test_common.py`、`python3 scripts/vast/nnue/test_teacher_generation.py`、`python3 scripts/vast/nnue/test_generation_chain.py`、`python3 scripts/vast/spsa/test_spsa.py`、および`python3 scripts/vast/zero/test_vast_zero.py`。vast.aiで借りる計算機のPythonは3.11なので、手元のPythonに加えてPython 3.11でも実行する。 |
| `scripts/colab/`（Google Colabの計算機を操作する共通モジュール） | `python3 scripts/colab/test_colab_ops.py`。CIのPythonジョブが3.11で実行するため、手元のPythonに加えてPython 3.11でも実行する。 |
| `scripts/loop/`（minaseを無人で改善するループの実行器） | `python3 scripts/loop/test_loop_phase1.py`、`python3 scripts/loop/test_loop_phase2.py`、`python3 scripts/loop/test_loop_phase3.py`、`python3 scripts/loop/test_loop_phase5.py`、`python3 scripts/loop/test_loop_phase6.py`、および`python3 scripts/loop/test_loop_phase7b.py`。CIのPythonジョブが3.11で実行するため、手元のPythonに加えてPython 3.11でも実行する。 |
| `scripts/bench/bench_compare.py` | `python3 scripts/bench/test_bench_compare.py` |
| `scripts/lishogi/select_validation_games.py` | `python3 scripts/lishogi/test_select_validation_games.py` |
| `scripts/release/release_checks.py` | `python3 scripts/release/test_release_checks.py` |
| `scripts/release/dist.py`、`scripts/release/smoke_test.py`、または`scripts/release/dist/`（配布アーカイブの補助スクリプトと同梱文書のひな形） | `python3 scripts/release/test_dist.py`および`python3 scripts/release/test_smoke_test.py`。CIのPythonジョブが3.11で実行するため、手元のPythonに加えてPython 3.11でも実行する。 |
| `scripts/release/desktop_dist.py`、`scripts/release/desktop_dist/`、または`.github/workflows/release-desktop.yml`（デスクトップアプリの配布アーカイブ作成と自己検証のスクリプトおよびワークフロー） | `python3 scripts/release/test_desktop_dist.py`。CIのPythonジョブとリリースワークフローがPython 3.11で実行するため、手元のPythonに加えてPython 3.11でも実行する。 |
| `scripts/ci/check_workflow_tests.py`または`.github/workflows/` | `python3 scripts/ci/test_check_workflow_tests.py`および`python3 scripts/ci/check_workflow_tests.py` |
| `scripts/ci/check_doc_links.py`または`.githooks/pre-push` | `python3 scripts/ci/test_check_doc_links.py` |
| `scripts/ci/check_research_archive.py`または`docs/research/` | `python3 scripts/ci/test_check_research_archive.py`および`python3 scripts/ci/check_research_archive.py` |
| `tools/lishogi-bot/`（lishogiのBot用ブリッジ）または`crates/minase/src/protocol/usi.rs` | `python3 tools/lishogi-bot/tests/strict_run.py unit`を実行し、`cargo build --locked -p minase --bin minase`の後に`MINASE_BIN="$PWD/target/debug/minase" MINASE_TEST_NET="$PWD/crates/minase/nets/test-layer-stack.bin" python3 tools/lishogi-bot/tests/strict_run.py integration`を実行する。 |
| `tools/train/progress/series_progress.py`（学習系列の進捗図の道具） | `(cd tools/train/progress && uv run --frozen python -m unittest test_series_progress)`。独立のPython環境を持つため、未導入なら先に`uv sync --frozen --project tools/train/progress`を実行する。 |
| `tools/train/zero`、または下記の影響ファイル | [開発用のコンテナ](dev-container.md)内で`(cd tools/train/zero && uv run --frozen python -m tests.strict_run)`を実行する。GPU環境では`tests.cuda_encoding`も名指しで実行する。 |

AlphaZero型の学習の道具`tools/train/zero`（以下、zero）のテストのうちCPUで実行できるものは、CIの`zero`ジョブが`master`および`release/*`へのpushとプルリクエストで実行する。
手元の計算機で2〜3分かかり学習環境の全体を要するため標準のRust検査には入れていないが、次のいずれかを変えたときはマージの前に開発用のコンテナ内で実行する。

- `tools/train/zero`のファイル
- zeroのテストが読む`scripts/vast/common/common.py`、`scripts/vast/zero/cycle_worker.py`、`scripts/vast/zero/rental.py`、`scripts/vast/zero/zero_vast.py`、および`scripts/colab/colab_ops.py`
- `docs/measurements/alphazero-multi-gpu/`の`compare-validation.py`、`compile-gradients.py`、および`launch-vast.py`
- `crates/minase/tests/fixtures/nn-positions.jsonl`
- 教師データを読むzeroの拡張モジュール`mnsd_reader`が依存する`crates/minase`と`crates/minase-core`

`tests.strict_run`は、`unittest discover`と同じ規則でテストを集めて実行し、失敗したテストか飛ばしたテストが1件でもあれば0でない終了コードで終わる。
GPUを使う環境では、局面をネットの入力面へ符号化する処理をCUDAの上で照合する`tests.cuda_encoding`も実行する。
このテストは`unittest discover`の収集規則に合わないファイル名なので`tests.strict_run`に含まれず、[開発用のコンテナの手引き](dev-container.md)にあるコマンドで名指しして実行する。

測定記録と監査報告には、記録した版を再現するためのスクリプトとそのテスト（`docs/`の下の`test_*.py`）を同梱したものがある。
これらは記録の一部として凍結してあり、CIとマージ前の検査では実行せず、書き換えもしない。
凍結した記録のスクリプトと同じ処理に修正が要るときは、記録の側を変えずに、`scripts/`か`tools/`に現行の道具として新しく置き、テストもそこに置く。

### デスクトップアプリ（`apps/desktop`）を変更したときの追加検査

`apps/desktop/src-tauri`はルートのCargoワークスペースから除外した独立ワークスペースであり、標準の`--workspace`コマンドでは検査されない。
GitHub Actionsでは、[.github/workflows/ci-desktop.yml](../../.github/workflows/ci-desktop.yml)が、`apps/desktop/**`、共通の画面部品`packages/chushogi-ui/**`、標準評価ネットの定義`apps/standard-net.json`、`crates/minase/**`、`crates/minase-core/**`、ルートのnpm設定、またはルートのCargo設定の変更時に、Linux、Windows、およびmacOSで検査を実行する。
ルートのnpm設定は`package.json`、`package-lock.json`、および`.node-version`を、ルートのCargo設定は`Cargo.toml`、`Cargo.lock`、および`.cargo/**`を指す。
`apps/desktop/`、またはそれが依存する`crates/minase-core`の公開APIや`crates/minase`のUniversal Shogi Interface（USI）応答を変更したときは、標準の検査に加えてマージ前に次のコマンドを通す。
初回はリポジトリのルートで`npm ci`を実行し、`apps/desktop/src-tauri`のMSRV検査（`cargo +1.97 check`）用にRust 1.97のツールチェーンも導入しておく。
下の例ではLinuxおよびWindowsの`x86_64`向けに`target-cpu=x86-64`を指定しており、Apple SiliconのmacOSでは`target-cpu=apple-m1`に、ARM64のLinuxおよびWindowsでは`target-cpu=generic`に置き換える。
また、Windowsでは`MINASE_DESKTOP_TEST_ENGINE`の末尾を`minase.exe`にする。

```console
npm run typecheck --workspace packages/chushogi-ui
npm test --workspace packages/chushogi-ui
npm run typecheck --workspace apps/desktop
npm test --workspace apps/desktop
npm run build --workspace apps/desktop
cargo fmt --manifest-path apps/desktop/src-tauri/Cargo.toml --check
RUSTFLAGS="-C target-cpu=x86-64" cargo clippy --locked --workspace --manifest-path apps/desktop/src-tauri/Cargo.toml --all-targets -- -D warnings
RUSTFLAGS="-C target-cpu=x86-64" cargo clippy --locked --workspace --manifest-path apps/desktop/src-tauri/Cargo.toml --lib --bins -- -D warnings
RUSTFLAGS="-C target-cpu=x86-64" cargo +1.97 check --locked --workspace --manifest-path apps/desktop/src-tauri/Cargo.toml --all-targets
cargo build --locked -p minase --bin minase
MINASE_DESKTOP_TEST_ENGINE="$PWD/target/debug/minase" cargo nextest run --locked --workspace --manifest-path apps/desktop/src-tauri/Cargo.toml
```

### ブラウザ版（`apps/wasm`）を変更したときの追加検査

`apps/wasm`もルートのCargoワークスペースから除外した独立ワークスペースであり、標準の`--workspace`コマンドでは検査されない。
GitHub Actionsでは、[.github/workflows/ci-wasm.yml](../../.github/workflows/ci-wasm.yml)が、`apps/wasm/**`、`packages/chushogi-ui/**`、`apps/standard-net.json`、`crates/minase/**`、`crates/minase-core/**`、または前節と同じルートのnpm設定とCargo設定の変更時に起動する。
このワークフローはLinuxで、Rustのテスト、WebAssembly（以下WASM）のビルド、フロントエンドのテスト、およびGitHub Pagesに配備する内容の静的検査を実行する。
`apps/wasm/`や`packages/chushogi-ui/`を変更したとき、またはそれらが依存する`crates/minase`と`crates/minase-core`の公開API、規則オプション、およびUSI応答を変更したときは、標準の検査に加えてマージ前に次のコマンドをリポジトリのルートから通す。
初回はリポジトリのルートで`npm ci`を実行し、`cargo install wasm-bindgen-cli --version 0.2.130 --locked`で`wasm-bindgen-cli`を導入しておく。
cargoは`apps/wasm`を作業ディレクトリにして実行する。
こうすると、rustupが`apps/wasm/rust-toolchain.toml`の固定するRust `1.100.0`と`wasm32-unknown-unknown`のターゲットを選ぶ。
ルートの`.cargo/config.toml`が指定する`-C target-cpu=native`などを引き継がないように、cargoには空の`RUSTFLAGS`を明示する。
`build:wasm`は内部で空の`RUSTFLAGS`を指定するので、実行時に`RUSTFLAGS=""`を付ける必要はない。
ただし、`CARGO_ENCODED_RUSTFLAGS`が定義されているとエラーで終わるので、定義している環境では解除してから実行する。

```console
(cd apps/wasm && cargo fmt --check)
(cd apps/wasm && RUSTFLAGS="" cargo clippy --locked --workspace --all-targets -- -D warnings)
(cd apps/wasm && RUSTFLAGS="" cargo clippy --locked --workspace --target wasm32-unknown-unknown -- -D warnings)
(cd apps/wasm && RUSTFLAGS="" cargo nextest run --locked --workspace)
npm run build:wasm --workspace apps/wasm
npm run typecheck --workspace apps/wasm
npm test --workspace apps/wasm
npm run fetch:net --workspace apps/wasm
npm run build --workspace apps/wasm
npm run pages:artifact --workspace apps/wasm -- "$(mktemp -u)"
```

`npm test`は、TypeScriptが作る規則の正準文字列とRustの表示が一致するかを、ビルド済みの規則照会WASMで全10,368通りについて照合するので、`build:wasm`の後に実行する。
`pages:artifact`は、引数で指定したディレクトリに配備する内容を組み立てて静的検査を行う。
指定先が既に存在すると上書きせずエラーにするので、上の例では`$(mktemp -u)`でまだ存在しないパスを渡している。
画面の挙動を変えたときは、ChromeとFirefoxでの診断ページの確認（`check:browsers`）と自動対局試験（`e2e:play`）も実行する。
手順は[ブラウザ版のREADME](../../apps/wasm/README.md)にある。
公開サイト`https://stepney141.net/minase/wasm/`は、`master`へのマージでは更新されない。
公開するときは、[.github/workflows/deploy-wasm.yml](../../.github/workflows/deploy-wasm.yml)を`master`から手動で起動する。

### 除外したワークスペースのロックファイル

`apps/desktop/src-tauri`は`crates/minase-core`を、`apps/wasm`は`crates/minase`と`crates/minase-core`をパスで参照し、それぞれ独自の`Cargo.lock`に版と依存を記録している。
そのため、参照先のcrateの版または依存を変えると、対応する`Cargo.lock`が古くなり、`--locked`を付けたビルドとテストが失敗する。
変えたときは、次のコマンドでそれぞれの`Cargo.lock`を更新して同じコミットに入れ、前の2節の`--locked`を付けたコマンドが通ることを確かめる。

```console
cargo update --manifest-path apps/desktop/src-tauri/Cargo.toml -p minase-core
(cd apps/wasm && cargo update -p minase -p minase-core)
```

### 所要時間の管理と測定機への配慮

遅い層は速い層と分けて単独に実行できるようにし、`cargo nextest run -p <crate>`や`--test <名前>`で一部だけを回せる形を保つ。
遅いテストを足したときは検査全体の所要時間を測り、目標の10分を超えたら、まず固定の費用の分離と削減を検討し、本数の削減は最後にする。
固定の費用とは、テストバイナリのビルドとリンク、プロセスの起動、および対局ハーネスがコミット指定（`commit:`）のエンジンを用意するためのビルドである。

影響を受けるテストだけの実行、マージ前とマージ後の分離、不安定なテストの自動検出、およびマージキューは今は置かない。
結果のキャッシュは、ビルドの成果物を`target/`と`target/match-cache/`に持つ範囲にとどめる。
棋力測定に使う計算機（測定機）で測定が走っている間は、[測定中の負荷の教訓](../lessons/check-running-measurements-before-cpu-load.md)に従って`nice -n 19`と`-j`で負荷を抑える。

## masterが赤くなったとき

`master`のテストが失敗する状態（赤）になったら、原因の変更を直すか戻す。
赤の`master`の修正は、機能の開発より優先する。
赤にした変更をマージした者（委任なら委任元の主エージェント）が、戻すか直す責任を持つ。

## テスト専用のコードの置き場所

本番の型のフィールド、本番の関数の中の分岐、および本番の型のメソッドに`#[cfg(test)]`を付けず、`#[cfg(not(test))]`も使わない。
テストと本番で異なるコードがコンパイルされ、テストが本番の挙動を確かめていない部分が生じるからである。
理由と棄却した代案は、[本番の型と関数からテスト専用コードを排除するADR](../adr/keep-test-only-code-out-of-production-types-and-functions.md)にある。

この規則は、CIの`python`ジョブとマージ前の検査で実行する`scripts/ci/check_cfg_test.py`が強制する（[ソース検査で規則を強制するADR](../adr/enforce-the-test-only-code-rule-with-a-source-check.md)）。
`#[cfg(not(test))]`は、CIのclippy（`cfg_not_test`）でも拒否される。

- **許可される形**：`#[cfg(test)] mod tests;`や`#[cfg(test)] mod test_support;`のようなテスト用の子モジュールの宣言だけである。
- **違反になる属性とマクロ**：子モジュールの宣言以外に現れる`#[cfg(test)]`、`#[cfg(all(test, …))]`や`#[cfg(any(test, …))]`のように`test`を条件に含む属性、`#[cfg_attr(test, …)]`と`#[cfg_attr(not(test), …)]`、ファイル先頭の`#![cfg(test)]`、および`cfg!(test)`である。
- **違反になる子モジュール宣言**：`#[cfg(not(test))] mod …;`のように、本番ビルドで有効になり得る条件を付けた子モジュールの宣言である。

テストだけが使う補助関数は、その子モジュール（`X/tests.rs`または`X/test_support.rs`）に置く。
Rustの子モジュールは親モジュールの非公開のフィールドを読めるので、子モジュールに`impl`を書けば、本番の可視性を広げずに済む。
別の実行ファイルのテストから使う補助の項目は、フィーチャ`test-util`で公開する`test_util`モジュールに置き、自分自身を指す開発依存でこのフィーチャを有効にする。

この規則のもとで探索の途中の状態をテストで確かめたいときは、本番の探索器にテスト用の停止や観測の仕掛けを足さない。
判断のある部品を直接呼ぶか、本番の停止の仕組み（外部からの停止フラグ、ノード数の上限、およびテストが時刻を進める時計）で止めるか、フィーチャ`invariants`の整合検査で確かめる。

## `#[ignore]`で除外するテスト

GPUを要するテスト、直前局面の生成器の全列挙、および検定式、仮説、正則化、判定境界、または停止規則を変えたときに回すモンテカルロ検証は、`#[ignore]`で通常の実行から外している。
除外するテストには、理由の文字列と、実行する条件および標準コマンドを記した手引きの両方を要する。
現在の例は、[NNUE学習の応用運用とリファレンス](nnue-training-operations.md#gpuありの検査)の`gpu_`テストと、[SPRTの拡張測定条件と運用リファレンス](sprt-reference.md#モンテカルロ検証)のモンテカルロ検証である。

直前局面の生成器の全列挙は、直前局面の生成器または合法手生成を変えたときに次のコマンドで実行する。
releaseビルドでの所要時間は、前者が約6分、後者が約9分であり、後者は最大で約6 GBのメモリを使う（[計測記録](../measurements/predecessor-generator/predecessor-generator-profile.md)）。

```console
cargo test -p minase-core --release predecessor_completeness -- --ignored --test-threads=1
cargo test -p minase-core --release predecessor_oracle -- --ignored --test-threads=1
```

理由も実行手順もない`#[ignore]`は見かけだけの成功なので、有効化するか削除する。
理由の文字列がない`#[ignore]`は、CIのclippy（`ignore_without_reason`）で拒否される。
GPUやファイルがないときに早期に`return`して成功させる書き方は、実質的に飛ばしたテストを成功に見せるので書かず、`#[ignore]`か失敗にする。
除外の対象でも、純粋なロジックを抽出した部分は通常のユニットテストで守り、除外を解くときは、除外の原因になった方式のまま戻さず原因を取り除いた形で戻す。

## 不安定なテスト

不安定なテストは再実行で隠さず、原因を特定して書き直す。
`cargo test`を再実行したら通った、という形で見つかった場合も不安定なテストとして記録し、再試行で通すしくみは置かない。

不安定な失敗が出たら、シード、`--io-log`、およびテストの出力を保存してから再実行し、原因の分析に使う。
すぐに直せないときは理由を書いた`#[ignore]`で通常の実行から外して直し、同じテストが3回以上不安定になったら必ず隔離する。
隔離したまま放置した除外は、前節の規則に従い、理由と実行手順を備えて残すか削除する。

## 回帰テストとレビュー

修正の後に書いたテストは、修正がなくても通る危険がある。
修正対象の処理を一時的に外してテストが失敗することを確かめ、その後で修正を戻して採用する（[回帰テストの教訓](../lessons/confirm-regression-test-fails-without-fix.md)）。

ロジックを変えたのにテストの差分がない変更は疑い、レビューで指摘して最低限の正常系と異常系を足す。
ただし、方策の式や係数だけを変える変更は例外であり、テストの差分がなくてよい。
その採否は棋力測定で決める。

## 変異による検出力の確認

新しい領域のテストを書き終えたら、実装へ意味を変える変異を一時的に加え、テストが検出することを確かめる。
試す変異の代表例は、条件の反転、`<`と`<=`の入替、境界定数の変更、必須の副作用の除去、もっともらしい誤った戻り値の返却、および検証分岐の省略である。

判断を関数や型へ切り出して既存のテストを値の検査へ移したときは、切り出した判断の中の変異に加えて、本番の呼び出し元がその結果を使わない変異と、失敗の原因の型を診断の文言へ変える表示の実装が別の原因の文言を返す変異も試す（[配線の代表例と診断の文言の検査を残す教訓](../lessons/keep-a-wiring-example-and-the-diagnostic-text-when-moving-tests-to-extracted-decisions.md)）。

生き残った変異は、検証の弱さか未カバーの挙動かを判定してテストを補強し、再び適用する。
意味を変えない変異と判定したときは、その根拠を記録する。
変異を自動生成する道具は補助にとどめ、判定の主体は手で選んだ代表的な変異とする。
既存のテストの強さを測りたいときは、`cargo-mutants`を変更の差分に限って1回走らせてよい。

## 棚卸し

テストは定期的に棚卸しする。
狙いは速度ではなく、陳腐化と重複の除去、および欠落の発見である。

削る対象は、次の3つに限る。

1. 機能が削除されて不要になった陳腐化したテスト。
2. 後から追加されたテストと検証内容が重なる重複したテスト。
3. [テストの手引きの「書く範囲」節](testing-minase-rules.md#書く範囲)が書かないと定める、方策の式と選んだ値だけを確かめるテスト。

重複のうち、前の層で検証できるのに後の層に残っているものは優先して外し、利用経路の確認用に代表の1〜2事例は残す。
消す前に、その挙動が別のテストで検証されているかを確かめる。
「最近落ちていない」は削除の理由にならず、落ちないのは守れている証拠である。

棚卸しでは、次の項目もあわせて確かめる。

- **除外と省略の照合**：`#[ignore]`の一覧と、「別の層で担保する」を理由に省いたテストについて、除外の理由が今も事実か、その層のテストが実在するかを照合する。
- **未テスト領域の列挙**：テストを持たないモジュールとcrateを列挙する。列挙するときは`target/`、`data/`配下のworktree、および`node_modules/`を除外する。
- **未テスト領域の順位づけ**：見つけた未テストの領域は、誤ったときの影響（対局の結果、測定の結果、学習の結果）で順位を付けて記録し、直さないと決めた領域もその理由とともに記録する。
- **層の配分の点検**：層ごとのテストの本数と所要時間を数え、層2で済む検証が層3以降に回っていないかを確かめる。
- **実装結合の兆候**：差し替え用の型や呼び出しの記録を検証するテストが増えていないかを数える。増えていれば、実装の詳細への結合が進んでいる兆候である。
- **手引きの実行確認**：手引きが述べるコマンドと検査が実在し、動くことを確かめる。

記録した版を再現するために測定記録と監査報告へ同梱したテスト（`docs/`の下の`test_*.py`）は、棚卸しの対象にしない。
凍結した記録の一部であり、陳腐化や重複を理由に削ったり、現行のコードに合わせて直したりしないからである。

## 方針を変えたとき

[テストの手引き](testing-minase-rules.md)や本書の方針に合わない既存のテストを見つけても、一括では書き直さず、機能の追加と修正で触ったファイルから順に直す。
ただし、実装を写したテストが大半を占めて安全網として働いていない場合は例外であり、2026年8月のspec-first再構築は、この理由で全面的に書き直した（[規範文書から期待値を導くADR](../adr/derive-test-expectations-from-normative-documents.md)）。
