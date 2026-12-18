# minase本体のクロスプラットフォーム配布バイナリ整備の設計書（トラック1）

## 先に読む要約

本書は、[中将棋デスクトップアプリとクロスプラットフォーム配布の統括計画](desktop-distribution.md)のトラック1として、中将棋エンジン`minase`単体のビルド済みバイナリをWindows、macOS、およびLinux向けに自動生成し、下書きGitHub Releaseへ添付する仕組みを整備する計画を定める。
現在の[release.yml](../../.github/workflows/release.yml)はLinux上での検査と下書きGitHub Releaseの作成までしか行わず、エンジンの利用者がコンパイル環境なしで実行できるバイナリを配布していない。
また[.cargo/config.toml](../../.cargo/config.toml)はビルド環境のCPU専用命令を使う`-C target-cpu=native`を指定しているため、そのままビルドすると配布先のパソコンで未対応のCPU命令による異常終了を起こす。

そこで本トラックでは、代表的な本将棋エンジンであるやねうら王のGitHub Releases構成を参考に、Windows、macOS、およびLinux向けの汎用64ビット、拡張命令AVX2、およびARM64を含む計9系統の実行ファイルをGitHub Actionsで自動ビルドする。
各バイナリには基準CPU命令セット（`x86-64-v2`や`x86-64-v3`など）を明示して`.cargo/config.toml`の`target-cpu=native`を上書きし、ビルド後にテスト用固定評価ネットを用いたUSIおよびCECPのスモークテスト（最小限の起動と基本動作を確かめる簡易検査）を通す。
通過したバイナリは、ライセンス文書一式、利用案内、およびファイル検証用のSHA-256チェックサムとともにアーカイブ化して下書きGitHub Releaseへ添付し、開発者が確認したうえで手動公開する。
あわせて、WindowsおよびmacOSでのメモリアロケータ`mimalloc`と推論ライブラリ`ort`のビルド適合性の課題を解消し、常設CIへのクロスプラットフォームビルド確認の追加、決定事項のADR化、および[リリースの手引き](../guides/release.md)と`README.md`の更新を行う。
完了条件は、9系統すべてのバイナリがGitHub Actions上でビルドおよび対応ランナーでの実行検証を通り、アーカイブとSHA-256チェックサムが生成でき、既存のLinuxテストと探索性能基準である`bench`の結果に退行がないことである。

## 状態

2026年12月18日に起案した段階であり、着手していない。
着手の前提となる未完了の計画はなく、[トラック0（技術構成の確定と事前検証）](desktop-architecture-verification.md)と並行して進めることもできる。
次の一手は、利用者の承認と着手指示を受けて作業用ブランチとworktreeを作成し、フェーズ1のOS別ビルド適合確認へ進むことである。

## 目的

本トラックの目的は、Rustのビルド環境を持たないエンジンの利用者が、XBoard、WinBoard、その他のUSIクライアント、あるいは将来のデスクトップアプリから`minase`をすぐ使えるようにすることである。
あわせて、[トラック2](desktop-app-mvp.md)以降のデスクトップアプリが再利用できる再現可能なエンジンビルド設定と成果物命名規則を確立し、開発者が手動で各OSのバイナリをコンパイルする負担をなくす。

## 適用範囲

本トラックで行う作業は次の6点である。

