# リリースの手引き

本書は、ブランチ運用、版数の決定と出口条件、クレートおよびデスクトップアプリのリリース手順、ならびに評価ネットの独立配布の手順を定める。
版数推定や変更履歴生成の前提となるコミットメッセージの規約は、[CONTRIBUTING.md](../../CONTRIBUTING.md)にある。

## 版数管理の対象と方針

ルートワークスペースの3つのクレート、`apps/desktop/`のデスクトップアプリ、および外部の評価ネットは、それぞれ異なる役割を持つため、版数管理の単位を分ける。

| 対象 | 版数方式 | タグの形 | 変更履歴と配布先 |
|---|---|---|---|
| ライブラリ`minase-core` | セマンティックバージョニング（0.x系） | `minase-core-vX.Y.Z` | `crates/minase-core/CHANGELOG.md`、GitHubリリース、およびcrates.io |
| エンジン`minase` | セマンティックバージョニング | `vX.Y.Z`（プレリリースは`-alpha.N`、`-rc.N`を添える） | リポジトリルートの`CHANGELOG.md`、GitHubリリース（9系統のビルド済みバイナリを添付する）、およびcrates.io |
| デスクトップアプリ`minase-desktop`（表示名`Minase`） | セマンティックバージョニング（0.x系から開始） | `desktop-vX.Y.Z`（プレリリースは`-alpha.N`、`-rc.N`を添える） | GitHubリリース（同梱エンジン、標準評価ネット、および許諾文書を含む6系統の`.zip`と`SHA256SUMS.txt`を添付する。crates.ioとnpmには公開しない） |
| 学習器`minase-trainer` | 対象外（`publish = false`） | 付けない | 開発専用ツールのため配布しない |
| 評価ネット（NNUEの`.nnue`、PV-MCTSの`.onnx`） | `minase-<方式>-<構造>-<規則>-<YYYYMMDD>-<SHA256先頭8桁>` | コードリポジトリにはタグを付けない | Hugging Face Hubのモデルリポジトリ（`stepney141/minase-nets`） |

`minase-core`と`minase`はそれぞれ独立した版数を持ち、1クレートずつリリースする（[crateごとに版数を付けるADR](../adr/release-each-crate-separately-and-publish-by-hand.md)）。
デスクトップアプリは画面側の機能追加で版数を上げる頻度や互換性境界がエンジン本体と異なるため、`desktop-vX.Y.Z`の独立タグで配布する（[独立タグと6系統.zipパッケージ配布のADR](../adr/distribute-the-desktop-app-as-six-per-cpu-zip-packages-under-independent-desktop-tags.md)）。
評価ネットはエンジン本体から分離し、同じ評価形式のまま強いネットが得られた場合はエンジンの版数を上げずにHugging Face Hubへ公開する（[評価ネットをHugging Face Hubへ置くADR](../adr/host-evaluation-networks-on-hugging-face-hub-and-name-them-by-structure.md)）。

## ブランチ運用

日常の開発はトランクベースとし、設計書ごとの作業ブランチを`master`へ統合する。
常設の`develop`ブランチは作らない（[トランクベースと必要時リリースブランチのADR](../adr/release-from-master-with-on-demand-release-branches-and-milestone-criteria.md)）。
作業ブランチを`master`へ統合するときは、早送り（fast-forward）でマージできなければリベースせずにマージコミットを作る。
測定記録や設計書がブランチのコミットハッシュを参照していることがあり、リベースするとその参照が切れるためである。
マージコミットにはコミット規約を適用しないため、件名はgitの既定の`Merge branch '<名前>'`のままでよい。

### 既公開版のパッチ保守（`release/X.Y`）

公開済みの版に不具合修正を出す必要が生じ、かつ`master`が破壊的変更や次期開発へ進んでいる場合は、該当タグから保守ブランチを切る。
修正はまず`master`へ入れ、そのコミットを保守ブランチへ`git cherry-pick`してからパッチ版をリリースする。

```console
git switch -c release/2.6 v2.6.0
git cherry-pick <修正コミット>
```

ブランチ名は、エンジンが`release/2.6`のような`release/X.Y`、ライブラリが`release/minase-core-0.3`のような`release/minase-core-X.Y`、デスクトップアプリが`release/desktop-0.1`のような`release/desktop-X.Y`とする。

### 次期版の安定化とリリース候補

メジャー版やマイナー版の公開前に破壊的変更を凍結し、その間も`master`で後続の研究開発を続けたい場合は、`master`から`release/X.Y`（例：`release/3.0`）を切る。
安定化ブランチ上で`-rc.N`の検証と修正を進め、正式版を出した後に安定化ブランチ上の修正コミットを`master`へ取り込む。
保守の役目を終えた`release/*`ブランチは、タグが残っていることを確認してからローカルとリモートから削除する。

