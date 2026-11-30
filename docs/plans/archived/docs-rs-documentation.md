# docs.rs 向け公開ドキュメントの全面改訂

## 先に読む要約

本設計書は、中将棋の規則を実装する Rust パッケージ（クレート）である `minase-core` と、指し手の探索および局面評価を担う対局エンジン兼ライブラリクレートである `minase` について、Rust の公開 API（Application Programming Interface）ドキュメント配信サイトである docs.rs 上の公開ドキュメントの品質を全面的に改善する計画を定める。
Rust では、ソースコード内の `//!` や `///` のコメントから rustdoc が HTML 形式の API リファレンスを生成し、パッケージ登録サイト crates.io へ公開すると docs.rs がその文書を自動生成して掲載する。
両クレートの現在の公開ドキュメントは、英語で書かれた `README.md` と異なり本文の大半が日本語であり、さらにリポジトリ内部の設計判断記録（Architecture Decision Record、以下 ADR）のファイルパスや内部開発手順がそのまま露出している。
また、両クレートのライブラリ本体が実行ファイルや評価関数の学習用プログラム（学習器）と内部で共有するモジュールが公開一覧に並び、Rust のビルド道具である Cargo が提供するオプション機能（Cargo フィーチャ）ごとの有効条件を表示する設定も備わっていない。
本計画では、crates.io 経由で訪れる国内外のライブラリ利用者が `README.md` と同じ英語で迷わず読めるよう、両クレートの公開ドキュメントを英語へ全面的に書き直す。
公開範囲 `pub` を維持して既存利用者との互換性を保ちつつ一覧を整理するため、内部共有モジュールには文書一覧から隠す属性 `#[doc(hidden)]` を付与し、内部向けの ADR 参照や設計メモは公開されない通常のソースコメント（`//`）へ分離する。
あわせて、主要な利用場面にコンパイルと実行を自動検証できるコード例（doctest）を追加し、docs.rs 用の設定を整え、英語の公開ドキュメントと内部コメントを分離する開発規約の更新ならびに継続的インテグレーション（CI）とマージ前のローカル検査の導入を行う。
両クレートの公開ドキュメントの英語化と一覧整理、doctest の通過、対象とするすべての Cargo フィーチャおよびビルドターゲット構成における警告をエラーとして扱う検証の通過、ならびに規約と CI への反映がすべて完了した時点で本計画を完了とする。

## 状態

> 本書は完了時点で凍結した記録であり、以後の変更を反映しない。現行の仕様はコードのコメントに、設計判断は[docs/adr/](../../adr/README.md)にある。

完了（採用）。完了日は 2026年11月30日である。`minase-core` と `minase` の公開 rustdoc の英語化、`#[doc(hidden)]` による公開面の整理、doctest の追加、docs.rs メタデータ設定、および CI・リリース検査と開発規約の更新をすべて完了し、設計判断を [ADR](../../adr/write-public-rustdoc-in-english-and-hide-internal-modules.md) へ移した。

## 目的

外部の Rust ライブラリ利用者がリポジトリ内部の文書を参照せずに両クレートの仕様を理解して使えるよう、crates.io で公開している `minase-core` と `minase` の docs.rs ページを整備する。
両クレートの現在の docs.rs ページは、完了した計画書の仕様をすべて doc コメントへ移す従来の運用によって内部開発メモが蓄積しており、言語も `README.md` と食い違っているため、外部ライブラリ利用者にとって入口として機能していない。
本計画により、公開 API の概要、型とモジュールの役割、制約とエラー条件、Cargo フィーチャと有効になる公開項目の対応関係、および実行可能な使用例を外部文書を辿らずに docs.rs 上だけで確認できるようにする。
あわせて、公開 rustdoc と内部向けコメントの境界をリポジトリの開発規約と CI へ定着させ、今後の開発で同様の混在や言語の不一致が再発しない仕組みを整える。

## 適用範囲

本計画の対象は、crates.io へ公開する 2 クレート（`crates/minase-core` と `crates/minase`）およびそれらを支える設定、開発規約、自動検査である。

- ルート `Cargo.toml` の静的検査（lint）設定と `crates/minase/Cargo.toml` の docs.rs メタデータ設定を更新する。
- `crates/minase-core/src/` と `crates/minase/src/` にある公開モジュールと公開項目の `//!` と `///` コメントを英語化し、doctest を追加し、内部共有モジュールと試験・検証補助項目へ `#[doc(hidden)]` を付与する。
- 公開 rustdoc と内部コメントの分離方針を `CONTRIBUTING.md`、`docs/plans/README.md`、および新規 ADR へ反映し、rustdoc 警告検査と doctest の標準コマンドを `docs/guides/testing-minase-rules.md` へ追加する。
- `.github/workflows/ci.yml` と `.github/workflows/release.yml` へ rustdoc 生成検査と doctest 実行を追加する。
- `crates/minase-core/README.md` と `crates/minase/README.md` のフィーチャ記述について、docs.rs では非掲載とする `minase-core` の `test-util` の位置づけと、docs.rs で有効化する `minase` の `search-stats` の記載漏れを最小限に整合させる。