1. **WindowsおよびmacOSでの`minase`ビルド適合化**：`crates/minase`および`crates/minase-core`について、Windows（`x86_64-pc-windows-msvc`および`aarch64-pc-windows-msvc`）とmacOS（`aarch64-apple-darwin`および`x86_64-apple-darwin`）でビルド・テストが通ることを確かめ、`mimalloc`、`ort`、ファイルロック用クレート`fs2`、またはOS固有パス処理に問題があれば修正する。
2. **配布用ビルド設定とCPU命令セット系統の定義**：`.cargo/config.toml`の`target-cpu=native`を上書きしつつ、探索速度を維持するためのインライン展開設定`-C llvm-args=-inline-threshold=1000`を引き継ぐ配布ビルド規約を整備し、汎用64ビットとAVX2の2系統を含む9ターゲットを統一的にビルドできるようにする。
3. **リリースワークフロー（`release.yml`）の拡張**：エンジンタグ`v*`のpush時に9系統のバイナリをマトリックスビルドし、ビルドジョブと対応ランナーでの実行検査ジョブを通してUSIおよびCECPのスモークテストを実行する。通過した成果物をプラットフォーム別アーカイブ（WindowsとmacOSは`.zip`、Linuxは`.tar.gz`）と`SHA256SUMS.txt`にまとめ、下書きGitHub Releaseへ自動添付する。
4. **常設CI（`ci.yml`）へのクロスプラットフォーム検査追加**：将来の変更でWindowsやmacOSのビルドが壊れるのを防ぐため、`ci.yml`にWindowsおよびmacOSでのコンパイル確認ジョブ（キャッシュ付き、`timeout-minutes`を設定し、CIの実行時間が過度に増えない軽量な構成）を追加する。
5. **ライセンス同梱物と利用案内の整備**：単体配布アーカイブへ`minase`のGPL-3.0-or-later本文（`COPYING`）、`minase-core`のMITライセンス本文、第三者著作権表示、GPL第6条に基づく対応ソース提供案内、および標準評価ネット取得先を記した利用案内を同梱する。
6. **文書とADRの整備**：[リリースの手引き](../guides/release.md)にバイナリ成果物の確認手順と標準評価ネットの案内手順を追記し、`README.md`にビルド済みバイナリの選び方と未署名バイナリの初回起動手順を記載する。あわせて、対象系統・ビルド設定・ライセンス同梱の設計判断を`docs/adr/`のADRへ記録する。

次の事項は本トラックの対象外とする。

- 評価ネット（`.nnue`）はエンジン単体アーカイブへ同梱しない。エンジン本体と評価ネットは版数管理とライセンス（GPL-3.0-or-laterとCC BY 4.0）が独立しているため（[リリースの手引き](../guides/release.md)）、単体エンジン配布物にはHugging Face Hub（`stepney141/minase-nets`）からの取得案内を同梱し、ネット同梱はデスクトップアプリ側（トラック2）で扱う。
- Windowsコード署名およびmacOSのApple公証は行わず、macOSの単体バイナリはアドホック署名（`codesign -s -`）にとどめる。
- 32ビットOS（x86）向けバイナリや、特定世代CPU向けのAVX-512・Zen固有ビルドは対象外とし、互換性と速度のバランスが取れた9系統に絞る。
- 開発専用ツールである学習器`minase-trainer`は引き続き配布対象外とする。

## 依存関係

- 既存のリリース運用とタグ規約は[リリースの手引き](../guides/release.md)および[release.yml](../../.github/workflows/release.yml)が定める。
- リリース設定（`release.toml`など）を変更する場合は、教訓[リリース設定は使い捨てのクローンで本番を実行して確かめる](../lessons/rehearse-release-config-in-a-clone.md)に従い、`cargo release --execute`まで予行検証する。
- 最小対応Rust版（MSRV）検査は教訓[最小対応版は実際のツールチェーンで検査する](../lessons/verify-msrv-with-toolchain.md)に従う。
- スモークテストで使う固定評価ネットは教訓[探索のテストは学習済みの埋め込みネットに依存させない](../lessons/search-tests-use-a-fixed-net.md)に従い、`crates/minase/nets/test-layer-stack.bin`を使う。
- `.cargo/config.toml`の扱いは教訓[ビルド設定を変えた後はコミットのビルドを混ぜて比べない](../lessons/do-not-mix-builds-across-cargo-config-changes.md)に留意し、既存のローカル開発時の`target-cpu=native`の挙動を壊さないように環境変数`RUSTFLAGS`による上書きを基本とする。

## 設計判断

