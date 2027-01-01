# 6つの実行環境と9つのエンジン系統でのTauri v2およびエンジンの組み込み3構成の比較検証

## 目的

[デスクトップアプリの技術構成の確定と事前検証の設計書](../../plans/archived/desktop-architecture-verification.md)の比較検証項目1、2、3、5、および6に基づき、Windows、macOS、ならびにLinuxの各x86_64環境とARM64環境からなる計6つの実行環境で、中将棋エンジン`minase`を別実行ファイルとして同梱するsidecar方式の案Bと、グラフィカルユーザーインターフェース（以下GUI）本体にエンジンをリンクする内包方式のうち`native`フィーチャを有効にした案A-nativeおよび最小フィーチャの案A-minimalの計3構成をビルドし、デスクトップアプリ基盤Tauri v2による共通画面部品の描画、エンジン子プロセスの起動と終了時の回収、有償証明書を使わないmacOSアドホック署名の整合性、Windowsでのコンソールウィンドウ抑止、x86_64でのCPU命令セット自動選択、Linuxでの`.tar.gz`形式と`.AppImage`形式の差異、ならびにキャッシュを使わないビルド時間と配布サイズを実測で比較する。

## コマンドライン

GitHub Actionsの6つのネイティブ実行環境（`windows-latest`、`windows-11-arm`、`macos-15`、`macos-15-intel`、`ubuntu-24.04`、および`ubuntu-24.04-arm`）上で、事前検証の完了時に撤去する試作スクリプトに対するPythonの単体テストを通したのち、各環境の静的検査、パッケージ生成、および起動確認テストを一括で行う検証スクリプトを実行した。

```console
python apps/desktop/scripts/test_scripts.py
python apps/desktop/scripts/ci_probe.py --runner-id <環境ID> --out probe-summary-<環境ID>.json
```

この検証スクリプトが各環境で順に実行したコマンドは次のとおりである。

```console
npm ci
npm run build
cargo clippy --locked --all-targets --target <Rustターゲット> --no-default-features --features <構成フィーチャ> -- -D warnings
cargo nextest run --locked --target <Rustターゲット> --no-default-features --features <構成フィーチャ>
npx tauri build --ci --target <Rustターゲット> --config <構成別設定> --features <構成フィーチャ> -- --locked --no-default-features
```

案Bでは、GUI本体のビルドに先立ち、単体エンジン配布スクリプト`scripts/release/dist.py`と同じ条件でエンジン実行ファイルをビルドした。
生成対象は、x86_64環境が汎用命令セット`x86-64-v2`用の`minase-v2`とAVX2拡張命令セット`x86-64-v3`用の`minase-v3`の2本、ARM64環境が`minase`の1本であり、全6環境あわせて計9系統となる。
生成した各実行ファイルは動的リンク先の検査に通し、macOSでは`codesign --force -s -`でアドホック署名を施してから`apps/desktop/src-tauri/binaries/`へ配置した。
Linux向けの単体エンジン3系統は`quay.io/pypa/manylinux_2_28_x86_64`および`quay.io/pypa/manylinux_2_28_aarch64`コンテナ内でビルドし、コンテナ内でのRustツールチェーン導入と依存クレート取得に要した準備時間と、純粋な`cargo build --release`の時間を分けて記録した。

パッケージ生成後の起動確認テストでは、主配布アーカイブ（Windowsは`.zip`、macOSは`ditto`で圧縮した`.app`の`.zip`、Linuxは`.tar.gz`）を、シンボリックリンクを解決した一時ディレクトリの実体パスへ`Path.resolve()`を用いて展開した。
そのうえで、展開した実行ファイルおよびLinux案Bの単一実行イメージ`.AppImage`について、配置先とは別の空ディレクトリを作業ディレクトリとして次の自己検査コマンドを起動した。
画面を持たないLinux環境では、仮想Xサーバーとプロセス間通信バスであるD-Busのセッションを組み合わせた`xvfb-run -a -s "-screen 0 1280x800x24" dbus-run-session --`を介して起動した。