次の 4 点は本計画の対象外とする。

- crates.io へ配布しない評価関数学習器 `crates/minase-trainer` と、実行ファイル専用層 `crates/minase/src/bin/minase/` のコメントは英語化しない。
- 公開 API の関数型・引数・戻り値（シグネチャ）の変更、型名の変更、または公開範囲（`pub`）の縮小による互換性の破壊は行わない。
- 公開モジュール内の非公開項目および `pub(crate)` 項目に付いたコメントは docs.rs に出力されないため、一括英語化の対象とせず既存記述を維持する。
- `docs/` 配下の開発者向け日本語ドキュメントは英語化しない。

## 依存関係

本計画は他の進行中の計画（マイルストーン）の完了に依存しない。
ただし、`crates/minase-core` の最小対応 Rust 版（MSRV）は 1.88、`crates/minase` の MSRV は 1.92 である。
docs.rs 上で Cargo フィーチャごとのバッジを表示するための `#![cfg_attr(docsrs, feature(doc_cfg))]` は、通常ビルドで未定義の条件名 `docsrs` を使うため、Rust 1.80 以降の `unexpected_cfgs` 警告へ対応しつつ両クレートの MSRV に対応するツールチェーンでエラーと警告を出さずにビルドできる必要がある。
また、`crates/minase` の既定フィーチャ `native` を外した構成（`default-features = false`）は、ブラウザ向け対局アプリ `minase-chushogi-wasm` が WebAssembly ターゲット（`wasm32-unknown-unknown`）で利用しているため、この構成でもビルド、文書生成、および doctest が通る状態を維持する。

## 設計判断

本計画で採用する方式と棄却した代案を次に整理する。

| 論点 | 採用する方式 | 棄却した代案と理由 | 出どころ |
|---|---|---|---|
| 対象クレート | `minase-core` と `minase` の両方を統一した方針で改訂する。 | `minase` 単独の改訂では、`minase` のドキュメントから参照する `minase-core` のページが日本語の内部メモのまま残り、読者が両クレートを行き来する際に言語と構成の一貫性が失われる。 | 利用者の決定（2026年11月30日） |
| 公開 rustdoc の言語 | 英語に統一する。 | 日本語を維持すると、英語で書かれた両クレートの `README.md` や `Cargo.toml` の `description` と食い違い、crates.io 経由のライブラリ利用者にとって入口と本文の言語が一致しない。 | 利用者の決定（2026年11月30日） |
| 内部共有モジュールの露出 | 既存の公開範囲 `pub` を保ちつつ、内部用途のモジュールと項目へ `#[doc(hidden)]` を付与する。公開項目のシグネチャに現れる型だけは `#[doc(hidden)]` を付けずに docs.rs の公開一覧へ残す。 | 全モジュールを docs.rs の公開一覧へ残すと外部のライブラリ利用者が入口を見失う。一方で `pub` を削るとワークスペース内の実行ファイルや `minase-trainer`、既存ライブラリ利用者との互換性を壊す。またシグネチャに現れる型まで隠すと docs.rs 上で型ページへのリンクが途切れる。 | 利用者の決定（2026年11月30日）、シグネチャに現れる型の例外は書き手の判断 |
| ADR 参照と内部仕様メモの扱い | 公開項目の rustdoc から ADR のリポジトリ内パスと内部設計メモを通常のソースコメント（`//`）へ移し、規則書 `docs/rules/chu-shogi.md` への言及は英語の簡潔な説明と GitHub 上の絶対 URL に置き換える。 | `//!` や `///` の doc コメントにリポジトリ内の相対パスを残すと docs.rs 上で解決できない参照が残り、外部のライブラリ利用者に不要な内部経緯が露出する。 | 利用者の決定（2026年11月30日） |
| docs.rs のフィーチャ表示と対象クレート | ルート `Cargo.toml` の `[workspace.lints.rust]` に `unexpected_cfgs = { level = "warn", check-cfg = ['cfg(docsrs)'] }` を追加し、Cargo フィーチャで有効化が切り替わる公開項目（`#[doc(hidden)]` 対象を除く）を持つ `crates/minase` のみに `[package.metadata.docs.rs]` と `#![cfg_attr(docsrs, feature(doc_cfg))]` を設定する。`#[cfg_attr(docsrs, doc(cfg(...)))]` の手動付与は `#[cfg(feature = "...")]` からの自動表示でバッジが付かない箇所だけに限定する。 | `minase-core` の `invariants` フィーチャは着手の適用・巻き戻し内部の整合検査のみを有効化し、公開 API の項目を増減させないため、`minase-core` に `doc_cfg` を入れても表示が変わらず不要である。`all-features = true` は試験用の `test-util` と重い整合検査の `invariants` を有効にしてしまうため採らない。docs.rs が使う現行の nightly コンパイラでは `feature(doc_cfg)` が `#[cfg(feature = "...")]` から自動でバッジを出すため、全項目への手動付与は冗長である。 | 書き手の判断 |
| docs.rs のターゲット指定 | `crates/minase/Cargo.toml` の `[package.metadata.docs.rs]` には `targets` を指定せず、docs.rs 既定の単一ホストターゲット（`x86_64-unknown-linux-gnu`）に任せる。 | `minase` の既定フィーチャ `native` はホスト依存クレートを含むため `wasm32-unknown-unknown` でビルドできない。`targets` に `wasm32-unknown-unknown` を加えると docs.rs のビルド自体が失敗する。 | 書き手の判断 |
| 既存規約の更新 | 公開 API の契約と使い方は英語の rustdoc に、内部実装の仕様・規則書 `docs/rules/chu-shogi.md` の条文番号メモ・ADR 参照は通常コメント（`//`）または `#[doc(hidden)]` モジュール内のコメントに置く規則を `CONTRIBUTING.md`、`docs/plans/README.md`、および新規 ADR へ明文化する。 | 現行の `CONTRIBUTING.md` と `docs/plans/README.md` は完了した計画書の仕様をすべて doc コメントへ移す運用を定めているため、規約を改めないと今後のマイルストーン完了時に日本語の内部メモが再び公開 rustdoc へ混入する。 | 書き手の判断 |

