# デスクトップアプリをapps/desktop配下の独立したCargoワークスペースに分離し、ビルド時のRUSTFLAGSの明示と専用のCIワークフローでエンジン本体と切り離す

## ステータス

承認済み。決定日は2027年1月1日。

## コンテキスト

一般向けのデスクトップアプリをエンジン本体と同じ単一リポジトリ内の`apps/desktop/`で管理することは、エンジンの開発者が2026年12月18日に決めた（[統括計画](../plans/desktop-distribution.md)）。
しかし、デスクトップアプリの基盤であるTauri v2をルートの仮想Cargoワークスペース（[仮想マニフェスト構成のADR](arrange-crates-under-a-virtual-workspace.md)）の`members`へ直接加えると、390個を超える依存クレートとLinux上のGTKやWebKitGTKなどのシステムパッケージが、エンジン側のテストや最小対応Rust版の検査へ波及する。
公開クレートの最小対応Rust版（MSRV）は`minase-core`が`1.88`、`minase`が`1.92`であるのに対し、[事前検証の測定記録](../measurements/desktop-architecture-verification/whitebase-build-times-and-monorepo-ci.md)で確認したTauri v2の依存木はRust `1.97`以降を要求する。
さらに、リポジトリ直下の`.cargo/config.toml`に置かれた`-C target-cpu=native`は、Cargoによる親ディレクトリの探索を通じて子ワークスペースにも継承される。
これに加えて、Node.jsの依存物やビルドの生成物を除外しないと、文書のリンク検査`scripts/ci/check_doc_links.py`が`node_modules/`内のMarkdownまで走査して失敗する。

## 決定

`apps/desktop/src-tauri/Cargo.toml`を`publish = false`としたうえで独立した`[workspace]`と独自の`Cargo.lock`を置き、ルートの`Cargo.toml`の`exclude`に`apps/desktop`を加える。
これにより、公開クレートのMSRVを据え置いたまま、デスクトップアプリ側の開発とビルドにRust `1.97`以降および長期サポート版（LTS）のNode.js 24を要求する。
アプリとエンジンの配布ビルドおよび継続的インテグレーション（CI）では、`RUSTFLAGS`より優先される`CARGO_ENCODED_RUSTFLAGS`が空文字列での定義を含めて存在しないことを先に検査したうえで、親の`.cargo/config.toml`を上書きする`RUSTFLAGS`を毎回明示する。
エンジンを除くアプリのGUI本体の基準命令セットは、x86_64で`x86-64`、macOSのARM64で`apple-m1`、WindowsとLinuxのARM64で`generic`とし、Windowsでは`+crt-static`、macOSでは`MACOSX_DEPLOYMENT_TARGET=11.0`を併用する。
`.gitignore`では、`apps/desktop/`配下の`node_modules/`、`dist/`、`src-tauri/target/`、およびビルド時の生成物を除外する。
デスクトップアプリ専用のCIワークフローは、`apps/desktop/**`に加えて依存先の`crates/minase/**`、`crates/minase-core/**`、およびルートのCargo設定の変更時にも起動させる。
その全ジョブには、`timeout-minutes`、`cargo-nextest`、および依存先まで遡らないパッケージ指定の`cargo fmt --check -p`を適用する。

## 検討した代案

デスクトップアプリを別リポジトリへ分離する案は、エンジン版数や標準評価ネットの固定および設計書とリリースの管理が分散するため採らなかった。

ルートのCargoワークスペースの`members`へアプリを加える案は、エンジン本体の高速なCI、`scripts/ci/check_msrv.sh`、および探索結果の不変検査`scripts/bench/check_bench_unchanged.py`にGUIの依存クレートとシステムライブラリの導入を巻き込むため採らなかった。

GUI本体のx86_64バイナリまで`x86-64-v2`以上でビルドする案は、未対応の古いCPUで案内ダイアログを表示する前に不正命令で異常終了するため採らなかった。

ルートの`.cargo/config.toml`から`target-cpu=native`を取り除く案は、作業機での自己対局や速度測定の前提を壊すため採らなかった。

## 結果

`crates/minase`と`crates/minase-core`のビルド、テスト、MSRV検査、および既存のリリーススクリプト（`scripts/release/release_checks.py`と`scripts/release/dist.py`）は、`apps/desktop/`の影響を受けずにそのまま動作する。
一方で、ワークスペースを分離したうえ、`crates/`配下のみを走査する既存の静的検査（`check_clock_exceptions.py`、`check_cfg_test.py`、および`check_engine_launches.py`）は`apps/desktop/`を自動では検査しない。
そのため、[最初の公開版の実装](../plans/archived/desktop-app-mvp.md)ではアプリ側に専用の`clippy.toml`と`nextest.toml`を置き、新設するデスクトップアプリ用ワークフローを`scripts/ci/check_workflow_tests.py`の検査対象へ明示的に加える必要がある。
