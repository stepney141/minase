# lintの抑制の理由、最小対応版、および学習器のunsafeの範囲を検査で強制する設計書

## 先に読む要約

本マイルストーンでは、中将棋（将棋の古い大型の変種）のエンジンminaseの開発規則のうち、文書に書いてあるだけで機械的な検査がない3つを、Rustの静的検査の道具clippyとCI（継続的インテグレーション、GitHub Actionsでpushのたびに走る自動検査）で失敗させる形に置き換える。
項目1は、コンパイラやclippyの警告を抑える属性`#[allow(…)]`に、理由を書く引数`reason = "…"`を必須にする。現在の`#[allow]`54件のうち、属性の中に理由を書いたものは1件だけで、もう不要になった抑制も3件ある。不要になった抑制を検出できる`#[expect(…)]`への置き換えも、置き換えられない箇所の数を測ったうえで採否を決める。
項目2は、各crate（Rustのパッケージ）がビルドできると宣言した最小のRustの版（MSRV）で実際にビルドできることを、その版のコンパイラを使ってCIで確かめるようにする。現在は`minase-core`が1.88、`minase`が1.92を宣言しているが、どちらの版でも検査していない。
項目3は、評価関数の学習器`minase-trainer`で、Rustの安全性の検査を外す`unsafe`のコードを、GPUの処理を置くモジュールのうち許可を明示した部分の外に書くとclippyが失敗するようにし、各`unsafe`ブロックに安全である前提を書いたコメントを必須にする。
完了条件は3つある。1つ目は、規則に反する変更を一時的に入れると、CIか手元の検査が該当するlint（検査の規則）、構成、または理由を挙げて失敗することである。2つ目は、現在のコードの違反が0件であることである。3つ目は、規則を強制する検査の名前を手引きと教訓に書き、判断をADR（設計判断を1件ずつ記録した文書）に書いたことである。

## 状態

本書は完了時点で凍結した記録であり、以後の変更を反映しない。現行の仕様はコードのコメントに、設計判断は[docs/adr/](../../adr/README.md)にある。
状態は完了（採用）である。2026年12月8日に起案し、2026年12月9日に着手して、同じ日にフェーズ0〜3を終えた。
起案の根拠は、2026年12月8日に行ったリポジトリの点検と、clippy、Cargo、およびRustの参照文書の確認（「参考資料」節）である。
未解決の前提はない。
フェーズ0の測定では、構成によって発火が変わり`#[expect]`にできない外側の抑制は0件だったので、「設計判断」節の基準に従って`allow_attributes`を採った（[測定記録](../../measurements/lint-reasons-msrv-and-trainer-unsafe/lint-reasons-msrv-and-trainer-unsafe-phase0-suppressions.md)）。宣言した版の検査では、`minase-core`の1.88での全ターゲットの2つの構成だけが、テストのコードにある9つの`const`の表を理由に通らなかった（[測定記録](../../measurements/lint-reasons-msrv-and-trainer-unsafe/lint-reasons-msrv-and-trainer-unsafe-phase0-msrv.md)）。この9つの表をフェーズ2で`static`に直し、`rust-version`と依存は変えないことは、2026年12月9日の利用者の決定である。
完了条件はすべて満たした。各フェーズの完了の条件に挙げた変異は、名前を挙げたlint、構成、または理由で検査を失敗させた（[変異の記録](../../measurements/lint-reasons-msrv-and-trainer-unsafe/lint-reasons-msrv-and-trainer-unsafe-mutations.md)）。54件の抑制は、43件を`#[expect]`に、3件を条件つきの`#[expect]`にし、8件を削った（[扱いの記録](../../measurements/lint-reasons-msrv-and-trainer-unsafe/lint-reasons-msrv-and-trainer-unsafe-suppression-dispositions.md)）。更新した後の「マージ前の検査」はすべて成功し、作業ブランチのプルリクエストのCIでも全ジョブが成功した。足した2つのMSRVのジョブは最長のジョブ`rust`より短く、CIの全体の待ち時間は延びていない（[所要時間の記録](../../measurements/lint-reasons-msrv-and-trainer-unsafe/lint-reasons-msrv-and-trainer-unsafe-ci-job-times-after.md)）。
抑制に理由を必須にして`#[expect]`で書く決定と、学習器の`unsafe`を許可を明示したモジュールに限る決定は、2本のADR（[抑制の理由](../../adr/require-reasons-on-lint-suppressions-and-write-them-as-expect.md)、[学習器の`unsafe`](../../adr/allow-unsafe-only-in-explicitly-permitted-trainer-gpu-modules.md)）へ移した。検査の手順は[テストの手引き](../../guides/testing-minase-rules.md)の「マージ前の検査」と[リリースの手引き](../../guides/release.md)へ、宣言した版を検査する規則は[教訓](../../lessons/verify-msrv-with-toolchain.md)へ移した。構成によって発火が変わる抑制の書き方はルートの`Cargo.toml`の`[workspace.lints.clippy]`のコメントに、学習器のlintの出どころは`crates/minase-trainer/Cargo.toml`の`[lints]`のコメントに、最小対応版の検査の構成は`scripts/ci/check_msrv.sh`にある。

## 目的

### 前提の知識

本書を読むのに要る用語を先に説明する。