## 公開面の整理

互換性を保ちながら docs.rs の見通しを良くするため、両クレートで docs.rs の公開一覧へ掲載する範囲と `#[doc(hidden)]` で隠す範囲を明確に分ける。
公開項目のシグネチャに現れる型を隠すと docs.rs 上で型ページへ辿れなくなるため、そのような型だけは `#[doc(hidden)]` を付けずに docs.rs の公開一覧へ残し、英語で簡潔に説明する。

### `minase-core` の公開面

`minase-core` は中将棋の盤、駒、局面、合法手生成、規則セット、対局の進行と勝敗裁定（対局審判）、ある局面へ 1 手で至り得る直前局面を逆算する直前局面生成、および棋譜の文字列表記を提供する汎用ライブラリである。
このため、これらの機能を担う 10 モジュール（`board`, `game`, `movegen`, `mv`, `piece`, `position`, `predecessor`, `promotion`, `rules`, `notation`）とトップレベルの再公開項目（盤上の升の集合をビット列で表す `Bitboard`、局面 `Position`、着手 `Move`、合法手生成器 `MoveGenerator`、対局進行と裁定を管理する `Game`、規則セット `Rules`、直前局面生成器 `PredecessorGenerator`、局面文字列表記 SFEN の変換関数 `parse_sfen` と `to_sfen` など）はすべて docs.rs へ掲載する。
一方、内部・試験専用である次の 2 モジュールと 2 メソッドは `#[doc(hidden)]` で隠す。

- `rng` は、すでに `#[doc(hidden)]` が付与されている決定的な疑似乱数生成器モジュールであり、現状どおり非掲載を維持する。
- `test_util` は、`test-util` フィーチャで有効化する試験標本モジュールであり、新たに `#[doc(hidden)]` を付与する。
- `Position::shuffled_initial` は、すでに `#[doc(hidden)]` である `rng::XorShift64` を引数に取る自己対局専用の初期配置生成メソッドであるため、新たに `#[doc(hidden)]` を付与する。
- `movegen::CaptureCache::capacity` は、`test-util` フィーチャでのみ公開する容量確認メソッドであるため、新たに `#[doc(hidden)]` を付与する。

クレートトップ（`crates/minase-core/src/lib.rs`）には、ライブラリの概要、モジュール構成の案内、規則セットとローカルルールの概要、最小の実行可能な使用例、および着手の適用・巻き戻し後に盤面の整合性を検査する `invariants` フィーチャの説明を配置する。

### `minase` の公開面

`minase` は、実行ファイル本体（対局エンジンと開発用サブコマンド）と評価関数学習器 `minase-trainer` が共有する層を多く含む。
外部のライブラリ利用者が使う 4 モジュールを docs.rs の公開一覧へ掲載し、内部専用層を `#[doc(hidden)]` で隠す。