```console
<展開先実行ファイル> --self-test --lang <ja|en> --report-out <結果JSONパス> [--engine-variant <auto|v2|v3>]
```

すべてのテストとビルドは決定的に動作し、乱数を使わないためシードの指定はない。

## 対象

測定対象は、`master`のコミット`188ec3b3a11cad551df8787889a148fd8f72cef5`から分岐した検証用ブランチの試作コミット`9311262c86261f33a0361997967d73b78de1bca2`であり、GitHub Actionsの実行IDは`52972859251`である。
版数`4.0.0-alpha.1`のエンジン本体`crates/minase`と版数`0.7.0`の`crates/minase-core`は変更しておらず、共通画面部品パッケージ`@stepney141/minase-chushogi-ui`は40桁のコミットハッシュ`dcaaf1a40d00c40a2f358dbe5af2e1602ea0afbd`で固定して取り込んだ。

GUI本体のコンパイルには、すべての構成でリンク時最適化を有効にしたreleaseプロファイル（`lto = true`、`codegen-units = 1`）とインライン展開閾値の指定`-C llvm-args=-inline-threshold=1000`を用い、Windowsの2環境ではCランタイムを静的リンクする`-C target-feature=+crt-static`を付与した。
また、未対応CPUでの不正命令による異常終了を防ぐため、GUI本体のCPU基準命令セットはx86_64環境で`-C target-cpu=x86-64`、最小対応OS版を`MACOSX_DEPLOYMENT_TARGET=11.0`としたmacOS ARM64環境で`-C target-cpu=apple-m1`、WindowsおよびLinuxのARM64環境で`-C target-cpu=generic`に統一した。
内包方式である案A-nativeと案A-minimalの2構成は、単体エンジンと同様にメモリアロケータ`mimalloc`で探索を高速化する`alloc-mimalloc`フィーチャを有効にした。
同梱する評価関数の重みファイルには494,537バイトの試験用軽量ネット`crates/minase/nets/test-layer-stack.bin`（SHA-256 `1aae95c631a25800cd277b185be1f4a9547aea48511105ffd886c56ae74916b3`）を用い、結果の表には1,811,602バイトの本番配布用標準評価ネットとの未圧縮サイズ差である1,317,065バイトを加算した本番見込みサイズを併記した。

## 環境

2026年12月31日にGitHub Actionsの標準ホステッドランナー6環境でキャッシュを使わずに計測した。
全環境とも長期サポート版（LTS）のNode.js 24、Python 3.11、安定版Rustツールチェーン`rustc 1.101.0`、および`cargo-nextest 0.9.152`を導入した。
加えてUbuntu 24.04を用いるLinuxの2環境には、`libwebkit2gtk-4.1-dev`、`libgtk-3-dev`、`libayatana-appindicator3-dev`、`librsvg2-dev`、`patchelf`、`xvfb`、`xauth`、`dbus-x11`、`file`、およびユーザー空間ファイルシステムFUSE用の`libfuse2t64`を追加した。
各ランナーは独立した仮想マシン上で単一ジョブとして動作し、他の並行処理はない。

## 結果

6つの実行環境すべてで、Pythonの単体テスト40件、6環境と3構成の組み合わせによる計18回の`cargo clippy`、単体エンジン計9系統のビルドと動的リンク先の検査、および各構成の`cargo nextest run`（6環境それぞれで案Bは39件、案A-nativeは43件、案A-minimalは43件）が失敗0件、除外0件で通過した。
続くパッケージ生成と起動確認テストでも、計18個の主配布パッケージに加え、補助形式として生成したmacOSのディスクイメージ`.dmg`計6個とLinux案Bの`.AppImage`計2個がいずれも失敗0件で通過した。

### 単体テスト、WebViewの描画、USIハンドシェイク、および子プロセスの回収（項目1および項目5）