| 論点 | 採る方式 | 棄却した代案と理由 |
|---|---|---|
| ターゲットとCPU系統の選定 | やねうら王のリリース構成を参考に、Windows 3系統（汎用`x86-64-v2`、AVX2`x86-64-v3`、ARM64）、macOS 3系統（Apple Silicon `aarch64`、Intel汎用`x86-64-v2`、Intel AVX2 `x86-64-v3`）、Linux 3系統（汎用`x86-64-v2`、AVX2`x86-64-v3`、ARM64）の計9系統とする | 汎用`x86-64`1本だけにする案はNNUE評価やビット演算のAVX2・POPCNT（ビット数カウント命令）を活かせないため、汎用版とAVX2版を出し分けて速度差を実測で確認する方針を採る。逆にAVX-512やZen世代別に細分化する案は配布物の選定が分かりにくくなりCI負荷も増すため採らない。 |
| ビルドと実行検査の分離およびランナー選定 | GitHub公式の提供ランナー（`windows-latest`、`windows-11-arm`、`macos-15`、`macos-15-intel`、`ubuntu-22.04`、`ubuntu-24.04-arm`）を使い、ビルドジョブと実機実行検査ジョブを分離して9系統すべてを実行検証する。特定アーキテクチャの提供ランナーが利用できない場合のみ未検証と明記する | 形式検査だけで「9系統すべて動作確認済み」と扱う案は未対応命令や実行時クラッシュを見逃すため採らない。廃止が進んでいる`macos-14`等へ固定する案も保守性が落ちるため採らない。 |
| 配布アーカイブ形式と命名 | WindowsとmacOSは`.zip`、Linuxは`.tar.gz`を基本とし、`minase-vX.Y.Z-<ターゲットID>.<拡張子>`のようにOSとCPU系統が一目で分かるファイル名にする | `.7z`形式のみにする案はWindowsやmacOSの標準機能だけで展開できない環境があるため採らない。 |
| `ort`のOS別扱い | `ort`の`tensorrt`・`cuda`フィーチャはAlphaZero型のPV-MCTS推論用であり、標準のNNUEによるαβ探索には不要である。まず現行の動的読み込み（`load-dynamic`）構成のまま全OSでコンパイルできるか確認し、特定OSでビルドを妨げる場合のみ実行プロバイダフィーチャをターゲット条件で切り分け、全ターゲットでαβ探索の動作を保証する | 非Linux環境で`native`（実行ファイル・CLI・CECP等を有効にするフィーチャ）ごと切り落とす案は起動引数やCECP対応がOSごとに食い違うため採らない。 |
| `RUSTFLAGS`の指定 | 配布ビルド時は`RUSTFLAGS="-C target-cpu=<系統> -C llvm-args=-inline-threshold=1000"`を明示して`.cargo/config.toml`の`target-cpu=native`を上書きする | `.cargo/config.toml`自体から`target-cpu=native`を消す案は、作業機での自己対局や探索速度測定の前提（`bench`速度）を変えるため採らない。 |
| スモークテストの内容 | 対応ランナー上で生成バイナリを実際に起動し、固定評価ネット`crates/minase/nets/test-layer-stack.bin`と置換表`1 MiB`を用いてUSIとCECPの双方で探索完了と正常終了を確認する | ビルド成功やバイナリ形式だけを検査する案は動的ライブラリ欠落や未対応のCPU命令の混入を見逃すため採らない。なお現行の`minase`は`--version`引数を持たないため、版数はUSIの`id name`で確認する。 |

### 配布ターゲット行列