- **マイルストーン**は、設計書1本で進める作業の単位である。**利用者**は、AIエージェントに作業を指示し、着手とマージを許可する開発者を指す。**主エージェント**は利用者と対話して設計の確定、検証、文書の編集、およびコミットを担うAIエージェントであり、**実装役**は主エージェントからフェーズごとにコードの実装を任されるエージェントである。
- minaseのワークスペースは3つのcrate（Rustのパッケージ）からなる。合法手生成のライブラリ`minase-core`、探索と通信を持つエンジン`minase`、および評価関数の学習器`minase-trainer`である。前の2つはcrates.ioに公開し、学習器は公開しない。
- crateは、ライブラリ、実行ファイル、テストなどの**ターゲット**からなる。`cargo check --lib`はライブラリだけを、`--lib --bins`はライブラリと実行ファイルを、`--all-targets`はテストを含む全ターゲットを検査する。テストのビルドには開発用の依存（dev-dependencies）も入る。
- **フィーチャ**は、crateの一部のコードを選んでコンパイルする仕組みであり、`#[cfg(feature = "名前")]`を付けたコードはそのフィーチャを有効にしたときだけコンパイルされる。たとえば`minase`のフィーチャ`tuning`は探索の係数を調整するためのコードを、`search-stats`は探索の統計を有効にする。どのフィーチャを有効にし、どのターゲットをビルドするかの組を、本書では**構成**と呼ぶ。`minase-core`と`minase`は、自分自身を開発用の依存に指定してフィーチャ`invariants`（内部状態の整合を確かめる検査）を有効にしているので、テストを含むビルドとライブラリだけのビルドとで構成が違う。同じく、`#[cfg(test)]`を付けたコードはテストのビルドでだけコンパイルされる。
- **lint**は、コンパイラ`rustc`またはclippyが行う検査の規則の1つ1つである。lintが警告を出すことを、本書では**発火**と呼ぶ。lintの水準は、許すallow、警告するwarn、エラーにするdeny、およびエラーにしたうえで範囲の中での許可も禁じるforbidの4つである。CIは`cargo clippy --workspace --all-targets -- -D warnings`を実行するので、warnの水準の警告もすべてエラーになる。
- lintの水準は、ソースの属性と`Cargo.toml`の`[lints]`表で決める。`#[allow(lint名)]`は付けた項目の中でそのlintを許す。`#[expect(lint名)]`も同じく許すが、その範囲でlintが1度も発火しなければ、lint`unfulfilled_lint_expectations`が発火する。どちらの属性にも`reason = "…"`で理由の文字列を書ける。`reason`と`#[expect]`はRust 1.81で安定した。属性には、項目の前に置く外側の属性`#[…]`と、ファイルやモジュールの先頭に置いて全体に掛ける内側の属性`#![…]`がある。`#[cfg_attr(条件, 属性)]`は、条件が真の構成でだけ属性を付ける。
- ルートの`Cargo.toml`の`[workspace.lints]`は、継承を宣言したcrateのすべてのターゲットに掛かる。`minase-core`と`minase`は継承し、`unsafe_code = "forbid"`で`unsafe`を禁じている。学習器はGPUの処理で`unsafe`を使うため継承せず、同じclippyのlintを自分の`[lints]`表に書き写している。
- **MSRV**（minimum supported Rust version）は、crateがビルドできると宣言した最小のRustの版であり、`Cargo.toml`の`rust-version`に書く。学習器は宣言しない。宣言のないcrateでは、clippyはMSRVによる制限をせず、すべてのlintを働かせる。
- **ツールチェーン**は、特定の版の`rustc`と`cargo`の組であり、`rustup`で導入して`cargo +1.88 check`のように版を指定して使う。
- `Cargo.lock`は、依存のcrateの版を固定するファイルであり、`--locked`を付けたcargoはこのファイルを書き換えずに使う。
- **unsafe**は、Rustのコンパイラによるメモリ安全性の検査の一部を外すキーワードであり、外した部分の安全は書き手が保証する。各`unsafe`ブロックの前に`// SAFETY:`で始まるコメントを置き、安全である前提を書く慣習がある。
- **変異**は、検査が働くことを確かめるために一時的に入れる、規則に反する変更である。
- **マージ前の検査**は、[テストの手引き](../../guides/testing-minase-rules.md)の「マージ前の検査」節が定める、作業ブランチをmasterへマージする前に手元で実行するコマンドの一覧である。

### 規則と現在の検査

規則は文書にあり、守られていない箇所と、守られていても検査がない箇所がある。

項目1で扱う「lintの抑制に理由を書く」という規則には、機械的な検査がない。
テストの手引きは、テストを通常の実行から外す`#[ignore]`に理由を求め、clippyの`ignore_without_reason`で強制しているが、lintの抑制には同じ検査がない。
2026年12月8日に数えた`#[allow]`は54件である。clippyのlintへの`#[allow]`が42件（引数が多すぎる関数への`too_many_arguments`が32件、`result_large_err`が4件、`large_enum_variant`、`type_complexity`、および`should_implement_trait`が2件ずつ）、未使用のコードへの`dead_code`が12件である。
このうち属性の中に理由を書いたものは`minase-core/src/rng.rs`の1件だけで、ほかは理由がないか、行末のコメントに理由がある。ほかに理由つきの`#[expect]`が`minase`の`bin/minase/main.rs`に1件ある。
抑制のうち3件はもう不要である。`alphabeta/searcher.rs`の`MoveRecord`の2つのフィールドに付けた`#[allow(dead_code)]`は、両フィールドが`ordering.rs`と`capture_history.rs`で読まれているので発火しない。`selfplay_gen/output.rs`の`generate_chunks`に付けた`#[allow(clippy::too_many_arguments)]`は、引数が7個で、lintが発火する8個に達していない。
`#[allow]`は発火しなくなっても何も言わないので、こうした抑制は残り続ける。