| パス | docs.rs での扱い | 理由と記載する内容 |
|---|---|---|
| `protocol`（`engine`, `usi`, `usi::local`, および `native` 時の `cecp`） | 掲載 | 将棋対局プロトコル USI（Universal Shogi Interface）と XBoard 系プロトコル CECP（Chess Engine Communication Protocol、`native` フィーチャ有効時のみ）のアダプター、プロトコル非依存の対局状態機械 `Engine`、およびブラウザ向けローカルセッション `LocalUsiSession` を解説する。 |
| `search`（`alphabeta`, `mate_in_three`、`native` 時の `mcts`、およびトップレベル再公開型） | 掲載 | 探索器 `Searcher`、非同期制御ハンドル `SearchHandle`、探索済みの局面評価を再利用する置換表 `TranspositionTable`、探索制限 `SearchLimits`、探索局面スナップショット `SearchSnapshot`、探索イベント `SearchEvent`、αβ探索・王手限定 3 手詰み判定・モンテカルロ木探索（MCTS、`native` フィーチャ有効時のみ）、同期実行関数、および詰みおよび反復（千日手）による勝敗の評価値帯を表す定数を解説する。ただし `invariants` フィーチャ専用の内部整合検査 API（`mcts::Driver::assert_finished`, `mcts::tree::TreeViolation`, `mcts::tree::Tree::validate`）は `#[doc(hidden)]` とする。 |
| `eval`（`evaluate`, `nnue`, および `pst::Error`） | 一部掲載 | 差分更新型小型ニューラルネットワーク NNUE（Efficiently Updatable Neural Network）のファイル復号、入力特徴の定義（`nnue::input`）、および静的局面評価（先読みを行わない 1 局面の評価）を解説する。`eval::features`, `eval::handcrafted`, `eval::piece_values`, `eval::PIECE_STATE_COUNT`, `eval::piece_state_of`, および `eval::nnue::test_util` 配下の項目は学習器・比較・試験用のため `#[doc(hidden)]` とする。駒の位置評価表（Piece-Square Table、以下 PST）と 2 駒の組合せ補正を行う因子分解マシン（Factorization Machine、以下 FM）を扱う `eval::pst` は、`protocol::usi::local::LocalSessionConfigError::EmbeddedPstFormat(pst::Error)` のシグネチャに現れる `Error` だけを docs.rs の公開一覧へ残して英語化し、残りの型と関数（`Pst`, `FmWeights`, `evaluate_pst*` 等）へ個別に `#[doc(hidden)]` を付与する。 |
| `nn`（`native` フィーチャ有効時） | 一部掲載 | 方策（指し手の事前確率分布）と価値（勝率）を予測するニューラルネットワークを用いたモンテカルロ木探索 PV-MCTS（Policy-Value Monte Carlo Tree Search）向けに、推論の抽象トレイト `Evaluator`、ONNX（Open Neural Network Exchange）ランタイム評価器 `OnnxEvaluator`、局面をニューラルネットワークの入力平面へ変換する `nn::encoding::encode`（`nn::encode` としても再公開）、方策ラベルの変換関数 `policy_label` と正規化関数 `softmax` を解説する。`nn::control` と `nn::test_util` は `#[doc(hidden)]` とする。`nn::tensorrt_cache` は `nn::NnError::GpuQuery(GpuQueryError)` のシグネチャに現れる `GpuQueryError` と `GpuInfo` だけを docs.rs の公開一覧へ残して英語化し、内部のキャッシュ・GPU 照会補助項目へ個別に `#[doc(hidden)]` を付与する。 |
| `diagnostics`, `training`, `datagen`, `harness`, `stats` | `#[doc(hidden)]` | 実行ファイルの診断コマンド、教師データ交換形式と生成処理、対局ハーネス、統計検定という内部開発層であるため、docs.rs には表示しない。このうち `datagen`, `harness`, `stats` は既存の `#[doc(hidden)]` を維持し、`diagnostics` と `training` へ新たに付与する。 |

クレートトップ（`crates/minase/src/lib.rs`）には、実行ファイルとしての対局エンジンと Rust ライブラリという両面の位置づけ、`minase-core` との関係、`default-features = false` による `wasm32-unknown-unknown` 向けビルド、利用向けの `native`（ホスト依存機能）、`embedded-pst-search`（ブラウザ向けローカルセッションで埋め込み PST＋FM 評価を選択可能にする機能）、`search-stats`（探索統計の計測機能）の各 Cargo フィーチャ一覧と、開発専用の `invariants`（整合検査）、`tuning`（探索係数の調整用 USI オプション）、`test-util`（試験補助）についての簡潔な注記、および最小の使用例を配置する。

## docs.rs メタデータとフィーチャ表示

docs.rs は Rust の nightly コンパイラで文書を生成する。
`#![feature(doc_cfg)]` は nightly 専用の不安定機能であるため、安定版の通常ビルドおよび MSRV ビルドでは無効のまま保ち、`--cfg docsrs` を渡した docs.rs ビルドでのみ有効にする。

