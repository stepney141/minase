# 共通UI部品とブラウザ版WASMのmonorepo統合

## 先に読む要約

本マイルストーンは、これまで別リポジトリで管理していた共通のユーザーインターフェース（以下UI）部品`minase-chushogi-ui`とブラウザ内対局アプリ`minase-chushogi-wasm`を、12×12盤の大型将棋である中将棋の対局エンジン`minase`と同じ単一リポジトリ（monorepo）へ統合する。
これにより、既存のデスクトップアプリ`apps/desktop`とブラウザ版を同期して保守できる構成へ移す。
これまで手元確認に使ってきた非公開のブラウザGUI（グラフィカルユーザーインターフェース）`minase-gui`は廃止するため、画面部品を共有するアプリはデスクトップ版とブラウザ版の2つに絞られる。
TypeScriptで書かれたフロントエンドでは、ルートにJavaScriptパッケージ管理機構のnpm workspacesを設け、共通UIを`packages/chushogi-ui/`、ブラウザ版を`apps/wasm/`へ配置し、`apps/desktop/`と合わせて単一のロックファイル`package-lock.json`で依存関係を統一管理する。
ブラウザ上で動く実行形式のWebAssembly（以下WASM）へコンパイルするブラウザ版のRustコードは、エンジンと、盤面の合法手や規則を問い合わせる規則照会モジュールから成る。
これらがエンジン本体`crates/minase`や規則ライブラリ`crates/minase-core`のテストと最小対応Rust版検査へ依存を波及させないよう、デスクトップ版と同じく、Rustのビルド機構Cargoの設定ファイル`Cargo.toml`の`exclude`に置いた独立Cargoワークスペースへ分離しつつ、本体2クレート（Rustのパッケージ単位）への依存をリポジトリ内のパス依存へ切り替える。
あわせて、旧規則コード（`L0,P0,R1,E0`形式）に留まっていたブラウザ版を現行の英語規則オプション表記へ追従させ、`apps/desktop`で先行実装した自然言語による説明と標準規則からの差分色分けを備えた規則設定UIを`packages/chushogi-ui/`へ移して両アプリで共有する。
ブラウザ版の公開URLは、GitHubの静的サイト配信機能であるGitHub Pagesを用いて`minase`リポジトリから配信する`https://stepney141.net/minase/wasm/`へ移す。
旧URL`https://stepney141.net/minase-chushogi-wasm/`には新URLへ転送する静的ページを1回だけ配備し、その後、旧公開2リポジトリ（`minase-chushogi-ui`と`minase-chushogi-wasm`）を公開のままアーカイブ（読み取り専用化）、非公開の`minase-gui`を非公開のままアーカイブする。
完了条件は、旧外部リポジトリへの依存なしに共通UI、デスクトップ版、およびブラウザ版の型検査、自動テスト、およびビルドが通り、全10,368通り（4つの3択排他群と有無を選ぶ7つの修飾規則の組合せ）の規則表記におけるRustとTypeScriptの一致検査を通過することである。
さらに、デスクトップ版のOSとCPU別の6系統（Windows、macOS、Linuxそれぞれのx86_64とARM64）の配布用`.zip`生成、自動起動検査、および依存ライセンス検査、ChromeとFirefoxでのブラウザ自動対局試験と棋譜動画出力、新URLでの公開疎通確認、ならびにリポジトリのアーカイブ後における旧URLからの転送確認がすべて通ることを完了条件とする。

## 状態

本書は完了時点で凍結した記録であり、以後の変更を反映しない。現行の仕様はコードのコメントに、設計判断は[docs/adr/](../../adr/README.md)にある。