| ID | OS | CPU系統 | Rustターゲット | `-C target-cpu` | ビルド環境 | 実行検証環境 |
|---|---|---|---|---|---|---|
| `windows-x86_64-sse42` | Windows | 64ビット汎用（SSE4.2相当） | `x86_64-pc-windows-msvc` | `x86-64-v2` | `windows-latest` | `windows-latest` |
| `windows-x86_64-avx2` | Windows | 64ビットAVX2 | `x86_64-pc-windows-msvc` | `x86-64-v3` | `windows-latest` | `windows-latest` |
| `windows-aarch64` | Windows | ARM64 | `aarch64-pc-windows-msvc` | 既定（汎用ARMv8） | `windows-11-arm` | `windows-11-arm` |
| `macos-aarch64` | macOS | Apple Silicon | `aarch64-apple-darwin` | `apple-m1` | `macos-15` | `macos-15` |
| `macos-x86_64-sse42` | macOS | Intel汎用（SSE4.2相当） | `x86_64-apple-darwin` | `x86-64-v2` | `macos-15`（Xcode SDKクロス）または`macos-15-intel` | `macos-15-intel` |
| `macos-x86_64-avx2` | macOS | Intel AVX2 | `x86_64-apple-darwin` | `x86-64-v3` | `macos-15`（Xcode SDKクロス）または`macos-15-intel` | `macos-15-intel` |
| `linux-x86_64-sse42` | Linux | 64ビット汎用（SSE4.2相当） | `x86_64-unknown-linux-gnu` | `x86-64-v2` | `ubuntu-22.04`（標準Cライブラリglibc互換確保） | `ubuntu-22.04` |
| `linux-x86_64-avx2` | Linux | 64ビットAVX2 | `x86_64-unknown-linux-gnu` | `x86-64-v3` | `ubuntu-22.04` | `ubuntu-22.04` |
| `linux-aarch64` | Linux | ARM64 | `aarch64-unknown-linux-gnu` | 既定（汎用ARMv8） | `ubuntu-24.04-arm` | `ubuntu-24.04-arm` |

なお、Apple SiliconはM1以降のCPU命令をすべて満たすため`apple-m1`を指定し、WindowsとLinuxのARM64は機種ごとの命令差を避けるためRust既定の汎用ARMv8ターゲットを用いる。
また、Intel Mac向けランナー（`macos-15-intel`）やWindows ARM64ランナー（`windows-11-arm`）の利用可否とCPU命令対応はフェーズ1の実測で確認し、万一実行検査できない系統が生じた場合は未検証と明記して形式検査（macOSの`lipo -info`・`otool -L`等）の範囲を記録する。

### スモークテスト手順

各ターゲットの実行検証では、次の2手順を自動スクリプトで流し、終了コード0と期待応答を確かめる。

1. **USIスモークテスト**：`minase --protocol usi`を起動し、`usi`（`id name minase <版数>`と`usiok`を確認）、`setoption name RuleSet value JCSA`、`setoption name EvalFile value <固定評価ネット>`、`setoption name USI_Hash value 1`、`isready`（`readyok`待ち）、`usinewgame`、`position startpos`、`go depth 1`（合法な`bestmove`応答を待ってから次を送る）、`quit`を実行する。
2. **CECPスモークテスト**：`minase --protocol cecp`を起動し、`xboard`、`protover 2`（`feature done=1`待ち）、`variant chu`、`option RuleSet=JCSA`、`option EvalFile=<固定評価ネット>`、`memory 1`、`new`、`sd 1`、`go`（合法な`move`応答待ち）、`quit`を実行する（現行のCECPプロトコル契約に照らし、フェーズ1で厳密なコマンド順を固定する）。

### アーカイブ同梱物とチェックサム

各アーカイブには次のファイルを含める。

- エンジン実行ファイル（Windowsは`minase.exe`、macOSとLinuxは`minase`）
- ライセンス文書一式（`COPYING`、`LICENSE-MIT-minase-core`、および第三者著作権・GPL第6条に基づく対応ソース提供案内をまとめた`NOTICE.txt`）
- 利用案内（`README-BINARY.txt`：対応CPU系統、標準評価ネットのHugging Face Hub入手先、`EvalFile`および`RuleSet`の最小設定例、未署名バイナリの初回起動手順）

下書きGitHub Releaseには全アーカイブに加えて、全ファイルのSHA-256をまとめた`SHA256SUMS.txt`を添付する。

## 実装フェーズ

### フェーズ1　OS別ビルド適合とランナー実測