1. ルート `Cargo.toml` の `[workspace.lints.rust]` に `unexpected_cfgs = { level = "warn", check-cfg = ['cfg(docsrs)'] }` を追加する。両クレートは `[lints] workspace = true` を継承しているため、安定版（MSRV 1.88 および 1.92 を含む）のビルドでも `cfg(docsrs)` が未知の条件名として警告されない。
2. `crates/minase/Cargo.toml` へ `[package.metadata.docs.rs]` を追加し、`features = ["embedded-pst-search", "search-stats"]` および `rustdoc-args = ["--cfg", "docsrs"]` を設定する。これにより、既定の `native` に加えて docs.rs の掲載対象フィーチャが有効になる。`tuning` は USI オプションのみを増やし公開 Rust API を追加しないため含めず、試験・整合検査専用の `invariants` と `test-util` も除外する。
3. `crates/minase/src/lib.rs` 先頭に `#![cfg_attr(docsrs, feature(doc_cfg))]` を置く。`crates/minase-core` には Cargo フィーチャで有効化が切り替わる公開項目（`#[doc(hidden)]` 対象を除く）がないため、`#![cfg_attr(docsrs, feature(doc_cfg))]` と `[package.metadata.docs.rs]` は追加しない。

## 英語 rustdoc の執筆基準と doctest 方針

書き直したドキュメントの品質を両クレートで揃えるため、次の 5 つの基準に従う。

### 文体と用語

簡潔で中立的な技術英語を用い、docs.rs に掲載する公開ドキュメントへ日本語文字を残さない。
中将棋固有の用語は初出で英語の説明を添え、訳語とローマ字表記を統一する（例: 獅子の捕獲制限は lion capture restrictions、成り権の保留は deferred promotion、裸玉裁定は bare-king adjudication、隣接升へ進んで戻る非捕獲手は pass-like adjacent round-trip move *jitto*、隣駒を取って戻る手は stationary capture *igui*）。

### 構造と契約

docs.rs に掲載する非 `#[doc(hidden)]` の公開モジュールは 1 行の要約文で始め、必要に応じて概要と使用例を続ける。
公開関数および公開メソッドでは、エラーを返す条件を `# Errors` 節へ、パニックし得る条件を `# Panics` 節へ明記する。

### 相互リンクと自己完結性

型、メソッド、モジュール、およびコード上の識別子が `minase_core` である `minase-core` の項目へは rustdoc の内部リンク（intra-doc link、例: ``[`Position`]``）を用い、環境変数 `RUSTDOCFLAGS="-D warnings"` を指定した文書生成でリンク切れを検出する。
公開項目（`nn::encoding::encode` や `eval::nnue::input::Indexer` など）の説明は `#[doc(hidden)]` モジュールへ依存させず、自身のドキュメント内で仕様が完結するよう記述する。

### 規則書への参照と内部仕様の保全

規則の根拠を示す箇所では、本文で振る舞いを英語で簡潔に説明し、詳細が必要な場合に限り GitHub 上の規則書（`https://github.com/stepney141/minase/blob/master/docs/rules/chu-shogi.md`）へリンクする。
リポジトリ内の相対パス（`docs/adr/...`、`docs/plans/...`、`docs/guides/...`、`docs/rules/...`）および絶対 URL を伴わない単独表記の `chu-shogi.md` は公開 rustdoc に残さない。
公開モジュールの既存日本語 doc コメントに含まれる設計根拠、ADR 参照、および規則書の条文番号は削除せず、同じファイル内の通常コメント（`//`）へ移して保全する。
一方、`#[doc(hidden)]` に指定した内部モジュール全体（`datagen`, `harness`, `stats`, `diagnostics`, `training` 等）は docs.rs に出力されず開発者向け仕様の正本として機能するため、既存の日本語 `//!`・`///` コメントをそのまま維持する。

### doctest の配置と注意点

外部のライブラリ利用者が最初に触る入口（`minase-core` のクレートトップ、`Position` / `PositionBuilder`、`MoveGenerator`、`Game`、`Rules`、`notation::{sfen, usi, cecp}`、`PredecessorGenerator`、および `minase` のクレートトップ、`protocol::engine`、`protocol::usi::local`、`search`、`eval::nnue`）へ、外部ファイルやネットワークに依存しない自己完結型の doctest を配置する。

`cargo test --doc` は両クレートの `[dev-dependencies]` に含まれる開発依存クレート（gzip 展開用の `flate2` 等）や、自身に対する `invariants` および `test-util` フィーチャを有効にした状態でビルド・実行するため、doctest 内で誤って `test_util` や開発依存クレートを使っても手元のテストが通ってしまう落とし穴がある。
外部のライブラリ利用者がコードを複製しても必ずコンパイルできるよう、doctest では `test_util` と開発依存クレートを一切使用しない。
外部の NNUE ファイルや ONNX ランタイムを要する例はコンパイルのみを検証するコードブロック属性 `no_run` に限定し、外部ファイルなしで実実行できる NNUE の例には最小構成の `eval::nnue::LayerStackParameters` を用いる。
また、`native` 専用の型（`CecpProtocol`, `Searcher::mcts`, `nn`）を使う doctest は `#[cfg(feature = "native")]` のモジュール内に置くか、doctest 内のコードブロックや `fn main()` に `# #[cfg(feature = "native")]` を付与し、`--no-default-features` でも doctest が通るようにする。