CIのclippyは`--all-targets`の1つの構成しか検査していない。
この構成ではテストのビルドが入るので、開発用の依存がフィーチャ`invariants`を有効にし、ライブラリと実行ファイルもこのフィーチャを有効にした状態で検査される。そのため、`#[cfg(not(feature = "invariants"))]`の側のコードと、既定以外のフィーチャでだけコンパイルされるコードは検査されない。
`#[expect]`を採ると、構成によって発火が変わる箇所で`unfulfilled_lint_expectations`が発火してビルドが失敗する状態になっても、CIで検査されない構成では見つからない。

項目2で扱う最小対応版の規則にも、機械的な検査がない。
[教訓](../../lessons/verify-msrv-with-toolchain.md)は、`rust-version`を宣言または引き上げるときはその版のツールチェーンで全ターゲットを検査してから確定することを求める。
CIは最新の安定版だけでビルドするので、宣言より新しい言語機能や依存の版を使っても検出されない。
clippyの`incompatible_msrv`は、標準ライブラリの関数の版だけを見て、言語の構文と依存のcrateを見ない。

項目3の学習器の`unsafe`は、規則と実態がずれており、検査もない。
[ADR](../../adr/archive/allow-unsafe-only-in-the-trainer-gpu-code.md)は、`unsafe`を学習器のモジュール`nnue::gpu`に限り、各ブロックに前提を書くと定める。
現在の`unsafe`ブロック30個は、`nnue::gpu`に加えて、ADRの後に作られた`nnue::layerstack::gpu`と`nnue::simple::gpu`の、合わせて7つのファイルにあり、すべてに`SAFETY:`のコメントがある。
3つのモジュールのほかのファイル（GPUの処理の受け渡しを管理する`nnue/gpu/ring.rs`など）には`unsafe`がない。
学習器の`[lints]`は`unsafe_code`を許しているので、どのファイルに`unsafe`を書いても検査は通る。

## 適用範囲

本書は次を扱う。

- 項目1：ルートと学習器の`[lints.clippy]`へのlintの追加、既存の54件の`#[allow]`の削除または理由つきの属性への書き換え、CIとマージ前の検査のclippyの構成の追加、および項目1の判断を書く新しいADR。
- 項目2：宣言したMSRVのツールチェーンで検査するスクリプト、CIのジョブ、リリースのワークフローの手順、マージ前の検査、およびリリースの手引きへの追加。
- 項目3：学習器の`[lints]`へのlintの追加、`unsafe`を含む7つのファイルへの理由つきの属性、および`unsafe`を許す範囲を改めるADRの置き換え。

本書は次を扱わない。

- clippyの設定ファイル`clippy.toml`は作らない。起案済みの[テストの方針を既定値と機械的な検査で強制する設計書](../test-policy-enforcement.md)（以下、方針強制の設計書）の項目4が、時計の読み取りと待機を禁じるために作る。本書のどの項目も`clippy.toml`を要しない。
- 引数の多い関数の引数を減らす改修はしない。`too_many_arguments`の抑制は、発火しないものを削り、残りに理由を書く。
- 本番のコードに`#[cfg(test)]`を置かない規則の検査は、[本番のコードからテスト専用の項目を取り除く設計書](../remove-test-only-code-from-production.md)が扱う。
- 学習器にMSRVを宣言しない。公開しないcrateであり、利用者の側の版の幅を保証する必要がない。
- 宣言したMSRVの引き上げは、フェーズ0の結果で必要になった場合だけ利用者が決める。

## 依存関係

先に完了している必要のある設計書はない。

方針強制の設計書と、進行中の[テストの道具と実行環境を直す設計書](../test-tooling-and-environments.md)は、本書と同じ`.github/workflows/ci.yml`とテストの手引きを変更する。
これら2本と本書のどれを先にマージしてもよいが、後からマージする側が直前のmasterを取り込んで衝突を解き、方針強制の設計書の「依存関係」節の規則（正常な実行の最大の所要時間の2倍を5分単位に切り上げる）に従って、足すジョブとステップを足したジョブに時間の上限`timeout-minutes`を付ける。

方針強制の設計書の項目4も、CIのclippyにフィーチャ`search-stats,tuning`と`embedded-pst-search`の構成を足すと定めている。
本書の項目1は同じ構成を必要とするので、本書でも足す。
後からマージする側は、既にある構成を重ねて足さない。

本番のコードからテスト専用の項目を取り除く設計書は、`selfplay_gen/output.rs`の`#[cfg_attr(not(test), allow(dead_code))]`の2件を属性ごと取り除く。
本書が先にマージされる場合は、本書がこの2件を理由つきの属性に書き換える。
同書が先にマージされていれば、2件は既にないので本書では扱わない。

## 設計判断

