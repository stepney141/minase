# デスクトップアプリの技術構成の確定と事前検証の設計書（トラック0）

## 先に読む要約

本書は、[中将棋デスクトップアプリとクロスプラットフォーム配布の統括計画](desktop-distribution.md)のトラック0として、一般向けデスクトップアプリ（`apps/desktop/`）の本格的な実装へ入る前に、あとから変更すると手戻りの大きい技術構成を事前検証で確定する計画を定める。
トラック0はエンジン単体バイナリのリリース整備を担う[トラック1](archived/cross-platform-binary-release.md)と並行して進められ、双方の成果物が最初の公開版である[トラック2](desktop-app-mvp.md)以降の前提となる。
確定する領域は5つある。
第1に`stepney141/minase`内のmonorepo（単一リポジトリ）配置と既存CI・Cargoワークスペースとの隔離境界、第2にTauri v2のWindows、macOS、およびLinuxでの最小ビルドとOS標準WebView（WebView2、WKWebView、WebKitGTK）の動作である。
第3に、標準同梱する`minase`エンジンの組み込み方式（単一バイナリ内包方式とTauri sidecar方式の比較検証）を確定する。
あわせて第4に、全トラックの土台となる正準棋譜形式（分岐木・コメント・評価値・採用規則を保持できるJSONスキーマ）とローカル永続化のデータ設計を定め、第5にアプリ名、バンドル識別子、独立リリースタグ（例：`desktop-vX.Y.Z`）、およびGPL-3.0-or-laterを含むライセンス表記構成を確定する。
検証では机上の推測を避け、最小プロトタイプをGitHub ActionsのWindows、macOS、およびLinuxランナーでビルドし、アドホック署名（有償証明書を使わない簡易署名）下の整合性、ビルド時間、配布サイズ、および既存の盤面ライブラリ`shogiground`とグラフ描画ライブラリ`Chart.js`の表示を確かめる。
完了条件は、上記5領域の決定事項がADR（設計判断の記録）およびトラック2以降の前提仕様として確定し、既存の`minase`本体のCIに一切の退行がないことである。

## 状態

2026年12月18日に起案した段階であり、着手していない。
着手の前提となる未完了の計画はない。
次の一手は、利用者の承認と着手指示を受けて作業用ブランチとworktreeを作成し、フェーズ1のmonorepo境界と最小プロトタイプ検証へ進むことである。

## 目的

本トラックの目的は、デスクトップアプリをShogiHomeやXBoardの水準まで段階的に育てる過程で最も高コストなやり直しを防ぐため、本格的な機能実装の前に技術的リスクを最小の試作と実測で解消することである。
本計画では、有償のコード署名やApple公証を使わずに配布すること、Windowsの汎用64ビットと拡張命令AVX2を含む複数CPU系統に対応すること、および既存の共通UIパッケージ`@stepney141/minase-chushogi-ui`をブラウザ版`minase-chushogi-wasm`や開発用`minase-gui`と共有し続けることを同時に満たす必要がある。
これらの制約を実測に基づいて確定し、トラック2以降の全設計書が迷いなく参照できる確かな土台を築く。

## 適用範囲

本トラックで行う作業は次の5点である。