エンジンを起動しない判断ロジックの単体テストでは、まずx86_64のCPU機能フラグを入力とする系統選択について、`x86-64-v3`の選択、AVX2を備えていてもBMI2、FMA、またはOSXSAVEなどの必須命令フラグを欠く場合を含む`x86-64-v2`の選択、`LAHF-SAHF`の欠落など`x86-64-v2`未満のCPUをエラーで拒否する分岐、および未対応の系統が明示指定された際に別系統へフォールバックせず拒否する分岐の4通りすべてを検証した。
Windows向けのWebView2ランタイム版数文字列の解析では、複数のレジストリ候補から`0.0.0.0`以外の最初の有効な版数を選ぶ処理と、全候補が未導入の場合および版数文字列が不正な場合を専用エラー型で区別する処理を確かめた。
JSONベースの正準棋譜形式`.mchu`の検証では、未知のスキーマ版を本体解析の前に拒否する判定、正準形でない規則文字列ならびに循環および重複分岐の拒否、8種類の詰み探索検討ノートに対する直列化と逆直列化の整合を確認したほか、将棋系局面表記SFENを5欄に拡張して先獅子（獅子以外で獅子を取った直後の反撃制限）と成り保留の状態を復元し、合法手の判定に反映できることを確かめた。
対局一覧の索引JSONについても、保存、重複キーを拒否する読込、および全5項目のキーによる昇順と降順の並び替えを検証した。

OS標準のブラウザ描画部品であるWebView（WindowsのWebView2、macOSのWKWebView、およびLinuxのWebKitGTK 4.1）を用いた実アプリの自己検査では、6つの実行環境の全パッケージについて、画面言語を`setLanguage("ja")`で日本語にした起動と`setLanguage("en")`で英語にした起動をそれぞれ独立したプロセスで実行し、いずれも成功した。
すべての実行で、盤面描画ライブラリ`shogiground`の初期局面で駒を表す画面要素（セレクタ`sg-pieces > piece`）が92個存在し、プログラムから1手`7i7h`を適用して移動が完了すると、92個の駒要素のうち先手の歩1枚のみの座標が更新されることを確認した。
あわせて、グラフ描画ライブラリ`Chart.js`の478×218画素の`canvas`要素に非透明画素（Windowsで4,828画素、macOSで5,016画素、Linux x86_64で4,488画素、Linux ARM64で4,658画素）が描画されて評価値の系列データを投入する前後で画素配列が変化すること、ならびに未処理のJavaScriptエラーが0件であることを確かめた。

エンジン通信規約であるUSI（Universal Shogi Interface）のハンドシェイクと探索動作についても、全構成で次の項目をすべて確認した。
まず、`usi`に対する`id name minase 4.0.0-alpha.1`の版数応答、空白を含む一時ディレクトリへ複製した評価ネット`EvalFile`の読み込みとSHA-256ダイジェストの一致、ならびに`Threads=2`および置換表1 MiB（`USI_Hash=1`）での初期局面`go depth 1`に対する合法手`bestmove 1i1h`の応答がいずれも期待値と一致した。
次に、`RuleSet`オプションでのプリセット名`JCSA`、差分指定`lishogi+exhaustion:none`、および正準順の完全なオプション列の3形式すべての反映、案Bと案A-nativeでの空白を含むパスの規則ファイル`RulesFile`の読み込み、ならびに`MateGoal=examine`、`MateCheck=all_royals`、および`MateCookExtraPlies=0`を設定した詰み探索`go mate 5000`に対する`checkmate 7g7d`の応答を確認した。
さらに子プロセス管理では、`quit`送信後にプロセスが終了コード0で終了して出力読み取りスレッドが回収されることと、`go infinite`による探索中に管理ハンドルを破棄（Rustの`Drop`）した際に強制停止`ForcedKill`とプロセス回収が完了することを確かめた。
Windows、macOS、およびLinuxの各x86_64環境でビルドした案Bでは、エンジン系統指定を自動選択の`auto`ならびに明示指定の`v2`および`v3`に切り替えた全条件で日本語と英語の起動確認テストを通過し、`auto`では3環境とも`minase-v3`が選択されることを確認した。

### macOSでのアドホック署名、動的リンク先、およびシンボリックリンクの制約（項目2）