| 判断 | 採った方式 | 退けた代案と理由 |
|---|---|---|
| 項目全体の範囲（利用者の決定） | 抑制の理由、最小対応版、およびlintで表せるほかの規則の3つを1本の設計書で扱う。`#[cfg(test)]`の撤去とcargo-mutantsによる変異の検査は、別の設計書に分ける。 | 5つの規則を1本にまとめる案。`#[cfg(test)]`の撤去と、cargo-mutantsによる変異の検査の除外の一覧は、方針強制の設計書の項目5が消すテストと、項目5が定める方策と契約の区分に依存し、そのマージを待つ。本書の3項目は待つ理由がない。 |
| lintで表せるほかの規則の範囲 | 学習器の`unsafe`の範囲と前提のコメントの2つだけを検査にする。 | 文字列のエラー型、環境変数の既定値による代替、外部入力でのパニック、`dbg!`、および`print`の禁止を、clippyの`disallowed_types`やrestrictionのlintで表す案。文字列のエラー型、環境変数の既定値による代替、および外部入力でのパニックは、`Result<_, String>`のように型引数を指定して禁じる手段がないか、正当な使い方（引数の解析のcrate`clap`での値の解析、値がなければエラーにする環境変数の読み取り、内部の不変条件の検査）と区別できない。`dbg!`と`print`は、名前を挙げて禁じる文書がなく、規則を新しく作ることになる。時計の読み取りと待機の禁止は、方針強制の設計書の項目4が扱う。 |
| 項目1の必須のlint | ルートの`[workspace.lints.clippy]`と学習器の`[lints.clippy]`に`allow_attributes_without_reason = "warn"`を足す。このlintは、`#[allow]`と`#[expect]`の両方について、外側の属性と内側の属性の両方で`reason`のないものを報告する。 | 理由の記入をレビューに任せる案。現在54件の`#[allow]`のうち53件に属性の中の理由がなく、レビューでは止まっていない。 |
| 項目1の`#[expect]`への置き換え | `allow_attributes = "warn"`も足し、外側の`#[allow]`を`#[expect]`へ置き換える。このlintは内側の属性`#![allow]`を対象にしない。ただし、フェーズ0で数えた、`#[expect]`にできず外側の`#[allow]`のまま残す箇所が5か所を超えたら、`allow_attributes`は足さずに理由の必須化だけを採る。外側の`#[allow]`を残す箇所には、`allow_attributes`の警告を抑えるために`#[expect(clippy::allow_attributes, …)]`を添える必要があるからである。 | `allow_attributes`を最初から無条件で採る案。構成によって発火が変わる抑制は`#[expect]`にできず、自分自身を許す属性を添えた`#[allow]`で残すことになる。この形が増えると規則の例外が増えるので、数を見てから決める。ソースを読んだ範囲では、条件のない外側の抑制のうち構成で発火が変わるものは、フィーチャの有無で使われ方が変わると見込まれる`eval/mod.rs`の`pst`モジュールの1件であり、5か所はこれに数件の見落としを許す値である。理由の必須化だけを採る案は、発火しなくなった抑制が残り続ける問題を解かない。現在そうした抑制が3件ある。 |
| 構成によって発火が変わる抑制 | 抑制が`#[cfg_attr(条件, allow(…))]`のように条件つきで、条件が真のすべての構成で元のlintが発火するなら、`#[cfg_attr(条件, expect(…, reason = "…"))]`にする。`search/params.rs`の`FmScale`（唯一の読み手が`tuning`のときだけコンパイルされる）と、`selfplay_gen/output.rs`の2件（テストのビルドでだけ読まれる）がこれに当たる。条件のない抑制で構成によって発火が変わるものは、コードを直して抑制を消すか、理由つきの`#[allow(…, reason = "…")]`で残し、`allow_attributes`を採った場合は`#[expect(clippy::allow_attributes, reason = "…")]`を添える。 | 条件のない`#[expect]`にする案。発火しない構成で`unfulfilled_lint_expectations`が出て、その構成のビルドが失敗する。 |
| 項目1の恒久的な検査の構成 | CIのclippyとテストの手引きの「マージ前の検査」に、既存の`--workspace --all-targets`に加えて、`--workspace --lib --bins`、`-p minase --all-targets --features search-stats,tuning`、および`-p minase --all-targets --features embedded-pst-search`の3つを足す。 | フェーズ0と完了前の確認でだけ複数の構成を検査する案。`--all-targets`ではフィーチャ`invariants`が常に入り、既定以外のフィーチャは入らないので、`not(feature = "invariants")`の側と既定以外のフィーチャの側にある`#[expect]`は、その後の変更で壊れても検出されない。 |
| `too_many_arguments`の32件 | 1件ずつ、発火しないなら属性を削り、発火するなら、引数を分けている理由を`reason`に書いた`#[expect]`にする。 | ワークスペース全体で`too_many_arguments`を許す案。発火しない抑制が実在し、残す理由も公開APIの形、スレッドごとの借用の分割、およびホットパス（探索で最も頻繁に実行される部分）の再帰の少なくとも3種類に分かれる。一律に許すと、この区別が失われる。`clippy.toml`の`too-many-arguments-threshold`を上げる案は、閾値の根拠を説明できず、`clippy.toml`を方針強制の設計書と取り合う。引数を構造体にまとめる案は、探索のホットパスの関数を含み、速度の測定が要るので本書の範囲を超える。 |
| SPSAの係数表の属性 | `search/params.rs`の係数表の中の属性は、理由を足しても1行に収める。SPSA（係数を自己対局で調整する手法）の結果をソースへ反映するコマンド`minase spsa apply`は、係数表の中の`#[`で始まる行を1行の属性として読み飛ばし、複数行の属性の続きの行を不正な行として拒否するからである。 | 属性を複数行に分ける案。`minase spsa apply`が係数表を読めなくなる。 |
| 項目2の方式 | `scripts/ci/check_msrv.sh <crate名>`を1つ置く。スクリプトは`cargo metadata --no-deps`で指定したcrateの`rust-version`を読み、宣言がなければ失敗する。読んだ版のツールチェーンと、必要ならターゲット`wasm32-unknown-unknown`を`rustup`で導入し、「項目2の検査の構成」節に挙げた各構成で`--locked`を付けた`cargo check`を実行する。構成ごとの`RUSTFLAGS`はスクリプトが設定し、呼び出す側の環境に依存しない。1つの構成が失敗しても残りの構成を実行し、構成ごとの成否を表示したうえで、1つでも失敗があれば失敗で終わる。CIには`minase-core`と`minase`のそれぞれについてジョブ`msrv-minase-core`と`msrv-minase`を足し、`release.yml`では、タグの名前から決まるcrate（`minase-core-v`で始まるタグは`minase-core`、`v`で始まるタグは`minase`。既存の`scripts/release/release_checks.py`が判定する）について同じスクリプトを実行する。 | ワークフローに版を直接書く案。`rust-version`を変えたときにワークフローを書き換え忘れると、宣言と違う版を検査し続ける。`RUSTFLAGS`をCIのジョブの側でだけ設定する案は、手元のマージ前の検査でスクリプトを実行するときに`RUSTFLAGS`が設定されず、`.cargo/config.toml`の`target-cpu=native`がwasm32のビルドに渡って、CIと手元で結果が変わる。cargo-hackの`--rust-version`を使う案は、crateごとの版を読めるが、フィーチャの構成を別に書くことになり、検査の仕組みが2つになる。cargo-msrvは、ワークスペースへの対応がベータ版にしかない。 |
| 項目2の依存の版 | `--locked`で、リポジトリの`Cargo.lock`の版をそのまま使う。 | lockを更新させる案。resolver 3（Cargoの依存解決の方式の第3版）はMSRVを考慮して依存の版を選ぶが、それが働くのは`Cargo.lock`を作るか更新するときだけである。CIが実際に使う依存の組を確かめるには、lockを固定する必要がある。 |
| 宣言した版で通らないテストのコード（利用者の決定） | フェーズ0の検査で、`minase-core`の1.88での全ターゲットの構成が、`crates/minase-core/src/movegen/tests/relations/witnesses.rs`の9つの`const`の表を理由に通らなかった。表は`OnceLock`を持つ`static`の項目への参照を並べており、1.88は`const`の中のこの参照を拒否する。9つの表を`const`から`static`に直し、同じ構成が1.88で通ることを確かめる。 | `minase-core`の`rust-version`を上げる案は、原因がテストのコードの9行であり、crateの利用者が使える版の幅を狭める理由にならない。1.88の検査から全ターゲットの構成を外す案は、[教訓](../../lessons/verify-msrv-with-toolchain.md)が求める全ターゲットの検査から外れる。 |
| 項目2のwasm32（利用者の決定） | `minase`を1.92で、`wasm32-unknown-unknown`（ブラウザで動かすためのWebAssemblyのターゲット）について、既存のCIのジョブ`rust-wasm`と同じ2つの構成で検査する。`crates/minase/README.md`は、`default-features = false`でwasm32向けにビルドできると書いているからである。`minase-core`も、`rust-wasm`と同じく1.88でwasm32の構成を検査する。 | ホストのターゲットだけを検査する案。README.mdの記述を宣言した版で保証できない。 |
| 項目3の`unsafe`の範囲 | 学習器の`[lints.rust]`に`unsafe_code = "deny"`を足し、`unsafe`を含む7つのファイル（`nnue/gpu/device.rs`、`nnue/layerstack/gpu/`の`engine.rs`、`step.rs`、および`tests.rs`、`nnue/simple/gpu/`の`engine.rs`、`step.rs`、および`tests.rs`）の先頭にだけ、内側の属性`#![expect(unsafe_code, reason = "…")]`を付ける。内側の属性は、そのファイルのモジュールと、そのモジュールが宣言する子モジュールに及ぶ。この検査が保証するのは、許可を明示したモジュールとその子孫の外では`unsafe`を書けないことである。`unsafe`のないファイル（`nnue/gpu/ring.rs`など）には書けない。許可済みのモジュールに`unsafe`ブロックや子モジュールを足す変更と、新しいモジュールに理由つきの許可を足す変更は、検査では止めない。前者は`undocumented_unsafe_blocks`が前提のコメントを求め、後者は属性の差分としてレビューに現れる。`forbid`ではなく`deny`にするのは、`forbid`は内側の属性による許可も禁じるからである。 | 3つの`gpu`モジュールの宣言`mod gpu;`に属性を付ける案。各モジュールの中に`unsafe`が1か所以上あるので`#[expect]`は常に充足され、`unsafe`のない`ring.rs`などに新しく`unsafe`を書いても通る。`unsafe`ブロックを囲む最小の関数ごとに許可する案は、許可の属性が関数の数（7ファイルで十数個）だけ要り、前提のコメントをブロックごとに求める`undocumented_unsafe_blocks`と役割が重なる。学習器もワークスペースのlintを継承し、ワークスペースの`unsafe_code`を`forbid`から`deny`へ下げる案は、lintの表を1つにできるが、`minase-core`と`minase`で`#[allow(unsafe_code)]`を書けば`unsafe`が通るようになり、既存の保証を弱める。 |
| 項目3の前提のコメント | 学習器の`[lints.clippy]`に`undocumented_unsafe_blocks = "warn"`を足す。このlintは、`// SAFETY:`のコメントがない`unsafe`ブロックを報告する。コメントの有無と位置を確かめるだけで、書いた前提が正しいかは確かめない。公開する`unsafe fn`の安全条件の文書を求める`missing_safety_doc`は、clippyの既定のグループにあり、既に有効である。 | ADRの規則をレビューに任せる案。規則の内容が既存のlintとそのまま一致し、現在の違反が0件なので、検査にする費用が小さい。過去に前提のコメントが抜けた事例は見つかっておらず、[設計書の書き方](../README.md)の「教訓」節が再発を待たずに検査を足してよい場合として挙げる3条件のうち、3つ目（過去の問題のコードで検査が失敗することを確かめられる）は満たさない。3条件は検査を足してよい場合を定めたもので、満たさない検査を禁じてはいない。利用者がlintで表せる規則を検査にすることを指示したので、本書では足す。 |
| 項目3のADR | 既存のADRを置き換える新しいADRを書く。決定は、`unsafe`を3つの`gpu`モジュール（`nnue::gpu`、`nnue::layerstack::gpu`、`nnue::simple::gpu`）の中に限り、その中でも理由つきの許可を明示したモジュールにだけ書くこと、およびlintで強制することとする。ファイルの数は決定に含めない。既存のADRは置き換え済みにして`docs/adr/archive/`へ移す。 | 既存のADRを補う新しいADRを書く案。既存のADRは`nnue::gpu`に限ると定めており、範囲を3つのモジュールに改めるのは決定の変更である。承認済みのADRは本文を書き換えず、決定を変えるときは置き換える（[ADRの書き方](../../adr/README.md)の「不変性」節）。許可するファイルの数を決定に書く案は、ファイルを分けるたびにADRの置き換えが要る。 |
| 2つのlintの表 | ルートと学習器の`[lints.clippy]`は、どちらにも同じlintを書き、学習器の表のコメントに理由を残す現在の形を続ける。表が一致することを確かめる検査は足さない。足したlintが両方の表で働くことは、フェーズ1の変異を両方のcrateに入れて確かめる。 | 一致を確かめる小さな検査を足す案。表の食い違いはこれまで起きておらず、学習器の表には書き写したことを示すコメントがある。食い違いが実際に起きたら、[設計書の書き方](../README.md)の「教訓」節に従って検査を足す。 |
| `clippy.toml`の`msrv` | `clippy.toml`に`msrv`を書かない。`clippy.toml`を作る方針強制の設計書の項目4にも、同じ規則を書いてある。`clippy.toml`の`msrv`は各crateの`rust-version`より優先されるので、書くとcrateごとに違う版を宣言している意味がなくなる。 | `clippy.toml`の`msrv`で版を1か所にまとめる案。`minase-core`と`minase`は違う版を宣言しているので、1つの値では表せない。 |