## CI 検査と開発規約の更新

書き直し後の品質を維持するため、次の検査と規約を更新する。

- `.github/workflows/ci.yml` と `.github/workflows/release.yml` に、公開 2 クレート（`-p minase-core -p minase`）を対象とした rustdoc 警告検査（`RUSTDOCFLAGS="-D warnings"`）と doctest 実行を追加する。非公開の `minase-trainer` は対象外のため `--workspace` は使わずクレート名を明示する。
- `CONTRIBUTING.md` の「開発ドキュメント」節と `docs/plans/README.md` の該当箇所を更新し、公開 API の契約と使い方は英語の rustdoc（`//!`, `///`）に、内部実装の仕様・規則書 `docs/rules/chu-shogi.md` の条文番号メモ・ADR 参照は通常コメント（`//`）または `#[doc(hidden)]` モジュールのコメントに書く原則を明文化する。
- `docs/guides/testing-minase-rules.md` の「マージ前の検査」節へ rustdoc 警告検査と doctest の標準コマンドを追加する。
- 完了時の手順として、公開 rustdoc と内部コメントの分離、英語化、および `#[doc(hidden)]` による公開面整理の設計判断を `docs/adr/` へ 1 本の ADR として記録する。

## 実装フェーズ

作業は 4 つのフェーズに分けて進め、フェーズごとに検証とコミットを行う。

### フェーズ 1：設定・公開面・規約の整備

1. ルート `Cargo.toml` へ `unexpected_cfgs` 設定を追加し、`crates/minase/Cargo.toml` へ `[package.metadata.docs.rs]` を追加する。
2. `crates/minase/src/lib.rs` へ `#![cfg_attr(docsrs, feature(doc_cfg))]` を追加する。
3. 「公開面の整理」に従い、`minase` と `minase-core` の内部共有モジュールおよび試験・検証補助項目へ `#[doc(hidden)]` を付与する。`#[doc(hidden)]` の付与により既存の内部リンクがリンク切れ警告になる箇所（`crates/minase/src/lib.rs` や `crates/minase/src/nn/encoding.rs` 等）は、英語への全面改訂の前段階としてフェーズ 1 の時点で警告が出ないよう暫定的に修正する。
4. `CONTRIBUTING.md` と `docs/plans/README.md` へ公開 rustdoc と内部コメントの分離規約を反映し、`docs/guides/testing-minase-rules.md` へ rustdoc 警告検査と doctest の標準コマンドを追加する。

フェーズ 1 の完了条件は、既存の全テスト、`cargo clippy --workspace --all-targets -- -D warnings`、MSRV（1.88 および 1.92）の `-D warnings` ビルド、`wasm32-unknown-unknown` 向けビルド、ならびに「検証」節に定める全フィーチャ構成での `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps` がすべて通ることである。

### フェーズ 2：`minase-core` の rustdoc 全面改訂と doctest 追加

1. `crates/minase-core/src/lib.rs` のクレートトップを英語で全面的に書き直し、概要、クイックスタート（doctest）、モジュール案内、規則セット概要、および `invariants` フィーチャの説明を整える。
2. 公開 10 モジュール（`board`, `piece`, `mv`, `position`, `promotion`, `rules`, `movegen`, `game`, `predecessor`, `notation`）の公開されているすべてのモジュール、型、フィールド、列挙子、関数、メソッド、トレイト、および定数の `//!` と `///` を英語へ全面改訂する。
3. 既存の ADR 参照や規則書の条文番号メモなどの内部向け記述は通常コメント（`//`）へ移して保全する。
4. 主要な型と関数へ実行可能な doctest を追加し、`crates/minase-core/README.md` のフィーチャ記述を整合させる。

フェーズ 2 の完了条件は、`target/doc/minase_core/` と検索索引 `target/doc/search-index*.js`（ソース表示用の `target/doc/src/` は除外）において、日本語文字、リポジトリ内の相対パス `docs/...`、絶対 URL を伴わない単独表記の `chu-shogi.md`、および `test_util` や開発依存クレートを参照するコード例が 0 件であり、`RUSTDOCFLAGS="-D warnings" cargo doc --no-deps -p minase-core` と `cargo test --doc -p minase-core` がすべて通ることである。

### フェーズ 3：`minase` の rustdoc 全面改訂と doctest 追加

