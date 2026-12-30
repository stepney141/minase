# Minase

[![CI](https://github.com/stepney141/minase/actions/workflows/ci.yml/badge.svg?branch=master)](https://github.com/stepney141/minase/actions/workflows/ci.yml)
[![crates.io: minase](https://img.shields.io/crates/v/minase?label=minase)](https://crates.io/crates/minase)
[![crates.io: minase-core](https://img.shields.io/crates/v/minase-core?label=minase-core)](https://crates.io/crates/minase-core)

[English](README.md) | 日本語

Minaseは、Rust製の中将棋の合法手生成ライブラリおよび思考エンジンです。[日本中将棋連盟](https://www.chushogi-renmei.com/)の競技規則をはじめ、オンライン対局サイトのlishogiや、[HaChu](https://salsa.debian.org/debian/hachu)など外部エンジンの規則にも対応しています。対応している規則や典拠の詳細は、[中将棋統合競技規則案](docs/rules/chu-shogi.md)を参照してください。

## 名前の由来

Minaseという名前は、能書家として知られ、将棋駒の製作でも名を残した公家の水無瀬兼成（1514〜1602）に由来します。兼成は中将棋の駒も手掛けており、水無瀬家には「八十六歳」の銘が入った中将棋駒が今も伝わっています。大阪府島本町は2009年に、この一組を含む水無瀬家伝来の水無瀬駒を文化財に指定しました。詳しくは[Wikipedia「水無瀬兼成」](https://ja.wikipedia.org/wiki/%E6%B0%B4%E7%84%A1%E7%80%AC%E5%85%BC%E6%88%90)や[島本町の文化財紹介資料](https://www.town.shimamoto.lg.jp/uploaded/attachment/3733.pdf)に載っています。

## 概要

- 規則面では、獅子の2段階移動（居喰いとじっと）、先獅子の制限、獅子の足と裏足、成り、反復、駒枯れの終局裁定を実装しています。ローカルルールは、4群の規則オプション（`lion-counter:`、`promotion:`、`repetition:`、`exhaustion:`）と修飾規則の組み合わせ、あるいはプリセット（`JCSA`、`lishogi`、`hachu`）で選べます。
- 通信プロトコルは、lishogi拡張を含むUniversal Shogi Interface（USI）と、XBoard形式のChess Engine Communication Protocol（CECP）に対応しています。
- 探索部にはαβ探索、静止探索、反復深化、置換表、Lazy SMPによる並列探索を備えており、評価関数には外部ファイルから読み込むNNUE（差分更新型ニューラルネットワーク）を使っています。
- 単体テスト、perft、逐次確率比検定（SPRT）による自己対局試験環境をリポジトリに含めています。
- ライブラリクレート（`minase-core`）とエンジンクレート（`minase`）の両方で`unsafe`コードの使用を禁止しています。

## ベンチマーク

Minase v3.2.0に標準のNNUEネットワーク（[stepney141/minase-nets](https://huggingface.co/stepney141/minase-nets)で公開）を組み合わせて、同じマシン上で[HaChu](https://salsa.debian.org/debian/hachu) 0.21と比較測定を行いました。対局規則には、HaChuの既定設定に合わせたMinaseの`hachu`プリセットを使っています。

### 時間ハンデ対局による棋力比較

等時間（持ち時間60秒 + 1手1秒加算、1スレッド）の条件では、MinaseがHaChuに200戦全勝しました。勝率が100%に張り付いて実力差が見えなくなるのを避けるため、HaChuの持ち時間を60秒 + 1秒に固定したまま、Minaseの持ち時間を1/16、1/32、1/64へと縮め、各条件で100組の開始局面から先後を入れ替えた200局を戦わせました。持ち時間を1/64（0.937秒 + 0.016秒）まで減らした条件でも、Minaseが有意に勝ち越しています。下の表の勝率と推定Elo欄の括弧内は95%信頼区間（CI）です。

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/benchmark-hachu-strength-dark.svg">
  <source media="(prefers-color-scheme: light)" srcset="docs/assets/benchmark-hachu-strength-light.svg">
  <img alt="時間ハンデ対局におけるMinase v3.2.0とHaChu 0.21の棋力比較" src="docs/assets/benchmark-hachu-strength-light.svg" width="760">
</picture>

| 時間比 | Minaseの持ち時間 | 勝-分-敗（200局） | 勝率（95% CI） | 推定Elo（95% CI） |
|---|---|---:|---:|---|
| 1/1（等時間） | 60秒 + 1秒 | 200-0-0 | 100.0% | +inf |
| 1/16 | 3.75秒 + 0.062秒 | 197-0-3 | 98.5%（96.8%〜100.0%） | +726.9（+593.9〜+inf） |
| 1/32 | 1.875秒 + 0.031秒 | 182-0-18 | 91.0%（86.9%〜95.1%） | +401.9（+330.0〜+511.9） |
| 1/64 | 0.937秒 + 0.016秒 | 116-0-84 | 58.0%（51.5%〜64.5%） | +56.1（+10.7〜+103.4） |

### 探索速度（NPS）

1秒あたりの探索ノード数（NPS、nodes per second）を、置換表256 MBの設定で測定しました。1スレッドでは、Minaseは1ノードごとにNNUEを評価しながらも、人間が手動で調整した評価関数を用いているHaChuのおよそ70%の速度で動きます。さらに、HaChuが1スレッド動作なのに対してMinaseはLazy SMPに対応しているため、16スレッドでは12.27M NPS（1スレッド比13.49倍）まで伸びます。

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/benchmark-hachu-nps-dark.svg">
  <source media="(prefers-color-scheme: light)" srcset="docs/assets/benchmark-hachu-nps-light.svg">
  <img alt="HaChu 0.21とMinase v3.2.0の1秒あたり探索ノード数（NPS）比較" src="docs/assets/benchmark-hachu-nps-light.svg" width="760">
</picture>

| エンジン | スレッド数 | 評価関数 | 平均NPS（2回計測） | 倍率（Minase 1スレッド比） |
|---|---:|---|---:|---:|
| HaChu 0.21 | 1 | 手動調整の従来型 | 1,312,950 | 1.44倍 |
| Minase v3.2.0 | 1 | NNUE | 909,638 | 1.00倍 |
| Minase v3.2.0 | 4 | NNUE | 3,464,721 | 3.81倍 |
| Minase v3.2.0 | 8 | NNUE | 6,895,222 | 7.58倍 |
| Minase v3.2.0 | 16 | NNUE | 12,266,693 | 13.49倍 |

<details>
<summary>測定条件</summary>

- 2026年12月8日に、Intel Core Ultra 7 265KF（物理20コア、論理20コア）を搭載したLinuxマシンで測定しました。
- Minaseにはv3.2.0（コミット`0a45cadc7b82d733400e6a656753440018515bac`）を使い、評価ネットワークには`nnue/a/minase-nnue-sfnn_a_256x16x32_psqt-lishogi-20261124-41502087.nnue`（SHA-256 `415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9`）を指定しました。
- HaChuにはDebianパッケージ版`0.21-29-gdf26f4a-4`（上流コミット`df26f4a`）を`gcc -O2`でビルドしたものを使い、CECP経由で既定の規則設定のまま接続しました。
- 対局規則はHaChuの既定規則（`hachu`プリセット）、置換表のサイズは両エンジンとも256 MBに統一しています。
- 対局は各時間比条件ごとに100組の開始局面（200局）を使い、エンジンあたり1スレッド、16局並列、手数上限4,096手で実施しました。全800局を通じてMinase側の不正着手、クラッシュ、応答タイムアウト、時間切れはいずれも0件でした。HaChu側では1/64条件で3件の不正着手が起きましたが、この3局をすべてHaChuの勝ちとして集計し直してもMinaseは113勝0分87敗（勝率56.5%）になります。

</details>

## リポジトリ構成

このリポジトリは、次の2つのクレートからなるCargoワークスペースになっています。

| クレート | ディレクトリ | 内容 |
|---|---|---|
| `minase-core` | [crates/minase-core](crates/minase-core) | 盤面、駒、局面、合法手生成、規則セット、勝敗裁定、SFEN読み込み、外部通信(USI、CECP)を提供するライブラリ |
| `minase` | [crates/minase](crates/minase) | 探索、評価関数、USIとCECPのフロントエンド、後述の[付属ツール](#付属ツール)を含むエンジン本体 |

競技規則書をはじめとする開発ドキュメントは、[docs/](docs/)配下に日本語でまとめています。

## ビルド済みバイナリ

[GitHub Releases](https://github.com/stepney141/minase/releases)の各リリースページで、9種類のターゲット向けビルド済みバイナリを配布しています。お使いのOSとCPUに合うアーカイブを選んでください。

| OS | x86-64（標準ビルド） | x86-64（AVX2ビルド） | ARM64（aarch64） |
|---|---|---|---|
| Windows 10以降（ARM64版はWindows 11で動作確認済み） | `windows-x86_64-sse42` | `windows-x86_64-avx2` | `windows-aarch64` |
| macOS 11以降 | `macos-x86_64-sse42`（Intel） | `macos-x86_64-avx2`（Intel） | `macos-aarch64`（Apple Silicon） |
| Linux（glibc 2.28以降） | `linux-x86_64-sse42` | `linux-x86_64-avx2` | `linux-aarch64` |

x86-64環境では、CPUがx86-64-v3命令セット（AVX2、BMI1、BMI2、FMA）に対応していれば`avx2`を、非対応の場合や分からない場合は`sse42`を選んでください。`sse42`ビルドはx86-64-v2水準（SSE4.2、POPCNT）を対象にしています。[実測記録](docs/measurements/cross-platform-binary-release/x86-64-v2-v3-bench-speed.md)では`avx2`ビルドと`sse42`ビルドの探索速度の差は約2%なので、`sse42`を選んでも速度面の損はほとんどありません。

アーカイブをダウンロードしたら、同じリリースにある`SHA256SUMS.txt`でチェックサムを確認してから展開してください。各アーカイブには、細かいCPU要件とエンジン起動に必要な最小設定をまとめた`README-BINARY.txt`を同梱しています。なお、アーカイブに評価ネットワークは入っていないので、[エンジンの起動](#エンジンの起動)の手順に従って別途ダウンロードしてください。

WindowsやmacOSでは初回起動時に警告が出ることがあります。

- WindowsのSmartScreenで「認識されないアプリ」と警告が出た場合は、「詳細情報」を選んでから「実行」を押してください。
- macOSでは、展開したディレクトリで`xattr -d com.apple.quarantine ./minase`を実行するか、システム設定の「プライバシーとセキュリティ」から実行を許可してください。

ビルド済みバイナリのリリース時テストは、USIとCECP経由でNNUEネットワークを使う既定のαβ探索だけを対象にしています。バイナリにはAlphaZero型の探索（実行時にONNX Runtimeを読み込みます）や[付属ツール](#付属ツール)のサブコマンドも含まれていますが、これらはリリース試験の対象外なので注意してください。

## ビルド要件

両クレートともRust 2024エディションを使っており、`minase`エンジンにはRust 1.92以降、`minase-core`ライブラリにはRust 1.88以降が必要です。

## ビルド手順

```bash
git clone https://github.com/stepney141/minase.git
cd minase
cargo build --release
```

ビルドが終わると、エンジンの実行ファイルが`target/release/minase`に作られます。

## 使い方

### エンジンの起動

`--protocol`オプションでUSIかCECPを指定して起動します。

```bash
./target/release/minase --protocol usi
./target/release/minase --protocol cecp
```

ビルド済みバイナリを使う場合は、上の`./target/release/minase`を展開した`minase`または`minase.exe`に読み替えて実行してください。

既定のαβ探索を動かすには、プロトコルオプションとして規則セットの`RuleSet`と、ローカルの評価ネットワークを指定する`EvalFile`の両方を設定する必要があります。まず、お使いのMinaseに対応する[公開ネットワーク](https://huggingface.co/stepney141/minase-nets)をダウンロードしてください。探索のベンチマークに使っている標準のネットワークについては、[評価関数の手引き](docs/guides/evaluation-nnue.md#探索の測定に使う標準のネット)を参照してください。以下の例にある`/path/to/network.nnue`は、実際のファイルへの絶対パスに書き換えてください。Minaseはファイルの中身から形式を自動判別するので、`.nnue`ファイルだけでなく、変換済みの`.bin`ファイルがある場合もそのまま指定できます。

USIセッションでは、`usi`を送って`usiok`が返ってきたあと、`isready`の前に両方のオプションを設定します。

```text
usi
setoption name RuleSet value JCSA
setoption name EvalFile value /path/to/network.nnue
isready
```

`isready`を受け取ると、MinaseはファイルのSHA-256ダイジェストを`info string network_sha256`行として出力し、続けて`readyok`を返します。

CECPクライアントでは、`new`の前に`option RuleSet=JCSA`と`option EvalFile=/path/to/network.nnue`を送ります。XBoardを使う場合は、評価ネットワークを`-firstOptions "EvalFile=/path/to/network.nnue"`で、規則セットを`-firstInitString $'option RuleSet=JCSA\nnew\n'`で渡してください。なお、`RuleSet`は`-firstOptions`やEngine Settingsダイアログからは設定しないでください。XBoard 4.9.1やWinBoard 4.9.1には、文字列オプションの値をバッファ末尾を越えて書き込んでしまう不具合があるためです。また、プロトコル変換アダプタのUCI2WBは行を254バイトで切り詰めてしまうため、UCI2WB経由の接続には対応していません。

どちらのプロトコルでも、必須オプションが足りない場合やネットワークを読み込めない場合は、Minaseはエラーを出して終了します。

`RuleSet`には、プリセット名、プリセットに`+`区切りで差分を付けた形式、または`+`区切りの完全な規則オプション列を指定できます。プリセット名とオプション名は、どちらもASCIIの大文字と小文字を区別しません。

- `JCSA`は、日本中将棋連盟の競技規則のうち、千日手規則を4回出現引き分け（`repetition:fourfold-draw`）に置き換えた構成です。
- `lishogi`は、lishogiで使われている規則です。
- `hachu`は、HaChuの既定設定に合わせた規則です。

規則セットはどれも、`lion-counter:`、`promotion:`、`repetition:`、`exhaustion:`の4群から1つずつ選んだオプションと、必要に応じて加える修飾規則で構成されます。プリセットの一部だけ変えたいときは、先頭にプリセット名を置き、変える部分だけを`+`でつないで書いてください。4群のいずれかに属するオプションを書くとその群の選択が置き換わり、修飾規則を書くとそれが有効になり、`no-`を付けて書くとその修飾規則が外れます。たとえば、`lishogi+exhaustion:none`はlishogi規則から裸玉の裁定を外した構成に、`lishogi+no-kirin-promotion-recapture`は修飾規則を1つ外した構成になります。すでに有効な修飾規則をもう一度足す`lishogi+royal-capture-only`のように、プリセットの内容を変えない指定はエラーになるので注意してください。

プリセットを使わない完全指定では、4群それぞれからオプションをちょうど1つずつ指定する必要があり、修飾規則もあわせて書けます。たとえば、`lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard`は`JCSA`と同じ意味になります。すべての規則オプションと修飾規則の一覧は、[中将棋統合競技規則案](docs/rules/chu-shogi.md)の第33条に載っています。

`+`でつなぐ代わりに、1行に1項目（プリセット、規則オプション、修飾規則のいずれか）を書いたテキストファイルで規則セットを定義することもできます。ファイル内では`#`以降がコメントになります。このファイルを使うときは、`RuleSet`の代わりに、USIでは`setoption name RulesFile value /path/to/rules.txt`を、CECPでは`option RulesFile=/path/to/rules.txt`を指定してください。

```text
# lishogiから裸玉の裁定を除く
lishogi
exhaustion:none
```

### 秒読みの持ち時間設定

持ち時間を使い切ったあとの秒読みでは、秒読み時間からUSIオプション`ByoyomiMargin`（ミリ秒単位、既定値は30）を引いた時間を上限として探索します。既定値は、負荷の低いマシンでローカルGUIから対局する用途に向いています。ネットワーク経由で対局する場合やマシンの負荷が高い場合、特に先読み（ponder）を併用する場合は、この値を大きめに設定してください。lishogiのBot運用では3000（3秒）を使っています。

```text
setoption name ByoyomiMargin value 3000
```

### 引き分けの評価値

反復規則に`repetition:fourfold-draw`を選んでいる場合、千日手による引き分けの評価値はUSIオプション`DrawValueBlack`と`DrawValueWhite`（センチポーン単位、既定値は0、範囲は-28999〜28999）で決まります。探索開始時のルート局面の手番に対応するオプション（先手なら`DrawValueBlack`、後手なら`DrawValueWhite`）が選ばれ、やねうら王と同じように、ルート手番側にはそのままの値、相手側には符号を反転した値が適用されます。負の値を設定すると、その値を上回る評価値の指し手を千日手引き分けより優先するようになります。lishogiのBot運用では、互角の局面で引き分けを避けるために-1を使っています。既定値の0のままなら、引き分けを特別に避けたり狙ったりはせず、通常の探索と変わりません。

```text
setoption name DrawValueBlack value -1
setoption name DrawValueWhite value -1
```

## ライブラリとしての利用

Rustプロジェクトから局面操作や合法手生成だけを使いたい場合は、`Cargo.toml`に`minase-core`を追加してください。このクレートはエンジン本体に依存していません。

```rust
use minase_core::{Game, MoveGenerator, Position, Rules};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // 初期局面
    let pos = Position::initial();

    // 合法手生成
    let movegen = MoveGenerator::standard();
    let mut legal_moves = Vec::new();
    movegen.generate_moves(&pos, &mut legal_moves);
    println!("初期局面の合法手数: {}", legal_moves.len());

    // 対局の進行と終局判定
    let mut game = Game::new(Rules::JCSA);
    if let Some(&mv) = legal_moves.first() {
        let status = game.play(mv)?;
        println!("着手後の対局状態: {status:?}");
    }

    Ok(())
}
```

## 付属ツール

`minase`クレートから作られる実行ファイルは`minase`の1つだけです。`--protocol`を付けて起動すると対局エンジンとして動き、測定やデータ生成のための各種ツールはサブコマンドとして使えます。

| コマンド | 用途 |
|---|---|
| `minase --protocol <usi\|cecp>` | 対局エンジンとして起動します |
| `minase match run` | 自己対局や外部エンジンとの対局によるSPRT試験を実行します |
| `minase match report` | 保存済みの対局記録からEloレートと統計量を再計算します |
| `minase spsa` | SPSA（同時摂動確率近似）で探索や時間管理のパラメータを調整します |
| `minase data selfplay` | 評価関数の学習用に自己対局データを生成します |
| `minase data lishogi` | lishogiの棋譜を学習データへ変換します |
| `minase dev usi-random` | 対局試験環境の校正に使うランダム着手エンジンとして起動します |

エンジン自体の診断機能はサブコマンドではなく、起動済みエンジンへ送るUSIコマンドとして用意しています。

| USIコマンド | 用途 |
|---|---|
| `bench [depth <N>] [threads <N>] [repetitions <N>]` | 固定局面で探索のベンチマークを実行します |
| `perft <depth> [divide]` | 現在局面からの合法手の経路数を数えます |
| `random-play [games <N>] [seed <S>] ...` | セッションに設定した規則のもとでランダム対局を行い、不変条件を検証します |
| `nn-eval out <path>`, `nn-fixture out <path>` | 固定局面に対するネットワーク出力と、固定局面データ自体をそれぞれ書き出します |
| `d`, `eval`, `tt` | 盤面、評価値、置換表のエントリを表示します |

以下は、対局に使うネットワークと同じファイルで深さ5のベンチマークを実行する例です。

```bash
net=/path/to/network.nnue
printf 'usi\nsetoption name RuleSet value JCSA\nsetoption name EvalFile value %s\nisready\nbench depth 5\nquit\n' "$net" \
  | ./target/release/minase --protocol usi
```

`readyok`のあと、Minaseはベンチマーク結果の各行の先頭に`info string`を付けて出力します。`info string end`の行が出れば、ベンチマークは正常に完了しています。各コマンドの詳細は、[docs/guides/usi-commands.md](docs/guides/usi-commands.md)と[docs/guides/usi-extensions.md](docs/guides/usi-extensions.md)を参照してください。

## ライセンス

`crates/minase-core`は[MIT License](crates/minase-core/LICENSE-MIT)、`crates/minase`は[GNU General Public License第3版以降（GPL-3.0-or-later）](crates/minase/COPYING)で公開しています。エンジンの実行バイナリはライブラリをリンクしているため、両者を結合した配布物にはGPL-3.0-or-laterが適用されます。

Hugging Face Hubの[stepney141/minase-nets](https://huggingface.co/stepney141/minase-nets)で配布している評価ネットワークは、[クリエイティブ・コモンズ 表示 4.0 国際 ライセンス（CC BY 4.0）](https://creativecommons.org/licenses/by/4.0/)のもとで公開しています。`docs/`や`scripts/`を含むリポジトリ内のその他のファイルにはライセンスを付与しておらず、著作権者がすべての権利を留保します。
