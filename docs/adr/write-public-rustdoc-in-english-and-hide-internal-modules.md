# 公開クレートの rustdoc は利用者向けの英語で書き、内部共有モジュールは `#[doc(hidden)]` で隠す

## ステータス

承認済み。決定日は2026年11月30日。

## コンテキスト

crates.io で公開している `minase-core` と `minase` では、パッケージ説明と `README.md` を英語で提供している一方で、公開 API（Application Programming Interface）の rustdoc は日本語で書かれていた。
さらに、完了した設計書の仕様をすべて `//!` と `///` の doc コメントへ移す従来の運用により、docs.rs 上から辿れないリポジトリ内の設計判断の記録（ADR）のパスや、外部利用者には不要な規則書 `docs/rules/chu-shogi.md` の条文番号メモと内部開発手順がそのまま公開ドキュメントへ露出していた。

また、`minase` クレートは実行ファイルのサブコマンドや評価関数学習器 `minase-trainer` と共有する内部層を `pub` で公開しているため、診断コマンド用の `diagnostics`、教師データ形式などを扱う `training`、評価関数の学習用・比較用モジュール、および試験補助モジュールがそのまま docs.rs の一覧へ並び、外部の利用者が主要な入口を見つけにくかった。
加えて、フィーチャで公開項目が切り替わる `minase` には docs.rs 向けのフィーチャ表示設定がなく、継続的インテグレーション（CI）でも両クレートの rustdoc 警告検査とコード例のテストである doctest が検証されていなかった。
詳細な整理と改訂作業は [docs.rs 向け公開ドキュメントの全面改訂](../plans/archived/docs-rs-documentation.md) に記録した。

## 決定

公開クレートである `minase-core` と `minase` のうち docs.rs 掲載対象となる公開 API の `//!` と `///` は、外部の利用者向けに英語で記述し、リポジトリ内の相対パスや内部開発手順を含めない。
内部実装の仕様、規則書の条文番号メモ、および ADR への参照は通常のソースコメント（`//`）または `#[doc(hidden)]` を付与した内部モジュールのコメントへ分離して保全する。
既存の公開範囲 `pub` を維持したまま、実行ファイルや学習器と共有する内部モジュールおよび試験・検証補助項目には `#[doc(hidden)]` を付与する。ただし、それらの内部モジュールに属していても、掲載対象の公開 API のシグネチャに現れる型である `eval::pst::Error` および `nn::tensorrt_cache::{GpuInfo, GpuQueryError}` だけは、リンク切れを防ぐため `#[doc(hidden)]` を付けず docs.rs の一覧へ残す。
あわせて、公開 API にフィーチャ切り替え項目を持つ `crates/minase` へ `[package.metadata.docs.rs]` と `#![cfg_attr(docsrs, feature(doc_cfg))]` を設定してルート `Cargo.toml` で `cfg(docsrs)` を許可し、CI とリリース検査へ公開対象のフィーチャ構成ごとの rustdoc 警告検査と doctest を組み込む。

## 検討した代案

日本語の rustdoc を維持したまま内部パス参照だけを除く案は、英語で書かれた `README.md` や crates.io の説明と言語が食い違い続けるため棄却した。

内部共有モジュールの公開範囲 `pub` を縮小したり、別の内部クレートへ分離したりする案は、`minase-trainer` や既存の外部利用者との互換性を壊すうえにワークスペース構成の変更規模が大きくなるため棄却した。

すべての `pub` モジュールを docs.rs の一覧へ残したまま英語化する案は、実行ファイルの診断コマンドや教師データ形式など外部利用者が直接使わない層が前面に出続け、API の見通しを損なうため棄却した。

`crates/minase-core` にも `#![cfg_attr(docsrs, feature(doc_cfg))]` と `[package.metadata.docs.rs]` を設定する案は、`minase-core` には `#[doc(hidden)]` の対象外でフィーチャにより有効化が切り替わる公開項目が存在しないため棄却した。
また、`[package.metadata.docs.rs]` で `all-features = true` を指定する案は、試験専用の `test-util` と整合検査の `invariants` まで有効になるため棄却した。

## 結果

`minase-core` と `minase` の docs.rs ページは、`README.md` と同じ英語で外部利用者向けに完結し、主要な利用場面に実行可能な doctest を備える状態になった。
`crates/minase/Cargo.toml` に `[package.metadata.docs.rs]` を置き、`crates/minase/src/lib.rs` で `#![cfg_attr(docsrs, feature(doc_cfg))]` を有効化したことで、docs.rs 上で公開項目の有効化に必要な Cargo フィーチャ（`native`、`embedded-pst-search`、`search-stats`）の条件表示が自動で付く。
通常ビルドで未定義となる条件名 `docsrs` の警告を防ぐため、ルート `Cargo.toml` の `[workspace.lints.rust]` に `unexpected_cfgs = { level = "warn", check-cfg = ['cfg(docsrs)'] }` を追加しており、安定版および最小対応 Rust 版（MSRV）のビルドでも警告は発生しない。

一方で、今後の機能追加や設計書の完了時には、公開 API の契約を英語の rustdoc に、内部仕様や条文番号メモを通常コメント（`//`）または `#[doc(hidden)]` モジュールに書き分ける規律が必要になる。
この規律は `CONTRIBUTING.md` と `docs/plans/README.md` に反映し、GitHub Actions の `ci.yml` と `release.yml` へ公開対象のフィーチャ構成ごとの `RUSTDOCFLAGS="-D warnings" cargo doc` と `cargo test --doc` を組み込むことで、リンク切れやテスト失敗などの劣化を防ぐ。
なお、手元の `cargo test --doc` は `[dev-dependencies]` に含まれる開発依存クレートや自己依存の `test-util` フィーチャを有効にした状態で実行されるため、doctest 内で `test_util` や開発依存クレートを参照しても通過してしまう。通常の依存としてコード例を複製した外部利用者の環境ではコンパイルできなくなるため、doctest ではこれらを参照しないよう注意を要する。
