# デスクトップアプリ基盤と最初の公開版v0.1の設計書（トラック2）

## 先に読む要約

本書は、[中将棋デスクトップアプリとクロスプラットフォーム配布の統括計画](desktop-distribution.md)のトラック2として、一般向け中将棋デスクトップアプリの最初の公開版（v0.1）を`apps/desktop/`に構築する計画を定める。
共通の専門用語は[統括計画の用語節](desktop-distribution.md#共通の用語)に従う。
対象とするアプリの利用者は、パソコンの基本操作はできるが開発環境や設定ファイルの編集には慣れていない中将棋愛好家や将棋ソフトに親しむ層である。
この層がダウンロードして展開するだけで直ちに対局、検討、詰み探索、局面編集、ならびに棋譜と設定の保存を行える状態を作ることが本トラックの目標である。

アプリは表示名`Minase`（実行ファイル名`minase-desktop`、バンドルID`net.stepney141.minase`）として、デスクトップアプリ基盤Tauri v2と既存の共通画面部品パッケージ`@stepney141/minase-chushogi-ui`で構築する。
内部には[トラック0](archived/desktop-architecture-verification.md)で確定した外部バイナリ同梱のTauri sidecar方式による最新の`minase`エンジン（x86_64は汎用版`minase-v2`とAVX2版`minase-v3`の2本を同梱して起動時に自動選択、ARM64は`minase` 1本を同梱）と、SHA-256検証つきの別ファイルとして同梱する標準評価ネットを最初から備える。
画面機能は、開発用`minase-gui`が持つ人間対AI、AI対AI、詰み探索、および局面編集に加えて、規則判定つきの人間対人間（盤上で自由に合法手を並べる操作）とブラウザ版`minase-chushogi-wasm`が持つリアルタイム検討を統合する。
内部の棋譜モデルと標準保存形式は、後続トラックでの機能追加で破壊的変更を出さないよう、v0.1の段階から平坦ノード配列と独立した詰み探索記録欄を持つ正準棋譜`.json`形式（`"format": "minase-chu-kifu"`、`"schema_version": 1`）を採用し、設定はOS標準のアプリデータ領域に版番号つきJSONで保存する。
完了条件は、独立リリースタグ（例：`desktop-v0.1.0`）を起点にWindows、macOS、およびLinux向けのCPU別`.zip`配布物計6系統がGitHub Actionsで自動生成されて下書きリリースへ添付でき、初回無設定での起動から対局、検討、詰み探索、ならびに棋譜と設定の永続化までが一貫して動作することである。

## 状態

状態は起案であり、2026年12月18日に起案してまだ着手していない。
前提であった[トラック1：クロスプラットフォーム配布バイナリ整備](archived/cross-platform-binary-release.md)は2026年12月28日に、[トラック0：技術構成の確定と事前検証](archived/desktop-architecture-verification.md)は2027年1月1日に完了しており、組み込み方式、アプリ識別子、正準棋譜スキーマ、全OSの`.zip`配布形式、および初回公開前の実機確認項目を本書へ反映済みである。
次の一手は、利用者の着手指示を受けて実装用のブランチとworktreeを作成し、フェーズ1から着手することである。

## 目的

本トラックの目的は、アプリの利用者がminaseを使うための最小完成版を公開し、手元のパソコンの計算資源を活かした対局、検討、および詰み探索の体験を届けることである。
あわせて、[トラック3](desktop-app-study-and-play.md)から[トラック5](desktop-app-book-and-interchange.md)でShogiHomeおよびXBoard相当の機能群を無理なく積み増せるアプリ骨格、Rustバックエンドのエンジン管理層、および永続化基盤を確立する。

## 適用範囲

本トラックで実装する項目は次のとおりである。

1. **アプリ基盤と標準エンジンおよび評価ネットの同梱**
   - `apps/desktop/`に表示名`Minase`、実行ファイル名`minase-desktop`、バンドルID`net.stepney141.minase`を持つTauri v2のRustバックエンド（独立した`[workspace]`と`Cargo.lock`、Rust `1.97`以降）およびNode.js 24 LTS上のViteとTypeScriptによる画面を配置し、ルート`Cargo.toml`の`exclude`と`.gitignore`を設定してエンジン本体から分離した構成でビルドとテストを行えるようにする。
   - Tauriの`externalBin`によるsidecar方式で標準`minase`（x86_64は`minase-v2`と`minase-v3`の2本、ARM64は`minase` 1本）を組み込み、Windowsでは`CREATE_NO_WINDOW`を併用して`--protocol usi`で起動する。
   - `id name`で照合する同梱エンジンの版と、別ファイルで同梱する標準評価ネットのHugging Face HubリビジョンおよびSHA-256（起動前と`isready`応答の`network_sha256`で照合）をマニフェストへ固定する。
   - アプリ起動直後から設定作業なしで対局、検討、および詰み探索を開始できる既定プロファイルを提供する。
2. **対局、自由操作、リアルタイム検討、詰み探索、および局面編集**
   - **人間対AI**では、先手と後手の選択、固定思考時間、持ち時間と秒読み、ponderによる先読み、MultiPVによる複数読み筋、開始局面指定、規則選択（日本中将棋連盟標準の`JCSA`、`lishogi`、HaChu既定のプリセット`hachu`、および個別規則設定）、投了、ならびに新規対局を提供する。
   - **AI対AI**では、先手と後手双方のエンジン設定（v0.1では同梱`minase`同士で思考時間や設定を変えた対戦を基本とし、外部エンジン管理UIはトラック4で拡張する）、対局の開始と中止、ならびに評価値グラフと探索情報の記録を提供する。
   - **自由操作の人間対人間**では、エンジンを起動せずに`minase-core`の合法手判定のもとで盤上に自由に手を並べられ、任意の局面から対局や検討へ移れる操作を提供する。
   - **リアルタイム検討**では、盤面の局面移動に追従して`go infinite`とMultiPVで候補手、評価値、および読み筋を常時表示する検討モードを提供する（局面移動やMultiPV変更時は先に`stop`を送って旧`bestmove`を排出し、終局後の局面から手戻し検討する際は先に`gameover`を送ってエンジンの終局状態を解除し、検討中の`bestmove resign`は無視する）。
   - **詰み探索**では、攻め方の手を王手と残る王駒すべての1手捕獲（または`any_royal`選択時は王駒1枚以上への当たり）に限定するUSIコマンド`go mate`を用い、`any`、`shortest`、および`examine`の探索目標、受け方の王駒だけを置いた片玉図面への対応、手順再生、余詰手順の切替、ならびに対局や検討の任意局面からの遷移を提供し、`go mate`実行時にαβ探索の通常置換表が解放される前提で状態を管理する。
   - **局面編集**では、駒箱からの配置、移動、消去、手番切替、初期局面と全消去、ならびにUSIの`position`文字列および5欄拡張SFENの読み込みと書き出しを提供する。
3. **棋譜と設定のローカル永続化**
   - [正準棋譜のADR](../adr/store-canonical-game-records-as-flat-node-json-files-without-os-wide-json-file-associations.md)に従い、平坦ノード配列と独立した`mate_records`欄を持つ`.json`形式（`"format": "minase-chu-kifu"`、`"schema_version": 1`）による「開く」「保存」「名前を付けて保存」「新規作成」をOSネイティブのファイルダイアログで提供し、各欄の仕様を棋譜モジュールのソースコメントへ仕様の正として記載する。
   - 拡張SFENおよびUSI形式の着手列のクリップボードコピーと貼り付けを提供する。
   - [永続化のADR](../adr/persist-desktop-settings-profiles-and-game-indices-as-versioned-json-in-os-app-data-directories.md)に従い、ウィンドウサイズ、日本語と英語の言語設定、規則の前回値、持ち時間や思考設定、および音量設定を、ポータブルモードを設けない通常モードのみのOS標準アプリデータ領域に版番号つきJSONでアトミック保存（同一ディレクトリ内への一時ファイル書き出し、`sync_all`、および改名置換）し、全階層の重複キーと未知版数を拒否して再起動時に復元する。
4. **基本的な操作性、音、および日英対応**
   - 盤面操作時の基本的な効果音（着手音、成り音、終局音）とオンおよびオフの切替を提供する。
   - キーボードショートカット（左右矢印キーによる手送り、最初と最後への移動、保存や開く等の基本操作）を提供する。
   - `@stepney141/minase-chushogi-ui`が提供する言語設定関数（`setLanguage`）を画面部品生成前に呼び出し、日本語と英語のUI切替を提供する。
5. **クロスプラットフォーム配布ワークフローと初回起動案内**
   - 独立タグ`desktop-v*`を起点に、[配布パッケージのADR](../adr/distribute-the-desktop-app-as-six-per-cpu-zip-packages-under-independent-desktop-tags.md)に従う計6系統のCPU別`.zip`配布物（Windowsのx86_64版とARM64版ディレクトリ`.zip`、macOSのApple Silicon版とIntel版のアドホック署名つき`.dmg`および許諾文書入り`.zip`、Linuxのx86_64版とARM64版のUnix実行権限`0o755`つき`.zip`）を、`CARGO_ENCODED_RUSTFLAGS`拒否と明示`RUSTFLAGS`のもとでGitHub Actionsにより自動生成し、下書きGitHub Releaseへ添付する。
   - Windowsでウィンドウ生成前にシステム全体、現ユーザー、および32ビット互換領域WOW64のレジストリからWebView2ランタイムの有無を検出して未導入時に`MessageBoxW`で導入を案内する処理と、Linuxの最低対応環境（glibc 2.39以降かつシステム側のWebKitGTK 4.1導入済み）の案内を整える。
   - GPL-3.0-or-laterによるアプリ本体の`COPYING`、`LICENSE-MIT-minase-core`、GPL第3版第6条d項に基づく対応ソースタグ案内、`cargo-about`とnpm依存から生成する第三者許諾文書、CC BY-SA 4.0の駒SVG、およびCC BY 4.0の標準評価ネットの作者と出典および改変表示を全配布物へ同梱し、WindowsのSmartScreenならびにmacOSのGatekeeper（`/Applications`等のシンボリックリンクを含まない実体パスへの配置を含む）の初回起動手順を案内文書とリリースノートへ明記する。

次の事項は本トラックの対象外とし、後続トラックで扱う。

- 分岐（変化手順）のGUI編集操作、コメント編集UI、しおり、履歴一覧、同梱エンジンの複数設定同時検討、一括棋譜解析、待った、今すぐ指させる、一時停止、およびヒントの各対局操作、ならびにフィッシャー時間制はトラック3で扱う。
- GUIからの任意外部USIおよびCECPエンジン登録、連続対局、盤駒テーマ、配色、およびレイアウトのカスタマイズ、局面図の画像出力、ドラッグ＆ドロップと起動引数による棋譜読込、ならびに通信ログ出力はトラック4で扱う。
- 定跡機能およびXBoard PGNやlishogi棋譜との相互変換はトラック5で扱う。

## 依存関係

- [トラック0](archived/desktop-architecture-verification.md)で策定した5本のADR（[ワークスペース分離](../adr/isolate-the-desktop-app-in-a-separate-cargo-workspace-under-apps-desktop.md)、[Tauri v2とsidecar組み込み](../adr/build-the-desktop-app-on-tauri-v2-and-bundle-minase-as-cpu-dispatched-sidecar-binaries.md)、[6系統.zip配布と識別子](../adr/distribute-the-desktop-app-as-six-per-cpu-zip-packages-under-independent-desktop-tags.md)、[正準棋譜.json](../adr/store-canonical-game-records-as-flat-node-json-files-without-os-wide-json-file-associations.md)、および[JSON永続化](../adr/persist-desktop-settings-profiles-and-game-indices-as-versioned-json-in-os-app-data-directories.md)）に準拠する。
- [トラック1](archived/cross-platform-binary-release.md)のターゲット行列とビルドフラグ規約に準拠する。
- 盤面、棋譜一覧、評価値グラフ、探索情報、局面編集、および確認ダイアログは`@stepney141/minase-chushogi-ui`を40桁SHA固定で取り込み、必要な最小の拡張のみを共通パッケージへ反映する。
- 規則の照会（合法手、移動先強調、手順再生、終局裁定）はRustバックエンドが`crates/minase-core`の`Game`を直接呼び出して行い、エンジン探索中もUIを詰まらせない。

## 設計判断

| 論点 | 採る方式 | 棄却した代案と理由 |
|---|---|---|
| バックエンドと画面の責務境界 | エンジンプロセス管理、USI行送受信、`minase-core`による規則照会、棋譜ファイルの読み書き、および設定永続化をRust（Tauriコマンドとイベント）に置き、TypeScript側は画面状態と描画に専念する | 画面側へファイルの読み書きやプロセス管理を寄せる案は権限管理が複雑になり、Rust側の単体テストで検証できる範囲が狭まるため採らない。 |
| 画面モードの統合 | 1つのデスクトップウィンドウ内で「対局と自由操作」「検討」「詰み探索」「局面編集」を同一の現在局面と棋譜のモデル上で切り替えられる構成にする | 機能ごとに別ウィンドウや別ページへ分断する案は、ShogiHomeのように対局からそのまま検討や詰み探索へ移れる導線を損なうため採らない。 |
| 局面の復元と反復履歴 | 対局再開、手送り、および将来の分岐移動では、拡張SFEN単独ではなく開始局面から対象手までの着手列を`minase_core::Game`へ再生して反復履歴、先獅子、成り保留、および駒枯れ猶予状態を復元する | 拡張SFENだけで局面を復元する案は反復履歴や駒枯れ猶予が失われて反復規則および駒枯れ規則（`repetition:fourfold-draw`〜`repetition:forbid-fourth`および`exhaustion:none`）の裁定が壊れるため採らない。 |
| 終了時のプロセス回収 | ウィンドウ終了、アプリ終了、および対局切替の時点でRustバックエンドが必ず全エンジン子プロセスへ`quit`を送り、応答がなければ強制終了して回収する（教訓[スレッドを所有するハンドルはDropで回収する](../lessons/join-threads-on-drop.md)と同じ原則） | フロントエンドの画面終了イベント（`beforeunload`）だけに頼る案は強制終了や異常終了時にバックグラウンドのエンジンプロセスが残留するため採らない。 |
| CPU命令セットの選択 | Windows、macOS、およびLinuxの各x86_64配布物には、`x86-64-v2`の汎用版`minase-v2`と`x86-64-v3`のAVX2版`minase-v3`の2本を同梱する。起動時に`x86-64-v3`が要求する全命令（AVX、AVX2、BMI1、BMI2、FMA、F16C、LZCNT、MOVBE、SSE3〜SSE4.2、POPCNT、CMPXCHG16B、およびLAHF/SAHF）とOSXSAVEおよびXCR0によるOSのAVX状態保存を満たすときだけ`minase-v3`を選び、`x86-64-v2`の必須命令も満たさないCPUや選択済みバイナリの起動失敗では別バイナリへ切り替えず理由を表示して終了する | AVX2フラグだけで`x86-64-v3`を判定する案はBMI2やFMAを持たないCPUで未対応命令によるクラッシュを起こし、起動失敗時の暗黙フォールバックは障害原因を隠すため採らない。 |
| 入力検証とエラー分類 | 設定ファイル、棋譜ファイル、SFEN、およびUSI応答などの外部入力は境界で制約付きの型へ変換（parse, don't validate）し、原因別の専用エラー型を画面表示まで保持する。破損ファイルや未対応バージョンは黙って初期化や補完をせず明確なエラーダイアログを表示する（フォールバック禁止） | エラーを単なる文字列へ潰したり壊れた棋譜や設定を黙って初期化する案は、原因特定を妨げアプリの利用者の棋譜消失につながるため採らない。 |
| アプリCIの起動条件と検査規約 | `apps/desktop/**`だけでなく依存先の`crates/minase/**`、`crates/minase-core/**`、およびビルド設定変更時にもデスクトップアプリCIを起動し、`timeout-minutes`、`cargo nextest`、および独立MSRV検査を適用する | `apps/desktop/**`変更時だけCIを回す案はエンジン側クレートの公開API変更によるアプリ破損を見逃すため採らない。 |

## 実装フェーズ

### フェーズ1　Tauri基盤、Rustエンジン管理層、および永続化層の実装

- `apps/desktop/`の独立`[workspace]`と`Cargo.lock`による骨格、`minase-core`の`Game`による規則照会API、USIエンジン管理（起動、停止完了を待つ`stop`後の応答排出、`Drop`時のプロセス回収、およびイベント配信）、正準棋譜ファイルの読み書き、ならびに設定の永続化をRustで実装する。
- 標準`minase`と標準評価ネット（リビジョンとSHA-256を固定）の同梱読み込みとCPU必須命令検査を実装する。

### フェーズ2　基本対局、自由操作、および局面編集画面の構築

- `@stepney141/minase-chushogi-ui`を取り込み、人間対AI、AI対AI、自由操作の人間対人間、局面編集、ならびに正準棋譜の保存と読み込みの画面を構築する。
- 基本効果音、キーボードショートカット、および日英切替を組み込む。

### フェーズ3　リアルタイム検討と詰み探索画面の統合

- `go infinite`とMultiPVで追従するリアルタイム検討モードと、詰み探索画面（`go mate`、最短手数、余詰、片玉図面、手順再生、および他画面からの遷移）を同一ウィンドウ内へ統合する。
- フロントエンド用テスト基盤Vitestによる単体テストとTypeScript型検査を通す。

### フェーズ4　配布ワークフロー、CI追加、および初回公開準備

- `apps/desktop/`の専用CIワークフロー（依存クレート変更トリガー、Rust `1.97`以降の独立MSRV、パッケージ指定の`cargo fmt --check -p`、専用`clippy.toml`と`nextest.toml`、`timeout-minutes`、`scripts/ci/check_workflow_tests.py`への登録）と、`desktop-v*`タグ連動の6系統`.zip`下書きリリースワークフローを構築する。
- 同梱ライセンス一式、初回起動ガイド（Windows SmartScreen、WebView2未導入案内、macOS Gatekeeperと`/Applications`実体パス配置、Linuxのglibc 2.39以降およびWebKitGTK 4.1要件）、ならびにアプリの利用者向けの手引きを整備し、トラック0から引き継いだ初回公開前の実機確認項目を通しで実施する。

## 検証

テストは教訓[テストは判断のある段で、その段の入力で検査する](../lessons/test-each-decision-at-the-stage-that-makes-it.md)に従い、判断と資源を分離して設計する。

- **子プロセスなしのRust単体テスト**では、USIプロトコル状態機械（`stop`後の旧`bestmove`排出、終局後の`gameover`送信、単一探索世代管理）、時計計算、正準棋譜`.json`の読み書きと破損入力や未対応版数の型付きエラーによる拒否、重複キー拒否とアトミック置換を含む設定の永続化、WebView2の版文字列の判定、およびCPU命令の判定ロジックを網羅する。
- **代表例に限定した実プロセス統合テスト**では、実`minase`プロセスとの起動、USI握手、`go depth 1`、`go mate`、`stop`後の応答排出、および異常終了時のプロセス回収を代表ケースで検査し、探索には固定評価ネット`crates/minase/nets/test-layer-stack.bin`と置換表`USI_Hash=1`を使用する。
- **フロントエンド検証**では、TypeScript型検査、Vitest単体テスト、ならびに画面遷移と状態更新のテストを通す。
- **クロスプラットフォームCIと初回公開前の実機手動確認**では、Windowsのx86_64とARM64、macOSのApple SiliconとIntel、ならびにLinuxのx86_64とARM64の全6系統で`.zip`パッケージ生成とスモークテストが成功し、初回公開前に次の実機確認をすべて完了することを求める。
  1. Apple実機のFinder上で配布`.zip`を展開して`.dmg`を開き、`/Applications`などのシンボリックリンクを含まない実体パスへ`Minase.app`を配置したうえで、Gatekeeper隔離属性つきの初回起動の許可手順が案内文書どおりに完了し、対局、検討、詰み探索、ならびに棋譜と設定の保存と再読込が動作すること（可能な範囲で最小対応版のmacOS 11環境でもWKWebView描画を確認する）。
  2. Windows実機でSmartScreen警告からの初回起動手順と通常操作一式を確認するとともに、WebView2ランタイム未導入のWindows環境（仮想マシンを含む）でウィンドウ生成前に`MessageBoxW`の導入案内ダイアログが表示されて異常終了せずに終了すること。
  3. Ubuntu 24.04相当のLinux環境（WebKitGTK 4.1導入済み）で配布`.zip`を`unzip`展開した直後に実行権限の手動変更なしで起動し、通常操作一式と設定復元が動作すること。

## 完了条件

次の条件をすべて満たした時点でトラック2を完了とする。

1. `apps/desktop/`のv0.1が`master`へマージされ、既存の`crates/minase`および`crates/minase-core`のCIに退行がないこと。
2. `desktop-v*`タグに連動してWindows、macOS、およびLinux向けの配布成果物がGitHub Actionsで自動生成され、ライセンス文書一式とSHA-256チェックサムを含めて下書きGitHub Releaseへ添付できること。
3. 上記の検証項目（自動テスト、CI、および実機手動通し確認）をすべて満たしていること。

## 参考資料

- [統括計画：中将棋デスクトップアプリとクロスプラットフォーム配布](desktop-distribution.md)
- [トラック0：デスクトップアプリの技術構成の確定と事前検証](archived/desktop-architecture-verification.md)
- [トラック1：minase本体のクロスプラットフォーム配布バイナリ整備](archived/cross-platform-binary-release.md)
- [デスクトップアプリのワークスペース分離のADR](../adr/isolate-the-desktop-app-in-a-separate-cargo-workspace-under-apps-desktop.md)
- [Tauri v2とsidecarによるエンジン組み込みのADR](../adr/build-the-desktop-app-on-tauri-v2-and-bundle-minase-as-cpu-dispatched-sidecar-binaries.md)
- [独立タグと6系統.zipパッケージ配布のADR](../adr/distribute-the-desktop-app-as-six-per-cpu-zip-packages-under-independent-desktop-tags.md)
- [平坦ノード配列.jsonによる正準棋譜のADR](../adr/store-canonical-game-records-as-flat-node-json-files-without-os-wide-json-file-associations.md)
- [OS標準アプリデータ領域での版番号つきJSON永続化のADR](../adr/persist-desktop-settings-profiles-and-game-indices-as-versioned-json-in-os-app-data-directories.md)
- `minase-gui`リポジトリの`README.md`
- `minase-chushogi-wasm`リポジトリの`README.md`