Apple Silicon環境の`macos-15`とIntel環境の`macos-15-intel`の双方で、`signingIdentity: "-"`を指定して生成し`.zip`から展開した`Minase.app`バンドルと、`Contents/MacOS/`配下の全実行ファイル（案Bでは`minase-desktop`と同梱エンジン`minase`、または`minase-v2`および`minase-v3`）に対し、`codesign --verify --deep --strict --verbose=2`を実行したところ、すべて終了コード0で成功した。
`otool -L`による動的リンク先の検査でも、単体エンジンが参照するライブラリは`/usr/lib/libiconv.2.dylib`と`/usr/lib/libSystem.B.dylib`の2本のみであった。
GUI本体の`minase-desktop`も、`/usr/lib/`配下の`libSystem.B.dylib`、`libobjc.A.dylib`、および`libiconv.2.dylib`の3本と、`/System/Library/Frameworks/`配下の11個のシステムフレームワーク（`WebKit`、`AppKit`、`Foundation`、`CoreFoundation`、`CoreGraphics`、`CoreVideo`、`QuartzCore`、`ApplicationServices`、`Carbon`、`ColorSync`、および`CoreServices`）のみを参照しており、HomebrewなどのOS標準外の領域への依存は0件であった。

展開した`Minase.app`の複製に`xattr -w com.apple.quarantine "0081;00000000;Safari;"`で隔離属性を付与して`spctl --assess --type execute --verbose=4`を実行したところ、全構成で終了コード3と`<パス>/Minase.app: rejected`が出力され、Apple公証なしのアドホック署名に対するmacOSの実行保護機能Gatekeeperの既定の拒否応答を確認した。
Mac実機のFinder上から隔離属性つきの`.app`を初回起動時に許可して開く操作と、macOS 11実機での描画確認は継続的インテグレーション（以下CI）環境では再現できないため「実機未確認」とし、初回公開前の実機確認項目へ引き継ぐ。

なお、初回実行時に判明した仕様上の制約として、macOSの標準一時ディレクトリ`/var/folders/...`（`/var`が`/private/var`へのシンボリックリンク）のように起動パスの祖先にシンボリックリンクが含まれる状態で`.app`内の実行ファイルを直接起動すると、Tauri内部の`tauri_utils::platform::starting_binary::StartingBinary`がセキュリティ保護のため`BaseDirectory::Resource`などの解決を`"unknown path"`で拒否する。
シンボリックリンクを解決した実体パス`/private/var/...`や通常の導入先である`/Applications/Minase.app`ではこの拒否は発生しない。

### Windowsでの`.zip`展開後の起動、コンソール抑止、およびWebView2検出（項目3）

x86_64環境の`windows-latest`とARM64環境の`windows-11-arm`の双方で、`.zip`アーカイブを一時ディレクトリへ展開し、展開先とは別の作業ディレクトリから`minase-desktop.exe`を起動して3構成すべてが自己検査を通過した。
エンジン子プロセスに`CREATE_NO_WINDOW`（`0x08000000`）を指定して起動した際のコンソールウィンドウ抑止検査では、まず`EnumWindows`で列挙した子プロセス所有の可視ウィンドウ数が全構成で`0`であることを確認した。
加えて、検査用の別プロセスを`--probe-child-console <pid>`で起動して`AttachConsole`と`GetConsoleWindow`を呼び出したところ、GUIサブシステムで動作する案Aの子プロセスはコンソール自体が存在しないことを示す検査終了コード`0`を返し、コンソールサブシステムである案Bの単体`minase.exe`もウィンドウハンドルを持たないヘッドレスコンソール（`GetConsoleWindow() == NULL`）を示す検査終了コード`10`を返した。
対照実験として`CREATE_NEW_CONSOLE`で起動したプロセスに対しては、同じ検査プロセスが非NULLのコンソールウィンドウハンドル（非対話CIセッション上の非可視ウィンドウを示す検査終了コード`20`）を検出しており、検査機構自体が機能していることも実証できた。

