# 中将棋デスクトップアプリとクロスプラットフォーム配布の統括計画

## 先に読む要約

本計画は、中将棋エンジンminaseと一般向けのデスクトップアプリをWindows、macOS、およびLinuxへ配布するための6本のサブ計画を束ねる。
対象となるトラック0からトラック5を通じ、単一リポジトリ（monorepo）の構成方針、共通する設計原則、実行の順序、および全体の完了条件を定める。
本計画の起案時点のminaseはLinux中心のビルドと開発用のWebランチャー`minase-gui`を前提としており、アプリの利用者がパソコンでインストーラーの実行や圧縮ファイルの展開だけですぐに対局、検討、棋譜保存、および詰み探索を行える一般向けの手段がなかった。
ブラウザだけで動く対局アプリ（`apps/wasm`）は導入の障壁が低いが、シングルスレッド実行とWebAssemblyの制約により、手元の計算資源を活かした探索、外部エンジンの利用、およびローカルファイルへの永続化には向かない。

そこで本計画では、minase本体のリポジトリにデスクトップアプリをmonorepoとして収め、RustのバックエンドとOS標準のブラウザ描画部品であるWebViewを組み合わせるデスクトップアプリ基盤のTauri v2と、`packages/chushogi-ui/`に置く既存のユーザーインターフェース（以下UI）用の共通部品パッケージ`@stepney141/minase-chushogi-ui`を土台にする。
そのうえで、本将棋向けのShogiHomeおよびチェスと将棋変種向けのXBoardが備える対局、分岐つき棋譜編集、リアルタイム検討、一括棋譜解析、詰み探索、局面編集、エンジン管理、連続対局、見た目のカスタマイズ、および定跡の機能を段階的に実装する。
あわせて、minase本体のリリース基盤を整備し、代表的な本将棋エンジンであるやねうら王のリリース構成を参考に、Windows、macOS、およびLinux向けの汎用64ビット、CPUのベクトル拡張命令であるAVX2、およびARM系64ビットCPU向けのARM64を含む計9系統の配布バイナリを自動生成してGitHub Releaseの下書きへ添付し、確認後に手動公開する手順を確立する。
配布にあたり有償のコード署名やmacOSの公証には費用をかけず、デスクトップアプリは全OSとも外側のアーカイブをCPU別の`.zip`（WindowsとLinuxは展開してすぐ起動できるディレクトリ一式、macOSは有償証明書を使わないアドホック署名つき`.dmg`と許諾文書を収めた構成）に統一して初回起動手順の案内とともに運用する。
アプリへ同梱するminaseエンジンの実行形態は、[トラック0](archived/desktop-architecture-verification.md)の実測と比較検証に基づき、外部バイナリを同梱するTauri標準のsidecar方式でCPU命令セット別に自動選択する構成（x86_64は汎用版とAVX2版の2本同梱、ARM64は1本同梱）を採用し、棋譜は分岐を平坦なノード配列で表す`.json`ファイル、設定と履歴索引はOS標準のアプリデータ領域に置く版番号つきJSONファイルで管理する。
完了条件は、トラック0からトラック5までの全サブ計画が完了して`master`へマージされ、Windows、macOS、およびLinuxで動作するエンジン単体のバイナリとデスクトップアプリについて、下書きリリースの自動生成と手動公開の手順が確立することである。

## 状態

本計画は進行中である。
2026年12月18日に起案し、[トラック1：クロスプラットフォーム配布バイナリ整備](archived/cross-platform-binary-release.md)を2026年12月28日に、[トラック0：技術構成の確定と事前検証](archived/desktop-architecture-verification.md)および[トラック2：デスクトップアプリ基盤と最初の公開版](archived/desktop-app-mvp.md)を2027年1月1日に完了して`master`へマージした。
トラック3からトラック5は起案の段階にあり、未着手である。
2026年12月18日の利用者の決定により、開発用の`minase-gui`は非公開の開発道具として残しつつ一般向けにはデスクトップアプリへ一本化すること、デスクトップアプリと各トラックの設計書をminase本体のmonorepoに置くこと、および後述の「適用範囲」節で定めるカテゴリ1から6のShogiHomeとXBoardの主要機能を段階的にすべて計画へ含めることが確定している。
同日の決定ではあわせて、配布バイナリをWindows（汎用64ビット、AVX2、ARM64）、Intel Mac、Apple Silicon、およびLinuxのすべてを対象とし、署名や公証には費用をかけないことも定めた。
続く2027年1月1日の利用者の決定では、同梱エンジンにTauriのsidecar方式を採用し、全OSの配布パッケージの外側をCPU別の`.zip`（macOSはShogiHomeにならいアドホック署名つき`.dmg`と許諾文書を収めた`.zip`、LinuxはGNU Cライブラリであるglibc 2.39以降とLinux用のWebView部品であるWebKitGTK 4.1を必須とする実行権限つき`.zip`）に揃えた。
同日にはさらに、アプリ標準の正準棋譜形式の拡張子を`.json`としつつOS全体の`.json`拡張子の関連付けを登録しないこと、設定と履歴索引は実行ファイルと同じフォルダへ保存するポータブルモードを設けずOS標準のアプリデータ領域に置く版番号つきJSONに一本化すること、ならびに表示名`Minase`、実行ファイル名`minase-desktop`、OS上のアプリの識別子であるバンドルID`net.stepney141.minase`、および独立タグ`desktop-vX.Y.Z`を用いることも定めた。
次の一手は、利用者の着手指示を受けて[トラック3：棋譜編集・検討・解析・対局操作の充実](desktop-app-study-and-play.md)の実装へ進むことである。