- 対象ブランチへのpush、プルリクエスト、または使い捨てリポジトリ上のGitHub Actions（既定ブランチにない新規ワークフローは`workflow_dispatch`で初回起動できないため）で9系統のターゲットをビルド・実行し、`mimalloc`、`ort`、MSVC（Windows向けビルド環境）でのリンク、およびmacOSクロスコンパイルの失敗箇所と、ARM64・Intel Macランナーの可用性を洗い出す。
- コンパイルやリンクを妨げるOS依存箇所があれば、既存のLinux挙動を変えずに最小限の修正を入れる。
- 各ターゲットの生成バイナリの動的ライブラリ依存（Windowsの依存DLL検査、macOSの`otool -L`、Linuxの`ldd`）を確認し、余分な外部ランタイム依存が混入していないことを確かめる。

### フェーズ2　パッケージング・スモークテストスクリプトと`release.yml`拡張

- アーカイブ生成、ライセンス・案内ファイル同梱、USIおよびCECPのスモークテスト実行、ならびに`SHA256SUMS.txt`生成を担う補助スクリプトを`scripts/release/`へ追加し、その単体テストを書く。
- [release.yml](../../.github/workflows/release.yml)に`minase`タグ（`v*`）向けバイナリビルドジョブ群、実行検証ジョブ群、および下書きリリース添付ジョブを追加する（`minase-core-v*`タグ時はバイナリビルドを走らせない）。
- 使い捨てリポジトリまたは試験環境でタグ連動のビルド・検証・下書き添付を通しで確認する。

### フェーズ3　常設CIの追加、文書整備、およびADR作成

- [ci.yml](../../.github/workflows/ci.yml)にWindowsおよびmacOSのビルド確認ジョブを追加し、今後の変更でクロスプラットフォーム対応が壊れないようにする。
- [リリースの手引き](../guides/release.md)と`README.md`を更新し、バイナリ種別の選び方、手動公開前の確認手順、および初回起動手順を明記する。
- 9系統のターゲット選定、ビルドフラグ、およびライセンス同梱の設計判断を`docs/adr/`のADRとして記録する。

## 検証

- 既存の[テスト運用の手引き](../guides/testing-operations.md)が定める全検査（`cargo fmt`、`cargo clippy`、`cargo nextest`、`check_msrv.sh`、`check_doc_links.py`等）が通ること。
- 追加する`scripts/release/`の補助スクリプトに単体テストがあり、`ci.yml`の`python`ジョブと`check_workflow_tests.py`を通ること。
- 9系統すべてのビルドジョブと対応ランナーでの実行検証ジョブがGitHub Actions上で成功し、固定評価ネットを用いたUSIおよびCECPのスモークテストが通ること。
- `release.toml`を変更する場合は、教訓どおり使い捨てクローンで`cargo release --execute`まで予行検証すること。
- `crates/minase`の探索結果が変わらないことを`bench`比較で確認すること。

## 完了条件

次の条件をすべて満たした時点でトラック1を完了とする。

1. 9系統すべての`minase`バイナリがGitHub Actions上で自動ビルド・実行検証され、ライセンス文書一式と利用案内を含むアーカイブおよび`SHA256SUMS.txt`として下書きGitHub Releaseへ添付できること。
2. `ci.yml`にWindowsおよびmacOSの継続的ビルド検査が組み込まれていること。
3. [リリースの手引き](../guides/release.md)と`README.md`が更新され、決定事項がADRへ記録されていること。

## 参考資料

- [統括計画：中将棋デスクトップアプリとクロスプラットフォーム配布](desktop-distribution.md)
- [リリースの手引き](../guides/release.md)
- [.github/workflows/release.yml](../../.github/workflows/release.yml)
- [.cargo/config.toml](../../.cargo/config.toml)
- [crates/minase/Cargo.toml](../../crates/minase/Cargo.toml)
- [YaneuraOu GitHub Releases（2026年12月18日参照）](https://github.com/yaneurao/YaneuraOu/releases)
- [GitHub-hosted Runners Reference（2026年12月18日参照）](https://docs.github.com/en/actions/reference/runners/github-hosted-runners)
- [GitHub Actions Events: workflow_dispatch（2026年12月18日参照）](https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows#workflow_dispatch)