なお、GitHub ActionsのWindowsランナーにはWebView2ランタイムが導入済みであるため、WebView2未導入のWindows実機での案内ダイアログ（`MessageBoxW`）の目視確認は「実機未確認」とし、初回公開前の実機確認項目へ引き継ぐ。

### 6つの実行環境でのキャッシュを使わないビルド時間と配布サイズの比較（項目6）

単体エンジン計9系統の実行ファイルサイズとキャッシュを使わないビルド時間を次の表に示す。
Linuxの2環境については、`manylinux_2_28`コンテナ内での純粋な`cargo build --release`の所要時間を記し、丸括弧内にコンテナへのRust導入と`cargo fetch`の準備時間を併記した。

| エンジン系統ID | 実行環境 | Rustターゲットと`target-cpu` | 単体サイズ（バイト） | ビルド時間（秒） |
|---|---|---|---:|---:|
| `windows-x86_64-sse42` | `windows-latest` | `x86_64-pc-windows-msvc`（`x86-64-v2`） | 8,384,512 | 201.5 |
| `windows-x86_64-avx2` | `windows-latest` | `x86_64-pc-windows-msvc`（`x86-64-v3`） | 8,515,072 | 204.2 |
| `windows-aarch64` | `windows-11-arm` | `aarch64-pc-windows-msvc`（`generic`） | 7,496,704 | 199.0 |
| `macos-aarch64` | `macos-15` | `aarch64-apple-darwin`（`apple-m1`） | 7,508,320 | 183.8 |
| `macos-x86_64-sse42` | `macos-15-intel` | `x86_64-apple-darwin`（`x86-64-v2`） | 7,560,096 | 300.1 |
| `macos-x86_64-avx2` | `macos-15-intel` | `x86_64-apple-darwin`（`x86-64-v3`） | 7,671,104 | 240.3 |
| `linux-x86_64-sse42` | `ubuntu-24.04` | `x86_64-unknown-linux-gnu`（`x86-64-v2`） | 8,107,072 | 100.0（準備32.2） |
| `linux-x86_64-avx2` | `ubuntu-24.04` | `x86_64-unknown-linux-gnu`（`x86-64-v3`） | 8,190,704 | 100.9（準備7.7） |
| `linux-aarch64` | `ubuntu-24.04-arm` | `aarch64-unknown-linux-gnu`（`generic`） | 8,172,472 | 125.3（準備37.0） |

続いて、6つの実行環境での3構成の主配布パッケージ（Windowsは`.zip`、macOSは`.app`を収めた`.zip`、Linuxは`.tar.gz`）について、キャッシュを使わないビルド時間、試験用軽量ネット同梱時の実測サイズ、および本番配布用の標準評価ネットへ置き換えた場合の本番見込みサイズを次の表に示す。
サイズは1 MB = 1,000,000バイトで換算し、本番見込みサイズは試験用軽量ネット0.49 MBと標準評価ネット1.81 MBの未圧縮サイズ差である1,317,065バイトを実測値へ加算して算出した（圧縮後サイズについては追加分の圧縮を見込まない上限の目安となる）。
また、表中の総ビルド時間は、案AではフロントエンドとGUI本体のビルド時間の合計、案Bではこれに同梱する単体エンジン（x86_64は2本直列、ARM64は1本）の純粋なビルド時間を加えた合計である。

