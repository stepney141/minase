# デスクトップアプリの技術構成の確定と事前検証の設計書（トラック0）

## 先に読む要約

本書は、12×12の盤を用いるボードゲームである中将棋の対局プログラム`minase`について、[中将棋デスクトップアプリとクロスプラットフォーム配布の統括計画](../desktop-distribution.md)のトラック0として、アプリの利用者向けのデスクトップアプリを本リポジトリ内の`apps/desktop/`に本格実装する前に、変更コストの大きい技術構成を実測で確定する計画を定める。
エンジン単体の9系統バイナリ配布を整備した[トラック1](cross-platform-binary-release.md)は2026年12月28日に完了しており、本トラックの決定事項と合わせて最初の公開版である[トラック2](../desktop-app-mvp.md)以降の前提となる。
なお、中将棋や配布基盤に関する共通の専門用語は[統括計画の用語節](../desktop-distribution.md#共通の用語)で定義し、本書で「利用者」と記す場合は開発と承認を指示する開発者を指す。
確定する領域は5つある。
第1に、単一リポジトリ（monorepo）内におけるRustのパッケージ管理ツールCargoのワークスペース分離と、既存の継続的インテグレーション（以下CI）検査との境界を定める（試作アプリを置いた状態で分離を実証して検証済みの差分を記録し、恒久的な適用はトラック2で行う）。
第2に、デスクトップアプリ基盤であるTauri v2を用いたWindows、macOS、およびLinux（x86_64とARM64の計6実行環境）でのビルドと、OS標準のブラウザ描画部品であるWebView上での共通画面部品（盤面描画ライブラリ`shogiground`およびグラフ描画ライブラリ`Chart.js`）の動作を確かめる。
第3に、標準同梱する`minase`エンジンの組み込み方式（単一実行ファイルにリンクして自身を子プロセスとして起動する2構成と、外部実行ファイルを同梱するTauri sidecar方式の計3構成）を比較して採用構成を確定し、第4に、分岐手順、コメント、評価値、および採用規則を保持する正準棋譜形式（データ記述形式であるJSONのスキーマ）とローカル保存先の配置規則を定める。
第5にエンジンとGUIの通信規約であるUSI（Universal Shogi Interface）の現行実装とトラック2からトラック5の要求仕様との適合を照合したうえで、アプリ名、実行ファイル名、OS上の識別子であるバンドルID、独立リリースタグ（例：`desktop-vX.Y.Z`）、およびGPL-3.0-or-laterを含むライセンス同梱構成を確定する。
検証では最小の試作アプリをGitHub Actionsの6実行環境と手元のLinux作業機でビルドして単体テストとスモークテスト（最小限の起動と基本動作の検査）に通し、有償証明書を使わないmacOSアドホック署名下の整合性、画面描画、CPU命令セット選択、子プロセス回収、探索速度、ビルド時間、および配布サイズを測定記録に残す。
完了条件は、全5領域の検証記録と仕様を揃えて利用者の承認を得たのち、それらを設計判断の記録（以下ADR、`docs/adr/`）および後続設計書へ反映し、検証用の一時コードを撤去した状態で既存の`minase`本体のマージ前検査および探索結果の不変検査（以下`bench`不変検査）に退行（既存の検査や探索結果が壊れること）がないことである。

## 状態

本書は完了時点で凍結した記録であり、以後の変更を反映しない。現行の仕様はコードのコメントに、設計判断は[docs/adr/](../../adr/README.md)にある。

2027年1月1日に完了（採用）とした。
6つのGitHub Actions実行環境上の計9系統と手元の作業機での比較検証および利用者の承認により、Rust `1.97`以降とNode.js 24 LTSを用いる`apps/desktop/`の独立Cargoワークスペースへの分離、Tauri v2と案Bのsidecar方式によるCPU命令セット別のエンジン自動選択、独立タグ`desktop-vX.Y.Z`による全OS共通のCPU別`.zip`配布6系統（表示名`Minase`、実行ファイル名`minase-desktop`、バンドルID`net.stepney141.minase`）、OS全体の`.json`関連付けを行わない平坦ノード配列の正準棋譜`.json`形式、ならびにOS標準のアプリデータ領域のみを用いる版番号つきJSONによる永続化を確定し、検証用の一時コードを撤去した。
実測結果は[6実行環境でのビルドと動作比較](../../measurements/desktop-architecture-verification/cross-platform-tauri-and-engine-modes.md)、[探索速度と5,000局索引処理の測定](../../measurements/desktop-architecture-verification/whitebase-allocator-and-index-speed.md)、および[ビルド時間とCI分離の測定](../../measurements/desktop-architecture-verification/whitebase-build-times-and-monorepo-ci.md)に、設計判断は[ワークスペース分離のADR](../../adr/isolate-the-desktop-app-in-a-separate-cargo-workspace-under-apps-desktop.md)、[Tauri v2とsidecar組み込みのADR](../../adr/build-the-desktop-app-on-tauri-v2-and-bundle-minase-as-cpu-dispatched-sidecar-binaries.md)、[6系統.zip配布のADR](../../adr/distribute-the-desktop-app-as-six-per-cpu-zip-packages-under-independent-desktop-tags.md)、[正準棋譜.jsonのADR](../../adr/store-canonical-game-records-as-flat-node-json-files-without-os-wide-json-file-associations.md)、および[JSON永続化のADR](../../adr/persist-desktop-settings-profiles-and-game-indices-as-versioned-json-in-os-app-data-directories.md)にある。

## 目的

本トラックの目的は、デスクトップアプリを本将棋向けのShogiHomeやチェスと将棋変種向けのXBoardの水準まで段階的に育てる過程で、後から覆すと手戻りの大きい技術判断を最小の試作と実測で確定することである。
デスクトップアプリの整備では、2026年12月18日の利用者の決定（[統括計画](../desktop-distribution.md#状態)）に基づき、有償のコード署名やApple公証を使わずに配布すること、Windows、macOS、およびLinuxのすべて（x86_64環境の汎用64ビット版と拡張命令AVX2版、ならびに各OSのARM64環境）に対応すること、および既存の共通ユーザーインターフェース（以下UI）パッケージ`@stepney141/minase-chushogi-ui`をブラウザ版`minase-chushogi-wasm`や開発用`minase-gui`と共有し続けることを同時に満たす必要がある。
これらの制約の下で成立する構成を実測データによって確定し、トラック2以降の全設計書が迷いなく参照できる土台を整える。

## 適用範囲

本トラックで行う作業は次の5点である。

1. **monorepoの配置とCI境界の設計と確認**：`apps/desktop/`のディレクトリ構造、ルート`Cargo.toml`の`exclude`への`apps/desktop`追加、および`apps/desktop/src-tauri/`における独立した`[workspace]`、`Cargo.lock`、開発用と配布用の各プロファイルの配置を定める。リポジトリルートの`.cargo/config.toml`（`-C target-cpu=native -C llvm-args=-inline-threshold=1000`）がCargoの階層探索で継承されるため、これを確実に上書きできるよう、より優先順位の高い`CARGO_ENCODED_RUSTFLAGS`が設定されている場合はビルドを拒否したうえで環境変数`RUSTFLAGS`を毎回明示する方針と、Node.js（`@stepney141/minase-chushogi-ui`のCIと揃えたNode 24 LTS）およびTauri依存クレートの要求版から導くRust最小対応版（MSRV）の方針を確定する（試作で分離を実証して検証済みの差分を記録し、ルート設定への恒久的な適用はトラック2で行う）。あわせて既存のCI検査スクリプト群について、`crates/`配下のみを走査する3本（`check_clock_exceptions.py`、`check_cfg_test.py`、`check_engine_launches.py`）、ルートワークスペースの公開2クレートのみを検査する`check_msrv.sh`、`crates`とルートCargo設定のみを入力署名とする`check_bench_unchanged.py`、固定リストのワークフローに`timeout-minutes`と`cargo nextest run`を要求する`check_workflow_tests.py`、ならびにGitの除外対象でない全Markdownファイルを走査する`check_doc_links.py`の走査範囲を実コードと突き合わせる。そのうえで、`.gitignore`で除外すべきアプリ生成物（`node_modules/`、`dist/`、`src-tauri/target/`）と、トラック2でアプリ側へ設ける検査範囲を確定する。
2. **Tauri v2のOSおよびCPU別最小検証**：Windows（x86_64およびARM64）、macOS（Apple SiliconおよびIntel、トラック1のエンジン最小対応版と揃えた`MACOSX_DEPLOYMENT_TARGET=11.0`）、ならびにLinux（x86_64およびARM64）の6つのGitHub ActionsランナーでTauri v2の最小試作アプリをビルドする。`@stepney141/minase-chushogi-ui`を40桁コミットSHAで取り込み、`shogiground`による12×12盤面と駒92枚の描画および盤面更新と、`Chart.js`による評価値グラフ描画がOS標準のWebView（WindowsのWebView2、macOSのWKWebView、LinuxのWebKitGTK 4.1）上で未処理のJavaScriptエラーなしに完了することを自己検査で確かめる。あわせてWindowsでWebView2ランタイムが未導入の場合にウィンドウを生成する前で検出して導入を案内する方式を定める。Linuxについては、ユーザー空間ファイルシステムFUSEへの依存や同梱するGNU劣等一般公衆利用許諾（LGPL）ライブラリの許諾義務を伴う`.AppImage`と、システム側のWebKitGTK 4.1を利用する`.tar.gz`のビルド成立性および起動条件を比較し、配布形式、最低対応ディストリビューション、および必要なシステムライブラリを確定する。
3. **同梱する`minase`の組み込み3構成の比較検証**：GUI実行ファイルに`crates/minase`をリンクして専用引数で自分自身を子プロセスとして起動する単一バイナリ内包方式の`native`有効構成（案A-native）および`default-features = false`構成（案A-minimal）、ならびにTauriの`externalBin`で別実行ファイルを同梱して子プロセスとして起動するsidecar方式（案B）の3構成を試作する。機能差、6ランナー上のエンジン計9系統での起動とUSIの初期握手、macOSアドホック署名（`signingIdentity: "-"`）下の整合性、Windowsでのコンソールウィンドウ抑止、終了時の子プロセス回収、案Bに固有のCPU命令セット自動選択、アロケータ（`mimalloc`とOS標準アロケータ）別の探索速度、ビルド時間、および配布サイズを実測し、採用方式を決める。
4. **正準棋譜形式と永続化ストレージの仕様確定**：分岐手順、指し手コメント、評価値と深さと読み筋の記録、消費時間、しおり、5欄の拡張SFENによる開始局面（獅子以外で獅子を取った直後の反撃制限である先獅子の対象升と、敵陣進入時に成らずに残した成り保留の印を含む）、正準順の完全な規則オプション列による採用規則、対局メタデータ、および対局の着手履歴とは独立した詰み探索記録を保持できる正準棋譜形式（JSONスキーマ、単一拡張子、版番号管理、再帰を使わない平坦ノード配列の不変条件）を定義する。あわせてアプリ設定、エンジンプロファイル、および対局一覧索引の保存方式と、OS標準領域を使う通常モードおよび実行ファイルと同じディレクトリに保存するポータブルモード（Windowsのzip配布とLinuxの`.tar.gz`配布に限定）のデータ保存先ならびに書き込み失敗時の扱いを確定する。
5. **エンジン側プロトコルの適合確認ならびにアプリの識別情報とライセンス構成の確定**：`crates/minase/src/protocol/usi.rs`の現行USIコマンドとオプション（通常探索、フィッシャー時間制、深さとノード数制限、`go infinite`、`MultiPV`、`RuleSet`の完全指定と差分指定、`RulesFile`、`go mate`および`MateGoal`と`MateCheck`と`MateCookExtraPlies`、ならびに診断用の`d`と`eval`）をトラック2からトラック5の全要求仕様と照合し、セッション終了や置換表解放などの運用制約と不足の有無を文書化する。あわせてアプリ表示名、実行ファイル名、バンドルID、独立リリースタグ（`desktop-vX.Y.Z`）と既存の`scripts/release/release_checks.py`との分離方針、ならびにライセンス構成（アプリ本体のGPL-3.0-or-later、`minase-core`のMIT、`cargo-about`とnpm依存から生成する第三者許諾表示、CC BY-SA 4.0のベクター画像形式SVGによる駒画像、別ファイルとして同梱するCC BY 4.0の標準評価ネット、およびGPL-3.0第6条d項に基づく対応ソース提供案内）を確定する。

次の事項は本トラックの対象外とする。

- 本番の対局画面、検討画面、詰み探索画面、および棋譜編集画面の実装はトラック2以降で扱う。
- `minase`単体バイナリのリリース基盤は完了済みの[トラック1](cross-platform-binary-release.md)および分割後のリリースワークフロー（`release-minase.yml`、`release-minase-core.yml`、`_release-verify.yml`）が担う。
- 事前検証用の試作アプリと一時ワークフローは、共存状態での分離検証と測定記録の作成を終えた後に撤去する。ルート`Cargo.toml`、`.gitignore`、および常設CIへの恒久的な変更は、検証済みの差分をADRと測定記録に残したうえでトラック2の実装開始時に適用する。

## 依存関係

- 統括方針、共通の用語、および利用者の決定事項は[統括計画](../desktop-distribution.md)が定める。
- エンジン単体の9系統ターゲット定義、CPU基準命令セット、動的依存検査、および第三者ライセンス生成設定は、[9系統配布のADR](../../adr/distribute-prebuilt-engine-binaries-for-nine-targets-built-with-explicit-cpu-baselines.md)、[ライセンス同梱のADR](../../adr/bundle-generated-third-party-license-texts-and-name-the-source-tag-in-binary-archives.md)、および`scripts/release/dist.py`を参照する。
- 規則セットの入力文法と正準出力形式は[規則セット入力形式のADR](../../adr/accept-rule-sets-as-option-lists-preset-diffs-or-rule-files-through-one-parser.md)に、詰み探索のUSI入出力は[詰み探索USI公開のADR](../../adr/expose-iterative-mate-search-up-to-8192-plies-with-examination-across-native-and-wasm-usi-behind-isready.md)に従う。
- 共通UIパッケージの取り込み規約（40桁SHA固定、呼び出し側へ導入を求める`peerDependencies`、TypeScript厳格設定、および`setLanguage`の初期化順序）は`minase-gui`リポジトリの`docs/plans/shared-ui-package.md`および`@stepney141/minase-chushogi-ui`の公開構成に従う。
- `crates/minase`の`native`フィーチャ境界とライセンス境界は[browser-wasm-app.md](browser-wasm-app.md)、[native分離のADR](../../adr/gate-host-dependent-code-behind-the-default-native-feature.md)、および[ライセンスADR](../../adr/license-library-under-mit-and-engine-under-gpl.md)に従う。
- 既存の検査規約とテスト設計は[テストの手引き](../../guides/testing-minase-rules.md)、[テスト運用の手引き](../../guides/testing-operations.md)、および[教訓の索引](../../lessons/README.md)の「Rustの実装とテスト」「速度の計測と最適化」「外部エンジンと通信」「文書とリリース」に従う。

## 設計判断

本トラックで比較および確定する主要な論点と判定基準は次のとおりである。

| 論点 | 検証対象と採る方針 | 決定基準と棄却する代案 |
|---|---|---|
| 同梱`minase`の組み込み方式 | 案B（Tauriの`externalBin`によるsidecar、`native`有効かつ`mimalloc`採用の単体`minase`を同梱、第一候補）、案A-native（単一バイナリへ内包して自身を子プロセスとして起動、`native`有効）、および案A-minimal（単一バイナリへ内包して自身を子プロセスとして起動、`default-features = false`）の3構成を比較する | 技術的合格条件は、下記の機能対応表における必須3項目（`EvalFile`とマルチスレッドαβ探索、スレッド駆動の`go mate`、`RuleSet`の完全指定と差分指定）を満たし、6ランナーの全対象でパッケージ展開後の起動、WebViewの自己検査、USIの握手、macOSでのアドホック署名検証、Windowsでのコンソールウィンドウ抑止、および終了時の子プロセス回収（案Bではこれに加えてx86_64での2本のバイナリからのCPU命令セット別選択）を通過することとする。案Bが全条件を通過すれば、CPU命令セットの自動選択、ビルドの分離、およびトラック1の成果物を再利用できる利点から案Bを推奨候補とし、案Bが不合格の場合のみ合格した案Aの構成を候補とする。いずれも不合格なら作業を止めて利用者と方針を決め直す。根拠のない事前のサイズ閾値は置かず、探索速度、ビルド時間、および配布サイズの実測表をフェーズ3で利用者へ提示して最終承認を得る。同一プロセス内でエンジンをライブラリとして別スレッドで直接起動する案は、エンジンの異常終了時に編集中の棋譜ごとGUIが落ちるため採らない。 |
| GUI本体と同梱エンジンのCPU基準命令セット | GUI本体のx86_64実行ファイルはベースラインの`-C target-cpu=x86-64`でビルドし、同梱エンジンはトラック1と同一の`x86-64-v2`（汎用版）と`x86-64-v3`（AVX2版）およびARM64（macOSは`apple-m1`、WindowsとLinuxは`generic`）を用いる | GUI本体まで`x86-64-v2`以上でビルドすると、未対応CPUでエラーダイアログを出す前に不正命令で異常終了するため採らない。また選択したバイナリの起動が失敗した際に別バイナリへ黙って切り替えるフォールバックは行わず、原因を表示して終了させる。 |
| monorepoのCargoワークスペースとCI分離 | `apps/desktop/src-tauri/Cargo.toml`に独立した`[workspace]`、`Cargo.lock`、および最適化プロファイル（releaseの`lto = true`と`codegen-units = 1`、ならびに案A開発時のエンジン最適化設定）を置き、ルート`Cargo.toml`の`exclude`にも`apps/desktop`を明示する | ルートワークスペースの`members`へ加える案は、Tauriの依存クレートとLinuxのGTKやWebKitなどのシステムパッケージをエンジン側の高速なCI、`check_msrv.sh`、および`check_bench_unchanged.py`へ波及させるため採らない。親`.cargo/config.toml`の`target-cpu=native`は階層探索で引き継がれるため、アプリとエンジンの配布ビルドおよびCIでは、`RUSTFLAGS`より優先される`CARGO_ENCODED_RUSTFLAGS`が未設定であることを検査したうえで、親設定を上書きする`RUSTFLAGS`を毎回明示する。 |
| 正準棋譜形式の構造と拡張子 | スキーマ版番号つきのJSON形式とし、単一拡張子（第一候補`.mchu`）と、配列添字をノード番号とする親番号つき平坦ノード配列（`parent < index`、添字`0`が着手を持たないルート）を採用する | 分岐木を入れ子のJSONオブジェクトで表す案は、数千手の深い手順で再帰デシリアライズがスタックを使い切る危険があり教訓[外部入力でパニックしない](../../lessons/no-panic-on-external-input.md)に反するため採らない。二重拡張子（`.minase.json`）はトラック4のOSファイル関連付け（`fileAssociations`）で汎用JSONと衝突しやすいため単一拡張子を優先する。未知のスキーマ版、破損構造、および不合法手はフォールバックせず専用エラー型で拒否する。 |
| 規則表記と開始局面および詰み探索記録の保存 | 採用規則は`minase_core::Rules::to_string()`が出力する正準順の完全な規則オプション列のみを保存し、開始局面は5欄の拡張SFENで保存する。詰み探索結果は問題図、採用規則、ならびに`MateGoal`、`MateCheck`、および`MateCookExtraPlies`を持つ独立した記録として保持する | 2026年12月29日に旧規則コードが廃止されており、公開済みの旧アプリによる棋譜も存在しないため、旧規則コードとの互換層やプリセット名での保存は採らない（プリセット名での保存は、将来のプリセット定義の変更で過去の棋譜の規則が変わってしまうため採用しない）。読込時は規則を先に`Rules::from_str`で解析して`to_string()`との完全一致を検査し、その規則のもとで5欄の拡張SFENを解析して`SetupPosition::restore_position()`で先獅子と成り保留を復元したうえで、全分岐を非再帰の`Game::play`で再生して検証する。詰み探索は対局の反復規則を使わず問題図以降の同一局面の再出現を攻め方の失敗とする仕様であるため、手順を対局の分岐へ取り込むときだけ元の対局履歴上で`Game`による合法性検査を行い、不合法なら途中で切り詰めずエラーで拒否する。 |
| 永続化ストレージとデータ保存先 | 初期版（v0.1）は各棋譜ファイルを正本とし、設定、エンジンプロファイル、および対局一覧索引（対局日時、対局者名、採用規則、および結果による絞り込みと並び替えを数千局規模でも即時処理できる構成）を版番号つきJSONで管理するか単一ファイル型データベースSQLiteを採るかを、C拡張のビルド依存の有無と実装の簡潔さから比較して確定する。保存先はOS標準のアプリデータ領域（通常モード）を既定とし、Windowsのzip配布とLinuxの`.tar.gz`配布に限り、明示指定によって実行ファイルと同じディレクトリへ保存する方式（ポータブルモード）を認める | 初期版から複雑なスキーマ移行機構を持ち込む案や、SQLiteのネイティブビルドによりクロスプラットフォームビルドの障害点を増やす案は、利益が上回る場合を除き採らない。macOSの`.app`バンドル（ダウンロード後のGatekeeper隔離属性のもとでは読み取り専用の無作為なパスへ配置されて起動する）およびLinuxの単一実行イメージであるAppImageの内部では、実行ファイルと同じディレクトリへの書き込みが成立しないためポータブルモードを提供しない。ポータブルモードの選択時に書き込みに失敗した場合は、通常モードへ黙ってフォールバックせずエラーを返す。 |
| Linuxの配布形式と最低対応環境 | Tauri標準バンドルの`.AppImage`と、実行ファイルおよびリソース一式をまとめた`.tar.gz`（必要システムライブラリ案内つき）の双方を6ランナー検証で評価する | Linux x86_64およびARM64双方でのビルド成立性、FUSE未導入環境での起動制約、ならびに同梱されるシステムライブラリの第三者ライセンス義務を比較し、他OSを含む6ランナーすべてで配布物の生成とスモークテストによる検証を確実に通せる形式を推奨候補としてフェーズ3で利用者の承認を得る。最低対応環境はビルド環境（`ubuntu-24.04`）のglibcおよびWebKitGTK 4.1の要件から確定する。 |

### 組み込み3構成の機能対応と対象プラットフォーム行列

`crates/minase`の公開APIをコードで確認した結果、`UsiProtocol::new()`、`UsiProtocol::run_channel`、および`alphabeta::Engine::new()`（`EvalFile`と1〜256ワーカーの`Threads`を宣言する設定）はCargoの`native`フィーチャに依存せず、スレッド駆動の`go mate`もWebAssembly以外のOSターゲットで利用できる。
一方で標準入力読み取りスレッド、`--io-log`、および異常時の終了コード制御は実行ファイル側（`crates/minase/src/bin/minase/engine.rs`）にあるため、案Aの2構成では起動分岐と標準入出力駆動をアプリ側に実装する必要がある。
3構成の機能差は次のとおりである。

| 項目（上3行が同梱エンジンの必須機能） | 案A-native（単一バイナリ、`native`有効） | 案A-minimal（単一バイナリ、`default-features = false`） | 案B（Tauri sidecar、単体`minase`同梱） |
|---|---|---|---|
| 【必須】`EvalFile`読み込みとマルチスレッドαβ探索（`Threads` 1〜256） | 対応 | 対応 | 対応 |
| 【必須】スレッド駆動の詰み探索（`go mate`、`MateGoal`、`MateCheck`、`MateCookExtraPlies`） | 対応 | 対応 | 対応 |
| 【必須】`RuleSet`（完全指定およびプリセット差分指定） | 対応 | 対応 | 対応 |
| 【任意】`RulesFile`オプション（GUI側で規則文字列へ展開して`RuleSet`送信可能） | 対応 | 非対応（GUI展開で代替可） | 対応 |
| 【任意】AlphaZero型探索PV-MCTS（`--search mcts`、トラック1でも配布保証対象外） | 起動分岐を実装すれば対応可 | 非対応 | 対応（単体バイナリと同一） |
| `--io-log`およびトラック1検証済み単体バイナリの無改変再利用 | アプリ側で再実装が必要 | アプリ側で再実装が必要 | そのまま再利用可能 |
| x86_64での汎用版（`x86-64-v2`）とAVX2版（`x86-64-v3`）の単一パッケージ同梱 | 不可（アプリ全体を2系統に分けて配布するかAVX2最適化を断念） | 不可（案A-nativeと同じ） | 可能（`x86-64`のGUI 1本とエンジン2本を同梱し起動時に選択） |

OSおよびCPU別のビルドと実行検証は、トラック1の9系統すべてを網羅する次の6ランナー行列で行う。
ARM64ランナーを無償で利用するため、GitHub Actionsの実行は公開リポジトリである本リポジトリの作業用ブランチへのpushで行う。

| ランナー | OSとCPU | アプリのRustターゲットとGUI側`target-cpu` | 検証する同梱エンジン系統（計9系統） |
|---|---|---|---|
| `windows-latest` | Windows x86_64 | `x86_64-pc-windows-msvc`（GUIは`x86-64`、`+crt-static`） | `windows-x86_64-sse42`（`x86-64-v2`）および`windows-x86_64-avx2`（`x86-64-v3`） |
| `windows-11-arm` | Windows ARM64 | `aarch64-pc-windows-msvc`（GUIは`generic`、`+crt-static`） | `windows-aarch64`（`generic`） |
| `macos-15` | macOS Apple Silicon | `aarch64-apple-darwin`（GUIは`apple-m1`、`MACOSX_DEPLOYMENT_TARGET=11.0`） | `macos-aarch64`（`apple-m1`） |
| `macos-15-intel` | macOS Intel | `x86_64-apple-darwin`（GUIは`x86-64`、`MACOSX_DEPLOYMENT_TARGET=11.0`） | `macos-x86_64-sse42`（`x86-64-v2`）および`macos-x86_64-avx2`（`x86-64-v3`） |
| `ubuntu-24.04` | Linux x86_64 | `x86_64-unknown-linux-gnu`（GUIは`x86-64`） | `linux-x86_64-sse42`（`x86-64-v2`）および`linux-x86_64-avx2`（`x86-64-v3`） |
| `ubuntu-24.04-arm` | Linux ARM64 | `aarch64-unknown-linux-gnu`（GUIは`generic`） | `linux-aarch64`（`generic`） |

### 比較検証の6項目と合否判定手順

比較検証では、教訓[テストは判断のある段で、その段の入力で検査する](../../lessons/test-each-decision-at-the-stage-that-makes-it.md)に従い、純粋関数で網羅すべき判断の単体テストと、パッケージ展開後の実アプリでしか確かめられないプロセス起動および入出力接続のスモークテストを分離して計測と確認を行い、結果を`docs/measurements/desktop-architecture-verification/`に記録する。

1. **パッケージ展開後の起動、WebViewの自己検査、USIの握手、および子プロセス回収（全構成共通）**：配布形態（Windowsの展開済みzipディレクトリ、macOSの`.app`バンドル、Linuxの配布アーカイブ展開先）をリポジトリ外の別ディレクトリに配置し、自己検査モードでアプリを起動する。Linuxのヘッドレス環境では仮想Xサーバー`xvfb-run`を用いる。WebView側では`@stepney141/minase-chushogi-ui`の`setLanguage("ja")`と`setLanguage("en")`双方の画面初期化を試せる構成とし、初期局面の駒を表す画面要素（DOM要素）が92個存在すること、プログラムから1手を適用した後に盤面の駒配置DOMが更新されること、および`Chart.js`の評価値グラフ`canvas`から読み出した画素配列に非透明（アルファ値0超）の描画画素が存在することを確認してRust側へ通知する。Rustバックエンド側では同梱エンジンを子プロセスとして起動し、`crates/minase/nets/test-layer-stack.bin`を空白を含む一時ディレクトリへ複製して試験用軽量ネットとして用意する。続いてトラック1のスモークテスト（`scripts/release/smoke_test.py`）に揃えた各応答待ち上限60秒のもとで、`usi`、`setoption name RuleSet value JCSA`、`setoption name EvalFile value <試験用軽量ネット>`、`setoption name USI_Hash value 1`（最小の1 MiB置換表）、`isready`、`usinewgame`、`position startpos`、`go depth 1`、および`quit`を順に送る。この一連の通信で、`usi`に対する`id name`の版数と`usiok`、`isready`に対する`info string network_sha256`の期待値一致と`readyok`、`go depth 1`に対する`bestmove`が`minase_core::Game::legal_moves()`に含まれる合法手であること、`info string error:`が1行も出ないこと、ならびに`quit`送信後60秒以内にプロセスが終了コード0で終了し出力読み取りスレッドの`join`が完了することを合格条件とする。あわせて異常終了経路（`quit`を送らずに管理ハンドルを`Drop`した場合）でも、強制停止と`wait`による回収が完了して子プロセスが終了していることを確認する。
2. **macOSアドホック署名と隔離属性（macOS、全構成共通）**：`signingIdentity: "-"`でビルドしてパッケージから取り出した`.app`（案Bでは同梱sidecarバイナリを含む）に対し、`codesign --verify --deep --strict --verbose=2`が終了コード0で成功し、`otool -L`の動的依存がOS標準領域（`/usr/lib/`および`/System/Library/`）に収まることを合格条件とする。あわせて参考として、CI上で`xattr -w com.apple.quarantine`を付与した状態での`spctl --assess`の出力（未公証のアドホック署名に対するGatekeeper拒否メッセージの確認）を測定記録へ残す。Apple実機でのFinder上からのGatekeeper初回許可操作はCIでは再現できないため「実機未確認」と明記し、トラック2における初回公開前の実機確認項目へ引き継ぐ。
3. **Windowsでのzip展開後の起動、コンソールウィンドウ抑止、およびWebView2検出（Windows、全構成共通）**：`windows-latest`と`windows-11-arm`で生成した実行ファイルとリソース一式をzipにまとめ、別のディレクトリへ展開したうえで、展開先とは異なる作業ディレクトリから起動して項目1を通過することを確認する。GUIサブシステム（`windows_subsystem = "windows"`）からエンジン子プロセスを起動する際に`CREATE_NO_WINDOW`（`0x08000000`）を指定し、実行中にエンジン子プロセスに紐づく可視コンソールウィンドウが存在しないことをWin32 APIによる検査またはプロセス属性の確認で検証する。WebView2ランタイムが導入済みのランナーでは実起動を確認し、未導入時の判定ロジック（検出結果の版文字列が空または不正な場合にウィンドウ生成前にエラー案内へ分岐する純粋関数）は単体テストで検証したうえで、未導入の実機でのダイアログ表示の確認をトラック2における初回公開前の実機確認項目へ引き継ぐ。
4. **アロケータとフィーチャ構成別の探索速度比較（作業機`whitebase`、全構成共通）**：作業機`whitebase`（Linux）において、releaseプロファイル（`lto = true`、`codegen-units = 1`）と同一`RUSTFLAGS`（`-C target-cpu=x86-64-v3 -C llvm-args=-inline-threshold=1000`）に揃えた案A-native（`mimalloc`ありおよび標準アロケータ）、案A-minimal（`mimalloc`ありおよび標準アロケータ）、ならびに案B（単体`minase`、`mimalloc`あり）を、構成ごとに分離した`CARGO_TARGET_DIR`でビルドする。USIの診断コマンド`bench`を持たない案A-minimalも同じ条件で比較できるよう、[評価関数の手引き](../../guides/evaluation-nnue.md#探索の測定に使う標準のネット)の本番配布用の標準評価ネット（SHA-256 `546d2085...`、1,811,602バイト）、`Threads=1`、および`USI_Hash=16`（16 MiB）を設定し、`crates/minase`の`bench`と同じ固定局面群に対して`usinewgame`、`position`、および`go depth 12`を順に送る。[トラック1の速度測定記録](../../measurements/cross-platform-binary-release/x86-64-v2-v3-bench-speed.md)と同じ単一の性能コア（`taskset -c 12`）に固定して全構成の合計探索ノード数が完全一致することを確かめたうえで、交互に3組実行した探索時間と毎秒探索ノード数（NPS）の中央値および幅を記録する。`ort`環境破棄の試験は[ONNX Runtime環境保持のADR](../../adr/hold-the-onnx-runtime-environment-until-process-exit-through-ort-rc15.md)に従い行わない。
5. **CPU命令セット出し分けの段階別検査と命名規則（案B固有）**：`x86-64-v3`が要求する全機能（SSE3、SSSE3、SSE4.1、SSE4.2、POPCNT、CMPXCHG16B、AVX、AVX2、BMI1、BMI2、FMA、F16C、LZCNT、MOVBE、およびOSXSAVE）と`x86-64-v2`が要求する全機能を入力フラグ構造体から判定する純粋関数を切り出し、`v3`選択、`v2`選択（AVX2はあるがBMI2やFMAが欠ける場合を含む）、および`v2`未満の明示的エラー拒否の3分岐すべてを単体テストで検査する。そのうえで、案Bのx86_64パッケージに`binaries/minase-v2`と`binaries/minase-v3`（ビルド入力時はターゲットトリプル付きの名前、バンドル後はターゲットトリプルを除いた名前）の2本を同梱し、ランナー上で自動選択経路と明示指定の双方により2本とも項目1のUSIの握手を通過することを確認する。
6. **ビルド時間と成果物サイズ（作業機`whitebase`および6ランナー、全構成比較）**：作業機`whitebase`において、メモリ制限ラッパー`compute`を付与し、依存関係を取得済みの状態かつ構成別の`CARGO_TARGET_DIR`で、(a) エンジン生成を含むreleaseプロファイル全体のクリーンビルド時間、(b) ビルド済みエンジン配置後のGUI単体のreleaseクリーンビルド時間（案Bのみ）、(c) GUI側Rustソース1行変更時のdevおよびrelease再ビルド時間（案Aではdevビルドした同一バイナリ内の`minase`探索を直接動かす際に無最適化による極端な低速化を避けるため、`minase`と`minase-core`依存への最適化指定を含めた実運用設定で測る）、ならびに(d) フロントエンド1行変更時のrelease再ビルド時間を、揺れの幅を確認するため各3回反復して計測し中央値と幅を記録する。あわせて6ランナーでのキャッシュなし総ビルド時間、展開後サイズ、圧縮後サイズ、およびx86_64でのエンジン2本同梱によるサイズ増分を表に記録する（試験用軽量ネット同梱サイズと、本番配布用の標準評価ネット1,811,602バイトを加えた本番見込みサイズを区別して記載する）。

## 実装フェーズ

### フェーズ1　monorepo境界、既存CI、およびエンジンのUSI適合の確認

- ルート`Cargo.toml`、`apps/desktop/src-tauri/`の独立ワークスペース設定、`.cargo/config.toml`の階層探索、`.gitignore`、および`scripts/ci/`と`scripts/bench/`配下の全検査スクリプトの走査対象を精査し、干渉有無とトラック2で追加すべき検査境界を整理する。
- `crates/minase/src/protocol/usi.rs`の現行USI仕様とトラック2からトラック5の全要求仕様を照合して対応表を作成する。

フェーズ1は、全CIスクリプトの走査境界と`crates/minase`のUSI適合照合表がコード根拠つきで揃い、エンジン側の改修要否が確定した時点で完了とする。

### フェーズ2　Tauri v2最小試作と3構成のOS別比較検証

- 作業用ブランチ上に最小のTauri v2検証アプリと一時検証ワークフローを構築し、`@stepney141/minase-chushogi-ui`（`shogiground`および`Chart.js`）の自己検査と、案A-native、案A-minimal、および案Bのエンジン起動ならびに単体テストを実装する。
- 試作アプリがworktree内に存在する状態で、ルートワークスペースの既存検査一式（`cargo metadata`による依存混入なしの確認を含む）と、作業用ブランチに対する常設`ci.yml`の手動起動（`workflow_dispatch`）を実行し、monorepo分離の実証結果を記録する。
- 作業機`whitebase`での探索速度とビルド時間の反復測定、およびGitHub Actionsの6ランナー9系統でのパッケージ生成とスモークテストを実行し、比較検証6項目の全結果を`docs/measurements/desktop-architecture-verification/`に記録する。

フェーズ2は、共存状態で既存CIに退行がないことの確認、作業機での反復測定、および6ランナーでの比較検証6項目の測定記録がすべて揃った時点で完了とする。

### フェーズ3　データ形式と識別情報の承認、ADR記録、および一時コード撤去

- 比較検証の実測結果（実機未確認項目および各方式のトレードオフを含む）を利用者へ報告し、組み込み方式、アプリ名、実行ファイル名、バンドルID、独立リリースタグ、Linux配布形式と最低対応環境、永続化ストレージ構成、ならびに正準棋譜形式の拡張子とJSONスキーマの承認を得る。
- 承認された設計判断（正準棋譜JSONスキーマとその有効例および拒否例、ならびにトラック2実装後はコードコメントを仕様の正とする旨を含む）を1決定1ファイルの原則に従って`docs/adr/`へ記録し、[統括計画](../desktop-distribution.md)およびトラック2以降の設計書（[desktop-app-mvp.md](../desktop-app-mvp.md)ほか）における未確定の前提記述と初回公開前の実機確認項目を更新する。
- 検証専用の試作コードと一時ワークフローを撤去し、既存の[マージ前の検査](../../guides/testing-operations.md#マージ前の検査)と`check_bench_unchanged.py`を通して本書を完了および凍結する。

フェーズ3は、下記の完了条件をすべて満たした時点で完了とする。

## 検証

判断のある段と実際のプロセス起動および通信の受け渡しを分離し、次の3点をすべて満たすことを確認する。

- **判断ロジックの単体テスト（試作検証中に実行し測定記録へ残す）**：CPU機能フラグからの系統選択と未対応CPU拒否の3分岐、WebView2版文字列からの未導入検出分岐、ならびに正準棋譜スキーマに対する有効例（分岐あり棋譜、指し手コメント、通常評価値と詰み評価値、先獅子と成り保留つきの5欄拡張SFEN開始局面、独立した詰み探索記録）と異常系拒否例（未知スキーマ版、非正準の規則文字列や旧規則コード、循環や親番号違反のノード配列、`Game::play`で弾かれる不合法手）が、エンジン子プロセスを起動しない単体テストで検証されていること。
- **パッケージ展開後の実アプリの通し検証（6ランナー上の計9系統）**：比較検証の6項目（WebView上の`shogiground`と`Chart.js`自己検査、空白を含むパスでの`EvalFile`読み込みとSHA-256照合、合法な`bestmove`確認、`quit`と異常終了時の子プロセス回収、macOSの`codesign --verify --deep --strict`と動的依存検査、Windowsのzip展開起動と`CREATE_NO_WINDOW`確認、Linuxの配布形式起動確認）の結果が測定記録に揃っていること。
- **共存時および撤去後に既存CIの退行がないことの確認**：試作コードが存在する状態でのワークスペース分離の確認と常設`ci.yml`の成功に加え、一時コード撤去後の最終コミットで[テスト運用の手引き](../../guides/testing-operations.md#マージ前の検査)の標準検査一式、`python3 scripts/ci/check_doc_links.py`、`python3 scripts/ci/check_research_archive.py`、および`master`との分岐点を基準にした`python3 scripts/bench/check_bench_unchanged.py`がすべて通ること。

## 完了条件

次の条件をすべて満たした時点でトラック0を完了とする。

1. monorepo構成（独立`[workspace]`、`Cargo.lock`、`RUSTFLAGS`明示、`.gitignore`と既存CI検査スクリプトの境界）、Tauri v2の6ランナー9系統ビルドとWebView（`shogiground`および`Chart.js`）動作、Linux配布形式と最低対応環境、WebView2未導入時の検出と案内方針、ならびに同梱`minase`組み込み方式が実測に基づいて確定し、`docs/measurements/desktop-architecture-verification/`の測定記録と`docs/adr/`のADRに記録されていること。
2. `crates/minase`の現行USIプロトコルとトラック2からトラック5の要求仕様との適合照合が完了し、正準棋譜形式の拡張子とJSONスキーマ（有効例と拒否例を含む）、永続化ストレージと保存先配置規則（通常モードとポータブルモード）、ならびにアプリ表示名、実行ファイル名、バンドルID、独立リリースタグ、およびライセンス同梱構成が確定し、利用者の承認を得たうえでADRに記録されていること。
3. [統括計画](../desktop-distribution.md)およびトラック2以降の設計書の未確定前提と初回公開前の実機確認項目（macOS Gatekeeper初回許可、Windows WebView2未導入環境での案内表示）が本トラックの決定結果で更新され、検証用の一時コードがすべて撤去されたうえで既存の`minase`本体のマージ前検査と`bench`不変検査がすべて通っていること。

## 参考資料

- [統括計画：中将棋デスクトップアプリとクロスプラットフォーム配布](../desktop-distribution.md)
- [トラック1：minase本体のクロスプラットフォーム配布バイナリ整備](cross-platform-binary-release.md)
- [9系統のビルド済みバイナリ配布のADR](../../adr/distribute-prebuilt-engine-binaries-for-nine-targets-built-with-explicit-cpu-baselines.md)
- [配布アーカイブへの第三者ライセンス文書同梱のADR](../../adr/bundle-generated-third-party-license-texts-and-name-the-source-tag-in-binary-archives.md)
- [規則セットの入力形式と単一解析器のADR](../../adr/accept-rule-sets-as-option-lists-preset-diffs-or-rule-files-through-one-parser.md)
- [詰み探索のUSI公開と検査出力のADR](../../adr/expose-iterative-mate-search-up-to-8192-plies-with-examination-across-native-and-wasm-usi-behind-isready.md)
- [ONNX Runtime環境をプロセス終了まで保持するADR](../../adr/hold-the-onnx-runtime-environment-until-process-exit-through-ort-rc15.md)
- [crates/minase/src/protocol/usi.rs](../../../crates/minase/src/protocol/usi.rs)
- [テストの手引き](../../guides/testing-minase-rules.md)
- [テスト運用の手引き](../../guides/testing-operations.md)
- [Tauri v2 Configuration & Bundle Documentation（2026年12月18日参照）](https://v2.tauri.app/reference/config/)
- [Tauri v2 Sidecar Documentation（2026年12月18日参照）](https://v2.tauri.app/develop/sidecar/)
- [Tauri v2 macOS Code Signing Documentation（2026年12月18日参照）](https://v2.tauri.app/distribute/sign/macos/)
- [Tauri v2 AppImage Distribution Documentation（2026年12月31日参照）](https://v2.tauri.app/distribute/appimage/)
- [Tauri v2 WebDriver Testing Documentation（2026年12月31日参照）](https://v2.tauri.app/develop/tests/webdriver/)
- [Microsoft Edge WebView2 Distribution（2026年12月18日参照）](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/distribution)
- [GitHub Actions Events: workflow_dispatch（2026年12月18日参照）](https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows#workflow_dispatch)
- [Cargo Configuration Hierarchical Structure（2026年12月18日参照）](https://doc.rust-lang.org/cargo/reference/config.html#hierarchical-structure)