## リリースの出口条件とプレリリース運用

感覚的なタイミングでリリースを切らず、クレートごとに基準で判断する。

### `minase-core`のリリース基準

`minase-core`は需要駆動で小さくリリースする。
不具合修正や互換性のある機能追加が入り、`minase`または外部利用者が必要とした時点で速やかに版数を上げる。
破壊的変更は利用者の追従負担を抑えるため、可能な範囲でまとめて出す。

### `minase`の正式版の出口条件

`minase`の正式版（`vX.Y.Z`）は、次の4条件をすべて満たした時点でリリースする。

1. 予定している公開API、起動引数、USI（Universal Shogi Interface）オプション、およびファイル形式の互換性変更が確定している。
2. [テスト運用の手引き](testing-operations.md#マージ前の検査)が定める検査とGitHub Actionsの継続的インテグレーション（Continuous Integration、以下CI）がすべて通っている。
3. [リリース前の手動確認一覧](#リリース前の手動確認一覧)をすべて終えている。
4. 探索、評価、または時間管理に変更を含む場合、推奨する評価ネットと組み合わせた棋力が直前の正式版を下回らないことを確認している（学習の移行途中などで一時的に弱くなっている状態では正式版を出さない）。

### プレリリース版の使い分け

プレリリース版は、識別子の役割を次のように使い分ける。

- **`-alpha.N`**（例：`v3.0.0-alpha.1`）：開発途中の動作確認や破壊的変更の先行共有に使う。棋力や仕様は未確定であってよい。
- **`-rc.N`**（例：`v3.0.0-rc.1`）：破壊的変更を凍結したリリース候補版であり、`tools/lishogi-bot/`や外部のGUIでの動作確認に使う。重大な問題が出なければそのまま正式版`vX.Y.Z`へ昇格させる。

## リリース前の手動確認一覧

自動テストでは外部クライアントや配備環境との実接続を検証できないため、`minase`のリリース候補版または正式版を出す前に次の項目を手元で確認する（[テストの手引きの「外部との境界」節](testing-minase-rules.md#外部との境界)）。

1. 対象のコミットで[マージ前の検査](testing-operations.md#マージ前の検査)の全項目が通っていることを確認する。
2. USIに対応したGUIから対象バイナリを起動してUSIオプションの`RuleSet`と`EvalFile`を設定し、`isready`に`readyok`が返って、対局を1局以上進められることを確認する。
3. 起動引数、USIオプション、または規則セット`lishogi`の裁定に変更がある場合は、`tools/lishogi-bot/`の統合テストおよび本番Dockerイメージのオフライン自己検査（[lishogi Botの運用手引き](lishogi-bot.md#ビルドとオフライン自己検査)）でUSIの握手と`EvalFile`の読み込みが通ることを確認する。
4. 探索や評価の変更を含む正式版では、推奨ネットの測定記録が`docs/measurements/`または`docs/training/`にあり、直前の正式版を下回っていないことを確認する。

## クレートのリリース手順

リリースには`git-cliff`と`cargo-release`を使う（Arch Linuxでは`sudo pacman -S git-cliff cargo-release`で導入できる）。
設定は[cliff.toml](../../cliff.toml)と[release.toml](../../release.toml)にあり、`release.toml`の`allow-branch`は`master`と`release/*`を許可している。

変更履歴はライブラリが`crates/minase-core/CHANGELOG.md`、エンジンがリポジトリルートの`CHANGELOG.md`であり、それぞれのクレートのディレクトリを変更したコミットだけを載せる（両方を変更したコミットは両方に載る）。
`cliff.toml`の設定により、`git-cliff`が変更履歴に載せるのは、`feat`、`fix`、`perf`、`refactor`、および互換性を壊す変更だけである。
以下では、ライブラリの版数を0.3.1、エンジンの版数を3.0.0として説明する。

### 1. ブランチの状態確認と版数の推定

対象ブランチ（`master`または`release/*`）を最新にして作業ツリーがクリーンであることを確かめ、`git-cliff`で次の版数を推定する。

```console
git switch master
git pull
git status
git cliff --include-path 'crates/minase-core/**' --tag-pattern '^minase-core-v' --bumped-version
git cliff --include-path 'crates/minase/**' --bumped-version
```

次の版数は、クレートごとのコミット種別から`git-cliff`が推定した値を参考に決める。
`fix`だけならパッチ、`feat`があればマイナー、互換性を壊す変更があればメジャーの版数が上がる。
ライブラリは0.x系なので、互換性を壊す変更ではマイナーの版数を上げる。

### 2. `cargo-release`の予行と実行

まず`--execute`を付けずに予行し、生成される変更履歴と更新対象を確認する。

```console
cargo release -p minase-core 0.3.1
```

問題がなければ、`--execute`を付けて本番を実行し、作られたコミットの内容を確認する。

```console
cargo release -p minase-core 0.3.1 --execute
git show --stat HEAD
```

エンジンも同じ手順で、まず予行して確認した後に本番を実行する。

```console
cargo release -p minase 3.0.0
```

```console
cargo release -p minase 3.0.0 --execute
```

予行と本番は「Publishing minase-core」のような行を表示するが、`release.toml`の`publish = false`により`cargo publish`は呼ばれず、`push = false`によりpushも行わない。
`cargo-release`は対象クレートの`Cargo.toml`と`Cargo.lock`の版数を更新し、`git-cliff`で今回の節を変更履歴の先頭へ追加する。

そのうえで、ライブラリではコミット`chore(release): minase-core-v0.3.1`と注釈付きタグ`minase-core-v0.3.1`（タグメッセージは`minase-core v0.3.1`）を作る。
エンジンではコミット`chore(release): v3.0.0`と注釈付きタグ`v3.0.0`（タグメッセージは`minase v3.0.0`）を作る。
エンジンが新しい版のライブラリを必要とする場合はライブラリを先にリリースし、`cargo-release`がライブラリの版数を上げるときにエンジンの`Cargo.toml`の`minase-core`要求も新しい版へ引き上げる。

`cargo-release`が更新するのは、ルートのワークスペースの`Cargo.lock`だけである。
ルートのワークスペースから除外したデスクトップアプリ`apps/desktop/`とブラウザ版`apps/wasm/`の`Cargo.lock`にも、版を上げたクレートの古い版が残る。
これらは、3節でリリースのコミットを直す場合はその後、pushの前に[テスト運用の手引き](testing-operations.md#除外したワークスペースのロックファイル)のコマンドで更新し、リリースのコミットに続く別のコミットに入れる。

### 3. 変更履歴の要約整備（正式版では必須）

自動生成された変更履歴には、同じリリース周期の途中で導入されて後に撤回または置換された変更がそのまま残ることがある。
pushの前に変更履歴を開き、正式版では該当バージョンの見出し直下に利用者向けの要約を2〜3文で書き加え、途中で撤回されて最終状態に存在しない項目を整理する。
編集した場合はリリースコミットをamendし、注釈付きタグを付け直す。

```console
git commit -a --amend --no-edit
git tag -f -a v3.0.0 -m "minase v3.0.0"
```

### 4. pushとGitHub Actionsによる下書きリリース確認

対象ブランチとタグをpushする。

```console
git push origin master minase-core-v0.3.1 v3.0.0
```

ただし、ライブラリとエンジンを続けてリリースしてエンジンの要求を引き上げた場合のように、エンジンの`Cargo.toml`が要求する`minase-core`の版がまだcrates.ioにない場合は、エンジンのタグを一緒にpushしない。
まず`master`とライブラリのタグだけをpushしてライブラリのワークフローの成功を確かめ、5節の手順でライブラリだけをcrates.ioへ公開してからエンジンのタグをpushする。

```console
git push origin master minase-core-v0.3.1
cargo publish -p minase-core
git push origin v3.0.0
```

この分離が要るのは、エンジンのワークフローが行う`cargo package -p minase`が、`--no-verify`を付けても依存をcrates.ioの版で解決するため、未公開のライブラリ版を要求すると失敗するからである（2026年11月27日のv3.1.1で起きた）。

`v[0-9]*`のタグをpushすると[.github/workflows/release-minase.yml](../../.github/workflows/release-minase.yml)が、`minase-core-v[0-9]*`のタグをpushすると[.github/workflows/release-minase-core.yml](../../.github/workflows/release-minase-core.yml)が自動で起動する（[GitHub Actionsでの検証と下書きリリースのADR](../adr/verify-commits-and-draft-releases-in-github-actions.md)）。
両ワークフローは、共通の検査を再利用ワークフロー[.github/workflows/_release-verify.yml](../../.github/workflows/_release-verify.yml)で実行する。
ワークフローは最初の4段階の検査を実行し、エンジンのタグではこれと並行して[ビルド済みバイナリ](#ビルド済みバイナリの生成と確認)の生成と実行検証を行う。
これらがすべて成功すると、最後のジョブが5段階目としてGitHubリリースの下書きを作成し、エンジンのタグでは配布アーカイブと`SHA256SUMS.txt`を添付する。
各段階の内容は次のとおりである。

1. タグ名と対象クレートの`Cargo.toml`の版数の一致を検査する。
2. `cargo fmt`、`cargo clippy`、テストランナーcargo-nextestによるワークスペースのテスト`cargo nextest run --workspace`、およびフィーチャ付きテスト`scripts/ci/run_feature_only_tests.sh`を実行する。
3. `scripts/ci/check_msrv.sh`で、対象クレートを`Cargo.toml`の`rust-version`に宣言したRustの最小対応版のツールチェーンで検査する。
4. パッケージ内容を検査し、`minase`では`cargo package -p minase --list`の`nets/`以下に本番のNNUEネットが混入していないことを確かめる。
5. `scripts/release/release_checks.py`で変更履歴から該当版の節を抽出し、`--draft`付きでGitHubリリースを作成する（プレリリース版には自動で`--prerelease`を付ける）。

ワークフローの成功を確認したら、GitHub上の下書きリリースを開き、エンジンでは次節の手順で添付物を確かめたうえで、推奨する評価ネットのHugging Face Hub上のダウンロードURLとSHA-256（PV-MCTSのネットを含む場合は`NnCpPerLogit`も）を追記してから公開する。
ネットのバイナリ自体はGitHubリリースへ添付しない。

#### ビルド済みバイナリの生成と確認

エンジンのタグでは、ワークフローがWindows、macOS、およびLinuxの9系統の実行ファイルをビルドし、配布アーカイブにまとめる（[9系統で配布するADR](../adr/distribute-prebuilt-engine-binaries-for-nine-targets-built-with-explicit-cpu-baselines.md)）。
系統の一覧、Rustターゲット、ビルドのフラグ、および使うランナーは、[scripts/release/dist.py](../../scripts/release/dist.py)の表が定める。
アーカイブの名前は`minase-vX.Y.Z-<ターゲットID>.zip`（WindowsとmacOS）または`minase-vX.Y.Z-<ターゲットID>.tar.gz`（Linux）であり、ターゲットIDは次の9つである。

| OS | x86_64の汎用版（`x86-64-v2`） | x86_64の高速版（`x86-64-v3`） | ARM64 |
|---|---|---|---|
| Windows | `windows-x86_64-sse42` | `windows-x86_64-avx2` | `windows-aarch64` |
| macOS | `macos-x86_64-sse42` | `macos-x86_64-avx2` | `macos-aarch64` |
| Linux | `linux-x86_64-sse42` | `linux-x86_64-avx2` | `linux-aarch64` |

各アーカイブは、実行ファイル、`COPYING`、`LICENSE-MIT-minase-core`、`NOTICE.txt`、`THIRD-PARTY-LICENSES.txt`、および利用案内`README-BINARY.txt`を含む（[同梱物のADR](../adr/bundle-generated-third-party-license-texts-and-name-the-source-tag-in-binary-archives.md)）。

ワークフローは、次の3段階で配布アーカイブを作って下書きへ添付する。

1. ビルドジョブが、系統ごとに実行ファイルをビルドし、OSが標準で備えるもの以外のライブラリに動的に依存していないことを検査したうえで、`cargo-about`で第三者ライセンス文書（`THIRD-PARTY-LICENSES.txt`）を生成してアーカイブを作る。
2. 実行検証ジョブが、系統ごとに、対応するCPUアーキテクチャのランナーでアーカイブを展開し、テスト用の固定ネットを使うスモークテスト（[scripts/release/smoke_test.py](../../scripts/release/smoke_test.py)）を、USIとCECP（Chess Engine Communication Protocol）の両方で実行する。
3. 9系統すべての実行検証と上の5段階の検査が成功すると、最後のジョブが9個のアーカイブとそれらのSHA-256をまとめた`SHA256SUMS.txt`を下書きへ添付する。

ワークフローが失敗したときの対処は、原因が設定にあるか一時的な障害かで分かれる。
ビルドジョブが依存クレートのライセンスで失敗したときは、新しく入ったライセンスを受け入れてよいかを判断し、受け入れるなら`scripts/release/dist/about.toml`の`accepted`へ足してコミットし、タグを付け直してpushし直す。
一時的な障害で失敗したジョブは、GitHubの画面から再実行できる。
下書きがある状態で再実行すると、ワークフローは下書きの題名と本文を変えずに添付物だけを上書きする。
同じタグのリリースが公開済みの場合は、ワークフローは何も変更せずにエラーで終了するので、公開した後に添付物を差し替えたいときは新しい版を出す。

下書きを公開する前に、次の3点を確かめる。

1. 添付物が、9個のアーカイブと`SHA256SUMS.txt`の計10個であること。
2. 手元のOSに合うアーカイブを1つダウンロードし、`sha256sum -c SHA256SUMS.txt --ignore-missing`で検証してから展開して、[リリース前の手動確認一覧](#リリース前の手動確認一覧)の2と同じ起動の確認が通ること。
3. 下書きの本文に、対応するソースコードの場所を示す段落（ワークフローが末尾に足す）と、推奨する評価ネットの案内があること。

ビルド済みバイナリは、利用者がRustのビルド環境なしで使うためのものであり、作業機での自己対局や速度の測定には、配布バイナリではなく手元でビルドした実行ファイルを使う。

### 5. crates.ioへの手動公開

crates.ioへの公開は取り消せないため、タグの検査とpushを確認してから手で実行する。
公開の前に手元でも`cargo package -p minase --list`を実行し、`nets/`以下にリポジトリ追跡済みの固定ネットとPST比較用ファイルだけがあることを確かめる。
エンジンの依存はcrates.io上のライブラリの版数で解決されるので、ライブラリを先に公開する。
ただし、4節の場合分けでライブラリを公開済みなら、`minase-core`の公開は行わずエンジンだけを公開する。

```console
cargo package -p minase --list
cargo publish -p minase-core
cargo publish -p minase
```

## デスクトップアプリ（`apps/desktop`）のリリース手順

デスクトップアプリ`Minase`（`apps/desktop/`）は独立したCargoワークスペースとnpmパッケージで構成されるため、`cargo-release`は使わず、[.github/workflows/release-desktop.yml](../../.github/workflows/release-desktop.yml)と[scripts/release/desktop_dist.py](../../scripts/release/desktop_dist.py)でOSとCPUアーキテクチャ別の6系統の`.zip`配布物と下書きリリースを生成する。
アーカイブのファイル名は`minase-desktop-vX.Y.Z-<ターゲットID>.zip`であり、ターゲットIDは`windows-x86_64`、`windows-aarch64`、`macos-aarch64`、`macos-x86_64`、`linux-x86_64`、および`linux-aarch64`の6つである。

### 1. マニフェスト版数の統一とローカル検査

版数を更新するときは、`apps/desktop/src-tauri/tauri.conf.json`、`apps/desktop/src-tauri/Cargo.toml`、`apps/desktop/src-tauri/Cargo.lock`、`apps/desktop/package.json`、およびルートの`package-lock.json`にある`apps/desktop`の項目をすべて同じ`X.Y.Z`にそろえる。
コミット前に[テスト運用の手引き](testing-operations.md#デスクトップアプリappsdesktopを変更したときの追加検査)が定めるローカル検査と`python3 scripts/release/desktop_dist.py resolve --tag desktop-vX.Y.Z`を通す。
このうち`desktop_dist.py resolve`は`Cargo.lock`を除く4ファイルの版数とタグの一致を検査し、`Cargo.lock`との整合は`cargo build --locked`および`cargo nextest run --locked`が強制する。

### 2. タグ付与前の配布ワークフロー検証と3環境での手動確認

新しいマイナー版やメジャー版のブランチを`master`へマージする前に、GitHub Actions上で`Release Minase Desktop`ワークフロー（[.github/workflows/release-desktop.yml](../../.github/workflows/release-desktop.yml)）を動かして最終配布物を検証する。
`release-desktop.yml`がすでに`master`にある通常のリリースでは、作業ブランチを指定して`workflow_dispatch`で手動実行する。
初回導入時や`release-desktop.yml`自体を変更したブランチをマージ前に確かめるときは、一時的な`release/desktop-*`ブランチへpushして起動し、確認後にその一時ブランチを削除する。
タグ以外の実行では`publish`ジョブによる下書きリリースの作成だけを抑止したまま、6系統すべての配布`.zip`の生成、別ディレクトリへの展開、`minase-desktop --self-test`による自動スモークテスト、および`SHA256SUMS.txt`の生成が走る。
`--self-test`は日本語と英語（`--lang ja`および`--lang en`）それぞれの起動、`x86_64`ランナーでの`auto`、`v2`、`v3`エンジン選択、ならびに実際のWebView上での駒SVG画像のデコードとCanvas描画を検査する。

ワークフローが生成した配布`.zip`をダウンロードし、公開前に次の3環境で一通りの動作を手動で確認する（各OSの初回起動手順は[利用者向けガイド](../user/ja/desktop-app.md#チェックサム確認とos別の初回起動手順)と同じである）。

1. Mac実機（macOS 11以降かつSafari 16.4相当以降のWebKit環境）のFinder上で外側の`.zip`を展開して`.dmg`を開き、`/Applications`などのシンボリックリンクを含まないパスへ`Minase.app`を配置したうえで、隔離属性が付いた状態からGatekeeperの許可手順を経て初回起動する。
2. Windows 10または11の`x86_64`実機で、SmartScreenの警告画面から初回起動する。あわせて、WebView2ランタイム未導入のWindows環境（仮想マシンを含む）では、ウィンドウ生成前に`MessageBoxW`の導入案内ダイアログが表示されて異常終了せずに終了することを確かめる。
3. Ubuntu 24.04相当のLinux `x86_64`環境（glibc 2.39以降、WebKitGTK 4.1導入済み）で`.zip`を`unzip`で展開した直後に、`chmod`による権限変更なしで`bin/minase-desktop`を起動する。

上記3環境すべてで、初期設定なしでの初回起動、人間対AIでの着手、自由操作、リアルタイム検討への移行、詰み探索の実行と手順再生、局面編集、正準棋譜`.json`の保存と再読込、日英切替および設定変更の再起動後の保持、ならびに効果音出力が一通り動作することを確かめる。

### 3. `desktop-vX.Y.Z`タグのpushと下書きリリースの確認

検証を終えて`master`へ統合したら、注釈付きタグ`desktop-vX.Y.Z`を作成してpushする。

```console
git tag -a desktop-v0.1.0 -m "Minase Desktop v0.1.0"
git push origin master desktop-v0.1.0
```

`desktop-v[0-9]*`タグのpushによって`release-desktop.yml`が起動し、マニフェスト版数とタグの一致検査、`verify`ジョブ、6系統の`build`ジョブ、6系統の`smoke`ジョブ、および`checksums`ジョブがすべて成功すると、`publish`ジョブがGitHubリリースの下書きを作成または更新する。
このうち`build`ジョブは、Hugging Face Hubからの標準評価ネット取得とSHA-256検証に加えて、`COPYING`、`LICENSE-MIT-minase-core`、`NOTICE.txt`、`README-DESKTOP.txt`、`THIRD-PARTY-LICENSES-DESKTOP.txt`、`THIRD-PARTY-LICENSES-ENGINE.txt`、および`THIRD-PARTY-LICENSES-NPM.txt`の用意と同梱を行う。

下書きを公開する前に、次の3点を確かめる。

1. 添付物が、6系統の`minase-desktop-vX.Y.Z-<ターゲットID>.zip`と`SHA256SUMS.txt`の計7個であること。
2. 手元のOSに合う`.zip`を1つダウンロードし、`SHA256SUMS.txt`との照合に通ったうえで展開後に起動できること。
3. 下書きの本文に、GPL第3版第6条d項に基づく対応ソースタグ`desktop-vX.Y.Z`のURL、同梱した標準評価ネットのSHA-256、およびWindows、macOS、Linuxそれぞれの展開と初回起動の要点が記載されていること。

## 評価ネットの公開手順（Hugging Face Hub）

エンジンは評価ネットを実行ファイルに埋め込まず、USIのオプション`EvalFile`または`NnModel`で指定した外部ファイルから読む（[EvalFileでのNNUE読み込みのADR](../adr/search-with-an-evalfile-nnue-and-allow-the-embedded-pst-and-fm-only-in-the-browser-session.md)）。
そのため、同じ評価形式のまま強いネットを学習できたときは、エンジンの版数を上げずにHugging Face Hub上のモデルリポジトリへネット単体を公開する（[公開先と命名のADR](../adr/host-evaluation-networks-on-hugging-face-hub-and-name-them-by-structure.md)）。

### リポジトリの構成とファイル名の規則

専用のモデルリポジトリ`stepney141/minase-nets`（`https://huggingface.co/stepney141/minase-nets`）を使い、形式ごとにディレクトリを分けて配置する。
公開ファイル名は`minase-<方式>-<構造>-<規則>-<YYYYMMDD>-<SHA256先頭8桁>.<拡張子>`の規則で付け、NNUEの拡張子は`.nnue`、AlphaZero型探索の拡張子は`.onnx`とする。
`<規則>`は、学習と評価の規則セットを小文字で書く（`jcsa`、`lishogi`など）。

#### NNUEの構造名の決まり方

NNUEの各形式と構造の仕様は[NNUEによる評価関数の構造と推論](evaluation-nnue.md#全体の構成)にある。
tatara形式のNNUEでは、`<構造>`をやねうら王の構造名に倣って`[sfnn_]<特徴>_<片側の幅>x<第1隠れ層の出力数>x<第2隠れ層の出力数>[_psqt]`の形で書く。
各部分は重みファイルの先頭にある構造記述（`Features=A(Friend)[13680->256x2],PSQT=1,Network=…`の文字列）から決まり、構造記述は`head -c 400 <ファイル> | strings | head -1`で表示できる。
一方、A型の直接出力形式（先頭4バイトが`DSA1`）は隠れ層を持たないため、構造名は`direct_a_<片側の幅>`と書く。
この形式は構造記述の文字列を持たないので、`<片側の幅>`は`DSA1`の直後にあるリトルエンディアンの32ビット符号なし整数から読み取る（幅が128なら構造名は`direct_a_128`である）。

| 要素 | 決まり方 |
|---|---|
| `sfnn_` | 2視点の出力の要素ごとの積を後段へ渡すStockfish型のネット（SFNN）に付ける。tataraのLayerStackがこれに当たり、2視点の出力を連結するSimpleには付けない。 |
| `direct_` | 第1層の出力を0〜127に切り詰めて2乗し、重みを掛けて出力へ直接足した値に、駒数で補間した線形の項を加える`DSA1`形式のネットに付ける。隠れ層がないため、特徴名と片側の幅だけを続ける。 |
| `<特徴>` | 入力特徴集合の名前を小文字にしたもの（tatara形式では`Features=`の後の名前）。A型は`a`、HalfKP_vmは`halfkpvm`である。 |
| `<片側の幅>` | tatara形式では`Features=`の`[<入力の次元>-><片側の幅>x2]`で`->`の直後にある数（`[13680->256x2]`なら`256`）、`DSA1`形式では先頭4バイトに続くリトルエンディアンの32ビット符号なし整数である。 |
| `<第1隠れ層の出力数>`と`<第2隠れ層の出力数>` | tatara形式に限り、`Network=`の式で入力側から1つ目と2つ目の`AffineTransform`（Simpleの1つ目は`AffineTransformSparseInput`）の出力数を書く。SFNNの第1隠れ層の出力数はskipに回す1つを含み、skipを除いた数で書くやねうら王（出力数16の層を15と書く）とは値が1だけ違う。 |
| `_psqt` | tatara形式の構造記述に`PSQT=1`があるネットに付ける。 |

#### リポジトリ内の配置パスと具体例

モデルリポジトリ内のパスは、次の形になる。

- `nnue/a/minase-nnue-direct_a_<片側の幅>-<規則>-<YYYYMMDD>-<SHA256先頭8桁>.nnue`（A型のNNUE、`DSA1`直接出力。片側の幅が128なら構造名は`direct_a_128`）
- `nnue/a/minase-nnue-sfnn_a_<片側の幅>x<第1隠れ層の出力数>x<第2隠れ層の出力数>_psqt-<規則>-<YYYYMMDD>-<SHA256先頭8桁>.nnue`（A型のNNUE、tatara LayerStack。片側の幅が256なら構造名は`sfnn_a_256x16x32_psqt`）
- `nnue/halfkp-vm/minase-nnue-halfkpvm_<片側の幅>x<第1隠れ層の出力数>x<第2隠れ層の出力数>-<規則>-<YYYYMMDD>-<SHA256先頭8桁>.nnue`（HalfKP_vmのNNUE、Simple。片側の幅が256なら構造名は`halfkpvm_256x32x32`）
- `zero/minase-zero-<構造>-<規則>-<YYYYMMDD>-<SHA256先頭8桁>.onnx`（AlphaZero型探索のONNXネット。例：`minase-zero-b20c256-lishogi-20261116-9a0b1c2d.onnx`）
- `README.md`（公開ネットの一覧と説明を載せるモデルカード）

具体例は`nnue/a/minase-nnue-direct_a_128-lishogi-20261215-546d2085.nnue`と`nnue/a/minase-nnue-sfnn_a_256x16x32_psqt-lishogi-20261124-41502087.nnue`である。
この命名により、単体ファイルをダウンロードしてディレクトリ階層が外れても、ファイル名だけで構造、規則セット、作成日、およびSHA-256の先頭8桁を判別でき、同日に再学習しても末尾のハッシュで衝突しない。

#### 内部保管名、識別方式、およびURLの固定

NAS（`/mnt/synology_nas/minase/nnue/nets/`など）の内部保管名は、既存の測定記録や学習スクリプトとの互換性を保つため`<64桁SHA-256>.bin`のままとし、Hugging Face Hubへ公開する段階でこの命名規則へ変換する。
エンジンはファイル名ではなくファイル全体のバイト列のSHA-256を`info string network_sha256`として報告するため、公開名を変えても照合の仕組みは変わらない（[ファイル全体のSHA-256で識別するADR](../adr/identify-nnue-networks-by-the-sha256-of-the-whole-file.md)）。

ダウンロードURLは、コミットハッシュまたはモデルリポジトリ側のタグで固定できる。
たとえば、次の形式で取得できる。

```text
https://huggingface.co/stepney141/minase-nets/resolve/<リビジョン>/nnue/a/minase-nnue-sfnn_a_256x16x32_psqt-<規則>-<YYYYMMDD>-<SHA256先頭8桁>.nnue
```

#### P型からA型への移行履歴

2026年11月25日より前は、NNUEの`<構造>`に入力特徴集合の種類だけを書き、`minase-nnue-p-<規則>-<YYYYMMDD>-<SHA256先頭8桁>.nnue`の名前で公開していた。
この名前で公開した2本は、まずモデルリポジトリのコミット`01ccc6f471e9696a37acfb3a2ac753c0add15a39`で、`<構造>`に構造記述の詳細を入れた`sfnn_p_256x16x32_psqt`の名前へ付け替えた（それより前のリビジョンを固定したURLは`minase-nnue-p-…`の名前のまま使える）。

同じ日に、入力特徴集合の名前をP型からA型へ改め、重みファイルの構造記述の名前も`P`から`A`へ変えた（[改名のADR](../adr/rename-the-p-type-input-features-to-a.md)）。
構造記述の名前が`P`のネットは`minase` 3.0.0までのエンジンだけが読むので`main`の`nnue/p/`から外しており、`minase` 3.0.0用のネットはリビジョン`01ccc6f471e9696a37acfb3a2ac753c0add15a39`の`nnue/p/`から取得できる。

同じネットを名前`A`へ変換したファイルは、モデルリポジトリのコミット`e10de30a70477a8c03d1fb951cdf664cef5c4ec1`から`nnue/a/`に置き、変換したファイルのSHA-256で名前を付けている（`<YYYYMMDD>`は変換した日ではなく変換前のネットを作った日とする）。

### モデルカード（`README.md`）の記載項目

新しいネットをアップロードしたら、モデルリポジトリの`README.md`の一覧表へ次の項目を追記する。

- リポジトリ内のパスとファイル全体のSHA-256（64桁の16進数）
- 評価形式と構造（例：`DSA1`直接出力 Aの`direct_a_128`、tatara LayerStack Aの`sfnn_a_256x16x32_psqt`、Simple HalfKP_vmの`halfkpvm_256x32x32`、Zero ONNX 20b256c）
- 対応する`minase`の版数範囲（例：`minase >= 3.0.0-alpha.1`）
- 学習と評価に使った規則セット（例：`lishogi`）
- PV-MCTS用ネットの場合は対応する`NnCpPerLogit`の値
- 強さ確認の測定記録（`docs/measurements/`または`docs/training/`）へのリンク

モデルリポジトリのファイルはすべてCC BY 4.0で配布する（[ライセンスのADR](../adr/license-evaluation-networks-under-cc-by-4-0.md)）。
モデルカード先頭のメタデータにある`license: cc-by-4.0`と本文の「License」の節は全ネットに共通なので、ネットを追加しても書き換えない。

### アップロード手順

アップロードにはHugging Faceの公式CLIである`hf`を使う（未導入の環境では`uvx --from huggingface_hub hf`でも実行できる）。
まずSHA-256を再確認し、構造名を決めて、未ログインなら認証を済ませてからアップロードする。
構造名は、tatara形式では先頭の構造記述を表示して確認し、`DSA1`形式では先頭4バイトに続くリトルエンディアンの32ビット符号なし整数から片側の幅を確認する。

```console
sha256sum /mnt/synology_nas/minase/nnue/nets/<SHA-256>.bin
# tatara形式の場合
head -c 400 /mnt/synology_nas/minase/nnue/nets/<SHA-256>.bin | strings | head -1
hf auth login
hf upload stepney141/minase-nets \
  /mnt/synology_nas/minase/nnue/nets/<SHA-256>.bin \
  nnue/a/minase-nnue-<構造>-<規則>-<YYYYMMDD>-<先頭8桁>.nnue \
  --commit-message "Add NNUE A network (<YYYY-MM-DD>, <先頭8桁>)"
```

アップロード後に返されるコミットURLからリビジョンを確認し、モデルカード`README.md`を更新して同じ方法でアップロードする。
`tools/lishogi-bot/Dockerfile`やエンジンのリリースノートから参照するときは、ファイルURLに加えてSHA-256を必ず併記し、取得側で`sha256sum`による検証を行える状態を保つ。