1. **monorepoの配置とCI境界の設計・確認**：`apps/desktop/`のディレクトリ構造、ルート`Cargo.toml`（現在`resolver = "3"`の仮想ワークスペースで`exclude = ["target", "data", ".claude"]`を持つ）の`exclude`指定、`apps/desktop/src-tauri/`の独立した`[workspace]`・`Cargo.lock`・releaseプロファイル配置、親`.cargo/config.toml`の階層探索に対する`RUSTFLAGS`明示方針、ならびにNode.jsとRustのツールチェーン固定を確定する。あわせて既存のCI検査スクリプト（時計呼び出しを検査する`check_clock_exceptions.py`、本番コードへのテスト専用記述を禁じる`check_cfg_test.py`、Markdownリンクを検査する`check_doc_links.py`、および最小対応Rust版を検査する`check_msrv.sh`）の走査対象と`apps/desktop/`配下の生成物除外を確定する。
2. **Tauri v2のOS別最小検証**：Windows、macOS（Apple SiliconおよびIntel）、およびLinuxのGitHub ActionsランナーでTauri v2の最小アプリをビルドし、`@stepney141/minase-chushogi-ui`に含まれる盤面描画ライブラリ`shogiground`とグラフ描画ライブラリ`Chart.js`がOS標準のWebView（WindowsのWebView2、macOSのWKWebView、LinuxのWebKitGTK）で描画・入力できることを確かめる。あわせてWindowsでWebView2ランタイムが未導入の場合の検出・導入案内と、Linuxの配布形式（`.AppImage`または`.tar.gz`）および必要システムライブラリを確定する。
3. **同梱minase組み込み方式の比較検証（案Aと案B）**：統括計画が挙げた案A（単一バイナリ内包方式、既存の`native`構成と`default-features = false`による軽量構成の双方を検討）と案B（Tauri sidecar方式、`externalBin`による別バイナリ同梱）を最小構成で試作する。ビルド時間、配布サイズ、汎用x86_64とAVX2の出し分け容易性、アロケータ（`mimalloc`）の選択と依存関係、ならびにmacOSアドホック署名（`signingIdentity: "-"`）下での子プロセス起動成否を実測し、採用方式を決める。
4. **正準棋譜形式と永続化ストレージの仕様確定**：分岐（変化手順）、指し手コメント、評価値・深さ・読み筋記録、消費時間、しおり、開始局面（中将棋の12×12盤と先獅子・成り保留などの付帯状態を表す拡張SFEN）、採用規則、および対局メタデータを保持できる正準棋譜形式（JSONスキーマ、拡張子、版番号管理）を定義する。あわせて、アプリ設定、エンジンプロファイル、対局履歴、および通常モード・ポータブルモード時のデータ保存先の配置規約を確定する。
5. **エンジン側プロトコル適合とアプリ識別・ライセンス構成の確定**：`crates/minase/src/protocol/usi.rs`の現行USIコマンド群（対局・フィッシャー時間制・深さ・ノード数・検討の`go infinite`・詰み探索の`go mate`・`MultiPV`・`setoption`、および局面診断用の`d`・`eval`）がトラック2からトラック5の全要件を満たすか最終照合し、不足があれば最小の変更計画を特定する。あわせて、アプリ表示名、実行ファイル名、OS上でアプリを一意に識別するバンドルID、独立リリースタグ（`desktop-vX.Y.Z`）、およびライセンス構成（`apps/desktop/`のGPL-3.0-or-later、MIT、CC BY-SA 4.0、CC BY 4.0、対応ソース提供案内）を確定する。

次の事項は本トラックの対象外とする。

- 本番の対局画面、検討画面、詰み探索画面、および棋譜編集UIの実装はトラック2以降で扱う。
- `minase`単体バイナリのリリースワークフロー構築はトラック1で扱う。
- 事前検証用の使い捨てコードは本番へ残さず、検証の結論をADRと設計書改訂として記録したうえで一時コードを取り除く。

## 依存関係

- 統括方針、共通の用語、および組み込み方式の比較軸は[統括計画](desktop-distribution.md)が定める。
- 共通UIパッケージの取り込み規約（40桁SHA固定、呼び出し側へ導入を求める`peerDependencies`、TypeScript厳格設定、言語設定の初期化順序）は`minase-gui`リポジトリの`docs/plans/shared-ui-package.md`に従う。
- `crates/minase`のフィーチャ境界（`native`）とライセンス境界は[browser-wasm-app.md](archived/browser-wasm-app.md)および[ライセンスADR](../adr/license-library-under-mit-and-engine-under-gpl.md)に従う。
- 既存の検査規約は[テスト運用の手引き](../guides/testing-operations.md)および[docs/lessons/README.md](../lessons/README.md)の「Rustの実装とテスト」「文書とリリース」に従う。

