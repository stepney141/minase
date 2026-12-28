# minase本体のクロスプラットフォーム配布バイナリ整備の設計書（トラック1）

## 先に読む要約

本書は、[中将棋デスクトップアプリとクロスプラットフォーム配布の統括計画](../desktop-distribution.md)のトラック1として、中将棋エンジン`minase`単体のビルド済みバイナリをWindows、macOS、およびLinux向けに自動生成し、下書きGitHub Releaseへ添付する仕組みを整備する計画を定める。
現在の[release.yml](../../../.github/workflows/release.yml)はLinux上での検査と下書きGitHub Releaseの作成までしか行わず、エンジンの利用者がコンパイル環境なしで実行できるバイナリを配布していない。
また[.cargo/config.toml](../../../.cargo/config.toml)はビルド環境のCPU専用命令を使う`-C target-cpu=native`を指定しているため、そのままビルドすると配布先のパソコンで未対応のCPU命令による異常終了を起こす。

そこで本トラックでは、代表的な本将棋エンジンであるやねうら王のGitHub Releases構成を参考に、Windows、macOS、およびLinuxのそれぞれについて3系統、合わせて9系統の実行ファイルをGitHub Actionsで自動ビルドする。
x86_64向けには、CPUの世代を表す基準命令セット`x86-64-v2`（SSE4.2とPOPCNTまで）の汎用版と、`x86-64-v3`（AVX2とBMI2まで）の高速版を出し分け、ARM64向けには1系統ずつを出す。
各バイナリは基準命令セットを環境変数`RUSTFLAGS`で明示して`.cargo/config.toml`の`target-cpu=native`を置き換え、ライセンス文書一式と利用案内とともに配布アーカイブにまとめる。
アーカイブは、対応するCPUアーキテクチャのランナー（GitHub Actionsがジョブを実行する計算機）で展開し、テスト用の固定評価ネットを用いたスモークテストに通す。
スモークテストは最小限の起動と基本動作を確かめる簡易検査であり、対局ソフトとエンジンを接続する2つの通信規約であるUSI（Universal Shogi Interface）とCECP（Chess Engine Communication Protocol）の両方で実行する。
通過したアーカイブは、作り直さずに、ファイル検証用のSHA-256チェックサムとともに下書きGitHub Releaseへ添付し、開発者が確認したうえで手動公開する。
あわせて、WindowsとmacOSで`minase`のビルドとテストが通るようにOS依存箇所を直し、pushのたびに動く常設の継続的インテグレーション（以下CI）へ両OSの検査を追加する。
さらに、決定事項をADR（設計判断の記録）へ記録し、手順を[リリースの手引き](../../guides/release.md)と`README.md`へ追記する。
完了条件は、9系統すべてのアーカイブがGitHub Actions上でビルドと実行検証を通って下書きGitHub Releaseへ添付され、常設CIにWindowsとmacOSの検査が入り、文書とADRがそろうことである。

## 状態

本書は完了時点で凍結した記録であり、以後の変更を反映しない。現行の仕様はコードのコメントに、設計判断は[docs/adr/](../../adr/README.md)にある。

