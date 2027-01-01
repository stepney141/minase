# デスクトップアプリ基盤と最初の公開版v0.1の設計書（トラック2）

## 先に読む要約

本書は、[中将棋デスクトップアプリとクロスプラットフォーム配布の統括計画](../desktop-distribution.md)のトラック2として、12×12盤の大型将棋である中将棋について、一般向けデスクトップアプリの最初の公開版（v0.1）を単一リポジトリ内の`apps/desktop/`に構築する計画を定める。
共通の専門用語は[統括計画の用語節](../desktop-distribution.md#共通の用語)および[競技規則書](../../rules/chu-shogi.md)に従い、本書で単に「利用者」と記す場合は開発と公開を判断する開発者を指す。
対象とするアプリの利用者はパソコンの基本操作はできるが開発ツールの導入や設定ファイルの編集には慣れていない層であり、配布アーカイブを展開するだけで人間対AI対局、AI対AI対局、合法手判定つきの自由操作（人間対人間）、リアルタイム検討、詰み探索、局面編集、ならびに棋譜と設定のローカル保存を直ちに行えるようにすることが目標である。

アプリは表示名`Minase`、実行ファイル名`minase-desktop`、OS上の識別子であるバンドルID`net.stepney141.minase`とし、RustバックエンドとOS標準のブラウザ描画部品WebViewを組み合わせるデスクトップアプリ基盤Tauri v2および共通画面部品パッケージ`@stepney141/minase-chushogi-ui`で構築する。
内部には[トラック0](desktop-architecture-verification.md)で確定した外部バイナリ同梱のTauri sidecar方式によって`minase`エンジンを子プロセス用に組み込み、64ビットx86系のx86_64版には汎用版`minase-v2`とベクトル拡張命令AVX2版`minase-v3`の2本を同梱して起動時に自動選択し、ARM系64ビットCPU向けのARM64版には`minase` 1本を同梱する。
評価関数にはニューラルネットワーク評価関数NNUEの推奨重みファイル（以下、標準評価ネット）を採用し、暗号学的ハッシュ値SHA-256で検証する別ファイルとして最初から同梱する。
単一ウィンドウの画面上で、対局と自由操作、複数候補手を並べるリアルタイム検討、詰み探索、および局面編集をRustバックエンドが保持する同一の局面および棋譜モデルの上で切り替えられる構成とする。
棋譜の保存には後続トラックでの機能追加で破壊的変更を出さないよう分岐木を親の配列添字で表す平坦ノード配列と独立した詰み探索記録欄を持つアプリ標準の正準棋譜`.json`形式（`"format": "minase-chu-kifu"`、`"schema_version": 1`）を採用し、設定はOS標準のアプリデータ領域に版番号つきJSONで保存する。
完了条件の第1は、エンジン単体のリリースと分離した独立リリースタグ（例：`desktop-v0.1.0`）および検証用の手動実行に連動して、Windows、macOS、およびLinuxの各x86_64版とARM64版からなるCPU別`.zip`配布物計6系統、許諾文書一式、ならびに`SHA256SUMS.txt`がGitHub Actionsで自動生成され、スモークテストを通過してGitHub Releaseの下書きへ添付できる状態になることである。
完了条件の第2は、初回無設定での起動から全機能モードならびに棋譜と設定の永続化までを実機で確認したうえで、既存エンジンの継続的インテグレーション（以下CI）に退行を起こさず`master`へマージされることである。

## 状態

本書は完了時点で凍結した記録であり、以後の変更を反映しない。現行の仕様はコードのコメントに、設計判断は[docs/adr/](../../adr/README.md)にある。

2027年1月1日に完了（採用）とした。
`apps/desktop/`にTauri v2と`@stepney141/minase-chushogi-ui`を用いたデスクトップアプリ`Minase`（v0.1）を構築し、標準の`minase`エンジンと標準評価ネットの同梱、基本対局と自由操作、リアルタイム検討、詰み探索、局面編集、正準棋譜`.json`と版番号つきJSONによる設定の永続化、ならびに6系統の`.zip`配布ワークフローとアプリの利用者向けの案内文書を整備した。
完了条件は、Rustの単体テストと実プロセスによる統合テスト、フロントエンドの型検査と単体テスト、GitHub Actionsの6環境における配布用`.zip`の生成と`--self-test`によるスモークテスト、実機での手動の通し確認、ならびに既存CIとマージ前の検査の通過で判定した。
仕様は`apps/desktop/src-tauri/src/`の各モジュールのコメントに、設計判断は[単一ウィンドウのセッション状態をRustバックエンドに集約するADR](../../adr/keep-desktop-session-state-in-the-rust-backend-across-one-multi-mode-window.md)、[評価ネットのディレクトリを作業ディレクトリにしてファイル名で渡すADR](../../adr/pass-evalfile-by-filename-from-the-resource-directory-and-verify-bundled-net-hashes.md)、および[効果音をWeb Audio APIで合成するADR](../../adr/synthesize-desktop-sound-effects-with-web-audio-without-bundled-audio-files.md)に、手順は[リリースの手引き](../../guides/release.md#デスクトップアプリappsdesktopのリリース手順)と[テスト運用の手引き](../../guides/testing-operations.md#デスクトップアプリappsdesktopを変更したときの追加検査)にある。

## 目的

本トラックの目的は、アプリの利用者がminaseを手元のパソコンで使うための最初の公開版を整え、マルチスレッド探索などの計算資源を活かした対局、検討、詰み探索、および局面編集を行えるようにすることである。
あわせて、[トラック3](../desktop-app-study-and-play.md)から[トラック5](../desktop-app-book-and-interchange.md)で本将棋向けグラフィカルユーザーインターフェース（以下GUI）のShogiHomeおよびチェスと将棋変種向けGUIのXBoardに相当する機能群を無理なく積み増せるよう、アプリの骨格、Rustバックエンドのエンジン管理層、および永続化基盤を確立する。

## 適用範囲

本トラックで実装する項目は次の5領域である。

1. **アプリ基盤と標準エンジンおよび評価ネットの同梱**
   - `apps/desktop/`に表示名`Minase`、実行ファイル名`minase-desktop`、バンドルID`net.stepney141.minase`を持つTauri v2のRustバックエンド（独立した`[workspace]`と`Cargo.lock`、最小対応Rust版であるMSRV `1.97`）およびNode.js 24 LTS上のビルドツールViteとTypeScriptによる画面を配置し、ルート`Cargo.toml`の`exclude`と`.gitignore`を設定してエンジン本体から分離した構成でビルドとテストを行えるようにする。
   - 同一コミットからビルドした標準`minase`（x86_64は`minase-v2`と`minase-v3`の2本、ARM64は`minase` 1本）を、配布スクリプト`scripts/release/desktop_dist.py`によりTauriのsidecar方式の配置規則に従って組み込む。
     実行時は将棋エンジン通信規約USIを指定する引数`--protocol usi`を渡し、Windowsではコンソール非表示フラグ`CREATE_NO_WINDOW`を併用して起動する。
   - AlphaZero型のモンテカルロ木探索であるPV-MCTSはv0.1の対象外とし、トラック4で扱う。
   - ビルドスクリプト`build.rs`で`crates/minase/Cargo.toml`から取得した同梱エンジンの版数と、別ファイルで同梱する標準評価ネットの取得元情報（Hugging Face Hub `stepney141/minase-nets`のリビジョンとSHA-256）をマニフェストへ固定する。
   - 実行時はエンジンの版数を`id name`応答と照合し、標準評価ネットのSHA-256を起動前のファイル検査と`isready`応答の`network_sha256`で二重に照合する。
   - アプリの起動直後から設定作業なしで対局、検討、および詰み探索を開始できる既定プロファイルを提供する。
   - 既定プロファイルの置換表容量はエンジンの標準既定値に合わせて`USI_Hash = 256` MiBとし、スレッド数`Threads`はAI対AIや先読みで2プロセスが並走しても計算機を飽和させないよう、論理コア数の半分を切り捨てて`1..=4`に収めた値（取得失敗時は`1`）とする。
2. **対局、自由操作、リアルタイム検討、詰み探索、および局面編集**
   - **人間対AI**では、先手と後手の選択、1手あたりの固定思考時間、持ち時間と秒読み、相手番に予想手を読む先読み（ponder）、複数の有望な読み筋を並べるMultiPV、開始局面の指定、英語規則オプションによる規則選択、評価値グラフと探索情報の表示、投了、ならびに新規対局を提供する。
   - v0.1の持ち時間と秒読みは標準的な秒読み1秒以上の対局を対象とし、1手の消費時間が残り持ち時間と秒読みの合計を超過したときに時間切れ負けと裁定する。
   - 規則選択では、`JCSA`（日本中将棋連盟規則のうち千日手だけを機械裁定可能な4回反復裁定`repetition:fourfold-draw`としたもの）、`lishogi`、および先行エンジンHaChu既定の`hachu`の3プリセットと、`+`で連結する個別規則オプションの設定を提供する。
   - **AI対AI**では、先手と後手それぞれの同梱`minase`に対する思考時間、スレッド数、置換表容量、およびMultiPVの設定、対局の開始と中止、ならびに評価値グラフと探索情報の記録と表示を提供する。
   - 外部エンジンの登録管理用のユーザーインターフェース（以下UI）はトラック4で拡張する。
   - **自由操作の人間対人間**では、エンジンを起動せずに`minase-core`の合法手判定のもとで盤上に自由に手を並べ、既存の分岐がある局面では読み取り専用の枝切替で手順を辿り、通常対局が可能な任意の局面から対局や検討へ移る操作を提供する。
   - 対局の進行中に自由操作、検討、詰み探索、または局面編集へ切り替える際は確認ダイアログで対局の中止と探索停止を確定させてから遷移し、終局後や自由操作中は確認なしで現在局面を引き継いで遷移する。
   - **リアルタイム検討**では、盤面の局面移動および検討中の盤上着手（自由操作と同じ分岐追加または既存枝への移動）に追従し、無制限探索`go infinite`とMultiPVによって候補手、評価値、評価値グラフ、および読み筋を常時表示する。
   - 局面移動やMultiPVの変更時は先に`stop`を送って旧`bestmove`を排出し、終局後の局面から手を戻して検討する際は先に`gameover`を送ってエンジンの終局状態を解除する。
   - 終局局面そのものでは`go`を送らずに裁定結果を表示し、検討中の`bestmove resign`は探索終了応答として消費するだけで対局結果には適用しない。
   - **詰み探索**では、攻め方の手を王手と残る王駒すべての1手捕獲（または`any_royal`選択時は王駒1枚以上への当たり）に限定するUSIコマンド`go mate`を用いる。
   - `any`、`shortest`、および`examine`の探索目標、受け方の王駒1枚または2枚だけを置いた片玉図面への対応、本手順ならびに変化ノートと余詰ノートの再生と自動再生、ならびに対局や検討の現在局面からの遷移を提供し、`go mate`の実行時にαβ探索の通常置換表が解放される前提で状態を管理する。
   - **局面編集**では、通常対局用（双方に王駒を要求）と詰み探索用（受け方の王駒1〜2枚を要求）の編集モードを備え、駒箱からの配置、移動、消去、手番切替、初期局面と全消去、編集後の付帯状態の整合検査、ならびに12×12盤面と付帯状態を表す拡張SFEN（Shogi Forsyth-Edwards Notation）とUSIの`position`文字列の読み込みおよび5欄拡張SFENの書き出しを提供する。
3. **棋譜と設定のローカル永続化**
   - 設計判断の記録（以下ADR）である[正準棋譜のADR](../../adr/store-canonical-game-records-as-flat-node-json-files-without-os-wide-json-file-associations.md)に従い、平坦ノード配列と独立した`mate_records`欄を持つ`.json`形式によって「開く」「保存」「名前を付けて保存」「新規作成」を提供する。
   - この形式は内部ヘッダに`"format": "minase-chu-kifu"`と`"schema_version": 1`を持ち、OSネイティブのファイルダイアログと未保存変更の確認ダイアログを備える。
   - 保存時は未編集の分岐、コメント、評価値、しおり、メタデータ、および詰み探索記録を欠損なく保持してアトミックに書き出し、各欄の定義は仕様の正として棋譜モジュールのソースコメントに記載する。
   - 拡張SFENおよびUSI形式の`position`文字列（開始局面と着手列）のクリップボードコピーと貼り付けを提供する。
   - [永続化のADR](../../adr/persist-desktop-settings-profiles-and-game-indices-as-versioned-json-in-os-app-data-directories.md)に従い、実行ファイルと同じフォルダへ書き込むポータブルモードは設けず、OS標準のアプリデータ領域に`{"schema_version": 1, "data": ...}`形式のJSONで設定を保存する。
   - 保存対象はウィンドウサイズ、日本語と英語の言語設定、規則の前回値、人間対AIおよびAI対AIの先後別の思考設定と持ち時間設定、ならびに効果音のオンとオフとする。
   - 書き出しは同一ディレクトリ内への一時ファイル出力、`flush`、`sync_all`、および改名置換によるアトミック保存とし、全階層の重複キー、未知フィールド、および未知版数を拒否して再起動時に復元する。
4. **基本的な操作性、音、および日英対応**
   - 外部の音声ファイルに依存せず、ブラウザ標準の`Web Audio API`（アプリの利用者の操作時に再開する`AudioContext`）で合成する着手音、成り音、および終局音と、オンおよびオフの切替を提供する。
   - キーボードショートカット（左右矢印キーによる手送り、HomeとEndによる最初と最後への移動、ならびに新規作成、開く、および保存の基本操作）を提供する。
   - `@stepney141/minase-chushogi-ui`の1回限りの言語設定関数`setLanguage`を画面部品生成前に呼び出し、言語切替時は進行中の対局があれば確認のうえで対局中止と探索停止を行い、設定を保存してWebViewを再読み込みすることで、Rust側が保持する現在棋譜と未保存状態を失わずに日本語と英語のUIを切り替える。
5. **クロスプラットフォームCI、配布ワークフロー、および初回起動案内**
   - 独立タグ`desktop-v*`、またはマージとタグ付与前の成果物検証に使う手動実行`workflow_dispatch`を起点に、[配布パッケージのADR](../../adr/distribute-the-desktop-app-as-six-per-cpu-zip-packages-under-independent-desktop-tags.md)に従う計6系統のCPU別`.zip`配布物と`SHA256SUMS.txt`をGitHub Actionsで自動生成し、タグ実行時はGitHub Releaseの下書きへ添付する。
   - 6系統の内訳は、Windows 10以降のx86_64版とARM64版のディレクトリ`.zip`、macOS 11以降のApple Silicon版とIntel版の`.zip`（外側の`.zip`直下にアドホック署名つき`Minase.app`入り`.dmg`と許諾文書一式を格納）、およびLinuxのx86_64版とARM64版のUnix実行権限`0o755`つきディレクトリ`.zip`である。
   - ビルド時は親ディレクトリのフラグ混入を防ぐため、`CARGO_ENCODED_RUSTFLAGS`の設定を拒否したうえで`RUSTFLAGS`を明示する。
   - Windowsでは、ウィンドウ生成前にシステム全体、現在のユーザー、および32ビット互換領域WOW64のレジストリからWebView2ランタイムの有無を検出し、未導入時に`MessageBoxW`で導入を案内する。
   - macOSでは`MACOSX_DEPLOYMENT_TARGET=11.0`かつSafari 16.4相当以降のWebKit、Linuxではglibc 2.39以降、WebKitGTK 4.1、および効果音出力用のGStreamer音声プラグインを導入済みのUbuntu 24.04相当とする動作要件の案内を整える。
   - 全配布物には、GPL-3.0-or-laterによるアプリ本体の`COPYING`、`LICENSE-MIT-minase-core`、GPL第3版第6条d項に基づく対応ソースタグ`desktop-vX.Y.Z`の案内、GUI側とエンジン側双方の`cargo-about`およびnpm依存ロックファイルから生成する第三者許諾文書、ならびにCC BY-SA 4.0によるベクター画像形式SVGの駒画像とCC BY 4.0による標準評価ネットそれぞれの作者、出典、および改変表示を同梱する。
   - WindowsのSmartScreen、macOSのGatekeeperと`/Applications`等のシンボリックリンクを含まない実体パスへの配置、およびLinuxでの`bin/minase-desktop`の起動手順を、案内文書とリリースノート雛形へ明記する。

次の事項は本トラックの対象外とし、後続トラックで扱う。

- 分岐（変化手順）の昇格、削除、およびマージなどのGUI編集操作、コメントとしおりの編集UI、対局履歴一覧、同梱エンジンの複数設定による同時検討、一括棋譜解析、ならびに詰み探索結果の棋譜への書き戻しはトラック3で扱う。
- 待った、今すぐ指させる、一時停止、およびヒントの各対局操作、秒読み0の切れ負けUI、フィッシャー時間制、深さとノード数および手数上限の対局制限、ならびに先獅子と成り保留の専用GUI編集もトラック3の対象とする。
- GUIからの任意の外部エンジン（USIおよびチェスエンジン通信規約CECP）の登録、PV-MCTSプロファイルへの対応、連続対局、盤駒テーマ、配色、およびレイアウトのカスタマイズ、音量スライダーと秒読み音、局面図の画像出力、ドラッグ＆ドロップと起動引数による棋譜読込、ならびに通信ログ出力はトラック4で扱う。
- 定跡機能およびXBoard PGNやlishogi棋譜との相互変換、ファイル単位の拡張SFEN＋USIテキスト一括入出力、ならびに自動保存ルールはトラック5で扱う。

## 依存関係

- [トラック0](desktop-architecture-verification.md)で策定した5本のADR（[ワークスペース分離](../../adr/isolate-the-desktop-app-in-a-separate-cargo-workspace-under-apps-desktop.md)、[Tauri v2とsidecar組み込み](../../adr/build-the-desktop-app-on-tauri-v2-and-bundle-minase-as-cpu-dispatched-sidecar-binaries.md)、[6系統.zip配布と識別子](../../adr/distribute-the-desktop-app-as-six-per-cpu-zip-packages-under-independent-desktop-tags.md)、[正準棋譜.json](../../adr/store-canonical-game-records-as-flat-node-json-files-without-os-wide-json-file-associations.md)、および[JSON永続化](../../adr/persist-desktop-settings-profiles-and-game-indices-as-versioned-json-in-os-app-data-directories.md)）と、[保存形式の単一版維持のADR](../../adr/keep-one-version-per-saved-format-and-allow-run-private-scratch-files.md)に準拠する。
- [トラック1](cross-platform-binary-release.md)のターゲット行列とビルドフラグ規約に準拠する。
- 盤面、棋譜一覧、評価値グラフ、探索情報、局面編集、確認ダイアログ、および翻訳辞書は、公開済みコミット`dcaaf1a40d00c40a2f358dbe5af2e1602ea0afbd`の40桁SHAに固定した`@stepney141/minase-chushogi-ui`から取り込む。
- 同パッケージ内の旧規則コード用モジュール（`rules`および`rule-settings-view`）は[英語規則オプション移行計画](english-rule-options.md)への追従が未完了であるためimportせず、本トラックでは`apps/desktop/`側に英語規則オプション選択UIを置いてRust側の`minase_core::Rules`で検証と正準化を行う。
- 規則の照会（合法手、移動先強調、手順再生、終局裁定）と現在棋譜の保持はRustバックエンドが`crates/minase-core`の`Game`を直接呼び出して行い、エンジン探索中もUIを詰まらせない。

## 設計判断

| 論点 | 採る方式 | 棄却した代案と理由 |
|---|---|---|
| バックエンドと画面の責務境界 | エンジンプロセス管理、USI行送受信、対局時計の裁定、`minase-core`による規則照会、現在棋譜の保持とファイル読み書き、および設定永続化をRust（Tauriコマンドとイベント）に置き、TypeScript側は画面状態と描画に専念する | 画面側へファイル読み書き、時計裁定、または棋譜の正本を寄せる案は権限管理が複雑になり、言語切替時のWebView再読み込みで編集中の棋譜が失われ、Rust単体テストで検証できる範囲も狭まるため採らない。 |
| 画面モードの統合と開始局面の境界 | 1つのデスクトップウィンドウ内で「対局と自由操作」「検討」「詰み探索」「局面編集」を同一の現在局面と棋譜モデル上で切り替える。通常対局、自由操作、および検討は双方に王駒がある局面だけを受理し、片玉図面（受け方の王駒1〜2枚のみ）は詰み探索と詰み探索用局面編集だけで受理して通常対局への直接遷移を型付きエラーで拒否する | 機能ごとに別ウィンドウへ分断する案は対局から検討や詰み探索へ移る導線を損ない、片玉図面を無検査で`Game::from_position`の通常対局へ渡す案は王駒不在のまま不整合な対局が進行するため採らない。 |
| 局面の復元、反復履歴、および詰み探索記録の分離 | 通常対局の再開、手送り、USI `position ... moves ...`の読込、および分岐移動では、5欄拡張SFENの開始局面から対象手までの着手列を`minase_core::Game`へ再生して反復履歴、先獅子、成り保留、および駒枯れ猶予状態を復元する。一方、正準棋譜の`mate_records`と詰み探索手順の再生は、問題図を起点に反復履歴を初期化し同一局面の初回再出現を攻め方失敗とする専用審判と王手条件（`all_royals`または`any_royal`）で独立に検証する | 拡張SFEN単体で通常対局の途中局面を復元する案は、反復履歴や駒枯れ猶予が失われて反復規則（`repetition:fourfold-draw`〜`repetition:forbid-fourth`）や標準駒枯れ規則`exhaustion:standard`の裁定が壊れるため採らない。逆に、通常対局の履歴をそのまま詰み探索記録の検証へ流用する案も、問題図以前の局面履歴が混入して再出現の裁定を誤るため採らない。 |
| 同梱パスの解決と`EvalFile`の作業ディレクトリ指定 | 実行ファイルの絶対パスからOS別の配置規則（Windowsは実行ファイルと同じディレクトリと`resources/`、macOSは`Contents/MacOS/`と`Contents/Resources/resources/`、Linuxの展開後`.zip`は`bin/`と`lib/Minase/resources/`）に従ってsidecarの絶対パスとリソースディレクトリを純粋関数で解決する。子プロセスの起動時は`Command::new`へsidecarの絶対パスを渡し、`Command::current_dir`を評価ネットのディレクトリに設定して`EvalFile`にはファイル名だけを送る | `EvalFile`へ絶対パスをそのまま送る案は、アプリの利用者が連続する空白やタブを含むフォルダへ`.zip`を展開した際にUSIの空白分割仕様によってパスが潰れて起動に失敗するため採らない。 |
| 終了時のプロセス回収 | 対局切替、ウィンドウ終了、アプリ終了、および管理ハンドルの`Drop`時点で、Rustバックエンドが全エンジン子プロセスへ`quit`を送り、固定上限時間`500 ms`内に終了しなければ強制停止したうえで`wait`と出力読取スレッドの`join`まで完了する（教訓[スレッドを所有するハンドルはDropで回収する](../../lessons/join-threads-on-drop.md)と同じ原則） | フロントエンドの終了イベント（`beforeunload`）だけに頼る案や強制停止後に`wait`と読取スレッドの`join`を省く案は、異常終了時にゾンビプロセスやスレッドが残留するため採らない。 |
| CPU命令セットの選択 | Windows、macOS、およびLinuxの各x86_64配布物には`x86-64-v2`の汎用版`minase-v2`と`x86-64-v3`のAVX2版`minase-v3`の2本を同梱する。起動時に`x86-64-v3`が要求する全命令（AVX、AVX2、BMI1、BMI2、FMA、F16C、LZCNT、MOVBE、SSE3〜SSE4.2、POPCNT、CMPXCHG16B、およびLAHF/SAHF）とOSXSAVEおよびXCR0によるOSのAVX状態保存を満たすときだけ`minase-v3`を選ぶ。いずれの失敗時も別バイナリへは切り替えない。CPUが`x86-64-v2`の必須命令も満たさない場合や起動前の同梱ファイル検査に失敗した場合には理由をダイアログで表示して終了し、画面表示後にエンジンの起動に失敗した場合には、編集中の未保存棋譜を失わないよう画面上で理由を表示して探索開始を中止する | AVX2フラグだけで`x86-64-v3`を判定する案はBMI2やFMAを持たないCPUで未対応命令によるクラッシュを起こし、起動失敗時の暗黙フォールバックは障害原因を隠すため採らない。 |
| 入力検証、エラー分類、および設定破損時の明示復旧 | 設定ファイル、棋譜ファイル、SFEN、およびUSI応答などの外部入力は境界で制約付きの型へ変換（parse, don't validate）し、原因別の専用エラー型を画面表示まで保持する。初回起動で設定ファイルが存在しない場合だけを既定値での初期化とし、破損、重複キー、未知フィールド、および未知の`schema_version`では黙って上書きせず、原因別のエラーダイアログで初期設定で起動するか終了するかをアプリの利用者に選ばせる。初期設定での起動が明示的に選ばれた場合に限り、既存ファイルを日時つき`.bak`へ退避したうえで初期化し、退避に失敗した場合は起動を中止する | エラーを単なる文字列へ潰したり、壊れた棋譜や設定を無言で初期化したりする案はデータ消失を隠し、逆にエラー表示後に即終了しか選べない案は設定ファイルの場所を知らないアプリの利用者が自力で復旧できなくなるため採らない。 |
| 効果音の生成方式 | 着手音、成り音、および終局音はブラウザ標準の`Web Audio API`による決定的な短い合成音で生成し、外部の音声バイナリファイルを持たない | 外部音源ファイルを同梱する案はバイナリ資産と第三者音声ライセンスの管理を増やすため採らない。 |
| アプリCIの前倒しと起動条件 | フェーズ1の時点から専用CIワークフローを稼働させ、`apps/desktop/**`だけでなく依存先の`crates/minase/**`、`crates/minase-core/**`、およびルートCargo設定の変更時にも起動して、`timeout-minutes`、`cargo nextest`、および独立MSRV検査を適用する | フェーズ4までCI構築を遅らせたり、`apps/desktop/**`の変更時だけCIを回したりする案は、実装途中のOS間不整合やエンジン側クレートの公開API変更による破損の発見が遅れるため採らない。 |

## 各論

### USI探索状態機械の契約

1プロセスにつき同時探索を最大1件に制限し、探索モードとエンジン応答を次の契約で管理する。

- **起動と準備**：起動直後に`usi`を送って`id name minase <ビルド時のエンジン版>`と`usiok`を検証し、`RuleSet`、`EvalFile`（ファイル名のみ）、`Threads`、`USI_Hash`、および必要に応じた`MultiPV`や詰み探索オプションを送って`isready`を実行する。
  `info string network_sha256 <64桁16進>`がマニフェストの期待値と一致したうえで`readyok`が返ることを要求し、`isready`中に`info string error:`またはプロセス終了が起きた場合は専用エラーとする。
  2局目以降に`RuleSet`を変更したときは、`usinewgame`（直前が終局状態なら先に`gameover`）を送ってから次の`position`を送る。
- **通常探索と先読み（ponder）**：`go`または`go ponder`の停止時は`stop`を送り、`bestmove`を受信して旧探索世代を閉じてから次の局面やオプションを送る。
  `bestmove resign`を受信したときは、対局中の通常探索および予想手が一致して`ponderhit`を送った後の探索ではエンジンの投了として終局処理を行い、予想手が外れて`stop`で取り消した先読みおよびリアルタイム検討では探索終了応答として消費するだけで盤面や勝敗を変更しない。
- **詰み探索（`go mate`）**：`go mate <ms>`の途中停止では`stop`を送った後に統計行と`checkmate`を受信して探索世代を閉じ、`go mate infinite`および制限時間内の探索完了では`stop`なしで返る`checkmate`で自然終了とする。
  `go mate`を実行するとエンジン内部でαβ探索の通常置換表が解放され、続く通常探索の開始時に再確保される前提で扱う。
- **探索破棄と拒否応答**：探索中に`gameover`または`quit`を送った場合は、`bestmove`も`checkmate`も返らない契約に合わせて待機状態を直ちに閉じる。
  一方、`info string error:`は未探索時の不正な`go`に対する拒否応答として扱い、すでに進行中の探索世代があるときに重複要求の拒否行を受信しても進行中の探索自体は終了扱いにしない。

### 正準棋譜v1のスキーマ境界と未編集情報の保持

正準棋譜（`"format": "minase-chu-kifu"`、`"schema_version": 1`）は全構造体と列挙型で未知フィールドと重複キーを拒否するため、後続トラックでスキーマ版を上げずに済むようv0.1のフェーズ1で欄と値域を確定する。

- **`Metadata`と値域**：すべて省略可能な欄として`played_at_ms`（Unixミリ秒）、`black`、`white`、`result`、`termination`、`time_control`、`title`、および`notes`を定義する。
  `result`は`black_win`、`draw`、または`white_win`をとり、`termination`は`checkmate`、`royal_capture`、`exhaustion`、`bare_king`、`repetition_draw`、`perpetual_attack_loss`、`resign`、`time_forfeit`、`max_plies`、または`aborted`をとる。
  `time_control`はタグ付き共用体とし、制限なし`none`、固定時間`fixed_movetime`、持ち時間と秒読み`byoyomi`、切れ負け`sudden_death`、フィッシャー加算`fischer`、深さ制限`fixed_depth`、およびノード数制限`fixed_nodes`を定義する。
- **本譜と分岐の保持**：`nodes`配列で同じ`parent`を持つ子ノードのうち、配列添字が最小の子を本譜と定義する。
  v0.1ではUI上で解いた詰み探索結果を新規に`mate_records`や分岐へ書き戻す編集機能は設けずトラック3で追加するが、既存の正準棋譜を開いて保存する際は、編集していない分岐、コメント、評価値、しおり`bookmarks`、メタデータ、および`mate_records`をすべて保持する。
  このうち評価値は`cp`、`+0`と`-0`を区別する符号つき`mate`、上下界`bound`、先手または手番の視点`perspective`、および読み筋`pv`で構成し、`mate_records`は[詰み探索の検討出力のADR](../../adr/expose-iterative-mate-search-up-to-8192-plies-with-examination-across-native-and-wasm-usi-behind-isready.md)が定める8種の検討ノートを`#[serde(flatten)]`なしの内部タグ構造で保持して未知フィールドを厳密に拒否する。
  自由操作や検討で途中局面から手を指したときは、同じ正準USI着手が既存の子にあればその子へ進み、なければ既存の手順を消さずに新しい子ノードを追加して進み、子ノードが複数ある局面では棋譜欄に読み取り専用の枝切替を表示する。
- **拡張SFENの境界と評価値の視点**：正準棋譜ファイルの`start_sfen`は、読み込み時に`minase_core::notation::sfen::to_extended_sfen`が出力する5欄の正準文字列と完全に一致するものだけを受理し、書き出し時も常に同形式を出力する。
  一方、局面編集UIおよびクリップボード貼り付けでは第5欄省略（4欄）と5欄の拡張SFENおよび`position ... moves ...`を受理し、Rust側で`SetupPosition`による開始局面の5欄正規化と`moves`の着手ノード展開を行う。
  エンジンが出力する手番視点の評価値はRust側で棋譜保存用の視点情報とともに正規化し、共通画面部品の評価値系列変換モジュール（`eval-series.ts`）へ渡す際に二重反転が起きないよう変換責務を一箇所に固定する。

### 標準評価ネットと同梱許諾構成

同梱する標準評価ネットは、[評価関数の手引き](../../guides/evaluation-nnue.md#探索の測定に使う標準のネット)に定める`minase-nnue-direct_a_128-lishogi-20261215-546d2085.nnue`（1,811,602バイト、SHA-256 `546d2085eeadd7bf54f4e2d3dbe777cdbf6e77698ce3187377b17a2cf3f483c7`、Hugging Face Hub `stepney141/minase-nets`リビジョン`c26d6297bfec48871bbba835caf912d7fa35216d`）とする。
配布パッケージの生成時は、`apps/desktop/src-tauri/Cargo.toml`と`crates/minase/Cargo.toml`の双方に対する`cargo-about`出力、および`apps/desktop/package-lock.json`から収集したnpm依存パッケージの第三者許諾文書を作成する。
その際、アプリ側の`cargo-about`にはTauri依存クレートがGPL-3.0-or-laterと互換のオープンソース許諾であることを検査する専用の`about.toml`を用いる。
作成した第三者許諾文書は、`COPYING`、`LICENSE-MIT-minase-core`、対応ソースタグの案内、ならびにCC BY-SA 4.0による駒SVG画像とCC BY 4.0による標準評価ネットそれぞれの帰属表示とあわせて同梱する。

## 実装フェーズ

### フェーズ1　Tauri基盤、Rustエンジン管理層、永続化層、および専用CIの実装

- ルート`Cargo.toml`の`exclude`と`.gitignore`を設定し、`apps/desktop/`に独立した`[workspace]`、`Cargo.lock`、およびエンジン版数を取得する`build.rs`を配置する。
  そのうえで、OS別の同梱パス解決関数、CPU必須命令とOSXSAVE/XCR0の検査、WindowsのWebView2レジストリ検出、USIエンジン状態機械（通常探索、先読み、詰み探索、`stop`後の排出、`gameover`、およびプロセス回収）、注入可能な時刻源による対局時計、ならびに`minase-core`による規則照会と局面再生をRustで実装する。
  あわせて、`mate_records`の専用検証とアトミック保存を含む正準棋譜v1、および破損時の退避復旧を含む版番号つきJSON設定の永続化をRustで実装する。
- `apps/desktop/`専用のCIワークフロー`.github/workflows/ci-desktop.yml`を構築する。
  このワークフローは依存クレートの変更時にも起動し、Node.js 24 LTSおよび独立MSRVであるRust `1.97`のもとで、`cargo fmt --check -p minase-desktop`、専用の`clippy.toml`と`nextest.toml`、および`timeout-minutes`を適用する。
  あわせて、`scripts/ci/check_workflow_tests.py`へデスクトップ用の`nextest`必須検査と`apps/desktop/src-tauri/.config/nextest.toml`の検査を登録する。

フェーズ1は、子プロセスなしのRust単体テスト、固定評価ネットを用いた実プロセス統合テスト、独立ワークスペースの整形検査、clippy、およびMSRV検査、ならびに`check_workflow_tests.py`がすべて通った時点で完了とする。

### フェーズ2　基本対局、自由操作、および局面編集画面の構築

- コミット`dcaaf1a40d00c40a2f358dbe5af2e1602ea0afbd`の`@stepney141/minase-chushogi-ui`を取り込み、英語規則オプション選択UI、人間対AI、AI対AI、自由操作の人間対人間（読み取り専用の既存分岐切替を含む）、通常用と詰み探索用の局面編集、クリップボードのSFENとUSIの入出力、ならびに未保存確認と未編集欄保持を備えた正準棋譜の「開く」「保存」「名前を付けて保存」「新規作成」画面を構築する。
- `Web Audio API`による基本効果音とオンおよびオフの切替、キーボードショートカット、設定破損時の退避初期化と終了の選択ダイアログ、ならびにWebView再読み込みによる日英UI切替を組み込む。

フェーズ2は、TypeScript型検査（`tsc --noEmit`）、Vitestによるフロントエンド単体テスト、Vite本番バンドルビルド、およびRustテストがすべて通った時点で完了とする。

### フェーズ3　リアルタイム検討と詰み探索画面の統合

- `go infinite`とMultiPVで局面移動に追従するリアルタイム検討モード（`stop`送信後の旧応答の排出、終局後に手を戻した際の`gameover`送信、終局局面での探索抑止、および`bestmove resign`の消費を含む）を同一ウィンドウ内へ組み込む。
- `go mate`による詰み探索画面を同一ウィンドウ内へ統合し、`any`、`shortest`、および`examine`の各探索目標、`all_royals`と`any_royal`の王手条件、片玉図面、本手順ならびに変化ノートと余詰ノートの再生および自動再生、ならびに対局と検討の現在局面からの遷移を実装する。

フェーズ3は、全4モード間の画面遷移と状態同期のVitest単体テスト、TypeScript型検査、および詰み探索から通常検討への復帰を含む実プロセス統合テストがすべて通った時点で完了とする。

### フェーズ4　配布ワークフロー、許諾同梱、および初回公開準備

- `desktop-v*`タグおよび`workflow_dispatch`に連動して6系統の`.zip`配布物と下書きリリースを生成するワークフロー`.github/workflows/release-desktop.yml`を実装する。
  このワークフローでは、タグ版数と`tauri.conf.json`、`Cargo.toml`、および`package.json`の一致検査、標準評価ネットの取得とSHA-256検証、GUI、エンジン、およびnpm依存の全許諾文書の生成、Unix実行権限`0o755`を保持した`.zip`およびmacOSのアドホック署名つき`.dmg`入り`.zip`のパッケージ作成、`--self-test`による6環境の自動スモークテスト、ならびに`SHA256SUMS.txt`の生成を行い、パッケージ作成スクリプトの単体テストをPython CIへ登録する。
- 初回起動案内とアプリの利用者向けの手引きとして`docs/user/ja/`、`docs/user/en/`、`README.md`、および`README.ja.md`を更新し、リリースの手引き`docs/guides/release.md`とテスト運用の手引き`docs/guides/testing-operations.md`を整備したうえで、出荷用アーカイブでの検証を実施する。

フェーズ4は、「完了条件」節の全項目を満たした時点で完了とする。

## 検証

テストは教訓[テストは判断のある段で、その段の入力で検査する](../../lessons/test-each-decision-at-the-stage-that-makes-it.md)に従い、判断と資源を分離して設計する。

- **子プロセスなしのRust単体テスト**では、まずOS別の同梱パス解決、CPU命令とOSXSAVE/XCR0の選択ロジック、WebView2の版文字列とレジストリ候補値の判定、および`id name`や`network_sha256`の不一致を型付きエラーとするマニフェスト照合を検査する。
  次に、USIプロトコル状態機械（通常探索、先読みの一致と不一致、`go mate`の`stop`終了と`infinite`自然終了、`gameover`破棄、対局と検討での`bestmove resign`の分岐、`info string error:`拒否、および`RuleSet`変更時の`usinewgame`）を検査する。
  続いて、`elapsed > remaining + byoyomi`の境界を含む注入時刻での時計計算、通常棋譜の`Game`再生と`mate_records`の専用審判検証、正準棋譜`.json`における未編集欄と分岐を保持した往復変換および破損や未知版数の拒否、ならびに設定永続化における重複キー、未知フィールド、および未知版数の拒否とアトミック置換および`.bak`退避を網羅する。
- **代表例に限定した実プロセス統合テスト**では、事前ビルドした`minase`バイナリのパスを環境変数で明示して本番のエンジン管理層を起動し、リポジトリ同梱のテスト用軽量固定ネット`crates/minase/nets/test-layer-stack.bin`と最小置換表`USI_Hash=1`を用いる。
  この条件のもとで、USI握手、規則設定と`state`照合、`go depth 1`、`go mate`、`stop`後の応答排出、`go mate`から通常探索への復帰、ならびに終了時と`Drop`時の強制プロセス回収および読取スレッドの`join`（応答しない模擬子プロセスを含む）を検査する。
- **フロントエンド検証**では、TypeScript型検査、規則オプションUI、モード遷移、評価値の視点変換、分岐切替、効果音制御、および言語切替時の状態更新を対象とするVitest単体テスト、ならびに本番ビルドを通す。
- **6系統パッケージの自動スモークテストと初回公開前の実機手動確認**では、まずGitHub Actionsの6環境すべて（Windowsのx86_64とARM64、macOSのApple SiliconとIntel、およびLinuxのx86_64とARM64）で最終配布`.zip`を別ディレクトリへ展開する。
  そのうえで、アプリ実行ファイルに組み込む自動自己検証モード`minase-desktop --self-test`とパッケージ検査スクリプトにより、同梱標準評価ネットのSHA-256照合、sidecar起動、`isready`、`go depth 1`、`go mate`、設定の保存と再読込、macOSの`codesign --verify --deep --strict`、Windowsでのコンソール非表示、Linuxの`0o755`権限保持、許諾文書一式の存在、および子プロセス回収を確認する。
  次に、`master`へのマージと公開タグ付与に先立ち、`workflow_dispatch`で生成した配布`.zip`を用いて次の3環境で実機の手動通し確認を行う。
  共通の確認項目は、初回無設定での起動、人間対AIでの着手、自由操作、リアルタイム検討への移行、詰み探索の実行と手順再生、局面編集、正準棋譜の保存と再読込、日英切替と設定変更の再起動後の復元、および効果音出力とする。
  OS固有の初回起動保護と画面描画は各OSの代表機で確認し、Intel Mac、Windows ARM64、およびLinux ARM64におけるCPU別バイナリの起動は上記6環境のCI自動スモークテストで担保する。
  1. Apple実機（Apple SiliconまたはIntel、macOS 11以降かつSafari 16.4相当以降のWebKit環境）のFinder上で配布`.zip`を展開して`.dmg`を開き、`/Applications`などのシンボリックリンクを含まない実体パスへ`Minase.app`を配置したうえで、Gatekeeper隔離属性つきの初回起動許可手順が案内文書どおりに完了し、上記の共通確認項目がすべて動作することを確認する。
  2. Windows 10または11のx86_64実機でSmartScreen警告からの初回起動手順と上記の共通確認項目を確認するとともに、WebView2ランタイム未導入のWindows環境（仮想マシンを含む）でウィンドウ生成前に`MessageBoxW`の導入案内ダイアログが表示され、異常終了せずに終了することを確認する。
  3. Ubuntu 24.04相当のLinux x86_64環境（glibc 2.39以降、WebKitGTK 4.1導入済み）で配布`.zip`を`unzip`展開した直後に、実行権限の手動変更なしで`bin/minase-desktop`が起動し、上記の共通確認項目がすべて動作することを確認する。

## 完了条件

次の条件をすべて満たした時点でトラック2を完了とする（下書きリリースの一般公開操作自体は利用者の判断で行う）。

1. `apps/desktop/`のv0.1が`master`へマージされ、既存の`crates/minase`および`crates/minase-core`のCI（`.github/workflows/ci.yml`）と[テスト運用の手引き](../../guides/testing-operations.md#マージ前の検査)が定めるマージ前検査に退行がないこと。
2. `desktop-v*`タグ（および検証用`workflow_dispatch`）に連動してWindows、macOS、およびLinux向けの6系統`.zip`配布成果物がGitHub Actionsで自動生成され、許諾文書一式と`SHA256SUMS.txt`を含めて下書きGitHub Releaseへ添付する手順が検証済みであること。
3. 上記の検証項目（Rust単体テストと実プロセス統合テスト、フロントエンド型検査と単体テスト、6系統CIスモークテスト、および3環境の実機手動通し確認）をすべて満たしていること。

## 参考資料

- [統括計画：中将棋デスクトップアプリとクロスプラットフォーム配布](../desktop-distribution.md)
- [トラック0：デスクトップアプリの技術構成の確定と事前検証](desktop-architecture-verification.md)
- [トラック1：minase本体のクロスプラットフォーム配布バイナリ整備](cross-platform-binary-release.md)
- [規則コードの英語オプション表記への移行](english-rule-options.md)
- [デスクトップアプリのワークスペース分離のADR](../../adr/isolate-the-desktop-app-in-a-separate-cargo-workspace-under-apps-desktop.md)
- [Tauri v2とsidecarによるエンジン組み込みのADR](../../adr/build-the-desktop-app-on-tauri-v2-and-bundle-minase-as-cpu-dispatched-sidecar-binaries.md)
- [独立タグと6系統.zipパッケージ配布のADR](../../adr/distribute-the-desktop-app-as-six-per-cpu-zip-packages-under-independent-desktop-tags.md)
- [平坦ノード配列.jsonによる正準棋譜のADR](../../adr/store-canonical-game-records-as-flat-node-json-files-without-os-wide-json-file-associations.md)
- [OS標準アプリデータ領域での版番号つきJSON永続化のADR](../../adr/persist-desktop-settings-profiles-and-game-indices-as-versioned-json-in-os-app-data-directories.md)
- [単一ウィンドウのセッション状態をRustバックエンドに集約するADR](../../adr/keep-desktop-session-state-in-the-rust-backend-across-one-multi-mode-window.md)
- [評価ネットのディレクトリを作業ディレクトリにしてファイル名で渡すADR](../../adr/pass-evalfile-by-filename-from-the-resource-directory-and-verify-bundled-net-hashes.md)
- [効果音をWeb Audio APIで合成するADR](../../adr/synthesize-desktop-sound-effects-with-web-audio-without-bundled-audio-files.md)
- [保存する各ファイル形式の版を1つに保つADR](../../adr/keep-one-version-per-saved-format-and-allow-run-private-scratch-files.md)
- `minase-chushogi-ui`リポジトリ（コミット`dcaaf1a40d00c40a2f358dbe5af2e1602ea0afbd`）
- `minase-gui`リポジトリ（コミット`fa1fecf`：`src/main.rs`、`web/src/shared/game.ts`）
- `minase-chushogi-wasm`リポジトリ（コミット`fc34dfb`：`site/shared/header.ts`、`site/analysis/`）