## 目的

本計画の目的は、深いパソコン知識を持たない中将棋愛好家などのアプリの利用者やエンジンの利用者が、minaseを手元のパソコンで無理なく使える環境を整備することである。
中将棋には本将棋のShogiHomeや将棋所にあたる手軽な標準デスクトップ向けグラフィカルユーザーインターフェース（以下GUI）が存在せず、既存のXBoardおよびWinBoardは設定手順や、獅子、角鷹、および飛鷲が1手で2回続けて動く2段階移動の入力が複雑である。
minase単体のWindows版やmacOS版バイナリを公開しても、評価関数用のニューラルネットワーク（NNUE、以下、評価ネット）の個別取得と通信プロトコルの設定をエンジンの利用者へ求める限り、普及の障壁は高いまま残る。

したがって本計画は、エンジン単体の配布バイナリの整備と、最新のminaseおよび標準評価ネットを最初から備えたデスクトップアプリの整備を一体として進める。
単体エンジンをXBoardや自前のツールから使いたいエンジンの利用者にはトラック1の配布バイナリを届け、対局から検討、棋譜管理、詰み探索までを1つのアプリで完結させたいアプリの利用者にはトラック2以降のデスクトップアプリを届ける。

## 適用範囲

本計画は、ShogiHomeおよびXBoardの主要機能を次の6カテゴリへ分類し、6本のサブ計画（トラック0からトラック5）へ割り当てて実装する。
専門用語の定義は後述の「共通の用語」節にまとめる。

### 機能カテゴリと担当トラックの対応表

| カテゴリ | 対象となる主な機能群 | 担当トラック | 主な確認方法 |
|---|---|---|---|
| カテゴリ1：対局機能 | 人間対AI、AI対AI、自由操作の人間対人間、持ち時間、秒読み、切れ負け、およびフィッシャー時間制、深さとノード数の制限、先読み、待った、今すぐ指させる、一時停止、ヒント、対局設定プリセット、連続対局（局数、先後入替、開始局面集、および集計） | トラック2：基本対局、トラック3：時間制と対局操作、トラック4：連続対局 | 対局状態機械と時計の単体テスト、固定モックおよび実エンジンによる通信と回収のテスト、手動通し確認 |
| カテゴリ2：棋譜の管理と編集 | 変化手順の分岐を含む正準棋譜の保存、読込、およびマージ、コメント、評価値、および消費時間の編集、しおり、履歴一覧、対局メタデータ、外部棋譜（XBoard PGN、lishogi棋譜、ならびに拡張SFENとUSI）の相互変換と一括変換、自動保存ルール | トラック2：正準形式の保存と読込、トラック3：分岐とコメントとしおりと履歴、トラック5：外部変換と一括変換と自動保存 | 棋譜木不変条件と往復変換の単体テスト、`minase-core`による合法性検証テスト |
| カテゴリ3：検討、解析、および詰み探索連携 | リアルタイム検討、複数設定および複数エンジンによる同時検討、読み筋プレビューと変化取り込み、盤面矢印、評価値と勝率換算のグラフ、棋譜全体と指定区間の一括自動解析、詰み探索（最短手数、余詰、および片玉図面）と棋譜への書き戻し | トラック2：リアルタイム検討と詰み探索、トラック3：複数設定同時検討と一括解析と矢印と勝率グラフ、トラック4：外部エンジンでの複数同時検討 | 解析ジョブと変換式の単体テスト、固定ネットを用いた探索と詰み探索の結合テスト |
| カテゴリ4：局面編集 | 駒箱からの配置、移動、および消去、拡張SFEN入出力、上下と左右の反転、問題図テンプレート、中将棋固有の付帯状態（先獅子と成り保留）のGUI編集 | トラック2：基本編集、トラック3：反転とテンプレートと先獅子と成り保留 | 拡張SFEN往復と`minase`への`position sfen`受理テスト |
| カテゴリ5：エンジンと定跡の管理 | 標準minaseと標準評価ネットの同梱、GUIからの任意USIおよびCECPエンジン登録とオプション自動列挙ならびにプロファイル保存、評価ネット管理、中将棋向け定跡の閲覧、編集、取り込み、ならびに対局と検討での利用 | トラック2：標準同梱、トラック4：任意エンジンとネット管理、トラック5：定跡 | オプションパーサと定跡照合の単体テスト、外部エンジン接続と棋譜一致の統合テスト |
| カテゴリ6：見た目、音、および操作性 | 基本効果音、秒読み音と音量調整、キーボードショートカット、日英切替、盤駒テーマ、ライトとダークの配色、画面レイアウト調整、局面図のPNGとSVG出力、ウィンドウへのドラッグ＆ドロップと起動引数による棋譜読込、通信ログ出力 | トラック2：基本音とショートカットと日英切替、トラック4：テーマとレイアウトと画像出力とOS統合とログ | 設定永続化と画像生成の自動テスト、各OSビルド成果物での手動通し確認 |

### サブ計画の一覧

各トラックの具体的な作業内容と検証条件は、それぞれの設計書が定める。