| 実行環境（形式） | 構成 | GUIビルド（秒） | 総ビルド（秒） | 展開後サイズ（MB） | 圧縮後サイズ（MB） | 本番見込み展開 / 圧縮後上限（MB） |
|---|---|---:|---:|---:|---:|---:|
| `windows-latest`（`.zip`） | 案B（エンジン2本） | 367.4 | 775.4 | 30.18 | 10.64 | 31.49 / 11.96 |
| `windows-latest`（`.zip`） | 案A-native | 425.3 | 427.7 | 15.46 | 5.06 | 16.78 / 6.38 |
| `windows-latest`（`.zip`） | 案A-minimal | 392.2 | 394.5 | 14.43 | 4.63 | 15.74 / 5.94 |
| `windows-11-arm`（`.zip`） | 案B（エンジン1本） | 342.2 | 543.8 | 19.02 | 6.85 | 20.33 / 8.16 |
| `windows-11-arm`（`.zip`） | 案A-native | 386.7 | 389.4 | 13.25 | 4.82 | 14.57 / 6.14 |
| `windows-11-arm`（`.zip`） | 案A-minimal | 345.3 | 348.0 | 12.36 | 4.41 | 13.67 / 5.73 |
| `macos-15`（`.app.zip`） | 案B（エンジン1本） | 266.1 | 451.3 | 17.50 | 6.59 | 18.81 / 7.91 |
| `macos-15`（`.app.zip`） | 案A-native | 291.7 | 293.1 | 12.59 | 4.66 | 13.90 / 5.97 |
| `macos-15`（`.app.zip`） | 案A-minimal | 289.8 | 291.2 | 11.69 | 4.25 | 13.01 / 5.57 |
| `macos-15-intel`（`.app.zip`） | 案B（エンジン2本） | 578.0 | 1,122.6 | 25.95 | 10.40 | 27.27 / 11.71 |
| `macos-15-intel`（`.app.zip`） | 案A-native | 498.6 | 502.7 | 13.11 | 4.88 | 14.43 / 6.20 |
| `macos-15-intel`（`.app.zip`） | 案A-minimal | 429.4 | 433.6 | 12.27 | 4.49 | 13.59 / 5.80 |
| `ubuntu-24.04`（`.tar.gz`） | 案B（エンジン2本） | 182.3 | 384.1 | 27.44 | 10.65 | 28.76 / 11.97 |
| `ubuntu-24.04`（`.tar.gz`） | 案A-native | 210.9 | 211.8 | 13.90 | 5.00 | 15.21 / 6.31 |
| `ubuntu-24.04`（`.tar.gz`） | 案A-minimal | 189.2 | 190.1 | 12.89 | 4.56 | 14.20 / 5.87 |
| `ubuntu-24.04-arm`（`.tar.gz`） | 案B（エンジン1本） | 203.3 | 329.6 | 18.71 | 6.96 | 20.03 / 8.27 |
| `ubuntu-24.04-arm`（`.tar.gz`） | 案A-native | 235.7 | 236.7 | 13.23 | 4.85 | 14.54 / 6.17 |
| `ubuntu-24.04-arm`（`.tar.gz`） | 案A-minimal | 221.7 | 222.8 | 12.29 | 4.43 | 13.60 / 5.75 |

x86_64の3環境で、案Bに`minase-v2` 1本のみを同梱した場合に対する`minase-v2`と`minase-v3`の2本同梱時のサイズ増分は、`windows-latest`で展開後+8,515,072バイトかつ圧縮後+3,331,142バイト、`macos-15-intel`で展開後+7,671,120バイトかつ圧縮後+3,351,510バイト、`ubuntu-24.04`で展開後+8,190,704バイトかつ圧縮後+3,449,929バイトであった。
いずれも圧縮後3.3〜3.5 MBの増分で汎用版とAVX2最適化版の双方を単一パッケージに収められ、標準評価ネットを含めた本番見込みの圧縮後サイズでも約11.7〜12.0 MBにとどまる。

なお、macOSの2環境と3構成の計6通りで参考計測したディスクイメージ`.dmg`の生成はいずれも9.4〜17.5秒で成功し、試験用軽量ネット同梱時のサイズも`.app`を収めた`.zip`とほぼ同等の4.26〜10.39 MB（`macos-15`の案Bで6,605,352バイト、`macos-15-intel`の案Bで10,392,343バイト）であった。

### Linuxでの`.tar.gz`と`.AppImage`の比較および最低対応環境

Ubuntu 24.04ランナー（x86_64およびARM64）上で生成した案Bの`.tar.gz`と`.AppImage`の比較結果は次の表のとおりである。