## 項目1の既存の抑制の扱い

フェーズ1で、次の表に従って54件の`#[allow]`を扱う。
件数は2026年12月8日にソースを検索して数えたものであり、フェーズ0で数え直す。

| 種類 | 件数 | 扱い |
|---|---:|---|
| `too_many_arguments` | 32 | 発火しないもの（`selfplay_gen/output.rs`の`generate_chunks`ほか、フェーズ0で見つけたもの）は属性を削る。残りは理由つきの`#[expect]`にする。 |
| `large_enum_variant`、`result_large_err`、`type_complexity`、`should_implement_trait` | 10 | 行末のコメントにある理由を`reason`へ移し、`#[expect]`にする。理由のないものは、抑制を残す理由を確かめて書く。 |
| `dead_code`のうち発火しないもの | 2 | `alphabeta/searcher.rs`の`MoveRecord`の2件は属性を削る。 |
| `dead_code`のうち条件つきの抑制 | 3 | `search/params.rs`の`FmScale`と`selfplay_gen/output.rs`の2件は、「設計判断」節のとおり条件つきの`#[expect]`にする。 |
| `dead_code`のうち条件のない抑制 | 7 | `eval/mod.rs`の`pst`モジュールと、学習器の統合テストで共有している補助のコードの6件（`tests/common/`の2つのファイルに付けた内側の属性2件と、補助を読み込む`tests/`の4つのファイルに付けた外側の属性4件）である。フェーズ0の記録で発火が構成によらないと分かったものは`#[expect]`にし、構成で発火が変わるものは、コードを直して消すか「設計判断」節の書き方にする。 |