| トラック | 設計書 | 主な役割 | 前提 |
|---|---|---|---|
| 0 | [デスクトップアプリの技術構成の確定と事前検証](archived/desktop-architecture-verification.md) | monorepoの境界、Tauri v2のOS別検証、minase組み込み方式の比較検証、正準棋譜形式と永続化設計、およびアプリ識別とライセンス構成の確定 | なし |
| 1 | [minase本体のクロスプラットフォーム配布バイナリ整備](archived/cross-platform-binary-release.md) | Windows、macOS、およびLinux向けエンジンバイナリ9系統の自動ビルド、スモークテスト、および下書きGitHub Releaseへの添付 | なし |
| 2 | [デスクトップアプリ基盤と最初の公開版v0.1](archived/desktop-app-mvp.md) | Tauri v2アプリ構築、標準minaseと標準評価ネットの同梱、基本対局、リアルタイム検討、詰み探索、局面編集、棋譜と設定の永続化、初回の下書きリリースの生成 | トラック0、トラック1 |
| 3 | [デスクトップアプリの棋譜編集・検討・解析・対局操作の充実](desktop-app-study-and-play.md) | 分岐編集、コメント、しおり、履歴、同梱エンジンの複数設定による同時検討、一括棋譜解析、勝率グラフ、矢印、待った等の対局操作、フィッシャー時間制、中将棋固有の局面編集 | トラック2 |
| 4 | [デスクトップアプリのエンジン管理・連続対局・カスタマイズ](desktop-app-engines-and-customization.md) | GUIからのUSIおよびCECPエンジン登録とオプション管理、外部エンジンでの同時検討、連続対局、盤駒テーマとレイアウト調整、局面図の画像出力、ドラッグ＆ドロップと起動引数による棋譜読込、通信ログ出力 | トラック2、トラック3 |
| 5 | [デスクトップアプリの定跡と外部棋譜連携](desktop-app-book-and-interchange.md) | 中将棋向け定跡の閲覧、編集、および利用、XBoard PGNやlishogi棋譜との相互変換、一括変換、自動保存ルール | トラック3、トラック4 |

### 対象外とする事項

次の事項は本計画の対象外とする。

- 開発用のWebランチャー`minase-gui`の一般公開やデスクトップアプリへの統合は行わず、`minase-gui`は[共通UI部品とブラウザ版WASMのmonorepo統合](archived/monorepo-ui-and-wasm.md)で2027年1月2日に廃止して非公開のままアーカイブした。
- XBoardが備えるインターネット上の対局サーバーへの接続、`cmail`によるメール対局、および中将棋以外のチェス変種への対応は対象外とし、本アプリはローカルでの対局、検討、および研究に特化する。
- Apple Developer Programの有料証明書によるmacOS公証やWindows向けの有償コード署名証明書の導入は行わず、未署名またはアドホック署名の範囲で運用する。
- iOSおよびAndroid向けのネイティブアプリ配布は対象外とし、スマートフォンやタブレットには既存のブラウザ版（`apps/wasm`、公開URLは`https://stepney141.net/minase/wasm/`）で対応する。
- `crates/minase`および`crates/minase-core`へGUI依存やJavaScript依存は持ち込まず、依存の向きは常にアプリ側からエンジン側への一方向とする。

### 関連リポジトリとの役割分担

本計画の対象と、それに関連するコンポーネントは、次の役割分担で並存する。
2026年12月18日の決定のうち`minase-gui`を非公開の開発道具として残す部分は、2027年1月1日の利用者の決定により、`minase-gui`を廃止して共通UI部品とブラウザ対局アプリを`minase`のリポジトリへ統合する内容に置き換わった（[共通UI部品とブラウザ版WASMのmonorepo統合](archived/monorepo-ui-and-wasm.md)）。

| 対象 | 置き場と公開状態 | 役割 |
|---|---|---|
| エンジンと規則ライブラリ | `stepney141/minase`（`crates/`、公開） | `minase-core`、USIおよびCECP対応エンジン`minase`、ならびに各OS向け単体の配布バイナリ |
| 一般向けデスクトップアプリ | `stepney141/minase`（`apps/desktop/`、公開、本計画で新設） | Windows、macOS、およびLinuxで対局と検討を行うための総合GUIアプリ |
| 共通UI部品 | `stepney141/minase`（`packages/chushogi-ui/`、公開） | 盤、棋譜、評価値グラフ、探索情報など、特定のフレームワークに依存しないTypeScript部品、CSS、および駒SVG |
| ブラウザ対局アプリ | `stepney141/minase`（`apps/wasm/`、公開） | インストール不要の入門用およびモバイル用のWebAssembly対局アプリ |
| オンラインBot配備 | `stepney141/minase`（`tools/lishogi-bot/`、公開） | lishogi上のBotアカウント専用ブリッジとDocker配備一式 |

### 共通の用語