## 設計判断

本トラックで比較・確定する主要な論点と初期評価は次のとおりである。

| 論点 | 検証対象の候補 | 決定基準 |
|---|---|---|
| 同梱minaseの組み込み方式 | 案B（Tauri `externalBin` sidecar、第一候補）と案A（単一バイナリ内包＋自己子プロセス起動、`native`構成および`default-features = false`構成を含む） | macOSアドホック署名下での確実な起動、Windowsでの汎用x86_64とAVX2の自動選択可否、アロケータ（`mimalloc`）と依存の扱い、およびGUI開発時のビルド速度を実測で比較する。案BがmacOSアドホック署名下で安定動作し、ビルド入力名（ターゲットトリプル付き）と実行時名（除去後）の管理が簡潔に収まるなら、CPU命令セット自動選択とビルド分離の利点から案Bを採用する。 |
| 永続化ストレージ | 設定とエンジンプロファイルはJSONまたは設定ファイル向けテキスト形式TOML、対局履歴・しおり索引は単一ファイル型データベースSQLiteまたはJSON索引 | Windowsでzipを展開して使うアプリの利用者がフォルダごと別パソコンへ移せる可搬性と、履歴検索の速さを両立できる最小構成（簡潔さを保つKISS原則）を選ぶ。初期版では、データベースの構造移行（マイグレーション）に伴う不要な複雑さを持ち込まない。SQLiteを採る場合は初期スキーマを最小に抑えるか、v0.1はJSON索引にとどめて件数増加時に移行するかを想定件数と実装規模から決める。 |
| 正準棋譜形式 | 版番号つきのJSON形式（拡張子案：`.mchu`または`.minase.json`） | 分岐木、開始局面（拡張SFENと採用規則）、各ノードのUSI指し手・消費時間・コメント・しおり・評価値・読み筋、および対局メタデータを1ファイルで損失なく表現でき、将来の形式拡張で未知バージョンを明確にエラー拒否（fail fast）できること。なお対局再開や分岐移動では拡張SFEN単独ではなく開始局面からの着手列再生で反復履歴と駒枯れ状態を復元する。 |
| 規則表記の保存 | [英語オプション表記](archived/english-rule-options.md)の規則セット（例：`lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard`）と、英語オプション表記への移行前の版が使っていた規則コードの列（[chu-shogi.md](../rules/chu-shogi.md)の付則）を、表記の形式を示す識別子またはスキーマ版で区別して保存する方式 | 新旧の規則表記を識別子やスキーマ版で明確に区別でき、表記が変わる際にも明示的な変換または版による区切りで対応できること。フォールバックによる曖昧な解釈は採らない。 |
| monorepoのCargoワークスペース分離 | `apps/desktop/src-tauri`をルート`Cargo.toml`から`exclude`し、独立した`[workspace]`、`Cargo.lock`、およびreleaseプロファイルを持つ`Cargo.toml`とする | 既存の`cargo nextest run --workspace`、`cargo clippy --workspace`、およびエンジン側`check_msrv.sh`がTauri依存やLinuxのGTK・WebKitシステムパッケージを要求せず、かつ親`.cargo/config.toml`の`target-cpu=native`を配布ビルドの`RUSTFLAGS`で確実に上書きできること。 |
| 起動時データディレクトリの扱い | OS標準のアプリデータ領域（通常モード）と実行ファイル隣接ディレクトリ（ポータブルモード）の切替 | Windowsでzipを展開して使うアプリの利用者がフォルダ単位で持ち運べる利便性と、macOSの`.app`バンドル内書き込み禁止制約の双方に破綻なく対応すること。 |

### 単一バイナリ内包（案A）とTauri sidecar（案B）の検証手順