1. `crates/minase/src/lib.rs` のクレートトップを英語で全面的に書き直し、対局エンジンとライブラリの両面、`native` と `default-features = false`（`wasm32-unknown-unknown`）の対応、フィーチャ一覧、および使用例を整える。
2. docs.rs 掲載対象となる `protocol`、`search`、`eval`（`evaluate`, `nnue`, `pst::Error`）、および `nn`（掲載対象のサブモジュールと `tensorrt_cache::{GpuInfo, GpuQueryError}`）の公開されているすべてのモジュール、型、フィールド、列挙子、関数、メソッド、トレイト、および定数の `//!` と `///` を英語へ全面改訂する。
3. 既存の ADR 参照や内部実装メモは通常コメント（`//`）へ移して保全する。
4. 主要な利用場面（`protocol::engine`, `protocol::usi::local`, `search`, `eval::nnue` など）へ doctest を追加し、`crates/minase/README.md` のフィーチャ記述を整合させる。

フェーズ 3 の完了条件は、`target/doc/minase/` と検索索引 `target/doc/search-index*.js`（ソース表示用の `target/doc/src/` は除外）において、日本語文字、リポジトリ内の相対パス `docs/...`、絶対 URL を伴わない単独表記の `chu-shogi.md`、および `test_util` や開発依存クレートを参照するコード例が 0 件であり、既定構成、`--no-default-features`、`--no-default-features --features embedded-pst-search`、および `--features embedded-pst-search,search-stats` の 4 構成すべてで `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps -p minase` と `cargo test --doc -p minase` が通ることである。

### フェーズ 4：CI 検査の追加、生成 HTML 確認、および完了処理

1. `.github/workflows/ci.yml` と `.github/workflows/release.yml` へ rustdoc 警告検査と doctest 実行を追加する。
2. 生成された `target/doc/minase_core/` と `target/doc/minase/` のトップページ、モジュール一覧、リンク、および公開面を目視と一時的な Python 検査スクリプトで確認する。nightly ツールチェーンを導入できる環境では `RUSTDOCFLAGS="--cfg docsrs -D warnings" cargo +nightly doc --no-deps -p minase --features embedded-pst-search,search-stats` も実行し、フィーチャバッジが正しく表示され、かつ nightly 固有の警告が出ないことを確かめる（導入できない場合は手動確認の残課題として利用者へ報告する）。
3. 公開 rustdoc と内部コメントの分離、英語化、および `#[doc(hidden)]` による公開面整理の設計判断を `docs/adr/` へ 1 本の ADR として作成し、`docs/adr/README.md` の索引へ登録する。
4. 「検証」節の全コマンドを実行し、完了条件をすべて満たしたうえで本設計書の「状態」節を「完了（採用）」と凍結の注記へ書き換えて `docs/plans/archived/` へ移し、`docs/ROADMAP.md` を更新する。

## 検証

各フェーズの終了時および本計画の完了前に、次のコマンド群を実行してすべて成功することを確認する。
`minase` のバイナリターゲットは `native` フィーチャを要求するため、`--no-default-features` を付ける検査では `--lib` を指定する。
また、リポジトリの `.cargo/config.toml` が既定でホスト CPU 最適化フラグ `-C target-cpu=native` を渡しているため、`wasm32-unknown-unknown` の検査では `.github/workflows/ci.yml` と同様に `RUSTFLAGS` を上書きして同フラグを外し、インライン化閾値 `-C llvm-args=-inline-threshold=1000` と警告エラー化 `-D warnings` を指定する。

```console
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
scripts/ci/run_feature_only_tests.sh

RUSTDOCFLAGS="-D warnings" cargo doc --no-deps -p minase-core
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps -p minase
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps -p minase --lib --no-default-features
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps -p minase --lib --no-default-features --features embedded-pst-search
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps -p minase --features embedded-pst-search,search-stats

cargo test --doc -p minase-core
cargo test --doc -p minase
cargo test --doc -p minase --no-default-features
cargo test --doc -p minase --no-default-features --features embedded-pst-search
cargo test --doc -p minase --features embedded-pst-search,search-stats

RUSTFLAGS="-D warnings" cargo +1.88 check -p minase-core
RUSTFLAGS="-D warnings" cargo +1.92 check -p minase
RUSTFLAGS="-D warnings" cargo +1.92 check --lib --no-default-features -p minase
RUSTFLAGS="-D warnings" cargo +1.92 check --lib --features embedded-pst-search,search-stats -p minase

RUSTFLAGS="-C llvm-args=-inline-threshold=1000 -D warnings" cargo check --target wasm32-unknown-unknown -p minase-core
RUSTFLAGS="-C llvm-args=-inline-threshold=1000 -D warnings" cargo check --lib --target wasm32-unknown-unknown --no-default-features -p minase
RUSTFLAGS="-C llvm-args=-inline-threshold=1000 -D warnings" cargo check --lib --target wasm32-unknown-unknown --no-default-features --features embedded-pst-search -p minase
```