学習器の統合テストの共有の補助の`#![allow(dead_code)]`は、テストのファイルごとに使う補助が違うために出る警告を抑えている。
内側の属性は`allow_attributes`の対象ではないが、`allow_attributes_without_reason`の対象なので理由を書く。
内側の属性は、`#[expect]`にできない箇所の数には入れない。

## 項目2の検査の構成

スクリプトは、crateごとに次の`cargo check`を宣言した版で実行する。
どれも`--locked`を付ける。

| crate | 版 | 構成 |
|---|---|---|
| `minase-core` | 1.88 | `--lib -p minase-core`（開発用の依存を含まない本番の構成）。`--all-targets -p minase-core`と、それに`--all-features`を足したもの。`--lib --target wasm32-unknown-unknown -p minase-core` |
| `minase` | 1.92 | `--lib --bins -p minase`（既定のフィーチャでの本番の構成）。`--all-targets -p minase`と、それに`--all-features`を足したもの。`--lib --no-default-features -p minase`と、それに`--features embedded-pst-search`を足したもの。`--lib --target wasm32-unknown-unknown --no-default-features -p minase`と、それに`--features embedded-pst-search`を足したもの |

本番の構成を別に検査するのは、`--all-targets`のビルドでは開発用の依存がフィーチャ`invariants`を有効にし、`#[cfg(not(feature = "invariants"))]`のコードがコンパイルされないからである。
`--all-targets`は開発用の依存もビルドするので、開発用の依存の1つが宣言した版を超えただけでも検査は失敗する。
[教訓](../../lessons/verify-msrv-with-toolchain.md)が求めるのは全ターゲットの検査なので、この失敗は検査の意図どおりであり、そのときは依存を古い版に固定するか、MSRVを上げるかを決める。
本書の検査が保証するのは、リポジトリの`Cargo.lock`の依存の組で宣言した版のビルドが通ることである。crateの利用者が自分のプロジェクトで解決する依存の版でのビルドは、`Cargo.lock`の版と違い得るので保証しない。

スクリプトは、ホストの構成では既存のCIのジョブと同じく`RUSTFLAGS="-C target-cpu=x86-64"`を、wasm32の構成では既存の`rust-wasm`のジョブと同じく`RUSTFLAGS="-C llvm-args=-inline-threshold=1000"`を設定する。
どちらも、リポジトリの`.cargo/config.toml`が指定する`target-cpu=native`を上書きするためである。ただし、呼び出す側が`RUSTFLAGS`より優先される`CARGO_ENCODED_RUSTFLAGS`を設定していると、スクリプトの指定が効かなくなるので、スクリプトはその変数が設定されていたら失敗する。

