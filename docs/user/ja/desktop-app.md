# デスクトップアプリ

[English](../en/desktop-app.md) | 日本語

Minaseデスクトップアプリ（実行ファイル名`minase-desktop`）は、12×12盤の中将棋を手元のパソコンで指すためのスタンドアロン対局アプリです。
配布アーカイブには思考エンジン`minase`と標準のNNUE評価ネットワーク（差分更新型ニューラルネットワーク、`minase-nnue-direct_a_128-lishogi-20261215-546d2085.nnue`）があらかじめ同梱されており、展開するだけで外部ファイルの追加ダウンロードや初期設定なしに対局、検討、詰み探索、および局面編集を始められます。
初回起動時の既定の設定では、Universal Shogi Interface（USI）の置換表サイズ`USI_Hash`を`256` MiBに設定します。
探索スレッド数`Threads`は、論理CPUコア数の半分（`1`から`4`の範囲に切り詰め）に設定します。

## 配布アーカイブと動作要件

[GitHub Releases](https://github.com/stepney141/minase/releases)のうち、`desktop-v`で始まるタグ（例：`desktop-v0.1.0`）のリリースページで、OSとCPUアーキテクチャに応じた6種類のZIPアーカイブを配布しています。
エンジン単体のコマンドライン版（`v3.x.y`タグ）が必要な場合は、[ビルド済みバイナリ](prebuilt-binaries.md)を参照してください。

| OSと動作要件 | 64ビットx86（x86_64） | ARM64（aarch64） |
|---|---|---|
| Windows 10以降（Microsoft Edge WebView2ランタイムが必要） | `minase-desktop-vX.Y.Z-windows-x86_64.zip` | `minase-desktop-vX.Y.Z-windows-aarch64.zip` |
| macOS 11以降（Safari 16.4相当以降のWebKit環境） | `minase-desktop-vX.Y.Z-macos-x86_64.zip`（Intel） | `minase-desktop-vX.Y.Z-macos-aarch64.zip`（Apple Silicon） |
| Linux（Ubuntu 24.04相当、glibc 2.39以降、WebKitGTK 4.1、GStreamer音声プラグイン） | `minase-desktop-vX.Y.Z-linux-x86_64.zip` | `minase-desktop-vX.Y.Z-linux-aarch64.zip` |

Windows、macOS、およびLinuxの各`x86_64`版には、SSE4.2世代にあたる`x86-64-v2`向けの汎用エンジン`minase-v2`と、AVX2世代にあたる`x86-64-v3`向けの高速エンジン`minase-v3`の両方を同梱しています。
アプリは起動時にCPUの`x86-64-v3`命令セット（AVX2、BMI1、BMI2、FMAなど）を調べ、あわせてOS側のAVX状態保存が有効かどうかも`OSXSAVE`および`XCR0`で検査します。
両方の条件を満たす環境では自動的に`minase-v3`を、それ以外の`x86-64-v2`対応環境では`minase-v2`を選択します。

## チェックサム確認とOS別の初回起動手順

ZIPアーカイブをダウンロードしたら、起動前に同じリリースページの`SHA256SUMS.txt`とSHA-256ハッシュ値を照合してください。
Linuxでは`sha256sum -c SHA256SUMS.txt --ignore-missing`、macOSでは`shasum -a 256 -c SHA256SUMS.txt --ignore-missing`で確認でき、WindowsのPowerShellでは`Get-FileHash .\minase-desktop-vX.Y.Z-windows-x86_64.zip -Algorithm SHA256`の出力値を`SHA256SUMS.txt`と見比べて確認できます。
照合が済んだら、必ずZIPアーカイブをすべて展開してから各OSの手順で起動してください。

### Windows

ZIPアーカイブを任意のフォルダへ展開し、`minase-desktop.exe`を開いて起動します。
初回起動時にWindowsのSmartScreenが「WindowsによってPCが保護されました」と表示した場合は、「詳細情報」を選んでから「実行」を押してください。
画面の描画にはMicrosoft Edge WebView2ランタイムを使用するため、同ランタイムが未導入の環境では、アプリはメインウィンドウを開く前に導入案内のダイアログを表示して終了します。

### macOS

外側のZIPアーカイブを展開すると、ディスクイメージ`Minase-X.Y.Z-macos-aarch64.dmg`（または`Minase-X.Y.Z-macos-x86_64.dmg`）とライセンス文書一式が現れます。
ディスクイメージを開き、`Minase.app`をシンボリックリンクを経由しないディレクトリ（`/Applications`など）へコピーしてから起動してください。
配布物にはアドホック署名のみを付与しているため、初回起動時にGatekeeperの確認が表示された場合は、システム設定の「プライバシーとセキュリティ」にある「このまま開く」を選ぶか、ターミナルで次のコマンドを実行して隔離属性を解除してください。

```bash
xattr -cr /Applications/Minase.app
```

### Linux

`unzip`コマンドでアーカイブを展開すると、`bin/minase-desktop`と同梱エンジンの実行権限（`0755`）がそのまま保持されます。
権限を変更せず、そのまま`bin/minase-desktop`を実行して起動してください。
Ubuntu 24.04でWebKitGTKや効果音用のGStreamerプラグインが不足している場合は、次のランタイムパッケージを導入します。

```bash
sudo apt-get install libwebkit2gtk-4.1-0 libgtk-3-0t64 libayatana-appindicator3-1 librsvg2-2 gstreamer1.0-plugins-base gstreamer1.0-plugins-good
```

## 主な機能と画面モード

単一ウィンドウの上部バーとモードタブから、同じ局面と棋譜を引き継いだまま次の機能を切り替えられます。
対局の進行中に別のモードへ移る操作や言語を切り替える操作を行った場合は、対局を中止してよいかを確認するダイアログが表示されます。

- **人間対AI**：先手と後手の選択、1手あたりの固定思考時間または持ち時間と秒読み（v0.1では秒読み1秒以上に対応）、相手番の先読みであるponder、候補手数を表すMultiPV、および対局規則を設定して対局します。規則は`JCSA`（日本中将棋連盟規則のうち、千日手のみ自動裁定可能な4回反復引き分け`repetition:fourfold-draw`としたもの）、`lishogi`、`hachu`の3プリセットまたは個別オプションの組み合わせから選べます。各規則の詳細は[規則セット](rule-sets.md)を参照してください。
- **AI対AI**：先手と後手それぞれの同梱エンジンに対して思考時間、スレッド数、置換表サイズ、およびMultiPVを個別に設定し、自動対局の進行と評価値グラフを観察できます。
- **自由操作**：エンジンを起動せず、合法手判定のもとで盤上に手順を並べるモードです。途中の局面から別の合法手を指すと既存の手順を残したまま新しい分岐が追加され、分岐がある局面では棋譜欄の分岐選択ボタン（枝の削除や並べ替えは行わない切り替え専用）から各手順を辿れます。
- **検討**：局面の移動や盤上での新しい着手に追従して無制限探索（`go infinite`）とMultiPVを実行し、候補手、評価値、読み筋、および評価値グラフをリアルタイムに更新します。
- **詰み探索**：現在局面または片玉図面（受け方の王駒1枚または2枚のみを置いた問題図）に対して、専用の`go mate`による詰み探索を実行します。探索目標は詰みの有無を調べる`any`、最短手順を求める`shortest`、変化と余詰を検討する`examine`から選べます。あわせて王手条件（残る王駒すべてを次の1手で取れる状態にする`all_royals`、またはそのうち1枚以上を取れる状態も含める`any_royal`）と長手数余詰の追加手数を指定でき、解図後は本手順、変化、および余詰ノートを盤上で再生または自動再生できます。
- **局面編集と詰み局面編集**：双方に王駒を置く通常対局用の「局面編集」タブと、受け方に1枚または2枚の王駒を置く詰み探索用の「詰み局面編集」タブを備えています。駒箱からの配置、盤上の駒の移動や消去、および手番の切り替えを行えます。クリップボード経由の入出力では、4欄または5欄の拡張SFEN（Shogi Forsyth-Edwards Notation）およびUSIの`position`文字列を貼り付けて読み込めるほか、現在の局面を5欄拡張SFENおよびUSIの`position`文字列としてコピーできます。

キーボードショートカットは、左矢印キーと右矢印キーで1手前後の移動、`Home`と`End`で手順の先頭と末尾への移動、`Ctrl+N`で新規棋譜の作成、`Ctrl+O`で開く操作、`Ctrl+S`で保存、`Ctrl+Shift+S`で名前を付けて保存に対応しています（macOSでは`Ctrl`の代わりに`Cmd`を使います）。
ヘッダからはブラウザ標準のWeb Audio APIによる合成効果音（着手音、成り音、終局音）のオンとオフを切り替えられるほか、編集中の棋譜を保持したまま表示言語を日本語と英語の間で切り替えられます。

## 棋譜ファイルと設定の保存場所

双方に王駒がある通常対局の棋譜は、既存の分岐木、コメント、評価値、しおり、対局メタデータ、および詰み探索記録を保持する正準棋譜JSON形式（`.json`、内部ヘッダ`"format": "minase-chu-kifu"`、`"schema_version": 1`）で任意の場所へ保存し、再度読み込めます。
受け方のみに王駒を置いた片玉の詰み問題図は正準棋譜JSONでは開始局面の対象外であるため、v0.1では5欄拡張SFENのコピーと貼り付けで保存や共有を行ってください。

アプリの設定（ウィンドウサイズ、表示言語、対局規則、人間対AIとAI対AIの思考設定および持ち時間設定、効果音のオンとオフ）は、実行ファイルと同じフォルダではなく、OS標準のアプリデータ領域配下の`net.stepney141.minase/settings.json`に保存されます。

- **Windows**：`%APPDATA%\net.stepney141.minase\settings.json`
- **macOS**：`~/Library/Application Support/net.stepney141.minase/settings.json`
- **Linux**：`$XDG_DATA_HOME/net.stepney141.minase/settings.json`（`XDG_DATA_HOME`未設定時は`~/.local/share/net.stepney141.minase/settings.json`）

起動時に`settings.json`の破損や未知の版数が検出された場合、アプリはファイルを黙って上書きせず、既存ファイルを日時つきの`.bak`へ退避して初期設定で起動するか、そのまま終了するかを選択するダイアログを表示します。

## リリース時テストの対象範囲と同梱ライセンス

v0.1のデスクトップアプリと同梱エンジンは、NNUE評価ネットワークを用いたαβ探索および`go mate`による詰み探索を対象としています。
AlphaZero型のモンテカルロ木探索（PV-MCTS）および外部エンジンの追加登録機能はv0.1には含まれていません。
リリースワークフローでは、この対象範囲について6ターゲットすべての配布アーカイブに対し、エンジン通信と実際のWebViewによる画面描画を確認する自動自己検証（`--self-test`）を実行します。

各配布アーカイブには、アプリ本体と同梱エンジンのライセンス文書である`COPYING`（GNU General Public License第3版以降、GPL-3.0-or-later）と`LICENSE-MIT-minase-core`、起動案内`README-DESKTOP.txt`、および対応ソースタグと資産の帰属表示を記した`NOTICE.txt`を同梱しています。
`NOTICE.txt`にはクリエイティブ・コモンズ 表示 - 継承 4.0 国際（CC BY-SA 4.0）の`ryoko_1kanji`のScalable Vector Graphics（SVG）駒画像と、クリエイティブ・コモンズ 表示 4.0 国際（CC BY 4.0）の標準評価ネットワークの表示が含まれており、あわせて第三者依存パッケージの許諾一覧である`THIRD-PARTY-LICENSES-DESKTOP.txt`、`THIRD-PARTY-LICENSES-ENGINE.txt`、および`THIRD-PARTY-LICENSES-NPM.txt`も同梱しています。