2026年12月28日に完了（採用）とした。
エンジンのタグのpushを契機に、9系統の配布アーカイブをビルドして対応ランナーで実行検証し、`SHA256SUMS.txt`とともに下書きGitHub Releaseへ添付する仕組みを整え、常設CIにWindowsとmacOSのテストを加えた。
完了条件は、リポジトリを複製した使い捨ての公開リポジトリでのタグからの通し確認と、作業用ブランチに対して手動起動した常設CIの全ジョブの成功で判定した。
決定は[9系統で配布するADR](../../adr/distribute-prebuilt-engine-binaries-for-nine-targets-built-with-explicit-cpu-baselines.md)と[同梱物のADR](../../adr/bundle-generated-third-party-license-texts-and-name-the-source-tag-in-binary-archives.md)に、手順は[リリースの手引き](../../guides/release.md#ビルド済みバイナリの生成と確認)に、基準命令セット別の速度は[測定記録](../../measurements/cross-platform-binary-release/x86-64-v2-v3-bench-speed.md)にある。

## 目的

本トラックの目的は、Rustのビルド環境を持たないエンジンの利用者が、XBoardやWinBoardなどのCECP対応ソフト、USI対応ソフト、あるいは将来のデスクトップアプリから`minase`をすぐ使えるようにすることである。
あわせて、[トラック2](../desktop-app-mvp.md)以降のデスクトップアプリが再利用できる再現可能なエンジンビルド設定と成果物命名規則を確立し、開発者が手動で各OSのバイナリをコンパイルする負担をなくす。

## 適用範囲

本トラックで行う作業は次の6点である。

1. **WindowsおよびmacOSでの`minase`のビルドとテストの適合化**：規則と合法手生成のライブラリ`crates/minase-core`とエンジン本体`crates/minase`について、WindowsとmacOSでビルドとテスト（`cargo nextest run -p minase-core -p minase`）が通るようにする。本番コードがOSに依存して失敗する箇所は修正する。該当する箇所として、原子的なファイル保存の後に親ディレクトリを`File::open`で開いて`sync_all`を呼ぶ処理が、`crates/minase/src/`の`datagen/output.rs`、`harness/storage.rs`（2箇所）、`harness/commit.rs`、および`bin/minase/spsa_runner/apply.rs`の5箇所にある。Rustの標準ライブラリの`File::open`はWindowsでディレクトリを開けないため、これらはWindowsで失敗する。テストだけがUnix系OSのコマンドを前提にしている箇所（`sh`や`python3`をテスト用の疑似エンジンとして起動するなど）は移植せず、該当するテストに`#[cfg(unix)]`と理由のコメントを付けて対象OSを限定する。
2. **配布用ビルド規約とCPU命令セット系統の定義**：9系統のそれぞれについて、Rustターゲット、`RUSTFLAGS`、ビルド環境、および実行検証環境を1つの表で定め、補助スクリプトがその表からビルドとパッケージングを行う。
3. **リリースワークフロー（`release.yml`）の拡張**：エンジン`minase`のタグ（`v[0-9]*`）のpush時に、検査、9系統のビルドとアーカイブ生成、対応ランナーでの実行検証、および下書きGitHub Releaseへの添付を順に行う。ライブラリ`minase-core`のタグ（`minase-core-v[0-9]*`）ではバイナリのビルドを行わず、従来どおり検査と下書きの作成だけを行う。
4. **常設CI（`ci.yml`）へのクロスプラットフォーム検査追加**：将来の変更でWindowsやmacOSの対応が壊れるのを防ぐため、`windows-latest`と`macos-15`で`minase-core`と`minase`のビルドとテストを実行するジョブを追加する。
5. **ライセンス同梱物と利用案内の整備**：配布アーカイブへ、`minase`のGPL-3.0-or-later本文、`minase-core`のMITライセンス本文、バイナリにリンクされる第三者クレートの著作権表示と許諾文の全文、対応ソースの入手先、および利用案内を同梱する。
6. **文書とADRの整備**：[リリースの手引き](../../guides/release.md)にバイナリ成果物の確認手順を追記し、`README.md`にビルド済みバイナリの選び方と、初回起動時にOSが警告を出す場合の対処手順を記載する。あわせて、対象系統、ビルド設定、およびライセンス同梱の設計判断を`docs/adr/`のADRへ記録する。

次の事項は本トラックの対象外とする。

- 評価ネット（`.nnue`形式の評価関数のファイル）はエンジン単体アーカイブへ同梱しない。エンジン本体（GPL-3.0-or-later）と評価ネット（CC BY 4.0）は、版数管理とライセンスが独立しているからである（[リリースの手引き](../../guides/release.md)）。エンジン単体アーカイブにはHugging Face Hub（`stepney141/minase-nets`）からの取得案内を同梱し、評価ネットの同梱はデスクトップアプリ側（トラック2）で扱う。どの版のエンジンにどのネットを勧めるかは、従来どおり下書きGitHub Releaseの本文と、Hugging Face Hub上の説明ページであるモデルカードに書く。
- Windowsコード署名およびmacOSのApple公証は行わず、macOSのバイナリは、開発者証明書を使わないアドホック署名（`codesign -s -`）にとどめる。
- 32ビットOS（x86）向けバイナリや、特定世代CPU向けのAVX-512・Zen固有ビルドは対象外とし、互換性と速度のバランスが取れた9系統に絞る。
- AlphaZero型の探索（PV-MCTS）は、推論ライブラリONNX Runtimeを利用者が別に用意して実行時に読み込む構成であり、配布バイナリでの動作保証の対象外とする。保証するのは、NNUE（差分更新できる小さなニューラルネットの評価関数）によるαβ探索をUSIとCECPから使えることである。
- 自己対局でエンジンの強さを測る対局ハーネスなど、開発者向けのサブコマンド（`minase match run`など）は、WindowsとmacOSでビルドとテストが通る範囲にとどめ、利用案内では扱わない。
- 開発専用ツールである学習器`minase-trainer`は引き続き配布対象外とする。

## 依存関係

- 既存のリリース運用とタグ規約は[リリースの手引き](../../guides/release.md)および[release.yml](../../../.github/workflows/release.yml)が定める。
- リリース設定（`release.toml`など）を変更する場合は、教訓[リリース設定は使い捨てのクローンで本番を実行して確かめる](../../lessons/rehearse-release-config-in-a-clone.md)に従い、`cargo release --execute`まで予行検証する。本トラックは`release.toml`を変更しない見込みである。
- 最小対応Rust版の検査は教訓[最小対応版は実際のツールチェーンで検査する](../../lessons/verify-msrv-with-toolchain.md)に従い、OS依存箇所の修正の後に`scripts/ci/check_msrv.sh`を通す。
- スモークテストで使う固定評価ネットは教訓[探索のテストは学習済みの埋め込みネットに依存させない](../../lessons/search-tests-use-a-fixed-net.md)に従い、`crates/minase/nets/test-layer-stack.bin`を使う。
- `.cargo/config.toml`の扱いは教訓[ビルド設定を変えた後はコミットのビルドを混ぜて比べない](../../lessons/do-not-mix-builds-across-cargo-config-changes.md)に留意し、`.cargo/config.toml`自体は変更しない。配布ビルドは環境変数`RUSTFLAGS`と`--target`の指定で行うので、成果物は`target/<Rustターゲット>/release/`に分かれ、作業機の通常のビルド（`target/release/`）と混ざらない。

## 設計判断

| 論点 | 採る方式 | 棄却した代案と理由 |
|---|---|---|
| ターゲットとCPU系統の選定 | Windowsの64ビット、AVX2、ARM64、Intel Mac、Apple Silicon、およびLinuxをすべて配布対象にすることは、2026年12月18日の利用者の決定である（[統括計画](../desktop-distribution.md)）。これを、やねうら王のリリース構成を参考に、Windows 3系統、macOS 3系統、およびLinux 3系統の計9系統とする。各OSの内訳は、x86_64の汎用版（`x86-64-v2`）、x86_64の高速版（`x86-64-v3`）、およびARM64である。ターゲットIDには、やねうら王の配布名で通用している`sse42`と`avx2`を使い、必要な命令の全体は利用案内に書く。`x86-64-v3`版が汎用版よりどれだけ速いかは確定した事実ではないので、フェーズ1で測って[測定記録](../../measurements/cross-platform-binary-release/x86-64-v2-v3-bench-speed.md)に残し、利用案内の選び方の根拠にする | 汎用`x86-64`1本だけにする案は、ビット演算のPOPCNT（ビット数を数える命令）やAVX2を使えないため採らない。AVX-512向けやZen世代別に細分化する案は、配布物の選定が分かりにくくなりCI負荷も増すため採らない |
| 実行検証の必須化 | 9系統すべてについて、対応するCPUアーキテクチャのランナーで配布アーカイブを展開して起動する実行検証を必須とする。フェーズ1で実行検証できない系統が見つかった場合は、その系統を未検証のまま添付せず、作業を止めて対象系統を利用者と決め直す | 実行検証できない系統を、バイナリ形式の検査だけで「未検証」と明記して配布する案は、未対応の命令や実行時の異常終了を見逃したものを配ることになるため採らない |
| 最低CPUでの起動確認 | 高機能なランナーで起動できても、汎用版が古いCPUで動く証明にはならない。そこでLinuxのx86_64の2系統は、実行検証ジョブの中で、CPUエミュレータQEMUのユーザーモードに`x86-64-v2`相当のCPUモデル（`Nehalem`）と`x86-64-v3`相当のCPUモデル（`Haswell-noTSX`）を指定したスモークテストも通す。`Haswell-noTSX`は、QEMUが再現できない命令拡張TSXを`Haswell`から除いたモデルであり、`x86-64-v3`が必要とする命令は変わらない。作業機のQEMU 11.1.4では、`target-cpu=native`のビルドが`Nehalem`の指定で不正命令により止まることを確かめてある。WindowsとmacOSのx86_64は同じRustコードを同じ`-C target-cpu`でビルドするので、命令セットの指定が効いていることの確認はLinuxで代表させ、両OSではランナーのCPUでの実行検証にとどめる | 命令の逆アセンブルで判定する案は、Rustの標準ライブラリが実行時にCPUを判別して使うAVX2のコードを含むため、機械的に合否を決められず採らない |
| ビルドと実行検証の分離 | ビルドジョブが署名と配布アーカイブの生成まで済ませ、アーカイブをジョブ間の受け渡し物（artifact）として保存する。実行検証ジョブはそのアーカイブを取得して展開し、同梱物の確認とスモークテストを行う。添付ジョブは検証済みのアーカイブを作り直さずに添付する | 実行ファイルだけを受け渡して後段でアーカイブにする案は、受け渡しでPOSIXの実行権限とmacOSの署名が失われ得るうえ、検証したものと配るものが同一でなくなるため採らない |
| 下書きGitHub Releaseへの添付 | ワークフロー全体の権限を読み取り（`contents: read`）にし、下書きの作成と添付を行う最後の1ジョブだけに書き込み（`contents: write`）を与える。このジョブは、検査と9系統の実行検証がすべて成功した後にだけ動き、9個のアーカイブがそろっていることを確かめて`SHA256SUMS.txt`を生成する。同じタグのReleaseが公開済みなら既存のReleaseを変更せずにエラーで終了し、下書きなら添付物を上書きして再実行できるようにする。同じタグに対する実行は同時に走らないように直列化する | 各ビルドジョブが個別に添付する案は、一部の系統だけが添付された下書きが残り、全ジョブに書き込み権限が要るため採らない。既存のReleaseを区別せず上書きする案は、公開済みの配布物とチェックサムを再ビルドの結果で差し替えてしまうため採らない |
| Linuxの互換範囲 | Linuxの3系統は、古いLinux配布版との互換を目的に保守されているコンテナイメージ`manylinux_2_28`（標準Cライブラリglibc 2.28）の中でビルドし、バイナリが要求するglibcのシンボルバージョンが2.28以下であることを検査する。実行検証はコンテナの外の`ubuntu-24.04`と`ubuntu-24.04-arm`で行う | `ubuntu-22.04`のランナーでビルドする案は、GitHubが同ランナーを2027年4月17日に廃止すると告知しているため採らない。最新のランナーで直接ビルドする案は、それより古いglibcの環境で起動できなくなるため採らない |
| WindowsのCランタイム | Windowsの3系統は`-C target-feature=+crt-static`でCランタイムを静的リンクし、Visual C++再頒布可能パッケージを入れていない環境でも起動できるようにする | 動的リンクのままにして再頒布可能パッケージの導入を案内する案は、エンジンの利用者に追加の手順を求めるため採らない |
| macOSの最小対応版 | macOSの3系統は環境変数`MACOSX_DEPLOYMENT_TARGET=11.0`を指定し、RustのコードとC言語で書かれたメモリアロケータ`mimalloc`の最小対応版をmacOS 11にそろえる。Intel向けの2系統は`macos-15-intel`でビルドし、同じランナーで実行検証する | Apple Siliconの`macos-15`からIntel向けにクロスビルドする案は、ビルド環境と実行検証環境が分かれて構成が増えるため採らない |
| `RUSTFLAGS`の指定 | 配布ビルドは9系統すべてで`RUSTFLAGS`と`--target <Rustターゲット>`を明示し、`cargo build --locked --release -p minase --bin minase --target <Rustターゲット>`でビルドする。Cargoは`RUSTFLAGS`があると`.cargo/config.toml`の`build.rustflags`を連結せずに丸ごと置き換えるので、`-C llvm-args=-inline-threshold=1000`（探索速度のためのインライン展開設定）も`RUSTFLAGS`へ書く。ARM64の系統も`RUSTFLAGS`を省略しない。より優先される環境変数`CARGO_ENCODED_RUSTFLAGS`が設定されていたら、ビルドの補助スクリプトが失敗させる | `.cargo/config.toml`自体から`target-cpu=native`を消す案は、作業機での自己対局や探索速度測定の前提（`bench`の速度）を変えるため採らない。`--target`を省く案は、`RUSTFLAGS`がビルドスクリプトや手続きマクロにも渡り、成果物の場所も変わるため採らない |
| `ort`（ONNX Runtimeのバインディング）の扱い | `ort`はAlphaZero型探索の推論にだけ使い、ONNX Runtimeを実行時に読み込む構成（`load-dynamic`）なので、ビルドとリンクにONNX Runtimeを必要としない。現行のフィーチャ構成のまま全ターゲットでビルドし、ONNX Runtimeのない環境でαβ探索が動くことをスモークテストと動的依存の検査で確かめる | 非Linux環境で`native`（実行ファイル、CECP、対局ハーネスなどを有効にする`minase`のフィーチャ）ごと切り落とす案は、起動引数やCECP対応がOSごとに食い違うため採らない。`ort`のフィーチャをOS別に切り分ける案は、フィーチャを参照するRust側のコードも分岐させることになるので、現行構成でビルドできない場合に限って検討する |
| 第三者ライセンスの同梱 | バイナリにリンクされるクレートの著作権表示と許諾文は、`Cargo.lock`から一覧を生成する道具`cargo-about`で系統ごとに生成して同梱する。受け入れるライセンスの一覧を設定ファイルに持ち、一覧にないライセンスのクレートが入ったらビルドを失敗させる。[第三者コードの監査](../../audits/third-party-code-provenance-2026-09-28.md)の所見F1（`crates/minase/src/stats.rs`の対数尤度比の計算と、MITライセンスで公開されているvdbergh/pentanomialとの表現の一致）は、同監査が解消策とした著作権表示とMIT許諾文を`crates/minase/src/stats.rs`と同梱物の両方へ付ける | 許諾文を手で書いて保守する案は、依存の更新で記載が漏れるため採らない |
| 対応ソースの案内 | GPLv3第6条d項（バイナリを置く場所と同等の方法で対応するソースコードを入手できるようにする方式）に従い、同梱物とReleaseの本文に、公開リポジトリのURLとそのバイナリに対応するタグを書く | 書面による申し出（第6条b項）の方式は、無償のネットワーク配布では不要な運用を増やすため採らない |
| 配布アーカイブ形式と命名 | WindowsとmacOSは`.zip`、Linuxは`.tar.gz`とし、ファイル名は`minase-vX.Y.Z-<ターゲットID>.<拡張子>`とする。アーカイブの直下には、拡張子を除いたアーカイブ名と同名のディレクトリを1つだけ置き、各ファイルをその中に収める | `.7z`形式のみにする案は、WindowsやmacOSの標準機能だけで展開できない環境があるため採らない |
| スモークテストの内容 | 配布アーカイブを展開した実行ファイルを実際に起動し、固定評価ネット`crates/minase/nets/test-layer-stack.bin`、最小の置換表（1 MiB）、および最小の探索深さ（1）を用いて、USIとCECPのそれぞれ1通りの手順で探索完了と正常終了を確かめる。確かめたいのは起動、ネットの読み込み、探索、および終了がそのOSとCPUで完走することであり、プロトコルの文法や着手の合法性は既存のRustのテストが担う。現行の`minase`は`--version`引数を持たないため、版数はUSIの`id name`とCECPの`feature myname`で確かめる | ビルド成功やバイナリ形式だけを検査する案は、動的ライブラリの欠落や未対応のCPU命令の混入を見逃すため採らない |
| 探索結果と速度の確認 | 本トラックは探索のコードを変えないので、固定局面を探索するコマンド`bench`の探索結果が`master`から分岐した時点と作業用ブランチの最新コミットで一致することを、既存の検査スクリプト`scripts/bench/check_bench_unchanged.py`を作業機で実行して確かめる。常設CIの同じ検査は`master`へのpushとプルリクエストでしか動かないので、作業機での実行を判定に使う。速度は採否の条件にしない | 配布バイナリの速度に合格の閾値を置く案は、ランナーごとの揺れが大きく、[テストの手引き](../../guides/testing-minase-rules.md)が速度の固定閾値をテストにしないと定めているため採らない |

### 配布ターゲット行列

`RUSTFLAGS`は、表の`-C target-cpu`と、追加の指定の列にある`-C`で始まるフラグに、全系統共通の`-C llvm-args=-inline-threshold=1000`を加えたものである。
追加の指定の列にある`MACOSX_DEPLOYMENT_TARGET`は、`RUSTFLAGS`とは別にビルド時に設定する環境変数である。

| ターゲットID | Rustターゲット | `-C target-cpu` | 追加の指定 | ビルド環境 | 実行検証環境 |
|---|---|---|---|---|---|
| `windows-x86_64-sse42` | `x86_64-pc-windows-msvc` | `x86-64-v2` | `-C target-feature=+crt-static` | `windows-latest` | `windows-latest` |
| `windows-x86_64-avx2` | `x86_64-pc-windows-msvc` | `x86-64-v3` | `-C target-feature=+crt-static` | `windows-latest` | `windows-latest` |
| `windows-aarch64` | `aarch64-pc-windows-msvc` | `generic` | `-C target-feature=+crt-static` | `windows-11-arm` | `windows-11-arm` |
| `macos-aarch64` | `aarch64-apple-darwin` | `apple-m1` | `MACOSX_DEPLOYMENT_TARGET=11.0` | `macos-15` | `macos-15` |
| `macos-x86_64-sse42` | `x86_64-apple-darwin` | `x86-64-v2` | `MACOSX_DEPLOYMENT_TARGET=11.0` | `macos-15-intel` | `macos-15-intel` |
| `macos-x86_64-avx2` | `x86_64-apple-darwin` | `x86-64-v3` | `MACOSX_DEPLOYMENT_TARGET=11.0` | `macos-15-intel` | `macos-15-intel` |
| `linux-x86_64-sse42` | `x86_64-unknown-linux-gnu` | `x86-64-v2` | なし | `ubuntu-24.04`上の`manylinux_2_28`コンテナ | `ubuntu-24.04`（ランナーのCPUとQEMUの`Nehalem`） |
| `linux-x86_64-avx2` | `x86_64-unknown-linux-gnu` | `x86-64-v3` | なし | `ubuntu-24.04`上の`manylinux_2_28`コンテナ | `ubuntu-24.04`（ランナーのCPUとQEMUの`Haswell-noTSX`） |
| `linux-aarch64` | `aarch64-unknown-linux-gnu` | `generic` | なし | `ubuntu-24.04-arm`上の`manylinux_2_28`コンテナ | `ubuntu-24.04-arm` |

`x86-64-v2`はSSE3、SSSE3、SSE4.1、SSE4.2、POPCNT、CMPXCHG16B、およびLAHF-SAHFを必要とし、`x86-64-v3`はそれに加えてAVX、AVX2、BMI1、BMI2、FMA、F16C、LZCNT、MOVBE、およびOSXSAVEを必要とする。
Apple SiliconのMacはすべてM1以降のCPU命令を満たすため`apple-m1`を指定し、WindowsとLinuxのARM64は機種ごとの命令差を避けるため汎用のARMv8を表す`generic`を指定する。
表のランナー名は2026年12月28日時点でGitHubが公開リポジトリへ無償で提供しているものであり、ランナーの廃止で名前を改めるときは、同じOSとCPUアーキテクチャの後継へ置き換える。

### 動的依存の合格基準

各系統のバイナリが動的に読み込むライブラリは、OSが標準で備えるものだけでなければならない。
Linuxでは、glibcに属するライブラリ（`libc`、`libm`、`libpthread`、`libdl`、および動的リンカ）と`libgcc_s`だけを許し、要求するglibcのシンボルバージョンが2.28以下であることを確かめる。
macOSでは、`/usr/lib/`と`/System/Library/`の下のライブラリだけを許す。
Windowsでは、Cランタイムを静的リンクした結果として、名前が`vcruntime`、`msvcp`、`ucrtbase`、または`api-ms-win-crt-`で始まるDLLへの依存がないことを、大文字と小文字を区別せずに確かめる。
残りの依存は、`kernel32.dll`のようにWindowsが標準で備えるDLLだけでなければならない。
許すDLLの名前の一覧は、フェーズ1の実測で確定して補助スクリプトに持たせる。
どのOSでも、ONNX Runtimeへの依存があれば不合格とする。
この検査は、ビルドジョブが配布アーカイブを作る前に補助スクリプトで行う。

### スモークテスト手順

スモークテストは、展開したアーカイブの実行ファイルに対して次の2手順を補助スクリプトで流す。
どの応答待ちにも60秒の上限を置き、上限の超過、応答待ちの途中で標準出力が閉じること、および0でない終了コードを失敗とする。
期待する版数は、タグから先頭の`v`を除いた文字列である。

1. **USI**：`minase --protocol usi`を起動し、`usi`を送って`id name minase <版数>`と`usiok`を確かめる。続けて`setoption name RuleSet value JCSA`（日本中将棋連盟の規則セット）、`setoption name EvalFile value <固定評価ネット>`、`setoption name USI_Hash value 1`、および`isready`を送って`readyok`を待つ。最後に`usinewgame`、`position startpos`、および`go depth 1`を送り、投了（`resign`）でない指し手を伴う`bestmove`を待ってから`quit`を送り、終了コード0を確かめる。`info string error:`で始まる行を受け取ったら失敗とする。
2. **CECP**：`minase --protocol cecp`を起動し、`xboard`と`protover 2`を送って`feature myname="minase <版数>"`と`feature done=1`を確かめる。続けて`variant chu`、`option RuleSet=JCSA`、`option EvalFile=<固定評価ネット>`、`memory 1`、`new`、`sd 1`、および`go`を送る。現行の`minase`のCECPは、獅子の2段階の移動を2行の`move`に分けて出すので、最初の`move`行で探索の完了を判断できない。そこで`go`の後に`ping 1`を送り、`pong 1`が返るまでに`move`行を1行以上受け取ったことを確かめてから`quit`を送り、終了コード0を確かめる。`Error`、`Illegal`、または`tellusererror`で始まる行を受け取ったら失敗とする。

`new`は探索深さの制限を消すので、`sd 1`は`new`の後に送る。

### アーカイブ同梱物とチェックサム

各アーカイブには次のファイルを含める。

- エンジン実行ファイル（Windowsは`minase.exe`、macOSとLinuxは実行権限を付けた`minase`）
- `COPYING`（`minase`のGPL-3.0-or-later本文）と`LICENSE-MIT-minase-core`（`minase-core`のMITライセンス本文）
- `NOTICE.txt`（`minase`の著作権表示、対応ソースを入手できる公開リポジトリのURLと対応するタグ、およびvdbergh/pentanomialの著作権表示とMIT許諾文）
- `THIRD-PARTY-LICENSES.txt`（その系統のバイナリにリンクされる第三者クレートの著作権表示と許諾文の全文）
- `README-BINARY.txt`（その系統が必要とするCPU命令と最低対応OS、系統の選び方、標準評価ネットのHugging Face Hub入手先、`EvalFile`および`RuleSet`の最小設定例、ならびに初回起動時にOSが警告を出す場合の対処手順）

下書きGitHub Releaseには9個のアーカイブに加えて、9個のアーカイブのSHA-256をまとめた`SHA256SUMS.txt`を添付する。

### 補助スクリプトのテスト

補助スクリプトはPythonの標準ライブラリだけで書いて`scripts/release/`に置き、3つのOSのランナーで同じコマンドで動かす。
その単体テストは常設CIの`python`ジョブで実行するので、Rustのツールチェーン、`minase`の実行ファイル、および実物の評価ネットを使わず、確かめたい判断ごとに次の入力で書く。

| 確かめる判断 | テストの入力 |
|---|---|
| ターゲットIDからRustターゲット、`RUSTFLAGS`、実行ファイル名、およびアーカイブ名を決める判断と、未知のIDおよび`CARGO_ENCODED_RUSTFLAGS`の拒否 | 文字列と環境変数の辞書 |
| アーカイブの生成、同梱物の欠落と余分なファイルの拒否、実行権限の保持、チェックサムの生成、およびその際の9系統の欠落と重複の拒否 | 一時ディレクトリに置いた数バイトのファイル |
| 動的依存の一覧とglibcのシンボルバージョンの合否 | 依存を調べるコマンドの出力を写した短い文字列 |
| スモークテストの応答行の合否（版数の不一致とエラー行） | 応答行の文字列 |
| スモークテストの進行の合否（応答の欠落、上限の超過、および0でない終了コード） | 子プロセスとして起動する、決まった応答を返す数行のPythonスクリプト |

実際の配布バイナリを使った起動の確認は、ワークフローの実行検証ジョブがUSIとCECPの各1通りで担う。
新しく追加するテストファイルは、[ci.yml](../../../.github/workflows/ci.yml)の`python`ジョブと[テスト運用の手引き](../../guides/testing-operations.md)の「変更対象に応じて実行するPythonスクリプト」の表へ登録する。

## 実装フェーズ

### フェーズ1　OS別ビルド適合とランナー実測

- 作業用ブランチへのpushで動く一時的なワークフローを置き、9系統のビルドと実行、およびWindowsとmacOSでの`cargo nextest run -p minase-core -p minase`をGitHub Actions上で走らせて、失敗箇所とランナーの可用性を洗い出す。既定ブランチにない新規ワークフローは手動起動（`workflow_dispatch`）できないので、pushを契機にする。
- 親ディレクトリの`sync_all`など本番コードのOS依存箇所を、Linuxの挙動を変えずに修正する。テストだけがPOSIXの道具を前提にする箇所は、`#[cfg(unix)]`と理由のコメントで対象OSを限定する。
- 各系統のバイナリについて、動的依存の一覧、Linuxのglibcのシンボルバージョン、およびQEMUに最低要件のCPUモデルを指定した起動を確かめる。
- 作業機で`x86-64-v2`版と`x86-64-v3`版の`bench`の速度を、同じ性能コアに固定して交互に3回ずつ測り、測定記録を`docs/measurements/cross-platform-binary-release/`に書く。
- 一時的なワークフローは、フェーズ3で常設CIのジョブを追加した時点で削除する。

フェーズ1は、9系統すべてがランナー上でビルドでき、一時的なワークフローの中でシェルから流したUSIの手順が対応ランナーで`bestmove`まで進み、WindowsとmacOSで`minase-core`と`minase`のテストが通り、かつ作業機のLinuxで[マージ前の検査](../../guides/testing-operations.md#マージ前の検査)が通った時点で完了とする。

### フェーズ2　補助スクリプトと`release.yml`の拡張

- ビルド、動的依存の検査、アーカイブ生成、スモークテスト、および`SHA256SUMS.txt`の生成を担う補助スクリプトと、その単体テストを`scripts/release/`へ追加する。同梱する文書のひな形と`cargo-about`の設定も同じ場所に置く。
- `crates/minase/src/stats.rs`へvdbergh/pentanomialの著作権表示とMIT許諾文を付ける。
- [release.yml](../../../.github/workflows/release.yml)を、検査、9系統のビルド、9系統の実行検証、および下書きの作成と添付の4段に組み替える。macOSのビルドジョブは、アーカイブ生成の前に`codesign -s -`で署名し、`codesign --verify --strict`で確かめる。Linuxのx86_64の2系統の実行検証ジョブは、ランナーのCPUでのスモークテストに加えて、QEMUに最低要件のCPUモデルを指定したスモークテストを行う。全ジョブに`timeout-minutes`を付け、`run`のステップはWindowsでも`bash`で動かして、ワークフローを検査するスクリプト[check_workflow_tests.py](../../../scripts/ci/check_workflow_tests.py)がシェルの構文として読める書き方にそろえる。
- リポジトリを複製した使い捨ての公開リポジトリで、エンジンのタグのpushから下書きへの添付までを通しで確かめる。あわせて、下書きがある状態での再実行、公開済みにした状態での再実行、およびライブラリのタグのpushも確かめる。公開リポジトリにするのは、ARM64のランナーが無償で使えるのが公開リポジトリに限られるからである。

フェーズ2は、使い捨てのリポジトリで、エンジンのタグから9個のアーカイブと`SHA256SUMS.txt`が下書きへ添付され、下書きがある状態での再実行が成功し、公開済みのReleaseがある状態での再実行が既存のReleaseを変更せずにエラーで終了し、ライブラリのタグが従来どおり下書きだけを作った時点で完了とする。

### フェーズ3　常設CIの追加、文書整備、およびADR作成

- [ci.yml](../../../.github/workflows/ci.yml)に`windows-latest`と`macos-15`のジョブを追加し、`RUSTFLAGS`で`target-cpu=native`を置き換えたうえで`minase-core`と`minase`のテストを実行する。`timeout-minutes`は、[テスト運用の手引き](../../guides/testing-operations.md)の規則どおり、キャッシュが効かない実行の所要時間の2倍を5分単位に切り上げて決める。
- [リリースの手引き](../../guides/release.md)と`README.md`を更新し、バイナリ種別の選び方、手動公開前の確認手順、および初回起動手順を明記する。
- 9系統のターゲット選定、ビルドフラグ、およびライセンス同梱の設計判断を`docs/adr/`のADRとして記録する。

フェーズ3は、追加したジョブを含む常設CIを作業用ブランチに対して手動起動して全ジョブが通り、文書とADRが推敲まで済んだ時点で完了とする。
`ci.yml`は既定ブランチにあるので、`workflow_dispatch`で起動できる。

## 検証

- 既存の[テスト運用の手引き](../../guides/testing-operations.md)が定めるマージ前の検査（最小対応Rust版を検査する`scripts/ci/check_msrv.sh`を含む）が、作業機のLinuxですべて通ること。
- 追加する`scripts/release/`の補助スクリプトに単体テストがあり、`ci.yml`の`python`ジョブと`check_workflow_tests.py`を通ること。
- `scripts/bench/check_bench_unchanged.py`を`master`から分岐した時点と作業用ブランチの最新コミットに対して実行し、探索結果が変わっていないこと。
- 9系統すべてのビルドジョブと実行検証ジョブがGitHub Actions上で成功すること。
- `release.toml`を変更した場合は、使い捨てクローンで`cargo release --execute`まで予行検証すること。

## 完了条件

次の条件をすべて満たした時点でトラック1を完了とする。

1. エンジンのタグのpushを契機に、9系統すべての配布アーカイブがGitHub Actions上でビルドされ、対応ランナーでの実行検証を通り、`SHA256SUMS.txt`とともに下書きGitHub Releaseへ添付されること（使い捨てのリポジトリでの通し確認で判定する）。
2. `ci.yml`にWindowsとmacOSのビルドとテストのジョブがあり、作業用ブランチに対して手動起動した常設CIの全ジョブが通っていること。
3. [リリースの手引き](../../guides/release.md)と`README.md`が更新され、決定事項がADRへ記録されていること。

## 参考資料

- [統括計画：中将棋デスクトップアプリとクロスプラットフォーム配布](../desktop-distribution.md)
- [リリースの手引き](../../guides/release.md)
- [.github/workflows/release.yml](../../../.github/workflows/release.yml)
- [.cargo/config.toml](../../../.cargo/config.toml)
- [crates/minase/Cargo.toml](../../../crates/minase/Cargo.toml)
- [YaneuraOu GitHub Releases（2026年12月18日参照）](https://github.com/yaneurao/YaneuraOu/releases)
- [GitHub-hosted Runners Reference（2026年12月18日参照）](https://docs.github.com/en/actions/reference/runners/github-hosted-runners)
- [Ubuntu 22.04のランナーの廃止の告知（actions/runner-images#14254、2026年12月28日参照）](https://github.com/actions/runner-images/issues/14254)
- [GitHub Actions Events: workflow_dispatch（2026年12月18日参照）](https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows#workflow_dispatch)
- [The Cargo Book: build.rustflags（2026年12月28日参照）](https://doc.rust-lang.org/cargo/reference/config.html#buildrustflags)
- [manylinux（2026年12月28日参照）](https://github.com/pypa/manylinux)
- [cargo-about（2026年12月28日参照）](https://github.com/EmbarkStudios/cargo-about)