古い版の`cargo`は、`[lints.clippy]`にある知らないlintの名前を無視する。
そのため、項目1と3で新しいlintを足しても、宣言した版の検査は壊れない。

## 実装フェーズ

コードの実装は、実装役へフェーズごとに委任し、主エージェントが検証してコミットする。
`docs/`の文書は主エージェントが編集する。
本マイルストーンのコミットは、種別`build`、`ci`、`refactor`、および`docs`で書く。
変異は実際に入れて、どの検査がどのlintの名前またはどの構成の名前で失敗したかを確かめてから戻し、結果を測定記録に書く。
CIで確かめる変異は、作業ブランチから切った使い捨てのブランチを作り、masterへのプルリクエストを開いてCIを走らせる。そのブランチはマージしない。

| フェーズ | 内容 | 完了の条件 |
|---|---|---|
| 0（測定） | 本番のコードを変えずに、使い捨ての差分で次を測り、測定記録`docs/measurements/lint-reasons-msrv-and-trainer-unsafe/`に書く。(1) 54件の外側と内側の`#[allow]`を、理由を仮に付けた`#[expect]`（条件つきの抑制は条件つきの`#[expect]`）へ置き換え、「設計判断」節の恒久的な検査の4つの構成でclippyを実行し、抑制ごとに、構成ごとの状態を「対象外（その構成では抑制の付いた項目か属性がコンパイルされない）」、「充足（元のlintが発火して抑えられた）」、および「未充足（`unfulfilled_lint_expectations`が発火した）」のどれかで記録する。(2) この記録から、対象外を除いた構成がすべて未充足の抑制（発火しない抑制）、対象外を除いた構成がすべて充足の抑制（`#[expect]`にできる抑制）、および対象外を除いた構成に充足と未充足が混ざる外側の抑制（`#[expect]`にできない抑制）の数を数える。(3) `minase-core`を1.88で、`minase`を1.92で、「項目2の検査の構成」節の構成のとおりに検査する。(4) 変更の前の既存のCIのジョブ`rust`の所要時間を、方針強制の設計書と同じ測り方（キャッシュが効く実行と効かない実行を3回ずつ）で測る。本番のコードからテスト専用の項目を取り除く設計書が先にマージされていれば、`selfplay_gen/output.rs`の2件は既にないので数えない。 | 抑制ごとの記録と3つの数、宣言した版での構成ごとの結果、および`rust`のジョブの所要時間が測定記録にある。`#[expect]`にできない外側の抑制が5か所を超えたら、`allow_attributes`を採らないことを記録する。採らない場合も、`#[expect]`にできる抑制は`#[expect]`にし、規則として強制するのは理由の必須化だけとする。宣言した版で検査が通らない構成があれば、原因の依存と構文を測定記録に書き、利用者が対応を決めて本書を改訂する。対応は、依存のcrateを`cargo update --precise`で古い版に固定して`Cargo.lock`の変更を本マイルストーンでコミットするか、`rust-version`を上げるかである。前者を選んだ場合、以後の`--locked`の検査はその固定した版を使う。 |
| 1（項目1） | 2つの`Cargo.toml`にlintを足し、「項目1の既存の抑制の扱い」節の表とフェーズ0の記録に従って既存の抑制を扱う。CIのclippyとテストの手引きの「マージ前の検査」に、恒久的な検査の3つの構成を足す。構成で発火が変わる抑制の書き方は、ルートの`Cargo.toml`の`[workspace.lints.clippy]`のコメントに書く。 | 恒久的な検査の4つの構成のclippyが、すべて`-D warnings`で通る。`minase spsa apply`のテストが通る。次の変異のそれぞれを、`minase`と`minase-trainer`の両方に入れたとき、clippyが名前を挙げたlintで失敗する。理由のない`#[allow(clippy::too_many_arguments)]`を足す変異では`allow_attributes_without_reason`で失敗する。`allow_attributes`を採った場合に、理由つきの外側の`#[allow(clippy::too_many_arguments, reason = "…")]`を足す変異では`allow_attributes`で失敗する。発火しない`#[expect(dead_code, reason = "…")]`を足す変異では`unfulfilled_lint_expectations`で失敗する。`minase`の`#[cfg(not(feature = "invariants"))]`で囲んだ使われる項目に`#[expect(dead_code, reason = "…")]`を足す変異では、`--lib --bins`の構成が`unfulfilled_lint_expectations`で失敗する（この変異は`--all-targets`の構成では検出されないので、構成を足した意味を確かめる）。構成を足した後の`rust`のジョブの所要時間をフェーズ0と同じ測り方で測り、ジョブに時間の上限`timeout-minutes`があれば、方針強制の設計書の規則で決め直す。 |
| 2（項目2） | `witnesses.rs`の9つの`const`の表を`static`に直す。`scripts/ci/check_msrv.sh`、`ci.yml`のジョブ、`release.yml`の手順、テストの手引きの「マージ前の検査」、リリースの手引きのワークフローの処理の説明、および教訓`verify-msrv-with-toolchain.md`の「以後の規則」に検査の名前を足す。足すジョブには、方針強制の設計書の「依存関係」節の規則で時間の上限を付ける。 | `minase-core`の規則コードの関係のテストが、表を直す前と同じ名前と件数で通る。使い捨てのブランチのCIで、次の変異のそれぞれについて、MSRVのジョブが失敗し、スクリプトの出力が失敗した構成の名前を挙げる。`minase-core`の`#[cfg(not(feature = "invariants"))]`の中に、1.88より後に安定した標準ライブラリの関数を使う変異では、`--lib`の構成が失敗する。`minase`のwasm32でだけコンパイルされる箇所に、1.92より後に安定した関数を使う変異では、wasm32の構成が失敗する。関数は、標準ライブラリの文書が示す安定化の版で選ぶ。`rust-version`を消す変異では、宣言がないことを理由にスクリプトが失敗する。変異のない状態で両方のジョブが成功する。両方のジョブの所要時間を測定記録に書く。CIのジョブは並行に走るので、MSRVのジョブが最長のジョブ`rust`より短ければ、CIの全体の待ち時間は延びない。長ければ、構成の数を減らすかどうかを利用者が決める。 |
| 3（項目3） | 学習器の`Cargo.toml`にlintを足し、`unsafe`を含む7つのファイルに理由つきの`#![expect(unsafe_code, …)]`を付ける。学習器の`Cargo.toml`の`[lints]`のコメントに、規則の出どころのADRを書く。 | 3つの`gpu`モジュールの外（たとえば`nnue/data`）と、`gpu`モジュールの中で許可のないファイル（`nnue/gpu/ring.rs`）のそれぞれに`unsafe`ブロックを足す変異で、clippyが`unsafe_code`で失敗する。許可済みのファイルの`unsafe`ブロックから`SAFETY:`のコメントを消す変異で、clippyが`undocumented_unsafe_blocks`で失敗する。変異のない状態で学習器のclippyとテストが通る。 |