- **monorepo**：`crates/`に置くエンジン本体と`apps/desktop/`に置く一般向けデスクトップアプリを同じ`stepney141/minase`リポジトリで管理する構成をいう。
- **Tauri v2**：RustのバックエンドとOS標準のWebView（WindowsのWebView2、macOSのWKWebView、LinuxのWebKitGTK）でデスクトップアプリを構成するフレームワークをいう。
- **USI / CECP**：GUIと将棋やチェスのエンジンが標準入出力で1行ずつ通信するためのプロトコルである。USIはUniversal Shogi Interfaceの略で将棋系エンジンが用い、CECPはChess Engine Communication Protocolの略でXBoardおよび既存の中将棋エンジンHaChuが用いる。
- **NNUE（評価ネット）**：着手ごとに差分更新できる評価関数用の小型ニューラルネットワークであり、外部の`.nnue`ファイルとして読み込む。**標準評価ネット**は、Hugging Face Hubの`stepney141/minase-nets`からファイル検証用の暗号学的ハッシュ値（SHA-256）を照合してアプリ配布物へ別ファイル同梱する推奨ネットをいう。
- **sidecar（`externalBin`）**：Tauriのバンドラーが、OS、CPU、および実行環境の組を表すターゲットトリプル付きの名前で入力された実行ファイルをアプリへ同梱し、実行時に子プロセスとして起動する仕組みをいう。
- **単一バイナリ内包方式**：デスクトップアプリのRust実行ファイル自身に`minase`クレート（Rustのライブラリ単位）をリンクし、専用サブコマンドを付けて自分自身を子プロセスとして起動する方式をいう。
- **正準棋譜形式**：変化手順の分岐、指し手コメント、評価値、消費時間、採用規則、対局メタデータ、しおり、および独立した詰み探索記録を平坦ノード配列で損失なく保存する本アプリ標準の`.json`棋譜ファイル（内部ヘッダ`"format": "minase-chu-kifu"`、`"schema_version": 1`）をいう。
- **拡張SFEN / PGN**：拡張SFENは中将棋の12×12盤面、手番、先獅子、および成り保留などを1行で表す局面表記であり、PGN（Portable Game Notation）はXBoard等が使うテキスト棋譜形式である。
- **SSE4.2 / AVX2 / ARM64**：CPU命令セットの区分である。x86_64ではSSE4.2相当の汎用64ビット拡張水準である`x86-64-v2`と、AVX2やBMI2などを含む高速なベクトル拡張水準である`x86-64-v3`を出し分ける。Apple SiliconやWindowsおよびLinuxのARM機が搭載するARM系64ビットCPUにはARM64（`aarch64`）を用いる。
- **アドホック署名 / Gatekeeper / SmartScreen**：アドホック署名は有償証明書を使わずにmacOSバイナリへ付与する簡易署名である。macOSのGatekeeperとWindowsのSmartScreenは、未公証または未署名のダウンロードされた実行ファイルに対して警告や実行制限を行うOSの保護機能である。
- **MultiPV / ponder / フィッシャー時間制**：MultiPVは複数の有望な読み筋（PV）を同時に出力する機能、ponderは相手の手番中に予想手を読んでおく先読み機能、フィッシャー時間制は1手指すごとに一定時間を残り時間へ加算する持ち時間方式である。
- **ADR / CI / MSRV / LTO / `bench`不変検査**：ADRは設計判断の記録（`docs/adr/`）、CIは継続的インテグレーション、MSRVは最小対応Rustバージョン、LTOはリンク時最適化、`bench`不変検査は探索結果を変えない変更で固定局面の探索ノード数と最善手が変わらないことを確かめる既存のCI検査である。
- **`mimalloc` / `ort`**：`mimalloc`は`minase`実行ファイルが採用している高速なメモリアロケータ、`ort`はONNX Runtimeを動的読み込みする推論用Rustクレート（AlphaZero型のモンテカルロ木探索であるPV-MCTSでのみ使用する）である。

## 依存関係

トラック0とトラック1は互いに独立しているため、どちらから着手しても並行して進めてもよい。
トラック2は、トラック0で確定した技術構成と正準棋譜スキーマ、およびトラック1で確立したクロスプラットフォームのエンジンビルド設定を前提とする。
トラック3はトラック2のアプリ基盤と正準棋譜モデルを前提とする。
トラック4は、トラック2のエンジン起動基盤に加えて、トラック3で拡張する分岐棋譜、時間制御、および同時検討の基盤の上で外部エンジン対応と連続対局を実装するため、トラック2とトラック3の完了を前提とする。
トラック5は、トラック3の分岐棋譜モデルとトラック4のエンジン設定基盤の上で実装する。

既存の`crates/minase`のUSI実装（`crates/minase/src/protocol/usi.rs`）は、`depth`、`nodes`、`movetime`、`btime`、`wtime`、`binc`、`winc`、`byoyomi`、`ponder`、`infinite`、`mate`、`MultiPV`、`EvalFile`、`RuleSet`、`ResignValue`、`ByoyomiMargin`、ならびに`DrawValueBlack`と`DrawValueWhite`をすでに備えている。
[トラック0の照合](../adr/build-the-desktop-app-on-tauri-v2-and-bundle-minase-as-cpu-dispatched-sidecar-binaries.md)により、フィッシャー時間制、深さとノード数の制限、`go infinite`によるリアルタイム検討、および`go mate`による詰み探索について`crates/minase`側の改修は不要であることが確定した。
一方でGUIバックエンドは、`stop`送信後の古い`bestmove`の排出、終局後の検討開始前の`gameover`送信、詰み探索時の通常の置換表の解放、ならびにAlphaZero型のPV-MCTS（`--search mcts`）における`go depth`拒否と完了時のみの`MultiPV`出力というプロトコル上の契約を守って実装する。
完了済みの[規則コードの英語オプション表記への移行](archived/english-rule-options.md)に合わせて規則保存には`minase_core::Rules::to_string()`の正準文字列のみを用い、起案中の[XBoardでの人間対局に向けたCECP機能追加](cecp-xboard-human-play.md)と着手の時期が重なる場合はCECP対局の扱いを合わせて調整する。

共通UIパッケージ`@stepney141/minase-chushogi-ui`は、ルートのnpm workspacesへ`packages/chushogi-ui/`として登録し、デスクトップアプリとブラウザ版の両方から参照する（[npm workspacesで管理するADR](../adr/manage-the-shared-ui-and-both-apps-as-npm-workspaces-in-the-minase-repository.md)）。
デスクトップアプリ向けの純粋な画面部品（分岐ツリー表示、盤面矢印、勝率グラフ、盤駒テーマ等）を`packages/chushogi-ui/`へ追加する場合は、同じコミットでブラウザ版`apps/wasm`の型検査とテストも通す。

## 設計判断

全トラックに共通する設計判断は次のとおりである。