| 比較項目 | `.tar.gz`（`ubuntu-24.04` x86_64 / ARM64） | `.AppImage`（`ubuntu-24.04` x86_64 / ARM64） |
|---|---|---|
| パッケージ化工程の追加時間 | 1秒未満 | 74.0秒 / 104.0秒 |
| 展開後サイズ（試験用軽量ネット同梱） | 27.44 MB / 18.71 MB | 283.21 MB / 291.91 MB |
| 圧縮後サイズ（試験用軽量ネット同梱） | 10.65 MB / 6.96 MB | 88.77 MB / 83.31 MB |
| 本番見込み圧縮後サイズ上限 | 11.97 MB / 8.27 MB | 90.09 MB / 84.62 MB |
| 同梱される`usr/lib`配下ファイル数 | 0個（システム側の共有ライブラリを参照） | 247個 / 246個（最上位`.so`だけで168本 / 167本） |
| 起動条件と検証結果 | システムのWebKitGTK 4.1等を利用して全試験通過 | `libfuse2t64`導入下でFUSE直接起動と`--appimage-extract-and-run`の双方が全試験通過 |

`objdump -p`および`objdump -T`による動的リンク先の検査の結果、`ubuntu-24.04`でビルドしたGUI本体`minase-desktop`が要求するGNU Cライブラリ（以下glibc）の最大シンボル版はx86_64とARM64の双方で`GLIBC_2.39`であり、主要な参照先は`libwebkit2gtk-4.1.so.0`、`libjavascriptcoregtk-4.1.so.0`、`libgtk-3.so.0`、`libgdk-3.so.0`、`libgdk_pixbuf-2.0.so.0`、`libsoup-3.0.so.0`、`libgio-2.0.so.0`、`libgobject-2.0.so.0`、`libglib-2.0.so.0`、`libcairo.so.2`、および`libdbus-1.so.3`であった。
なお、同梱する単体エンジン`minase`自体は`manylinux_2_28`コンテナでビルドされているため要求シンボルは`GLIBC_2.28`以下に収まっている。
したがって、`ubuntu-24.04`上でビルドしたLinux向け配布物の最低対応環境はglibc 2.39以降かつWebKitGTK 4.1（`libwebkit2gtk-4.1-0`およびGTK 3系ランタイム）を備えたディストリビューションであり、具体的にはUbuntu 24.04 LTS以降、Debian 13以降、およびFedora 40以降が該当する。

`.AppImage`はx86_64とARM64の双方でビルドおよび起動に成功したものの、圧縮後サイズが`.tar.gz`の8.3〜12.0倍にあたる83〜89 MBに達し、通常起動にUbuntu 24.04標準では未導入の場合があるFUSE 2ランタイム（`libfuse2t64`）を要する。
さらに、`libgtk-3.so.0`、`libglib-2.0.so.0`、`libcairo.so.2`、`libpango-1.0.so.0`、および`libjavascriptcoregtk-4.1.so.0`などGNU劣等一般公衆利用許諾（LGPL）を含む160本超のシステム共有ライブラリをバイナリ再配布することになるため、同梱する全ライブラリに対する完全な対応ソースコード提供または書面申し出の義務が発生する。
これに対し`.tar.gz`は本番見込みでも8〜12 MBと軽量であり、実行ファイルと同じディレクトリへの保存を行うポータブルモードとも整合し、OS標準パッケージのWebKitGTK 4.1を利用するためシステム共有ライブラリの再配布義務を負わない。

## 結論

6つの実行環境と9つのエンジン系統すべてで技術的合格条件を満たし、x86_64での2本目同梱による増分3.3〜3.5 MBを含めても本番見込みの圧縮後サイズ約7.9〜12.0 MBの範囲で汎用版`x86-64-v2`とAVX2版`x86-64-v3`の自動出し分けと単体エンジン成果物の無改変再利用を両立できるTauri sidecar方式の案Bが採用候補として妥当であり、Linuxの配布形式にはサイズ肥大とFUSE依存および約168本の共有ライブラリ再配布義務を避けられる`.tar.gz`形式（glibc 2.39以降かつWebKitGTK 4.1導入環境を対象）を選ぶのが適切である。