フェーズ0の後に、フェーズ1、2、3をどの順に進めてもよい。

## 検証

完了の前に、次を実行する。

1. 更新した後のテストの手引きの「マージ前の検査」を、本書で足したclippyの構成とMSRVの検査を含めてすべて実行する。
2. 2026年12月8日の時点の54件の`#[allow]`のそれぞれについて、削ったか、`#[expect]`にしたか、条件つきの`#[expect]`にしたか、理由つきの`#[allow]`にしたか、または先にマージされた設計書が取り除いていたかを、測定記録の表にする。
3. 作業ブランチのプルリクエストのCIで、`ci.yml`のすべてのジョブ（本書で足したclippyの構成と、ジョブ`msrv-minase-core`と`msrv-minase`を含む）が成功したことを確かめる。

## 完了条件

次をすべて満たしたとき、本マイルストーンを完了（採用）とする。

1. 各フェーズの完了の条件に挙げた変異のそれぞれで、名前を挙げたlint、構成、または理由で検査が失敗する。
2. 「検証」節の1から3がすべて成功する。検証の1で、現在のコードの違反が0件であることも確かめられる。
3. テストの手引き、リリースの手引き、および教訓`verify-msrv-with-toolchain.md`に、規則を強制している検査の名前が書いてある。項目1の判断（抑制に理由を必須にし、`#[expect]`を採るかどうか）を新しいADRに書いてあり、項目3の判断を、既存のADRを置き換える新しいADRに書いてある。

条件を満たさない場合は、条件を緩めて完了とせず、本書を改訂するか中断として閉じるかを利用者が決める。

## 参考資料

- 確認日は2026年12月8日である。
- `allow_attributes_without_reason`と`allow_attributes`は、clippyのrestriction（既定では無効で、プロジェクトが選んで有効にする）のグループにあり、対象のcrateのMSRVが1.81以上のときだけ働く（[clippyのlintの一覧](https://rust-lang.github.io/rust-clippy/master/index.html#allow_attributes_without_reason)、[msrvs.rs](https://github.com/rust-lang/rust-clippy/blob/master/clippy_utils/src/msrvs.rs)の`LINT_REASONS_STABILIZATION`）。`allow_attributes`を`#[expect(clippy::allow_attributes)]`で許して`#[allow]`を残す書き方と、内側の属性を対象にしないことは、clippyのテストの[allow_attributes.rs](https://github.com/rust-lang/rust-clippy/blob/master/tests/ui/allow_attributes.rs)にある。
- `undocumented_unsafe_blocks`は、`// SAFETY:`のコメントがない`unsafe`ブロックを報告する。`missing_safety_doc`は既定のグループ`style`にある（[clippyのlintの一覧](https://rust-lang.github.io/rust-clippy/master/index.html#undocumented_unsafe_blocks)）。
- lintの属性`#[expect]`と`reason`、内側の属性による水準の上書き、およびモジュールやファイルに付けた属性がその全体に及ぶことは、[Rust Referenceのlintの属性の章](https://doc.rust-lang.org/reference/attributes/diagnostics.html#lint-check-attributes)にある。
- cargoは、コンパイルの前に依存を含むすべてのビルドの単位の`rust-version`を調べ、ツールチェーンの版が足りなければ失敗する。resolver 3のMSRVを考慮した依存の選択は、`Cargo.lock`を作るか更新するときに働く（[Cargo Bookの`rust-version`](https://doc.rust-lang.org/cargo/reference/rust-version.html)、[依存の解決](https://doc.rust-lang.org/cargo/reference/resolver.html#rust-version)）。
- `clippy.toml`の`msrv`は、crateの`rust-version`より優先される（[clippyの設定](https://doc.rust-lang.org/clippy/configuration.html#specifying-the-minimum-supported-rust-version)）。
- cargo-hackの`--rust-version`と、cargo-msrvのワークスペースへの対応の状況は、それぞれの[cargo-hack](https://github.com/taiki-e/cargo-hack)と[cargo-msrv](https://github.com/foresterre/cargo-msrv)のリポジトリで確かめた。
- `minase spsa apply`が係数表の属性を1行として読み飛ばすことは、`crates/minase/src/bin/minase/spsa_runner/apply.rs`で確かめた。