| 論点 | 採る方式 | 棄却した代案と理由 |
|---|---|---|
| デスクトップGUI基盤 | Tauri v2（Rustバックエンド＋OS標準WebView＋`minase-chushogi-ui`） | ElectronはChromiumとNode.jsの同梱により配布サイズとメモリ消費が大きく保守負荷も高いため採らない。RustネイティブGUIは`minase-chushogi-ui`の資産を捨てて12×12盤面と日本語描画を二重管理することになるため採らない。ローカルサーバー＋既定ブラウザ起動はウィンドウ終了とプロセス終了の不一致やファイル操作の煩雑さからアプリの利用者向けの総合GUIに適さないため採らない。 |
| リポジトリ構成とCargo境界 | `stepney141/minase`内の`apps/desktop/`に置くmonorepoとし、ルート`Cargo.toml`から`exclude`したうえで、Rust `1.97`以降とNode.js 24 LTSを前提とする独立した`[workspace]`と`Cargo.lock`を`apps/desktop/src-tauri/`に置く（[ワークスペース分離のADR](../adr/isolate-the-desktop-app-in-a-separate-cargo-workspace-under-apps-desktop.md)） | 別リポジトリに分ける案は計画書、エンジン版数、およびリリース管理が分散するため採らない。ルートCargoワークスペースの`members`へ直接加える案はTauriの依存クレートとLinuxのGTKやWebKitGTKシステムパッケージをエンジン本体の高速なCIやMSRV検査へ波及させるため採らない。 |
| ライセンス構成と評価ネット同梱 | `apps/desktop/`本体のライセンスはGPL-3.0-or-laterとし、評価ネット（CC BY 4.0）はバイナリへ埋め込まず別ファイルとして同梱してSHA-256を検証する。配布物ごとにGPL第3版第6条d項に基づく対応ソースタグ案内、`minase-core`のMIT本文、`cargo-about`とnpm依存から生成した第三者許諾文書、ならびにCC BY-SA 4.0の駒SVGと評価ネットの出典および改変表示を含める（[配布パッケージのADR](../adr/distribute-the-desktop-app-as-six-per-cpu-zip-packages-under-independent-desktop-tags.md)） | 評価ネットを実行ファイルへ埋め込む案はCC BY 4.0とGPL-3.0-or-laterを単一バイナリへ結合する解釈上の懸念を生み、ネット単独の更新も難しくなるため採らない（[browser-wasm-app.md](archived/browser-wasm-app.md)と同じ原則）。`apps/desktop/`のライセンスを未定のまま進める案は既存の[ライセンスADR](../adr/license-library-under-mit-and-engine-under-gpl.md)がクレート外のファイルへライセンスを付与していないため採らない。 |
| 同梱minaseの組み込み方式 | Tauriの`externalBin`による案Bのsidecar方式を採用し、x86_64版には`minase-v2`と`minase-v3`の2本を同梱して起動時のCPU命令セット判定で自動選択し、ARM64版には`minase` 1本を同梱する（2027年1月1日の利用者の決定、[sidecar組み込みのADR](../adr/build-the-desktop-app-on-tauri-v2-and-bundle-minase-as-cpu-dispatched-sidecar-binaries.md)） | 案Cとして同一プロセス内でminaseをライブラリとして直接スレッド起動する方式は異常終了時に編集中の棋譜ごとGUIが落ち通信経路も二重になるため棄却し、案Aの単一バイナリ内包方式はx86_64の単一アーカイブ内でのCPU命令セットの出し分けができずGUIの再ビルド時間も長いため採らない。 |
| 配布形式と署名および公証 | 有償のコード署名とApple公証は行わず、全OSとも外側のアーカイブをCPU別の`.zip`計6系統に統一する。Windowsは展開してすぐ起動できるディレクトリ一式の`.zip`とし、macOSは`signingIdentity: "-"`と`MACOSX_DEPLOYMENT_TARGET=11.0`を指定したアドホック署名つき`.dmg`と許諾文書をShogiHomeにならって収めた`.zip`とし、Linuxはglibc 2.39以降かつWebKitGTK 4.1を必須としてUnix実行権限`0o755`を保持したディレクトリ一式の`.zip`とする（2026年12月18日および2027年1月1日の利用者の決定、[配布パッケージのADR](../adr/distribute-the-desktop-app-as-six-per-cpu-zip-packages-under-independent-desktop-tags.md)） | 有償証明書を導入する案は継続的な費用と鍵管理の負担が利用者の意向に反するため採らず、macOSで一切署名しない案はApple SiliconのOS制約で起動自体が拒否されるため採らない。Linuxの`.AppImage`は約83〜89 MBへの肥大化、ユーザー空間ファイルシステムであるFUSEへの依存、および約168本の同梱共有ライブラリに対するGNU劣等一般公衆利用許諾（LGPL）に基づく対応ソース提供の負荷が生じるため採らない。 |
| アプリ識別子とリリースタグの分離 | 表示名は`Minase`、GUI実行ファイル名は`minase-desktop`、バンドルIDは`net.stepney141.minase`とし、エンジン本体の`vX.Y.Z`とは分離した独立タグ`desktop-vX.Y.Z`で版数管理してGitHub Actionsから下書きリリースへ自動添付する（2027年1月1日の利用者の決定） | 既存の`v[0-9]*`タグをアプリと共有する案は`scripts/release/release_checks.py`のクレート版数照合と衝突し、GUIのみの修正でエンジン版数を上げざるを得なくなるため採らない。 |
| 棋譜データモデルと拡張子 | v0.1となるトラック2の時点から、`"format": "minase-chu-kifu"`と`"schema_version": 1`をヘッダに持ち、平坦ノード配列と独立した詰み探索記録欄を備えた`.json`ファイルを正準棋譜形式とし、パソコン内の汎用`.json`を奪わないようOS全体の`fileAssociations`は登録しない（2027年1月1日の利用者の決定、[正準棋譜のADR](../adr/store-canonical-game-records-as-flat-node-json-files-without-os-wide-json-file-associations.md)） | v0.1を線形な着手配列で作る案は後続トラックで破壊的変更を招き、入れ子木JSONは長手数での再帰スタック枯渇を招くため採らない。独自拡張子の新設は複雑さを増やし、`.json`へのOS関連付け登録は無関係なJSONファイルを奪うため採らない。 |
| 設定と履歴索引のローカル永続化 | 設定、エンジンプロファイル、および対局一覧索引はすべて通常モードのみのOS標準アプリデータ領域に版番号つきJSONでアトミック保存し、ポータブルモードとSQLiteは導入しない（2027年1月1日の利用者の決定、[永続化のADR](../adr/persist-desktop-settings-profiles-and-game-indices-as-versioned-json-in-os-app-data-directories.md)） | 5,000局規模でもJSONの読み込みと検索は数ミリ秒以下で完了するためSQLiteのネイティブCライブラリのビルド依存を増やす案は採らず、アプリフォルダ内へ書き込むポータブルモードは更新時の設定消失の事故と保存先の分岐による複雑さを増やすため採らない。 |
| サブ計画の統合 | 各トラックを`master`から切った作業ブランチとworktreeで実装し、完了のたびに`master`へマージして凍結する | 大きな統合ブランチに全トラックを溜める案は長期間にわたり`master`と乖離するため採らない。 |

