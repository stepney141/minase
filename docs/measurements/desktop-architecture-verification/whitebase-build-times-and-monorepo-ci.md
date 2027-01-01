# エンジンの組み込み3構成の作業機でのビルド時間と単一リポジトリでのCI分離の検証

## 目的

[デスクトップアプリの技術構成の確定と事前検証の設計書](../../plans/archived/desktop-architecture-verification.md)の適用範囲1および比較検証項目6に基づき、`apps/desktop/`にデスクトップアプリ基盤Tauriを用いた独立したCargoワークスペースを配置しても既存の`minase`本体の継続的インテグレーション検査群（以下CI）に影響しないことと依存クレートの最小対応Rust版であるMSRVの境界を確かめ、あわせて単体エンジンを別実行ファイルとして同梱するsidecar方式の案B、画面側の実行ファイルであるGUI本体へエンジンをリンクする内包方式のうち`native`フィーチャを有効にした案A-native、および最小フィーチャの案A-minimalの3構成について、作業機`whitebase`でのクリーンビルド時間と1行変更時の再ビルド時間を比較する。

## コマンドライン

まず作業機`whitebase`で、依存クレートとnpmパッケージを取得済みの状態から、構成ごとに独立した一時ディレクトリを`CARGO_TARGET_DIR`に指定し、環境変数`RUSTFLAGS`を明示して、3構成の実行順を入れ替えながら4区分のビルド時間を各3組計測した。

```console
compute python3 apps/desktop/scripts/measure_build_times.py \
  --rounds 3 \
  --out whitebase-build-times.json
```

このスクリプトが各組で実行した4区分のビルド条件は次のとおりである。