あわせて、`RUSTDOCFLAGS="-D warnings" cargo doc --no-deps -p minase-core` および `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps -p minase --features embedded-pst-search,search-stats` を実行した直後の生成物 `target/doc/minase_core/`、`target/doc/minase/`、および検索索引 `target/doc/search-index*.js`（ソース表示用の `target/doc/src/` は除外）を、本計画の作業中に手元で走らせる一時的な Python 検査スクリプトで走査し、次の 4 条件を満たすことを機械的に確認する。この一時スクリプトはリポジトリや CI へ恒久配置しない。

1. 日本語文字（ひらがな、カタカナ、漢字）が 0 件であること。
2. GitHub の絶対 URL 以外の相対パス（`docs/adr/`, `docs/plans/`, `docs/guides/`, `docs/rules/` 等）が 0 件であること。
3. 絶対 URL を伴わない単独表記の `chu-shogi.md` が 0 件であること。
4. HTML のコードブロック（`<pre class="rust ...">`）内での `test_util` または開発依存クレート（`flate2` 等）の使用が 0 件であること。

## 完了条件

次の 6 条件をすべて満たした時点で、本計画を「完了（採用）」とし、設計書を凍結して `docs/plans/archived/` へ移す。

1. ルート `Cargo.toml` に `unexpected_cfgs` の `cfg(docsrs)` 設定が、`crates/minase/Cargo.toml` に `[package.metadata.docs.rs]` が、`crates/minase/src/lib.rs` に `#![cfg_attr(docsrs, feature(doc_cfg))]` が設定され、MSRV（1.88 および 1.92）と `wasm32-unknown-unknown` 向けの各ビルド検査がエラーおよび警告なしで通ること。
2. 既存の `#[doc(hidden)]` 対象（`minase-core` の `rng`、および `minase` の `datagen`, `harness`, `stats`）を維持したうえで、本計画で対象とする `minase` の内部共有層（`diagnostics`, `training`, `eval::{features, handcrafted, piece_values}`, `eval::pst` の `Error` 以外, `eval::{PIECE_STATE_COUNT, piece_state_of}`, `eval::nnue::test_util` 配下の項目, `nn::{control, test_util}`, `nn::tensorrt_cache` の `GpuInfo`・`GpuQueryError` 以外, `search::mcts` の `invariants` 検査項目）および `minase-core` の内部・試験項目（`test_util`, `Position::shuffled_initial`, `movegen::CaptureCache::capacity`）へ `#[doc(hidden)]` が付与されて docs.rs 一覧から除外され、既存の公開 API 互換性が維持されていること。
3. 両クレートの生成物（`target/doc/minase_core/`、`target/doc/minase/`、および `target/doc/search-index*.js`）において、日本語文字、リポジトリ内の相対パス `docs/...`、絶対 URL を伴わない単独表記の `chu-shogi.md`、および `test_util` や開発依存クレートを参照するコード例が 0 件であること。
4. `minase-core` と `minase` のクレートトップおよび主要公開 API に doctest が追加され、「検証」節の `cargo test --doc` と `RUSTDOCFLAGS="-D warnings" cargo doc` の全組合せが通ること。
5. `.github/workflows/ci.yml` と `.github/workflows/release.yml` に rustdoc 警告検査と doctest 検証が組み込まれ、`CONTRIBUTING.md`、`docs/plans/README.md`、および新規 ADR へ公開ドキュメントの規約が、`docs/guides/testing-minase-rules.md` へ標準検査コマンドが、両クレートの `README.md` へフィーチャ記述の整合修正がそれぞれ反映されていること。
6. マージ前の既存検査（`cargo fmt --all --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`、`scripts/ci/run_feature_only_tests.sh`）がすべて通ること。

## 参考資料

- [docs/plans/README.md](../README.md)
- [docs/adr/README.md](../../adr/README.md)
- [CONTRIBUTING.md](../../../CONTRIBUTING.md)
- [docs/guides/testing-minase-rules.md](../../guides/testing-minase-rules.md)
- [docs/rules/chu-shogi.md](../../rules/chu-shogi.md)
- [docs/adr/split-rules-library-from-engine.md](../../adr/split-rules-library-from-engine.md)
- [docs/adr/gate-host-dependent-code-behind-the-default-native-feature.md](../../adr/gate-host-dependent-code-behind-the-default-native-feature.md)
- [docs/adr/keep-test-only-code-out-of-production-types-and-functions.md](../../adr/keep-test-only-code-out-of-production-types-and-functions.md)
- [docs/adr/write-public-rustdoc-in-english-and-hide-internal-modules.md](../../adr/write-public-rustdoc-in-english-and-hide-internal-modules.md)
- [docs.rs metadata 仕様](https://docs.rs/about/metadata)