### 同梱minaseの組み込み方式の比較（単一バイナリ内包とTauri sidecar）

アプリの利用者が最も簡単に使い始められる体験と、保守性および実行性能のバランスを見極めるため、Tauri v2アプリに標準エンジン`minase`を組み込む2つの候補（案Aと案B）を比較する。

| 評価軸 | 案A：単一バイナリ内包方式（GUI実行ファイルに`minase`クレートをリンクし、専用サブコマンドで自分自身を子プロセスとして起動） | 案B：Tauri sidecar方式（`externalBin`で別実行ファイルの`minase`を同梱してRust側から子プロセスとして起動） |
|---|---|---|
| macOS未公証環境での起動容易性 | 実行ファイルが1本のため、アドホック署名とGatekeeper許可の対象が最小限で済み、子バイナリ起因のブロックが起きにくい。 | `.app`内に別実行ファイルが増えるため、Tauriの`signingIdentity: "-"`による再帰的アドホック署名とバンドル検証が必須である。なお、フロントエンド側にはプロセス起動権限を持たせず、子プロセスの起動はRustバックエンド側に限定する。 |
| CPU命令セット最適化（汎用x86_64とAVX2の出し分け） | GUI本体とエンジンが同一バイナリになるため、WindowsやIntel Macで`x86-64-v2`の汎用版と`x86-64-v3`のAVX2版を出し分けるにはGUIバイナリごと2系統をビルドして配布する必要があり、1系統に絞る場合はGUI本体を汎用命令でビルドしてAVX2向けの最適化を諦めることになる。 | GUI本体は1本の汎用バイナリとし、内部に汎用版とAVX2版の`minase`を両方同梱して、起動時にCPU機能（`x86-64-v3`の必須命令群）を検査し最適な方を自動で選択できる。トラック1の配布バイナリ設計をそのまま再利用できる。 |
| アロケータおよびネイティブ依存の扱い | `mimalloc`を指定する`crates/minase`の`#[global_allocator]`は実行ファイル側の`src/bin/minase/main.rs`に置かれているため、ライブラリとしてリンクしても自動では継承されない。GUI側へ`mimalloc`を入れるか否かを独立に判断する必要があり、`default-features = false`でマルチスレッドのαβ探索、`EvalFile`、および`go mate`を組み込む軽量構成（`RulesFile`や`ort`などのネイティブ依存を含まない）と、`RulesFile`およびAlphaZero型のPV-MCTS探索を含む`native`付き構成の選択も生じる。なお`ort`は動的読み込みであり、通常のNNUE探索では初期化されない。 | エンジンとGUIが別バイナリとして完全に分離されるため、エンジン側だけ現行どおり`mimalloc`と`native`構成をそのまま使え、GUI側の依存やアロケータ設計へ一切影響しない。 |
| 障害隔離と強制停止 | 子プロセス分離のため、エンジンのパニックやメモリ不足でも編集中の棋譜を失わずに済み、プロセス終了で確実に停止できる。 | 案Aと同じくプロセス分離により安全に隔離して停止できる。 |
| 外部エンジンとの通信経路の統一性 | 標準入出力によるUSI通信を使うため、アプリの利用者が後から追加する外部USIエンジンと完全に同一の通信コード経路を共有できる。 | 案Aと同じく外部USIエンジンと同一の通信コード経路を共有できる。 |
| ビルド時間と開発効率 | GUI側のコード変更だけでも`minase`のリンクとLTOが関わるため、開発ビルドが重くなりやすい（開発時のみ外部バイナリ指定へ逃がす工夫が要る）。 | GUI側の開発中は既存のビルド済み`minase`バイナリを配置するだけでよく、フロントエンドとGUIバックエンドの反復ビルドが速い。 |
| エンジン単独での差し替えと更新 | アプリ全体の再ビルドと再配布が必要になる。 | トラック1で生成した新しい`minase`バイナリへ差し替える構成が自然である（ただしmacOSの`.app`内差し替えはアドホック署名の再適用と再検証を条件とする）。 |
| Tauri `externalBin`の命名と配置の管理 | 不要である。 | ビルド入力にはターゲットトリプル付きのファイル名（例：`minase-v3-x86_64-pc-windows-msvc.exe`）を用意し、バンドル後の実行時にはターゲットトリプルが除去された名前として解決される点を含め、論理名、ビルド入力名、および実行時名の対応を管理する必要がある。 |