比較検証では、次の6項目を同一の最小Tauri v2アプリ上で計測・確認して記録を残す。
なお、作業ブランチに新設したGitHub Actionsワークフローは既定ブランチにそのファイルが存在しないと`workflow_dispatch`で初回起動できないため、試走には対象ブランチへのpush、プルリクエスト、または使い捨てリポジトリを用いる。

1. **起動とUSI握手**：アプリ起動後、同梱`minase`をRust側から子プロセスとして起動し、`--protocol usi`で`usi`（`id name`で版数と`usiok`を確認）、`setoption name RuleSet value JCSA`、`setoption name EvalFile value <固定ネット>`（`crates/minase/nets/test-layer-stack.bin`）、`setoption name USI_Hash value 1`、`isready`（`readyok`待ち）、`usinewgame`、`position startpos`、`go depth 1`（合法な`bestmove`待ち）、`quit`の順に完走することを確認する。
2. **macOSアドホック署名と隔離属性**：`signingIdentity: "-"`でビルドした`.app`（および`.dmg`や`.zip`）について、`codesign --verify --deep --strict`が通ることを確認する。ダウンロード済みファイルにOSが付与する実行制限属性（隔離属性、`com.apple.quarantine`）が付いた状態でのGatekeeper初回許可からエンジン起動までの挙動は`codesign`の整合性検査だけでは確認できないため、Apple実機で確認できない場合は「実機未確認」と明記し、初回公開前（トラック2完了前）の実機確認を必須条件として引き継ぐ。
3. **Windowsポータブル配布とWebView2**：`windows-latest`でビルドした実行ファイルと関連資産をzipにまとめ、別ディレクトリへ展開して起動・エンジン握手できることを確認する。開発用ランナーではWebView2が導入済みのため、WebView2未導入環境での検出挙動と導入案内（Microsoft Edge WebView2配布仕様に基づく導線）は仕様として明記し、初回公開前の確認項目へ含める。
4. **アロケータとネイティブ依存の整理**：案Aにおいて`crates/minase`をリンクする際、`#[global_allocator]`（`mimalloc`）は`src/bin/minase/main.rs`にのみ定義されライブラリ経由では自動継承されない点を踏まえ、GUI側へ`mimalloc`を明示導入した場合と標準アロケータのままにした場合、および`default-features = false`構成のビルド成否と探索速度を比較する。推論ライブラリ`ort`は動的読み込みであり通常のNNUE探索では初期化されず、初期化後も意図的にプロセス終了まで解放しない仕様（既存ADR）であるため、`ort`環境破棄の試験は行わない。
5. **CPU命令セット出し分けの実現性**：案Bで`windows-x86_64-sse42`（`x86-64-v2`）と`windows-x86_64-avx2`（`x86-64-v3`）に対応する2バイナリをTauriの`externalBin`で同梱し、起動時のCPU機能検査による選択経路が無理なく組めるかと配布サイズ増加の許容範囲を測る。具体的には、`x86-64-v3`が要求する全命令（AVX2に加えてBMI1、BMI2、FMA、F16C、LZCNT、MOVBE、SSE4.2、POPCNT等）を満たす場合だけAVX2版を選び、`x86-64-v2`の必須命令を満たさないCPUでは理由を表示して終了させる。あわせて論理名・ビルド入力名・実行時名の命名規則を整理する。
6. **ビルド時間と成果物サイズ**：案Aと案Bのreleaseプロファイルを揃えたうえで、クリーンビルド時間、フロントエンドのみ変更時の再ビルド時間、Rust側のみ変更時の再ビルド時間、および展開後・圧縮後の配布サイズを表に記録する。

## 実装フェーズ

### フェーズ1　monorepo境界と既存CI・エンジン適合の確認