状態は完了（採用）である。2027年1月1日に起案して同日に着手し、2027年1月2日に完了した。共通UI部品を`packages/chushogi-ui/`へ、ブラウザ版を`apps/wasm/`へ統合して`master`へマージし、`https://stepney141.net/minase/wasm/`での公開、旧URLからの転送、および旧3リポジトリのアーカイブを終えた。設計判断は、[npm workspacesで管理するADR](../../adr/manage-the-shared-ui-and-both-apps-as-npm-workspaces-in-the-minase-repository.md)、[ブラウザ版のワークスペースを分離するADR](../../adr/isolate-the-browser-app-in-a-separate-cargo-workspace-under-apps-wasm-and-build-it-with-empty-rustflags.md)、[規則文字列の解析をRustだけで行うADR](../../adr/parse-free-form-rule-strings-only-in-rust-and-keep-the-shared-rule-ui-to-canonical-strings.md)、[標準評価ネットの配布情報を集約するADR](../../adr/keep-the-standard-network-metadata-in-one-json-file-shared-by-both-apps.md)、[npmのライセンスを実行時依存の閉包から集めるADR](../../adr/collect-npm-licenses-for-the-desktop-archive-from-the-runtime-dependency-closure.md)、および[ブラウザ版をGitHub Pagesから配信するADR](../../adr/serve-the-browser-app-from-the-minase-repository-pages-and-deploy-it-only-by-manual-dispatch.md)へ移した。マージ前の検査の手順は[テスト運用の手引き](../../guides/testing-operations.md#ブラウザ版appswasmを変更したときの追加検査)へ移した。

## 目的

本マイルストーンは、次の5点を達成する。

- 共通画面部品`packages/chushogi-ui/`、デスクトップアプリ`apps/desktop/`、ブラウザ対局アプリ`apps/wasm/`、およびエンジン本体`crates/`を単一リポジトリで管理し、UI改善や規則変更をデスクトップ版とブラウザ版へ1つのコミットで同時に反映できるようにする。
- ブラウザ版のエンジンと規則照会クレートの依存先を、外部パッケージ公開待ちの固定版（`minase 3.8.0`および`minase-core 0.6.1`）からリポジトリ内のパス依存へ切り替え、現行の英語規則オプション表記および最新の評価関数と探索挙動に常時追従させる。
- `apps/desktop/src/rules-ui.ts`で導入済みの、自然言語による説明とJCSA標準（日本中将棋連盟標準規則のうち千日手だけをLishogi式4回反復裁定に置き換えた構成）からの差分色分けを備えた規則設定UIを`packages/chushogi-ui/`へ移し、デスクトップ版とブラウザ版の双方で共通利用する。
- エンジン本体のCargoワークスペース、公開クレートの最小対応Rust版（MSRV：`minase-core` 1.88および`minase` 1.92）、固定局面集の探索ノード数と最善手が変わらないことを確かめる探索不変検査`bench`、および既存の継続的インテグレーション（CI）へWASMやNode.jsの依存を波及させずに分離を保つ。
- ブラウザ版の公開先を`minase`リポジトリのGitHub Pages（`https://stepney141.net/minase/wasm/`）へ一本化し、旧URL（`https://stepney141.net/minase-chushogi-wasm/`）からの転送を整えたうえで、役目を終える別リポジトリ3つをアーカイブする。

本マイルストーンはエンジン本体（`crates/minase`および`crates/minase-core`）の探索木、評価値、および合法手生成の挙動を変えない。したがって、自己対局の逐次確率比検定（SPRT）による棋力測定は行わない。

## 適用範囲

本マイルストーンで実施する作業は次のとおりである。

- ルートに`package.json`、`.node-version`（長期サポート（LTS）版のNode.js 24）、および単一の`package-lock.json`を設け、npm workspacesとして`packages/chushogi-ui`、`apps/desktop`、および`apps/wasm`を登録する。
- `minase-chushogi-ui`のコミット`dcaaf1a4`のソース、スタイルシート、駒のSVG（ベクター画像）ファイル群`pieces/ryoko_1kanji/`、ライセンス、およびテストを`packages/chushogi-ui/`へ取り込む。
- `scripts/release/desktop_dist.py`、その単体テスト`scripts/release/test_desktop_dist.py`、`.github/workflows/ci-desktop.yml`、および`.github/workflows/release-desktop.yml`をルートのnpm workspaces構成へ対応させる。特に配布用ライセンス文書の生成では、`apps/desktop`から到達する実行時依存だけを辿ってローカルworkspaceの実体からライセンス本文と駒SVGのライセンスを収録する。
- `apps/desktop/src/rules-ui.ts`にある規則データモデル、差分要約部品、および自然言語説明つき編集部品を`packages/chushogi-ui/`へ移設し、旧規則コード（`L0,P0,R1,E0`形式）用の`rules.ts`と`rule-settings-view.ts`を削除する。
- `minase-chushogi-wasm`のコミット`fc34dfb3`（旧`.node-version`を除く）を`apps/wasm/`へ取り込み、独立したCargoワークスペース（`apps/wasm/Cargo.toml`と`apps/wasm/Cargo.lock`）および`apps/wasm/rust-toolchain.toml`を構成し、ルート`Cargo.toml`の`exclude`に`"apps/wasm"`を加える。
- `apps/wasm/`のRust依存を`crates/minase`（`default-features = false`）と`crates/minase-core`のパス依存へ切り替え、共通UIのコミット差（`e51b5460`から`dcaaf1a4`まで）への追従と`crates/engine/src/lib.rs`の`LocalSessionConfig`の整合確認を行う。あわせて、`crates/rules/src/queries.rs`、フロントエンド各所の規則処理と初期規則、診断用台本`site/public/deep/*.usi`、棋譜動画出力スクリプト`scripts/replay-video.mjs`、およびブラウザ自動対局試験`scripts/e2e-play.mjs`を英語規則オプション表記と共通規則UIへ更新する。
- デスクトップ版とブラウザ版が共通で参照する標準NNUE（差分更新可能な小型ニューラルネットワーク評価関数）の配布情報を単一のJSONファイル（`apps/standard-net.json`）へ集約し、両アプリの参照箇所をすべてそこへ統一する。
- ブラウザ版のCIワークフロー（`.github/workflows/ci-wasm.yml`）とGitHub Pages配備ワークフロー（`.github/workflows/deploy-wasm.yml`）を新設し、`apps/wasm/.config/nextest.toml`とともに`scripts/ci/check_workflow_tests.py`の検査対象へ登録する。
- 作業ブランチでの検証完了後に利用者の許可を得て`master`へマージしたうえで、`deploy-wasm.yml`により新URL`https://stepney141.net/minase/wasm/`を公開して疎通を確認する。続いて旧`minase-chushogi-wasm`リポジトリの自動配備ワークフローを静的配備へ置き換えて転送ページを1回だけ配備し、旧3リポジトリをアーカイブしたうえで本リポジトリの関連文書を更新する。

次の項目は本マイルストーンの対象外とする。

- オンライン対局サイトlishogi向けBot（`tools/lishogi-bot/`）の英語規則オプション追従と配備の更新は、本統合とは独立した残作業として扱う。
- ブラウザ版への新機能追加（詰み探索画面、分岐棋譜編集、AI対AI対局など）は行わず、現行のブラウザ版機能（人間対AI対局、局面編集、棋譜と局面解析、診断3ページ、棋譜動画出力）を新基盤と新規則UIへ欠損なく移すことに絞る。
- 旧リポジトリのGitコミット履歴を`git subtree`や履歴マージで本リポジトリへ合流させることは行わない。理由は「設計判断」節に記す。
- 凍結済みの過去設計書（`docs/plans/archived/english-rule-options.md`、`docs/plans/archived/browser-wasm-app.md`など）の本文書き換え、および設計書中の移植元を示す歴史的な`minase-gui`言及の削除は行わない。

## 依存関係

既存の基盤と設計判断（Architecture Decision Record、以下ADR）のうち、本マイルストーンが前提とし、または更新する関係は次のとおりである。

- 独立Cargoワークスペース分離の原則は[デスクトップアプリを独立したCargoワークスペースに分離するADR](../../adr/isolate-the-desktop-app-in-a-separate-cargo-workspace-under-apps-desktop.md)に従い、WASMワークスペースにも同じ分離と`RUSTFLAGS`明示の原則を適用する。本マイルストーン完了時に、同ADRを補足するか2アプリ共通のADRへ更新する。
- ホスト依存機能の分離は[ホスト依存機能をnativeに分離するADR](../../adr/gate-host-dependent-code-behind-the-default-native-feature.md)に従い、`apps/wasm/crates/engine`は`default-features = false`で`crates/minase`に依存する。
- 英語規則オプションと差分指定の仕様は、[競技規則書](../../rules/chu-shogi.md)第20版、[規則セットの解析を1つの解析器へ統一したADR](../../adr/accept-rule-sets-as-option-lists-preset-diffs-or-rule-files-through-one-parser.md)、および現行の`crates/minase-core/src/rules/`を正とする。
- デスクトップアプリの配布統括計画[desktop-distribution.md](../desktop-distribution.md)および後続の[トラック3：棋譜編集・検討・解析・対局操作の充実](../desktop-app-study-and-play.md)は、これまで共通UIを別リポジトリの40桁コミットハッシュ（SHA）で固定する前提で書かれている。本マイルストーンをトラック3より先に完了することで、トラック3以降のUI部品追加を単一リポジトリ内で完結できる。
- 従う教訓は、[外部入力でパニックしない](../../lessons/no-panic-on-external-input.md)、[エラーを文字列へ失わない](../../lessons/typed-errors-over-strings.md)、[最小対応版は実際のツールチェーンで検査する](../../lessons/verify-msrv-with-toolchain.md)、[テストは判断のある段で、その段の入力で検査する](../../lessons/test-each-decision-at-the-stage-that-makes-it.md)、および[移動だけの再編は出力と試験名の一致で確かめる](../../lessons/verify-move-only-reorganization.md)である。

## 設計判断

次の表に、採る方式と棄却した代案およびその根拠をまとめる。
「利用者の決定」と記した項目が利用者の確定した決定事項であり、それ以外はコード調査と実機検証に基づく設計判断である。

| 項目 | 採る方式と理由 | 棄却した代案と理由 |
|---|---|---|
| 共通UIとブラウザ版の完全monorepo化および`minase-gui`の廃止（利用者の決定、2027年1月1日） | `packages/chushogi-ui/`、`apps/desktop/`、および`apps/wasm/`を`minase`リポジトリへ集約し、デスクトップ版とブラウザ版を共通UIとエンジン本体ごと1リポジトリで同期保守する。開発用の非公開ブラウザGUIである`minase-gui`は、非公開のままアーカイブして廃止する。 | 共通UIだけを`minase`へ取り込みブラウザ版を別リポジトリに残す案は、npmのGit依存がリポジトリルートの`package.json`を要求するためサブディレクトリの共通UIを直接参照できず、npmレジストリ公開や手動同期の負荷を生むため採らない。共通UIを別リポジトリに残す案は、両アプリのUI改修のたびに複数リポジトリのコミットとSHA更新の往復が発生するため採らない。 |
| ブラウザ版の公開URLを`https://stepney141.net/minase/wasm/`へ移行し、旧リポジトリへ転送ページを置いてアーカイブする（利用者の決定、2027年1月1日） | `minase`リポジトリ自身のGitHub Pagesへ`wasm/`サブディレクトリを配置して`https://stepney141.net/minase/wasm/`で配信し、`/minase/`トップには`/minase/wasm/`へのリンクを載せた静的な案内ページを置く。旧`minase-chushogi-wasm`リポジトリには、新URLへサブパス、クエリ、およびフラグメントを引き継いで転送する静的なページを1回だけ配備してから公開アーカイブする。これにより配備専用リポジトリやリポジトリ間認証トークンが不要になり、管理対象が`minase` 1本に収まる。 | 旧URL`https://stepney141.net/minase-chushogi-wasm/`を維持する案や`/minase-wasm/`を使う案は、GitHub Pagesプロジェクトサイトのパスがリポジトリ名に固定される。配備専用リポジトリやユーザーサイトリポジトリへの自動配備、または前段プロキシが別途必要となり運用が複雑化するため、利用者の決定により採らない。 |
| ブラウザ版の`minase`と`minase-core`をパス依存へ切り替え、英語規則オプションと新規則UIへ同時追従する（利用者の決定、2027年1月1日） | `apps/wasm/Cargo.toml`から`../../crates/minase`（`default-features = false`）と`../../crates/minase-core`をパス依存で参照し、取り込みと同時に英語規則オプションおよび自然言語説明と差分色分けつきの新規則UIへ統一する。 | crates.ioの固定版（`3.8.0`と`0.6.1`）のまま移植してから後から追従する案は、旧規則コード（`L0,P0,R1,E0`）用のUI部品とテストを新リポジトリへ一度持ち込んで直後に捨てる二度手間になるため採らない。 |
| ルートのnpm workspaces構成とNode.js 24 LTSへの統一 | ルートに`package.json`、`.node-version`（24）、および単一の`package-lock.json`を置き、`packages/chushogi-ui`、`apps/desktop`、`apps/wasm`をworkspacesとする。`@stepney141/minase-chushogi-ui`のパッケージ名と、バンドラ（Vite）が直接コンパイルできるTypeScriptソースをそのまま公開する`exports`は維持し、Node.jsはデスクトップ版と共通UIの基準である長期サポート（LTS）版のNode.js 24（`>=24.0.0`）へ統一する。3つの既存`package-lock.json`の全依存パッケージの`engines.node`を照合し、Node.js 24を満たさないのは旧ブラウザ版自身の`25.8.2`固定宣言だけであることを確認済みである。 | 3パッケージそれぞれに独立した`package-lock.json`を残す案は、`file:`依存やシンボリックリンクの扱いがOS間で不安定になり、CIと配布ビルドで依存ツリーの重複と不整合を招くため採らない。Node.js 25系へ上げる案は、デスクトップアプリのワークスペース分離ADRが定めるNode.js 24 LTSの前提から外れるため採らない。 |
| `apps/wasm`の独立Cargoワークスペース分離とビルド時の`RUSTFLAGS=""`明示 | ルート`Cargo.toml`の`exclude`に`"apps/wasm"`を加え、`apps/wasm/Cargo.toml`に独立した`[workspace]`と`apps/wasm/Cargo.lock`、`apps/wasm/rust-toolchain.toml`（旧ブラウザ版と同じ`1.100.0`と`wasm32-unknown-unknown`）を置く。親の`.cargo/config.toml`が指定する`-C target-cpu=native`と`-C llvm-args=-inline-threshold=1000`の継承を防ぐため、WASMビルドコマンド（通常用、調整用、および規則照会）とCIのすべてで`CARGO_ENCODED_RUSTFLAGS`未設定を検査したうえで`RUSTFLAGS=""`を明示する。 | ルートの仮想ワークスペースの`members`へWASMクレートを加える案は、`wasm-bindgen`依存と`rust-toolchain.toml`がエンジン本体のMSRV検査（1.88と1.92）や通常のCIへ波及するため採らない。`apps/wasm/.cargo/config.toml`に`[target.wasm32-unknown-unknown] rustflags = []`を置く案は、Cargo 1.100.0および1.101.0での実機検証により空配列が未指定扱いとなって親の`build.rustflags`がそのまま流入することを確認したため採らない。また`inline-threshold=1000`をWASMへ無検証で付与する案は、旧公開ビルドにない条件変更となりバイナリサイズや探索応答へ影響し得るため本マイルストーンでは採らない。 |
| 規則文字列の自由入力解析はRustを唯一の正とし、TypeScript共通UIは正準文字列と編集部品に徹する | 差分指定（`lishogi+exhaustion:none`や`no-`否定など）や大小文字混在を含む規則文字列の解析は`minase_core::Rules::from_str`を唯一の正とする。デスクトップ版は既存のRustバックエンド経由、ブラウザ版は`minase-wasm-rules`に追加する`canonicalize_rules`関数経由で正準化する。画面やアプリ内部の同期処理では常に正準化済みの完全指定文字列を保持し、TypeScriptの共通UI（`packages/chushogi-ui/src/rules.ts`）は正準文字列と`RuleSelection`の相互変換、3プリセット展開、および差分記述だけを担う。`apps/wasm`の自動テストでは規則照会WASMを呼び、全10,368通りの規則セットについて重複なく10,368種類の正準文字列が生成されRustの`Display for Rules`と完全一致することを照合する。 | TypeScript側にも差分指定、否定、重複、および競合の完全なパーサを二重実装する案は、RustとTypeScriptの双方で解析規則を保守し続ける負担を生み、将来の規則拡張時に判定の食い違いを招きやすいため採らない。逆にアプリ内部の同期比較箇所まで一律に非同期のWASM呼び出しへ置き換える案は、対局開始、再戦、および解析の制御を不要に複雑化させるため採らない。 |
| 共通規則UIの責務分割（枠と確定方針は各アプリが持つ） | `packages/chushogi-ui/`は規則データモデル（`rules.ts`）、コンパクトな差分要約（`rule-summary.ts`）、および自然言語説明、4カテゴリタブ、差分プレビューつきの編集部品（`rule-settings-view.ts`）を提供する。ダイアログの開閉、適用と取消の一括確定（デスクトップ版）、詳細設定ダイアログ内への埋め込みと棋譜再検証（ブラウザ版）、および対局中の無効化時にダイアログを閉じるか閲覧のみ許すかは各アプリ側で制御する。旧`minase-gui`専用の`hachuLocked`（外部エンジンHaChu接続時の規則固定）と到達不能な「未選択」状態は削除する。 | 共通部品へ`mode: "desktop" \| "wasm"`のような分岐フラグやモーダル枠まで抱え込む案は、デスクトップ版の棋譜破棄確認やブラウザ版の入れ子モーダル回避と衝突し、不要な複雑さを増やすため採らない。 |
| デスクトップ配布のnpmライセンス収集を依存閉包の探索へ改める | `scripts/release/desktop_dist.py`の`generate_npm_third_party_licenses`を、ルートの`package-lock.json`から`apps/desktop`の`dependencies`を起点に到達する実行時依存（共通UIの`peerDependencies`と入れ子`node_modules`の解決を含む）だけを辿る方式へ改める。workspaceの`link: true`項目は`resolved`が指す実体ディレクトリ（`packages/chushogi-ui`）を辿って`LICENSE`および`pieces/ryoko_1kanji/LICENSE.md`を読み取る。`resolve_desktop_release`はルートロックファイルの`packages["apps/desktop"].version`を照合する。 | ルートロックファイル内の`dev`でない全パッケージを無差別に列挙する現行方式のまま残す案は、workspaceエントリと`link: true`項目に`license`や`version`がなくエラーになり、将来`apps/wasm`専用の実行時依存が加わった際にもデスクトップ配布物へ混入するため採らない。 |
| 標準評価ネットの配布情報を1ファイルへ集約する | デスクトップ版とブラウザ版が参照する標準NNUEネットの情報を、リポジトリ名やリビジョンなどの構成要素だけを保持する`apps/standard-net.json` 1ファイルへ集約し、ダウンロードURLは構成要素から導出する。ネット本体はGitに含めず、ビルド時の取得とバイト長およびSHA-256照合、ならびにブラウザ配信時の`${sha256}.nnue`配置を維持する。 | 従来どおりデスクトップ側の`build.rs`、`bundle.rs`、`desktop_dist.py`とブラウザ側の`net.json`に重複定義を残す案は、評価ネット差し替え時の更新漏れと不整合の原因になるため採らない。`standard-net.json`内に構成要素と完全URLを二重に持つ案も内部不整合を招くため採らない。 |
| 初回配備は`master`マージ後に実施し、配備トリガーは明示的手動実行（`workflow_dispatch`）とする | GitHub Actionsの`workflow_dispatch`と`github-pages`環境は既定ブランチ（`master`）を前提とするため、フェーズ3の検証完了後に利用者の許可を得て`master`へマージしてから`deploy-wasm.yml`を手動起動して公開する。以降の更新も、未公開エンジン版（現行`4.0.0-alpha.1`など）を含む実験コミットが意図せず公開されるのを防ぐため、利用者が公開するコミットを選んで`master`上で手動起動する。 | 作業ブランチから直接`deploy-wasm.yml`を起動する前提を置く案は、既定ブランチにワークフローがない初回には実行できず、ブランチ削除で画面のクレジット表示にある`tree/<SHA>`リンクも切れるため採らない。`master`へのpushごとに自動配備する案も、開発途中の変更が即座に公開サイトへ反映されるため採らない。 |
| 旧リポジトリの履歴は取り込まず固定コミットからの複製とする | 共通UI（`dcaaf1a4`）とブラウザ版（`fc34dfb3`）はファイル一式を複製して取り込み、移行コミットの本文に元リポジトリ名と40桁SHAを記録する。過去の履歴は公開アーカイブされた旧リポジトリで引き続き参照できる。 | `git subtree`等で履歴を合流させる案は、無関係なコミット規約や過去の旧規則コード履歴が`minase`のコミット履歴検査（`check_bench_unchanged.py`等）と混ざるおそれがあり、利点が乏しいため採らない。 |

## 各論

### 用語と数値の根拠

本文で用いる主な用語と数値の根拠を次の表にまとめる。

| 語・数値 | 意味および根拠 |
|---|---|
| `crates/minase`、`crates/minase-core`、`crates/minase-trainer` | `crates/minase-core`は盤面、合法手生成、および規則セットを担うMITライセンスのライブラリ（MSRV 1.88）、`crates/minase`は探索部、評価関数、およびUSI（将棋エンジン通信プロトコル）通信を担うGPL-3.0-or-laterのエンジン本体（MSRV 1.92）、`crates/minase-trainer`は評価関数を学習する内部専用クレートである。 |
| `Tauri v2` | RustバックエンドとOS標準のWebView（ブラウザ描画部品）を組み合わせてデスクトップアプリを構築する基盤である。`apps/desktop/src-tauri/`はMSRV 1.97を要するため独立ワークスペースとしている。 |
| `minase-gui` | 手元やDocker環境でエンジン動作を確認するために使っていた非公開のブラウザGUIである。一般向けの`apps/desktop`が整備されたため廃止する。 |
| `ryoko_1kanji` | 盤面で使う中将棋の1文字漢字駒のSVG（ベクター画像）一式である。CC-BY-SA-4.0で提供されており、配布物には`pieces/ryoko_1kanji/LICENSE.md`の同梱が必須である。 |
| `JSPI`（JavaScript Promise Integration） | ブラウザのWebAssembly実行を一時中断してJavaScriptのイベントループへ制御を戻す仕組みである。ブラウザ版では探索中に停止命令`stop`や先読み的中通知`ponderhit`を受け取るために使い、非対応ブラウザでは`no-jspi`試験の対象となる専用案内画面を表示する。 |
| `NNUE`と`PST＋FM` | いずれも中将棋局面の評価関数である。`NNUE`は外部ファイルから読み込む小型ニューラルネットワーク、`PST＋FM`（駒位置表と2駒関係補正）は`embedded-pst-search`フィーチャでWASM内へ軽量に埋め込んで外部ネット取得なしに動かせる補助評価関数である。 |
| `3種WASM`（通常用、調整用、および規則照会） | `apps/wasm/crates/engine`から通常対局用と探索係数調整用（`tuning`フィーチャつき）の2種、`apps/wasm/crates/rules`から合法手移動先と開始局面検証を担う規則照会用1種の計3つのWASMモジュールを生成する。エンジンWASMは深い再帰探索でのスタック溢れを防ぐため、旧ブラウザ版の`build.rs`から8 MiBのスタックサイズ指定を引き継ぐ。 |
| `診断3ページ`（`script/`、`deep/`、`preview/`）と`replay/` | 旧ブラウザ版から引き継ぐ検証用および補助用のページである。`script/`は時刻つきUSI台本で`stop`応答遅延、`ponderhit`の応答締切、およびWASM線形メモリを測り、`deep/`は調整用WASMで深さ19まで探索して深い再帰中の制御返却を確認し、`preview/`は9,998手棋譜の局面照会による画面スレッド占有時間を測る。`replay/`は開発サーバー経由でChromeと`ffmpeg`を使い棋譜動画（GIF/MP4）を出力する機能であり、公開ビルドには含めない。 |
| `全10,368通り`と`19項目` | 中将棋の対局規則は、獅子、成り、反復、および終局の4つの3択排他群（各3選択肢、計12選択肢）と、有無を選ぶ7つの修飾規則から成るため、有効な組合せ総数は`3^4 × 2^7 = 10,368`通り、画面に説明文を並べる個別項目数は`12 + 7 = 19`項目となる。 |
| `正準文字列`と`差分指定` | 規則セットは、4つの排他群と有効な修飾規則を競技規則書第33条の正準順で`+`連結した小文字の完全指定文字列（例：`lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard`）を正準文字列とする。`JCSA`、`lishogi`、`hachu`の3プリセット名単独、およびプリセットから変更点だけを`+`や`no-`で続ける表記（例：`lishogi+exhaustion:none`、`lishogi+no-royal-capture-only`）を差分指定と呼ぶ。 |
| `デスクトップ配布6系統`と`スモーク` | Windows、macOS、Linuxそれぞれについてx86_64とARM64の計6種類の配布用`.zip`を作成する。`スモーク`は各`.zip`を展開した実バイナリを`--self-test`で起動し、日英のWebView描画とエンジンとの初期通信（ハンドシェイク）が通ることを確かめる自動検査である。 |
| `nextest`の`60s`と`terminate-after = 2` | Rustのテスト実行器`cargo-nextest`のタイムアウト規約であり、1テスト60秒で遅延警告を出し、2周期目（120秒）で強制打ち切りとする既存リポジトリ共通の上限である。 |

### ディレクトリ構成とnpm workspaces

統合後のリポジトリ構成は次のとおりとする。

```text
minase/
├── Cargo.toml                  # exclude に "apps/desktop", "apps/wasm"
├── Cargo.lock
├── package.json                # workspaces: ["packages/chushogi-ui", "apps/desktop", "apps/wasm"]
├── package-lock.json           # 単一の npm ロックファイル
├── .node-version               # 24
├── crates/                     # minase, minase-core, minase-trainer（変更なし）
├── packages/
│   └── chushogi-ui/            # @stepney141/minase-chushogi-ui（旧 minase-chushogi-ui）
│       ├── package.json        # version: "0.0.0"（private な内部 workspace パッケージ）
│       ├── src/                # rules.ts, rule-summary.ts, rule-settings-view.ts ほか
│       ├── styles/styles.css
│       ├── pieces/ryoko_1kanji/
│       ├── test/
│       └── LICENSE
└── apps/
    ├── standard-net.json       # デスクトップ版・ブラウザ版共通の標準NNUE配布情報
    ├── desktop/                # Tauri v2 デスクトップアプリ（既存）
    └── wasm/                   # ブラウザ対局アプリ（旧 minase-chushogi-wasm）
        ├── package.json
        ├── Cargo.toml          # 独立 [workspace]（crates/engine, crates/rules）
        ├── Cargo.lock
        ├── rust-toolchain.toml # 1.100.0 + wasm32-unknown-unknown
        ├── .config/nextest.toml
        ├── crates/
        ├── site/
        ├── scripts/
        └── vite.config.ts      # base: "/minase/wasm/"
```

`@stepney141/minase-chushogi-ui`は外部公開しない内部workspaceパッケージであるため版数を`0.0.0`のままとし、`apps/desktop/package.json`と`apps/wasm/package.json`から`"@stepney141/minase-chushogi-ui": "0.0.0"`で参照する。
`apps/desktop`と`apps/wasm`の双方がバンドラ（Vite）で`packages/chushogi-ui`のTypeScriptソースとCSSを直接コンパイルできるため、既存の`exports`（`rule-summary.ts`を追加）を維持し、共通UI専用の事前ビルド工程は設けない。
ルートの`package-lock.json`を初めて生成するときは、npmが既存のローカル`node_modules`から実行中のOS向けの任意依存だけを読み取って他OS向けの項目（`@tauri-apps/cli`やrolldownのネイティブ部品）を落とす現象を防ぐため、`node_modules`を削除したクリーンな状態から生成する。生成後は、`release-desktop.yml`および`ci-desktop.yml`の全6ランナーで`npm ci`を実行して検証する。

`.gitignore`には全workspace配下を含む`node_modules/`に加えて、`/apps/wasm/target/`、`/apps/wasm/site/dist/`、`/apps/wasm/site/public/nets/`、`/apps/wasm/site/wasm/`、および`/apps/wasm/crates/engine/web/wasm/`を追加する。これにより`scripts/ci/check_doc_links.py`（`git ls-files --exclude-standard`で走査）や`check_research_archive.py`が依存パッケージやビルド生成物を誤走査しない。なお、旧ブラウザ版の`.node-version`（`25.8.2`）は取り込まない。

### デスクトップ配布ライセンス収集と版数照合の改修

ルートのnpm workspaces化に合わせて、`scripts/release/desktop_dist.py`の次の3関数を更新する。

1. `resolve_desktop_release`：`apps/desktop/package-lock.json`の代わりにルート`package-lock.json`の`packages["apps/desktop"]["version"]`を読み、`apps/desktop/src-tauri/tauri.conf.json`、`apps/desktop/src-tauri/Cargo.toml`、および`apps/desktop/package.json`との一致を検査する。
2. `generate_npm_third_party_licenses`：ルート`package-lock.json`の`packages["apps/desktop"]`を起点に、`dependencies`および共通UIが宣言する`peerDependencies`（`chart.js`と`shogiground`）の実行時依存閉包だけを辿る。各依存先の解決では、まず参照元パッケージ配下の入れ子`node_modules/<名前>`を調べ、なければ親階層へ遡ってルートの`node_modules/<名前>`を解決する。`link: true`のエントリは`resolved`フィールドが指す実体ディレクトリ（`packages/chushogi-ui`）を辿って`LICENSE`および`pieces/ryoko_1kanji/LICENSE.md`を読み取る。実行時閉包に`optionalDependencies`が現れた場合は、現行のデスクトップ実行時依存に含まれない想定外の依存として明示的にエラーで失敗させる（fail fast）。
   移行直後のデスクトップ実行時依存閉包は、直接依存の`@stepney141/minase-chushogi-ui`、`@tauri-apps/api`、`chart.js`、`shogiground`と、`chart.js`の推移的依存である`@kurkle/color`の計5パッケージ（および駒SVGライセンス本文）である。`ci.yml`のPythonジョブは`npm ci`を実行しないため、`scripts/release/test_desktop_dist.py`では「実ロックファイル上の閉包とSPDX（ソフトウェアライセンスの標準識別形式）ライセンス式の検査（`node_modules`不要）」と「合成ツリーによるworkspaceリンク、入れ子依存、同名異版、WASM専用依存除外、`optionalDependencies`拒否、およびライセンス欠落拒否の検査」を分離し、実ファイル本文の収録確認は`npm ci`後の配布ビルド検証で行う。
3. `build_desktop_archive`：依存導入をルートの`npm ci`、フロントエンドビルドを`npm run build --workspace apps/desktop`へ改め、ロックファイルと`node_modules`の参照先をリポジトリルートにする。

`apps/desktop/src-tauri/tauri.conf.json`の`beforeDevCommand`、`beforeBuildCommand`、および`frontendDist`は`apps/desktop`基準の相対指定のまま維持する。

### Cargoワークスペース境界とCIおよびリリースの整合

`apps/wasm/Cargo.toml`は`publish = false`の独立した仮想ワークスペースとし、メンバーに`crates/engine`と`crates/rules`を置く。
`[workspace.dependencies]`で`minase = { path = "../../crates/minase", default-features = false }`および`minase-core = { path = "../../crates/minase-core" }`を指定し、`crates/engine`では`target_arch = "wasm32"`のときだけ`features = ["embedded-pst-search"]`を付与する。これは、ネイティブ環境では`crates/engine/src/lib.rs`全体が`#![cfg(target_arch = "wasm32")]`で無効化されており、WASMビルド時だけ埋め込みPST＋FM評価を有効にする既存設計を踏襲するためである。`crates/engine/build.rs`の8 MiBスタック指定もそのまま維持する。

親の`.cargo/config.toml`にある`rustflags = ["-C", "target-cpu=native", "-C", "llvm-args=-inline-threshold=1000"]`を確実に無効化するため、WASMビルドを実行するスクリプト（`apps/wasm/scripts/build-wasm.mjs`等へ切り出し`package.json`の`build:wasm`から呼ぶ）およびCI（`ci-wasm.yml`と`deploy-wasm.yml`）のすべてで次を強制する。

1. `CARGO_ENCODED_RUSTFLAGS`が環境変数に定義されていたら（空文字列を含む）即座にエラーで終了する。
2. `RUSTFLAGS=""`を明示して`cargo build --locked --release --target wasm32-unknown-unknown`（通常用、調整用、および規則照会）を実行する。
3. 作業ディレクトリを`apps/wasm`にして実行し、`apps/wasm/rust-toolchain.toml`（`1.100.0`と`wasm32-unknown-unknown`）がrustupにより確実に選ばれるようにする。

`apps/wasm/crates/rules/src/lib.rs`にある`#[cfg(any(target_arch = "wasm32", test))] mod queries;`は、リポジトリの規約（本番モジュールに`test` cfgを混ぜない方針）に合わせて`mod queries;`を無条件モジュールとし、WASM向けの`wasm_bindgen`公開関数群だけを`#[cfg(target_arch = "wasm32")]`、単体テストだけを`#[cfg(test)] mod tests;`へ整理する。ホスト側の通常ビルドで`queries`に対する`dead_code`警告が出ないよう、ネイティブ側からは公開モジュールとするか、`cargo clippy --target wasm32-unknown-unknown`と`--tests`で検査する形にして整合させる。なお、`scripts/ci/check_cfg_test.py`の現行走査範囲はルートの`crates/`のみであり、本マイルストーンでは走査範囲を変えず、`apps/wasm`側も同規約を満たす形に整える。

WASM用のRustテストでは、`apps/wasm/.config/nextest.toml`（`period = "60s"`、`terminate-after = 2`）を配置し、`ci-wasm.yml`および`deploy-wasm.yml`で`cargo nextest run --locked --workspace --manifest-path apps/wasm/Cargo.toml`（または`working-directory: apps/wasm`と`apps/wasm/Cargo.toml`の組み合わせ）を実行する。あわせて`scripts/ci/check_workflow_tests.py`を拡張し、ジョブまたはステップの`working-directory`と`--manifest-path`の双方を解釈してWASM向け必須ランナー（`apps/wasm/Cargo.toml`に対する`cargo nextest run`）、正の`timeout-minutes`、および`apps/wasm/.config/nextest.toml`を検証できるようにする。`wasm-bindgen-cli`の版数は`0.2.130`に固定し、`apps/wasm/Cargo.toml`の`wasm-bindgen = "=0.2.130"`と揃える。

`crates/minase`または`crates/minase-core`の版数や依存関係を変えた場合、除外ワークスペースの`apps/desktop/src-tauri/Cargo.lock`と`apps/wasm/Cargo.lock`が古くなり`--locked`ビルドが失敗し得るため、`docs/guides/testing-operations.md`（マージ前の検査）と`docs/guides/release.md`（本体リリース手順）の双方へ2つの子ワークスペースの`Cargo.lock`更新と`--locked`確認を加える。

### 共通規則UIのAPI設計とRust照合

`packages/chushogi-ui/src/`の規則関連モジュールは次の3ファイルへ整理し、`packages/chushogi-ui/package.json`の`exports`に`./rule-summary`を追加したうえで、旧規則コード用の`rules.ts`および`rule-settings-view.ts`（`hachuLocked`と未選択状態を含む）を削除する。

- `rules.ts`：`RulePresetName`（`JCSA`、`lishogi`、`hachu`）、各排他群と7修飾規則の型、日英の名称、短いチップ名、1〜2文の説明文、用語補足、`applyRulePreset`、`parseCanonicalRules`、`formatRulesExpression`、`matchingPreset`、および`describeRuleDifferences`を提供する。
- `rule-summary.ts`：確定済み`RuleSelection`からプリセット名ピルとJCSA標準との差分チップ列を描画する軽量要約部品を提供する。
- `rule-settings-view.ts`：3枚のプリセットカード、差分プレビュー、折りたたみ式の正準表記（任意のコピーコールバックつき）、状態バッジつきの4カテゴリタブ（獅子、成り、反復、終局）、およびカード形式の選択肢とチェックボックスから成る編集部品`createRuleEditor`を提供する。DOM IDとラジオボタンの`name`にはインスタンス単位の一意な接頭辞を付けて複数配置時の衝突を防ぐ。

両アプリの利用形態の差はアプリ側の薄い枠で吸収し、同期処理と非同期処理の境界を明確にする。

- **デスクトップ版（`apps/desktop/src/rules-ui.ts`）**：サイドバーに`rule-summary.ts`と「変更…」ボタンを置き、モーダル`<dialog>`内に`createRuleEditor`を収める。ダイアログ内の操作は下書き状態のみを更新し、「適用」押下時にダイアログを閉じてからバックエンドへ通知する。確定値は常にRustバックエンドのスナップショットと一致させ、対局開始時の無効化では開いているダイアログを閉じる。
- **ブラウザ版（`apps/wasm/`）**：既存の詳細設定`<dialog>`（`site/shared/settings-panel.ts`）内に`createRuleEditor`を直接配置してモーダルの入れ子を避け、変更通知を既存の設定更新および開始局面と棋譜の再検証へ渡す。対局中の無効化では入力のみを止め、タブ切替による閲覧は引き続き可能にする。
- **ブラウザ版内の旧パーサ呼び出しの整理**：旧ブラウザ版で同期的に`parseRuleSet`と`serializeRuleSet`を呼んでいるのは、`site/human-vs-ai/page.ts`（対局開始、局面編集、再戦時の規則比較）、`site/shared/game.ts`（対局と解析の規則正準化）、および`site/shared/state.ts`（設定値の検証）の3ファイルである。これらはいずれも画面内部で保持する完全指定の正準文字列を扱う経路であるため、同期関数の`parseCanonicalRules`と`formatRulesExpression`へ置き換える。初期規則やテスト定数（`site/main.ts`、`site/preview/main.ts`、`site/test/fixed-usi-engine.ts`、`crates/rules/src/queries/tests.rs`）もすべて英語の正準文字列へ改める。
- **自由入力と全10,368通り照合のRust境界**：自由な規則文字列（プリセット名、差分指定、`no-`否定など）を受け付ける入口は開発用動画出力コマンドラインツール（CLI、`scripts/replay-video.mjs`の`--rules`引数）のみであり、規則照会WASM（`apps/wasm/crates/rules`）に追加する`canonicalize_rules(input: &str) -> Result<String, JsError>`で正準化する。さらにTypeScript単体テスト実行器のVitestから同WASMを呼び、全10,368通り（`3^4 × 2^7`）の`RuleSelection`について、TypeScriptが生成する正準文字列が重複なく10,368種類存在し、`parseCanonicalRules`で往復一致し、かつRustの`canonicalize_rules`の不動点になること、および競技規則書第33条から独立に定めた3プリセットの期待値と一致することを自動検証する。

### ブラウザ版の移植、標準評価ネット、およびクレジット表示

`apps/standard-net.json`のスキーマは構成要素のみとし、ダウンロードURLは構成要素から導出する。

```json
{
  "hf_repo": "stepney141/minase-nets",
  "hf_revision": "c26d6297bfec48871bbba835caf912d7fa35216d",
  "hf_path": "nnue/a/minase-nnue-direct_a_128-lishogi-20261215-546d2085.nnue",
  "filename": "minase-nnue-direct_a_128-lishogi-20261215-546d2085.nnue",
  "bytes": 1811602,
  "sha256": "546d2085eeadd7bf54f4e2d3dbe777cdbf6e77698ce3187377b17a2cf3f483c7"
}
```

この単一ファイルを読む対象は、デスクトップ側とブラウザ側の次の全箇所とし、旧`net.json`は削除する。

- デスクトップ側：`apps/desktop/src-tauri/build.rs`（`cargo:rerun-if-changed=../../standard-net.json`と`build-dependencies`への`serde_json`追加により全定数と`MINASE_NET_SIZE_BYTES`を環境変数へ展開）、`apps/desktop/src-tauri/src/bundle.rs`（`STANDARD_NET_SIZE_BYTES`の直書きを環境変数参照へ変更）、および`scripts/release/desktop_dist.py`。
- ブラウザ側：`apps/wasm/scripts/fetch-net.mjs`、`apps/wasm/site/main.ts`、`apps/wasm/site/engine.worker.ts`、`apps/wasm/site/diagnostic-page.ts`、`apps/wasm/site/script/main.ts`、および`apps/wasm/scripts/e2e-play.mjs`。

ブラウザ配信時の配置名`nets/${sha256}.nnue`と、取得時および実行時のサイズとSHA-256検証はそのまま維持し、失敗時のフォールバックは行わない。

`apps/wasm/vite.config.ts`と`apps/wasm/site/main.ts`は次のとおり改める。

- `base`を`"/minase/wasm/"`とし、出力先を`apps/wasm/site/dist/`とする。既存の4公開ページ（トップ、`script/`、`deep/`、`preview/`）を維持し、`replay/`は引き続き公開ビルドから除外する。
- 旧`vite.config.ts`の`=3.8.0`正規表現抽出と共通UIコミット抽出を廃止し、定義定数を`__APP_REVISION__`（`minase`のコミットSHA）と`__MINASE_VERSION__`（`crates/minase/Cargo.toml`の版数）へ統一する。
- 画面のクレジット表示のソースリンクは、ディレクトリに`https://github.com/stepney141/minase/tree/${__APP_REVISION__}/<パス>`（`apps/wasm`、`packages/chushogi-ui`、`crates/minase`、`crates/minase-core`）、GPL本文に`https://github.com/stepney141/minase/blob/${__APP_REVISION__}/crates/minase/COPYING`を用いる。未公開のエンジン版も配備するため、公開タグおよびcrates.ioへのリンク要件（旧`site/main.ts`と`scripts/e2e-play.mjs`）は廃止する。
- `chart.js`と`@kurkle/color`は`LICENSE.md`も`package.json`も`exports`に公開していないため、`vite.config.ts`のビルド時処理で`chart.js`の公開エントリポイントを解決し、親ディレクトリへ遡って`package.json`のあるパッケージルートから`LICENSE.md`を読み込む。`@kurkle/color`も解決済み`chart.js`を起点に同様に解決してライセンス本文を供給する。`site/licenses/minase-core.txt`の複製は廃止し、`crates/minase-core/LICENSE-MIT`を直接参照する。
- 共通UIのコミット差（`e51b5460`から`dcaaf1a4`まで）と`crates/engine/src/lib.rs`の`LocalSessionConfig`の整合を確認したうえで、`site/public/deep/*.usi`の`RuleSet`、`scripts/replay-video.mjs`、`scripts/e2e-play.mjs`、および`site/`配下のテストを英語規則オプションと新URL`/minase/wasm/`へ更新する。

### GitHub Pages配備と旧リポジトリの転送およびアーカイブ

`minase`リポジトリのGitHub Pages公開アーティファクトは、次の構成で組み立てて`actions/upload-pages-artifact`および`actions/deploy-pages`（`permissions: { pages: write, id-token: write }`、`environment: github-pages`、`needs: build`）で配備する。

```text
<pages-artifact>/
├── index.html          # /minase/wasm/ へのリンクを載せた静的な案内ページ
└── wasm/               # apps/wasm/site/dist/ の中身一式
    ├── index.html
    ├── assets/
    ├── nets/
    ├── script/
    ├── deep/
    └── preview/
```

初回配備と旧URL（`https://stepney141.net/minase-chushogi-wasm/`）の移行は、ワークフローの実行要件を満たし、公開の途切れを防ぐため次の順序で行う。

1. 作業ブランチ上でアーティファクト生成と静的検査（ルートの案内ページ、`wasm/`配下の4公開ページ、`/minase/wasm/`でのアセットと評価ネット参照解決、`replay/`と旧URLの非混入）まで完了し、利用者の許可を得て`master`へマージする。
2. `minase`リポジトリのGitHub Pages公開元を「GitHub Actions」に設定し（`/minase/`に既存公開物がないことを確認）、`master`から`deploy-wasm.yml`を手動起動して`https://stepney141.net/minase/wasm/`を公開する。公開ページ上で全4ページの読込、評価ネット取得、1手着手、およびクレジットリンクを確認する。
3. 旧`minase-chushogi-wasm`リポジトリの単一コミットで、自動ビルド用`pages.yml`を静的ファイル配備ワークフローへ置き換えるとともに、トップおよび`script/`、`deep/`、`preview/`それぞれの`index.html`（HTTP 404を経由せず転送するため）、その他のパス用の`404.html`、ならびに移行先を記したREADMEを配置する。各転送ページでは、サブパス、クエリ、およびフラグメントを引き継いで`https://stepney141.net/minase/wasm/`へ置換遷移する`location.replace()`を先頭に置き、無条件に発火してサブパスが欠落するのを防ぐため`<meta http-equiv="refresh">`は`<noscript>`内に配置して手動リンクも添える。
4. 旧URLのトップ、3診断ページ、および`?lang=en`つきURLからの転送を確認する。
5. 旧`minase-chushogi-ui`（移行先README更新後）と旧`minase-chushogi-wasm`を公開アーカイブとし、非公開の`minase-gui`を非公開アーカイブとする。アーカイブ完了後に、旧URLからの転送が引き続き機能することを確認する。

### CIの起動条件と関連文書の更新

デスクトップ版CI（`ci-desktop.yml`）と新設するブラウザ版CI（`ci-wasm.yml`）は、共有ファイルと各ワークフロー自身を含む次のパスで起動する。なお、`ci-wasm.yml`ではRustの`cargo nextest run --locked`、3種WASMビルド、Vitest（全10,368通り一致テストを含む）、サイトビルド、およびPagesアーティファクト構成の静的検査を実行する。重いChromeとFirefoxでの実対局試験は、手元確認および配備前検査として扱う。

| 変更パス | `ci-desktop.yml` | `ci-wasm.yml` |
|---|:---:|:---:|
| `packages/chushogi-ui/**` | 起動 | 起動 |
| `package.json`、`package-lock.json`、`.node-version` | 起動 | 起動 |
| `apps/standard-net.json` | 起動 | 起動 |
| `apps/desktop/**`、`scripts/release/desktop_dist.py`、`.github/workflows/ci-desktop.yml` | 起動 | 対象外 |
| `apps/wasm/**`、`.github/workflows/ci-wasm.yml` | 対象外 | 起動 |
| `crates/minase/**`、`crates/minase-core/**`、`Cargo.toml`、`Cargo.lock`、`.cargo/**` | 起動 | 起動 |

完了時の文書更新対象は、`AGENTS.md`、`CONTRIBUTING.md`（`packages/chushogi-ui`、`apps/desktop`、および`apps/wasm`の配置とライセンス明記）、`README.md`、`README.ja.md`、`docs/ROADMAP.md`、`docs/plans/desktop-distribution.md`、`docs/plans/desktop-app-study-and-play.md`、`docs/guides/release.md`、`docs/guides/testing-operations.md`、`docs/guides/testing-minase-rules.md`とする。ここで整理するのは現在のビルドや開発の前提として残る旧リポジトリおよびシンボリックリンク参照であり、設計書中の移植元を示す歴史的な言及は残す。

## 実装フェーズ

各フェーズの完了時点で、既存のエンジン本体検査および対象アプリのビルドとテストが通る状態を保つ。フェーズ1で旧規則コードUIを一旦そのまま取り込みフェーズ2で差し替えるのは、フェーズ1を「npm workspaces化とデスクトップ配布基盤の移行のみ」に限定して切り分けを明快にするためである。

### フェーズ1：npm workspaces導入、共通UI取り込み、標準ネット集約、およびデスクトップ配布対応

- ルートの`package.json`、`.node-version`（24）、単一の`package-lock.json`、および`.gitignore`更新を導入し、`minase-chushogi-ui`（コミット`dcaaf1a4`）を`packages/chushogi-ui/`へ取り込む。
- 標準評価ネット定義を`apps/standard-net.json`へ集約し、`apps/desktop/src-tauri/build.rs`、`apps/desktop/src-tauri/src/bundle.rs`、および`scripts/release/desktop_dist.py`がそこから読む形へ改める。
- `apps/desktop/package.json`の`@stepney141/minase-chushogi-ui`をローカルworkspace参照（`0.0.0`）へ切り替え、`scripts/release/desktop_dist.py`（版数照合、閉包ベースのnpmライセンス収集、ビルド手順）、`scripts/release/test_desktop_dist.py`、`ci-desktop.yml`、および`release-desktop.yml`を更新する。
- **完了条件**：クリーンな状態からルートの`npm ci`だけで依存が揃い、`packages/chushogi-ui`の`typecheck`と`test`、`apps/desktop`の`typecheck`、`test`、および`build`、事前ビルドしたエンジンを`MINASE_DESKTOP_TEST_ENGINE`へ渡したデスクトップRust統合テスト、`python3 scripts/release/test_desktop_dist.py`、`python3 scripts/release/desktop_dist.py resolve`、ならびにタグなしの`release-desktop.yml`実行（`release/desktop-*`一時ブランチ）による6系統の`build`、`smoke`、`checksums`およびライセンス収録確認がすべて通ること。

### フェーズ2：規則UIの共通パッケージ移設と旧規則コードUIの廃止

- `apps/desktop/src/rules-ui.ts`の規則データモデル、差分要約、および自然言語説明つき編集部品を`packages/chushogi-ui/src/`（`rules.ts`、`rule-summary.ts`、`rule-settings-view.ts`、`exports`への`./rule-summary`追加）と`styles/styles.css`へ移設し、旧規則コード用の`rules.ts`と`rule-settings-view.ts`を削除する。
- `apps/desktop/src/rules-ui.ts`を共通部品を包む薄いモーダル枠（適用、取消、および無効化時クローズ）へ簡素化し、共通UI単体のテストとデスクトップ版の既存テストを更新する。
- **完了条件**：`packages/chushogi-ui`の`typecheck`と`test`、および`apps/desktop`の`typecheck`、`test`、`build`がすべて通り、`packages/chushogi-ui`内に旧規則コード（`L0`〜`E3`）の実装が残っていないこと。

### フェーズ3：`apps/wasm`の統合、英語規則追従、CIと配備ワークフローの整備、およびマージ前検証

- `minase-chushogi-wasm`（コミット`fc34dfb3`、旧`.node-version`を除く）を`apps/wasm/`へ取り込み、ルート`Cargo.toml`の`exclude`へ`"apps/wasm"`を追加する。独立した`apps/wasm/Cargo.toml`、`apps/wasm/Cargo.lock`、`apps/wasm/rust-toolchain.toml`、`apps/wasm/.config/nextest.toml`、および`RUSTFLAGS=""`を明示するビルドスクリプトを整備し、`crates/minase`と`crates/minase-core`をパス依存へ切り替える。
- `apps/wasm/crates/rules/src/queries.rs`を`Rules::from_str`へ更新して`canonicalize_rules`を追加し、`lib.rs`の`cfg`構成を整理する。`crates/engine/src/lib.rs`の`LocalSessionConfig`整合を確認する。
- ブラウザ版のフロントエンド（`vite.config.ts`の`base: "/minase/wasm/"`化と`chart.js`および`@kurkle/color`のライセンス解決、`site/main.ts`、`settings-panel.ts`、`page.ts`、`game.ts`、`state.ts`、`preview/main.ts`、`fixed-usi-engine.ts`、`apps/standard-net.json`参照各所、`site/public/deep/*.usi`、`scripts/replay-video.mjs`、`scripts/e2e-play.mjs`）をすべて英語規則オプションと共通UIへ更新し、全10,368通り一致テストを追加する。
- `.github/workflows/ci-wasm.yml`と`.github/workflows/deploy-wasm.yml`（Pagesアーティファクト生成と静的検査を含む）を追加し、`scripts/ci/check_workflow_tests.py`およびそのテストへ登録する。
- **完了条件**：`apps/wasm`で通常用と調整用の`rustc`引数に`-C target-cpu=native`と`-inline-threshold=1000`が含まれないことを確認すること。あわせて、`cargo nextest run --locked`、`npm run build:wasm --workspace apps/wasm`、`npm run fetch:net --workspace apps/wasm`、`typecheck`、`test`（全10,368通り一致テストを含む）、`build`、Pagesアーティファクトの静的検査、ローカルプレビューでのChromeとFirefox向け`check:browsers`（`script`、`deep`、`preview`、`no-jspi`）および`e2e:play`（NNUEとPST＋FM、評価関数切替、秒読み）、短い棋譜1件での`replay:video`動画出力とフレーム数確認、`check_workflow_tests.py`、ならびにエンジン本体の既存全検査（MSRV 1.88と1.92、および`bench`不変検査を含む）がすべて通ること。

### フェーズ4：`master`へのマージと`https://stepney141.net/minase/wasm/`の公開確認

- フェーズ3の完了を確認したうえで、利用者の明示的な許可を得て作業ブランチを`master`へマージする。
- `minase`リポジトリのGitHub Pages公開元を「GitHub Actions」に設定し（`/minase/`に既存公開物がないことを確認）、`master`から`deploy-wasm.yml`を手動起動して`https://stepney141.net/minase/wasm/`を公開する。
- **完了条件**：`master`上の`ci.yml`、`ci-desktop.yml`、`ci-wasm.yml`がすべて通過し、`https://stepney141.net/minase/wasm/`上で全4ページの読込、評価ネット取得、1手以上の着手、および`master`コミットを指すクレジットリンク（`crates/minase/COPYING`を含む）が正常に動作すること。

### フェーズ5：旧URL転送ページの配備、旧リポジトリのアーカイブ、および文書とADRの確定

- 旧`minase-chushogi-wasm`リポジトリで、ワークフローを静的配備へ置き換えつつ転送ページ（トップ、3診断ページそれぞれの`index.html`、および`404.html`）と移行案内READMEを1コミットで配備し、旧URLのトップ、3診断ページ、および`?lang=en`つきURLから`https://stepney141.net/minase/wasm/`への転送を確認する。
- 旧`minase-chushogi-ui`（移行案内README更新後）と旧`minase-chushogi-wasm`を公開アーカイブ、旧`minase-gui`を非公開アーカイブとし、アーカイブ後も旧URLからの転送が機能することを確認する。
- 関連文書、手引き、および`docs/ROADMAP.md`を更新し、本マイルストーンの設計判断をADRへ移したうえで本設計書を凍結する。
- **完了条件**：現在のビルドや開発の前提として残る旧リポジトリとシンボリックリンクの記述が現行文書から除かれ、旧URL転送とアーカイブ後疎通の確認および旧3リポジトリのアーカイブが完了し、かつ`python3 scripts/ci/check_doc_links.py`が通ること。

## 検証

[テストの手引き](../../guides/testing-minase-rules.md)の「判断のある段で検査する」原則に従い、各判断を最小の段で検査する。

### 共通UIと規則モデル（層1：Vitest単体テスト、エンジンおよびブラウザなし）

`packages/chushogi-ui`の既存テスト一式に加え、新規則UIのプリセット切替、19項目すべての自然言語説明表示、JCSA標準との差分チップ生成、4カテゴリタブの状態バッジ、インスタンス間のDOM IDとラジオ`name`の非衝突、および入力無効化時のタブ閲覧維持を検査する。

### デスクトップ配布ライセンスと版数照合（層1〜2：Python単体テストおよび配布ワークフロー）

- `scripts/release/test_desktop_dist.py`で、`node_modules`なしの環境でも実ロックファイルから到達する5パッケージとSPDXライセンス式を検査し、合成ツリーでworkspaceリンク、入れ子依存、同名異版、WASM専用依存除外、`optionalDependencies`拒否、およびライセンス欠落拒否を検査する。
- タグなしの`release-desktop.yml`実行により、6系統すべての`build`、`smoke`、`checksums`と実ライセンス本文および駒SVGライセンス収録を検証する。

### Cargoワークスペース分離と本体非波及（層1〜2）

- ルートで`cargo metadata --offline --locked --no-deps`の`workspace_members`が既存3クレート（`minase`、`minase-core`、`minase-trainer`）のままであることを確かめる。
- WASMの通常用および調整用ビルドで実際の`rustc`引数に`-C target-cpu=native`と`-inline-threshold=1000`が含まれないことを確認する。
- 既存の[マージ前の検査](../../guides/testing-operations.md#マージ前の検査)（`cargo fmt --all --check`、`check_clock_exceptions.py`、`cargo nextest run --workspace`、`run_feature_only_tests.sh`、MSRV 1.88と1.92、`check_workflow_tests.py`、`check_engine_launches.py`、`check_cfg_test.py`、`check_doc_links.py`）および`check_bench_unchanged.py`（ルート`Cargo.toml`変更時の探索不変確認）をすべて通す。

### 規則表記のRustとTypeScriptの相互照合（層1：ネイティブRustテストおよびVitest＋規則照会WASM）

- 差分指定や不正入力の網羅検査は既存の`crates/minase-core/src/rules/tests.rs`が担うため、`apps/wasm/crates/rules`の`cargo nextest run --locked`とVitestの`canonicalize_rules`境界検査は受理とエラー伝達（`JsError`）の代表例に絞る。
- `apps/wasm`のVitestからビルド済み規則照会WASMを呼び、全10,368通りの規則セットについて重複なく10,368種類の正準文字列が生成され、`parseCanonicalRules`で往復一致し、かつ`canonicalize_rules`の不動点になること、および競技規則書第33条から独立に定めた3プリセットの期待値と一致することを検査する。

### デスクトップ版とブラウザ版の統合および公開疎通（層2〜3）

- `apps/desktop`のVitest（モーダル編集、適用と取消、未保存棋譜の確認ダイアログ、対局中クローズ）と、事前ビルドしたエンジンを`MINASE_DESKTOP_TEST_ENGINE`へ渡したRust統合テストを通す。
- `apps/wasm`のVitest（規則変更後の棋譜再検証、再戦、および解析の状態遷移）、ローカルプレビューでのChromeとFirefox向け`check:browsers`（`script`、`deep`、`preview`、`no-jspi`）と`e2e:play`（NNUEとPST＋FM、評価関数切替、秒読み）、短い棋譜1件での`replay:video`動画出力とフレーム数確認、およびPagesアーティファクトの静的検査を通す。
- 公開後の`https://stepney141.net/minase/wasm/`では、配備と`base`の配線確認（4ページ読込、評価ネット取得、1手着手、クレジットリンク）および旧URLからの転送確認（アーカイブ前後）を行う。

## 完了条件

1. ルートのnpm workspaces（`packages/chushogi-ui`、`apps/desktop`、`apps/wasm`）と単一の`package-lock.json`により、外部Gitリポジトリ`minase-chushogi-ui`への依存なしにクリーン環境から`npm ci`が通り、`packages/chushogi-ui`の`typecheck`と`test`、ならびに`apps/desktop`と`apps/wasm`の`typecheck`、`test`、および`build`がすべて通ること。
2. `packages/chushogi-ui`の規則UIが英語規則オプション表記および自然言語による説明と差分色分け方式へ統一され、`apps/desktop`と`apps/wasm`の双方がその共通規則UIを用い、旧規則コード（`L0`〜`E3`）のUI実装が除去されていること。
3. `apps/wasm`が独立したCargoワークスペースかつ`crates/minase`と`crates/minase-core`へのパス依存として`RUSTFLAGS=""`明示でビルドおよびテストでき、全10,368通りの規則セットと3プリセットのRustとTypeScriptの一致テスト、ChromeとFirefoxでのローカルブラウザ試験、および短い棋譜1件での棋譜動画出力が通ること。
4. `scripts/release/desktop_dist.py`の版数照合とnpmライセンス収集、タグなしの`release-desktop.yml`実行による6系統の`build`、`smoke`、`checksums`、`ci-desktop.yml`、`ci-wasm.yml`、`check_workflow_tests.py`、およびエンジン本体の既存全CI検査（MSRV 1.88と1.92、および`bench`不変確認を含む）がすべて通ること。
5. `master`マージ後に`https://stepney141.net/minase/wasm/`が`minase`リポジトリのGitHub Pagesから公開されて4ページの読込、評価ネット取得、着手、およびクレジットリンクが動作し、旧URL`https://stepney141.net/minase-chushogi-wasm/`（トップ、3診断ページ、クエリつき）からの転送が旧リポジトリのアーカイブ後も機能すること。
6. 旧公開2リポジトリ（`minase-chushogi-ui`と`minase-chushogi-wasm`）の公開アーカイブおよび旧`minase-gui`の非公開アーカイブ、現行文書、手引き、およびROADMAPの更新、ならびに設計判断のADR移し替えが完了し、かつ`python3 scripts/ci/check_doc_links.py`が通ること。

## 参考資料

- 取り込み元リポジトリ：
  - `stepney141/minase-chushogi-ui`（コミット`dcaaf1a40d00c40a2f358dbe5af2e1602ea0afbd`、ライセンス：GPL-3.0-or-later AND CC-BY-SA-4.0）
  - `stepney141/minase-chushogi-wasm`（コミット`fc34dfb3c92f612fb9d2e1a6e416cfb650aca717`、ライセンス：GPL-3.0-or-later）
- 本リポジトリの関連文書とADR：
  - [デスクトップアプリを独立したCargoワークスペースに分離するADR](../../adr/isolate-the-desktop-app-in-a-separate-cargo-workspace-under-apps-desktop.md)
  - [ホスト依存機能をnativeに分離するADR](../../adr/gate-host-dependent-code-behind-the-default-native-feature.md)
  - [規則セットの解析を1つの解析器へ統一したADR](../../adr/accept-rule-sets-as-option-lists-preset-diffs-or-rule-files-through-one-parser.md)
  - [中将棋デスクトップアプリとクロスプラットフォーム配布の統括計画](../desktop-distribution.md)
  - [規則コードの英語オプション表記への移行（凍結）](english-rule-options.md)
  - [ブラウザ内で動く対局アプリ（凍結）](browser-wasm-app.md)
  - [中将棋統合競技規則案 第20版](../../rules/chu-shogi.md)
- 外部公式仕様：
  - npm workspaces（`https://docs.npmjs.com/cli/v11/using-npm/workspaces/`）
  - `package-lock.json`形式（`https://docs.npmjs.com/cli/v11/configuring-npm/package-lock-json/`）
  - Node.jsパッケージのエントリポイント（`https://nodejs.org/api/packages.html#package-entry-points`）
  - Cargo設定の探索と`rustflags`の優先順位（`https://doc.rust-lang.org/cargo/reference/config.html#buildrustflags`）
  - GitHub Pagesのプロジェクトサイト、カスタムドメイン、カスタム404、およびワークフロー配備（`https://docs.github.com/en/pages/getting-started-with-github-pages/what-is-github-pages`）
  - GitHub Actionsの`workflow_dispatch`（`https://docs.github.com/en/actions/how-tos/manage-workflow-runs/manually-run-a-workflow#configuring-a-workflow-to-run-manually`）