- (a) エンジン生成を含むrelease全体のクリーンビルドでは、全構成でフロントエンドの`npm run build`を実行したうえで、案Bについては`-C llvm-args=-inline-threshold=1000`を付けたルートの単体`minase` 2本（`-C target-cpu=x86-64-v2`版と`-C target-cpu=x86-64-v3`版）と、`RUSTFLAGS="-C target-cpu=x86-64 -C llvm-args=-inline-threshold=1000"`を指定したグラフィカルユーザーインターフェースであるGUI本体の`--release --no-default-features --features mode-sidecar,tauri/custom-protocol`をそれぞれ新規の`CARGO_TARGET_DIR`でビルドした合計時間を測った。案A-nativeと案A-minimalについては、同じ`RUSTFLAGS`のもとで、それぞれ`mode-embedded-native,alloc-mimalloc,tauri/custom-protocol`および`mode-embedded-minimal,alloc-mimalloc,tauri/custom-protocol`を有効にした単一バイナリのreleaseクリーンビルド時間とフロントエンドのビルド時間の合計を測った。
- (b) 案Bのみで計測するビルド済みエンジン配置後のGUI単体のreleaseクリーンビルドでは、単体`minase` 2本を`binaries/`へ配置した状態からGUI本体だけをクリーンビルドする時間を、案Aとフラグを揃えた`-C target-cpu=x86-64 -C llvm-args=-inline-threshold=1000`の条件と、エンジンを含まないGUI本体向けにインライン展開閾値の指定を外した`-C target-cpu=x86-64`のみの条件（後掲の表の区分(b')）の2通りで測った。
- (c) GUI側のRustソースコードを1行変更したときの`dev`および`release`再ビルドでは、`apps/desktop/src-tauri/src/lib.rs`の公開定数`BUILD_PROBE_MARKER`の文字列リテラルを書き換えて再ビルドし、計測後に元のバイト列へ復元した。なお、`dev`プロファイルでは開発時の探索速度低下を避けるため、`minase`と`minase-core`にのみ`opt-level = 3`を指定している。
- (d) フロントエンドを1行変更したときの`release`再ビルドでは、バンドラであるViteのコメント除去によって成果物が同一にならないよう、`apps/desktop/src/ui-probe.ts`にある画面要素（DOM）へ出力する定数`BUILD_PROBE_MARKER`を書き換えて`npm run build`を実行し、`apps/desktop/dist/`配下のSHA-256ダイジェストが変化したことを確かめたうえで`tauri/custom-protocol`有効時の`release`再ビルド時間を測った。

続いて、`apps/desktop/`の試作一式がリポジトリ内に共存する状態で、[テスト運用の手引き](../../guides/testing-operations.md#標準の検査コマンド一覧)の標準検査一式、文書リンクと調査メモの分類の検査、および探索結果の不変検査スクリプト`check_bench_unchanged.py`からなる手元の22個の検査コマンドを実行し、あわせてGitHub Actions上の常設CIワークフロー`ci.yml`を起動した。

```console
cargo metadata --locked --no-deps --format-version 1
cargo metadata --manifest-path apps/desktop/src-tauri/Cargo.toml --locked --format-version 1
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
python3 scripts/ci/check_doc_links.py
python3 scripts/ci/check_research_archive.py
python3 scripts/bench/check_bench_unchanged.py master HEAD
gh workflow run ci.yml --repo stepney141/minase --ref desktop-architecture-verification
```

これらのビルドおよび検査はいずれも乱数を使わないため、シードの指定はない。

## 対象

作業機でのビルド時間測定とGitHub Actionsの常設`ci.yml`（実行ID `52958395685`）は試作コミット`3e4867422f0d84ab84435f0cac2f7b11ac193329`を対象とし、試作アプリ共存下での手元の22個の検査コマンドは起動確認テスト用のコード3箇所のみを更新したコミット`9311262c86261f33a0361997967d73b78de1bca2`を対象とした。
ルートの`Cargo.toml`と`.gitignore`、ならびに`apps/desktop/src-tauri/`の`Cargo.toml`と`Cargo.lock`は両コミットで同一であり、分岐元の`master`コミットは`188ec3b3a11cad551df8787889a148fd8f72cef5`である。
作業機で使用したツールチェーンは`rustc 1.101.0 (4fe83d837 2026-12-22)`、`cargo-nextest 0.9.152`、Node.js `v25.8.2`、およびVite `8.2.1`である。
なお、GitHub Actions上の常設CIおよびOSとCPU別の6環境ビルド検証では長期サポート版（LTS）のNode.js 24を使用する。

## 環境

2026年12月31日に作業機`whitebase`（Intel Core Ultra 7 265KF、20コア20スレッド、Linux 6.18.68-2-lts）およびGitHub Actionsランナーで実行した。
作業機での実行中、棋力測定（`minase match run`および`minase spsa`）や他の並列ジョブは動いていなかった。
測定はメモリ制限用の`compute`コマンドを介し、上限を`MemoryHigh=16 GiB`とするsystemdスライス`compute.slice`のもとで単一ジョブとして順次実行した。
総経過時間4,619.3秒のビルド時間測定では、リンク時最適化（以下LTO、`lto = true`）のピーク時に`compute.slice`のメモリ使用量が最大15.60 GiBに達した。
この最大値は16,747,085,824バイトに相当し、1分間隔で採取した`compute.slice/memory.pressure`の`full avg10`が最大1.49%となる瞬間があったものの、`systemd-oomd`による強制終了やエラーは0件であった。

## 結果

### 単一リポジトリのワークスペース分離とMSRV境界

ルート`Cargo.toml`の`exclude`に`"apps/desktop"`を追加し、`apps/desktop/src-tauri/Cargo.toml`に空でない独立`[workspace]`と専用の`Cargo.lock`を配置した結果、ルートの`cargo metadata --locked --no-deps`が返すパッケージは`minase`、`minase-core`、および`minase-trainer`の3クレートのみに保たれ、Tauri側の依存クレート（396個）は1件もルートへ混入しなかった。
試作一式が共存する状態で実行した手元の全22個の検査コマンドは合計373.4秒ですべて終了コード0で通過し、`check_bench_unchanged.py master HEAD`でも`188ec3b3a11cad551df8787889a148fd8f72cef5`と`9311262c86261f33a0361997967d73b78de1bca2`の探索結果がαβ探索1条件および方策と価値のネットワークを用いるモンテカルロ木探索（PV-MCTS）3条件の計4条件すべてで完全に一致した。
GitHub Actions上の常設`ci.yml`（実行ID `52958395685`）も全ジョブが`conclusion: success`で成功した。

`apps/desktop/src-tauri/Cargo.lock`に固定された396個のクレートの`rust-version`宣言を集計したところ、`tauri 2.13.1`、`tauri-build 2.8.1`、`wry 0.58.3`、および`webkit2gtk 3.1.0`は`1.92`を要求し、`tauri-build`が`cargo_metadata`経由で利用する間接依存の`cargo-platform 0.3.5`が最大の`1.97`を要求していた。
ワークスペースを分離したことで、公開クレートである`minase-core`のMSRV `1.88`と`minase`のMSRV `1.92`を一切引き上げずに、非公開クレート（`publish = false`）であるデスクトップアプリ側ではRust 1.97以上を独立して採用できる。
これにより、x86_64のCPU命令セット判定に使う`core::arch::x86_64::__cpuid`を`unsafe`なしで呼び出せるRust 1.94以上の要件も満たせる。

### 作業機`whitebase`での3構成ビルド時間比較

除外した実行および異常終了はいずれも0件であった。
各構成における3組の中央値と最大値から最小値を引いた幅（単位はいずれも秒）は次の表のとおりである。

| 計測区分と内訳 | 案B（sidecar） 中央値（幅、秒） | 案A-native 中央値（幅、秒） | 案A-minimal 中央値（幅、秒） |
|---|---:|---:|---:|
| (a) release全体クリーンビルド合計 | 230.703（82.594） | 143.915（12.197） | 125.546（16.434） |
| 　うちフロントエンド（`npm run build`） | 0.580（0.751） | 0.575（0.558） | 1.321（0.120） |
| 　うち単体エンジン`x86-64-v2`ビルド | 62.945（23.612） | 該当なし | 該当なし |
| 　うち単体エンジン`x86-64-v3`ビルド | 63.593（11.757） | 該当なし | 該当なし |
| 　うちGUI本体releaseクリーンビルド（`-inline-threshold=1000`） | 106.772（49.660） | 143.340（11.639） | 124.225（16.554） |
| (b) エンジン配置後のGUI単体releaseクリーンビルド（統一フラグ） | 106.772（49.660） | 該当なし | 該当なし |
| (b') エンジン配置後のGUI単体releaseクリーンビルド（標準インライン閾値） | 90.078（21.737） | 該当なし | 該当なし |
| (c) GUI側Rust 1行変更時の`dev`再ビルド | 1.736（0.972） | 1.901（0.713） | 0.935（0.813） |
| (c) GUI側Rust 1行変更時の`release`再ビルド | 94.050（24.310） | 83.919（32.156） | 83.654（10.696） |
| (d) フロントエンド1行変更時の`release`再ビルド合計 | 74.482（28.525） | 99.843（4.768） | 85.389（34.833） |
| 　うちフロントエンド（`npm run build`） | 1.284（0.966） | 1.021（0.445） | 0.937（0.577） |
| 　うちGUI本体release再ビルド（フロントエンド成果物の再埋め込みとLTOリンク） | 73.198（27.559） | 99.240（4.741） | 84.451（34.256） |

案Bの区分(a)は、`x86-64-v2`版が約62.9秒、`x86-64-v3`版が約63.6秒かかる単体エンジン2本の直列クリーンビルドを含むため、合計で230.7秒を要する。
一方、エンジンを変更しない通常のGUI開発や、単体エンジン配布用のビルド済みバイナリを再利用する区分(b')では、エンジン向けの`-inline-threshold=1000`をGUI本体に付ける必要がないためreleaseクリーンビルドが中央値90.1秒で完了し、案A-nativeのGUI本体releaseクリーンビルド（143.3秒）より53.2秒短い。
日常の開発で最も頻度の高いGUI側Rustコード変更時の`dev`再ビルドはいずれの構成も0.9〜1.9秒で完了した。
区分(d)のフロントエンド変更時の`release`再ビルドでも、エンジン本体をLTOでリンクし直さない案Bは中央値74.5秒で完了し、99.8秒の案A-nativeおよび85.4秒の案A-minimalより短かった。

## 結論

ルート`Cargo.toml`の`exclude`と`apps/desktop/src-tauri/`の独立ワークスペースによって既存の`minase`本体のCI検査群ならびにMSRV `1.88`および`1.92`をTauri側の396個の依存クレート（MSRV `1.97`）から完全に分離でき、さらにエンジンとGUI本体のビルドを切り離せる案Bは、標準インライン閾値でのGUI単体releaseクリーンビルドが90.1秒、フロントエンド変更時のrelease再ビルドが74.5秒といずれも案A-nativeより短時間で完了する。