以上の比較と[トラック0](archived/desktop-architecture-verification.md)における6ランナーでの実測および作業機でのベンチマークの結果、`mimalloc`を有効にした場合の探索速度に案Aと案Bの有意差はなく、x86_64の単一アーカイブ内でのCPU命令セットの自動選択、トラック1の成果物を改変せずに再利用できる点、およびGUIの再ビルド時間の短さから、Tauri sidecar方式である案Bを採用した（[sidecar組み込みのADR](../adr/build-the-desktop-app-on-tauri-v2-and-bundle-minase-as-cpu-dispatched-sidecar-binaries.md)）。

### 配布バイナリの対象プラットフォーム方針

やねうら王のGitHub Releases構成（Windows 64ビットのSSE4.2、AVX2、およびARM64、ならびにmacOSのIntel SSE4.2、Intel AVX2、およびApple Silicon）を参考に、トラック1のエンジン単体バイナリ計9系統およびトラック2以降のCPU別`.zip`によるデスクトップアプリ計6系統では、以下のプラットフォームを網羅する。
x86_64のエンジンをSSE4.2およびPOPCNT対応の汎用版`x86-64-v2`と、AVX2版`x86-64-v3`の2系統に分けるのは、古いパソコンでの互換性を保ちつつ、新しいCPUでNNUE評価やビット演算の拡張命令を活かせるようにするためである。
細かなターゲットトリプル、`-C target-cpu`フラグ、およびGitHub Actionsランナー構成は[トラック1の設計書](archived/cross-platform-binary-release.md)と[配布パッケージのADR](../adr/distribute-the-desktop-app-as-six-per-cpu-zip-packages-under-independent-desktop-tags.md)で定める。

- Windowsでは、エンジン単体を`x86-64-v2`、`x86-64-v3`、および`aarch64`の3系統とし、デスクトップアプリを2エンジン同梱のx86_64版と1エンジン同梱のARM64版について、展開してすぐ起動できる`.zip`の2系統とする。
- macOSでは、エンジン単体をApple Silicon向けの`aarch64`、Intel汎用の`x86-64-v2`、およびIntel AVX2向けの`x86-64-v3`の3系統とし、デスクトップアプリをApple Silicon版とIntel版のそれぞれについて、アドホック署名つき`.dmg`と許諾文書を収めた`.zip`の2系統とする。
- Linuxでは、エンジン単体をglibc 2.28以下で動作する`x86-64-v2`、`x86-64-v3`、および`aarch64`の3系統とし、デスクトップアプリをx86_64版とARM64版のそれぞれについて、Unix実行権限`0o755`を保持した`.zip`の2系統（glibc 2.39以降およびWebKitGTK 4.1必須）とする。

### monorepoとCIの境界

`apps/desktop/`を`stepney141/minase`リポジトリに置く場合でも、既存のエンジン開発の速度と品質検査を損なわないよう、[ワークスペース分離のADR](../adr/isolate-the-desktop-app-in-a-separate-cargo-workspace-under-apps-desktop.md)に従って次の境界を設ける。

- ルート`Cargo.toml`の`exclude`に`apps/desktop`を追加し、`apps/desktop/src-tauri/`に独立した`[workspace]`、`Cargo.lock`（Rust `1.97`以降）、およびreleaseプロファイルを置く。これにより、既存の`cargo nextest run --workspace`、`cargo clippy --workspace`、およびエンジン側のMSRV検査へTauri依存やLinuxのGTKとWebKitGTKシステムパッケージを混入させない。
- Cargoは親ディレクトリの`.cargo/config.toml`を階層探索するため、配布ビルドとCIでは`CARGO_ENCODED_RUSTFLAGS`が未設定であることを検査したうえで、GUI側とエンジン側それぞれに明示的な`RUSTFLAGS`を指定する。
- デスクトップアプリ用のビルド、Node.js 24 LTSによる型検査、単体テスト、clippy、パッケージ指定の`cargo fmt --check -p`、および独立MSRV検査は、専用ワークフロー（全ジョブに`timeout-minutes`と`cargo nextest`を適用）として構成し、`apps/desktop/**`だけでなく依存先の`crates/minase/**`、`crates/minase-core/**`、およびルートCargo設定の変更時にも起動して依存関係の破損を検出する。
- `.gitignore`で`apps/desktop/`配下の`node_modules/`、`dist/`、`src-tauri/target/`、およびビルド時生成物を除外し、`scripts/ci/check_doc_links.py`および`check_research_archive.py`が依存パッケージ内のMarkdownを走査しないようにする。`crates/`配下のみを走査する検査（`check_clock_exceptions.py`、`check_cfg_test.py`、および`check_engine_launches.py`）とは別に、アプリ側には専用の`clippy.toml`と`nextest.toml`を置く。
- エンジン本体側の`crates/minase`と`crates/minase-core`は、これまでどおり`apps/desktop/`の存在を知らない構成を保つ。

## 実装フェーズ