- ルート`Cargo.toml`の`exclude`方針、`apps/desktop/src-tauri/`の独立ワークスペース設定、および`scripts/ci/`配下の検査スクリプトの走査対象を精査し、干渉箇所と生成物除外ルールを洗い出す。
- `crates/minase/src/protocol/usi.rs`の現行USIコマンドとトラック2からトラック5の要求仕様（対局、フィッシャー時間制、検討、一括解析、詰み探索、連続対局）を突き合わせ、不足や制約を文書化する。

### フェーズ2　Tauri v2最小プロトタイプと案A・案Bの比較検証

- 作業用ブランチ上で最小のTauri v2検証アプリを組み、`@stepney141/minase-chushogi-ui`の盤面表示と、案A・案B双方のエンジン起動を確認する。
- 対象ブランチへのpushまたは使い捨てリポジトリ上のGitHub ActionsでWindows、macOS、およびLinuxのビルドとスモークテストを行い、6項目の計測結果を`docs/measurements/desktop-architecture-verification/`に記録する。

### フェーズ3　データ形式・永続化・識別情報の確定とADR化

- 比較検証の結果（実機未確認項目を含む）を利用者へ報告し、組み込み方式、アプリ名・バンドルID・独立リリースタグ、Linux配布形式、および正準棋譜形式の拡張子とJSONスキーマの承認を得る。
- 確定した技術構成を`docs/adr/`のADRとして記録し、トラック2以降の設計書（[desktop-app-mvp.md](desktop-app-mvp.md)等）の前提節を更新する。検証専用の一時コードは撤去してクリーンな状態で完了とする。

## 検証

- 既存の`minase`本体のマージ前検査（[テスト運用の手引き](../guides/testing-operations.md)）がすべて通ること。
- 案Aと案Bの比較計測記録に、OS別のビルド成否、ビルド時間、配布サイズ、正確なUSI手順（`usinewgame`・`position startpos`・`go depth 1`・`bestmove`待ち）の通過結果、および`codesign`検証結果がすべて揃っていること。
- 正準棋譜スキーマに対し、分岐あり棋譜、コメント、評価値、先獅子・成り保留つきの開始局面、および不正バージョン拒否のテストケースを仕様として例示できていること。

## 完了条件

次の条件をすべて満たした時点でトラック0を完了とする。

1. monorepo構成（独立`[workspace]`・`Cargo.lock`・`RUSTFLAGS`明示・既存CIとの分離）、Tauri v2のOS別ビルド成立、Linux配布形式、WebView2導入案内方針、および同梱`minase`組み込み方式（案Aまたは案B）が実測に基づいて確定し、ADRに記録されていること。
2. 正準棋譜形式のJSONスキーマ、永続化ディレクトリの配置規則（通常モードとポータブルモード）、およびアプリ名・独立リリースタグ・ライセンス表示構成が確定し、利用者の承認を得ていること。
3. トラック2以降の設計書の未確定前提と初回公開前の実機確認項目が本トラックの決定結果で更新されていること。

## 参考資料

- [統括計画：中将棋デスクトップアプリとクロスプラットフォーム配布](desktop-distribution.md)
- [Tauri v2 Configuration & Bundle Documentation（2026年12月18日参照）](https://v2.tauri.app/reference/config/)
- [Tauri v2 Sidecar Documentation（2026年12月18日参照）](https://v2.tauri.app/develop/sidecar/)
- [Tauri v2 macOS Code Signing Documentation（2026年12月18日参照）](https://v2.tauri.app/distribute/sign/macos/)
- [Microsoft Edge WebView2 Distribution（2026年12月18日参照）](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/distribution)
- [GitHub Actions Events: workflow_dispatch（2026年12月18日参照）](https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows#workflow_dispatch)
- [Cargo Configuration Hierarchical Structure（2026年12月18日参照）](https://doc.rust-lang.org/cargo/reference/config.html#hierarchical-structure)
- [crates/minase/src/protocol/usi.rs](../../crates/minase/src/protocol/usi.rs)
- [テスト運用の手引き](../guides/testing-operations.md)