1. 2027年1月1日に完了した**フェーズ1（技術確定とエンジン配布）**では、技術構成の確定と事前検証を行うトラック0と、`minase`本体のクロスプラットフォーム配布バイナリを整備するトラック1を完了し、設計判断をADRへ、手順を手引きへ反映した。
2. 2027年1月1日に完了した**フェーズ2（最初の公開版）**では、トラック2のデスクトップアプリ基盤とv0.1を実装し、Windows、macOS、およびLinuxでアプリの利用者がそのまま対局、検討、詰み探索、および棋譜保存を行える初回版を整備した。
3. **フェーズ3（中核機能の充実）**では、トラック3として分岐つきの棋譜編集、コメント、しおり、履歴、同梱エンジンの複数設定による同時検討、一括棋譜解析、待った等の対局操作、フィッシャー時間制、および中将棋固有の局面編集を実装する。
4. **フェーズ4（拡張性とカスタマイズ）**では、トラック4としてGUIからのエンジン管理、外部エンジンでの同時検討、連続対局、盤と駒のテーマとレイアウトの調整、局面図の画像出力、ドラッグ＆ドロップと起動引数による棋譜の読み込み、および通信ログの出力を実装する。
5. **フェーズ5（定跡と外部連携）**では、トラック5として定跡の閲覧、編集、および利用、外部棋譜形式との相互変換と一括変換、ならびに自動保存ルールを実装する。

## 検証

各トラックの自動テスト、CIビルド、および手動確認の詳細はそれぞれの設計書の検証節が定める。
統括計画としては、各トラックのマージ時に次の2点が常に成り立つことを求める。

- `crates/minase`および`crates/minase-core`の既存の自動検査（フォーマット、clippy、テスト、MSRV、wasmチェック、および`bench`不変検査）に退行がないこと。
- 配布成果物にライセンス表示（GPL-3.0-or-later、MIT、CC BY-SA 4.0、CC BY 4.0、および対応ソース提供案内）とSHA-256チェックサムが欠落していないこと。

## 完了条件

次の条件をすべて満たした時点で本統括計画を完了とし、有効な設計判断をADRおよび手引きへ移して凍結する。

1. トラック0からトラック5までの全設計書が完了して`master`へマージされていること。
2. `minase`単体のバイナリが、Windowsの汎用、AVX2、およびARM64、macOSのApple Silicon、Intel汎用、およびIntel AVX2、ならびにLinuxの汎用、AVX2、およびARM64の計9系統向けにGitHub Actionsで自動生成され、下書きGitHub Releaseへの添付と手動公開の手順が確立していること。
3. 一般向けデスクトップアプリが適用範囲の表に定めたカテゴリ1から6の全機能を備え、Windows、macOS、およびLinux向けの配布物がGitHub Actionsで再現可能に生成されて下書きリリースへ添付され、公開手順が確立していること。

## 参考資料

- [トラック0：デスクトップアプリの技術構成の確定と事前検証](archived/desktop-architecture-verification.md)
- [トラック1：minase本体のクロスプラットフォーム配布バイナリ整備](archived/cross-platform-binary-release.md)
- [トラック2：デスクトップアプリ基盤と最初の公開版v0.1](archived/desktop-app-mvp.md)
- [デスクトップアプリのワークスペース分離のADR](../adr/isolate-the-desktop-app-in-a-separate-cargo-workspace-under-apps-desktop.md)
- [Tauri v2とsidecarによるエンジン組み込みのADR](../adr/build-the-desktop-app-on-tauri-v2-and-bundle-minase-as-cpu-dispatched-sidecar-binaries.md)
- [独立タグと6系統.zipパッケージ配布のADR](../adr/distribute-the-desktop-app-as-six-per-cpu-zip-packages-under-independent-desktop-tags.md)
- [平坦ノード配列.jsonによる正準棋譜のADR](../adr/store-canonical-game-records-as-flat-node-json-files-without-os-wide-json-file-associations.md)
- [OS標準アプリデータ領域での版番号つきJSON永続化のADR](../adr/persist-desktop-settings-profiles-and-game-indices-as-versioned-json-in-os-app-data-directories.md)
- [単一ウィンドウのセッション状態をRustバックエンドに集約するADR](../adr/keep-desktop-session-state-in-the-rust-backend-across-one-multi-mode-window.md)
- [評価ネットのディレクトリを作業ディレクトリにしてファイル名で渡すADR](../adr/pass-evalfile-by-filename-from-the-resource-directory-and-verify-bundled-net-hashes.md)
- [効果音をWeb Audio APIで合成するADR](../adr/synthesize-desktop-sound-effects-with-web-audio-without-bundled-audio-files.md)
- [リリースの手引き](../guides/release.md)
- [ブラウザ内で動く対局アプリ（minase-chushogi-wasm）の設計書](archived/browser-wasm-app.md)
- `minase-gui`リポジトリの`README.md`および`docs/plans/shared-ui-package.md`
- [XBoardでの人間対局に向けたCECP機能追加と文書整備の設計書](cecp-xboard-human-play.md)
- [ShogiHome（sunfish-shogi/shogihome、2026年12月18日参照）](https://github.com/sunfish-shogi/shogihome)
- [GNU XBoard Manual（2026年12月18日参照）](https://www.gnu.org/software/xboard/manual/xboard.html)
- [YaneuraOu GitHub Releases（2026年12月18日参照）](https://github.com/yaneurao/YaneuraOu/releases)
- [Tauri v2 Sidecar Documentation（2026年12月18日参照）](https://v2.tauri.app/develop/sidecar/)
- [Cargo Configuration Hierarchical Structure（2026年12月18日参照）](https://doc.rust-lang.org/cargo/reference/config.html#hierarchical-structure)
