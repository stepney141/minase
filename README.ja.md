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

ルートのCargoワークスペースには2つのクレートを置き、[apps/desktop](apps/desktop)には独立したCargoワークスペース（`apps/desktop/src-tauri`）とTypeScriptフロントエンドからなるTauri v2デスクトップアプリを配置しています。
[apps/wasm](apps/wasm)にはエンジンをWebAssemblyとして動かすブラウザ版の対局アプリを、[packages/chushogi-ui](packages/chushogi-ui)には両アプリが共有する画面部品を配置しています。

| 構成要素 | ディレクトリ | 内容 |
|---|---|---|
| `minase-core` | [crates/minase-core](crates/minase-core) | 盤面、駒、局面、合法手生成、規則セット、勝敗裁定、SFEN読み込み、外部通信(USI、CECP)を提供するライブラリ |
| `minase` | [crates/minase](crates/minase) | 探索、評価関数、USIとCECPのフロントエンド、開発用サブコマンドを含むエンジン本体 |
| `minase-desktop` | [apps/desktop](apps/desktop) | Tauri v2バックエンド、同梱エンジン管理、正準JSON棋譜、ならびに対局、検討、詰み探索、および局面編集の統合画面からなるデスクトップアプリMinase |
| `minase-wasm` | [apps/wasm](apps/wasm) | <https://stepney141.net/minase/wasm/>で公開しているブラウザ版の対局アプリ。エンジンと規則照会モジュールそれぞれのWebAssemblyビルド、およびエンジンとの対局と棋譜の解析を行う画面からなる |
| `@stepney141/minase-chushogi-ui` | [packages/chushogi-ui](packages/chushogi-ui) | デスクトップアプリとブラウザ版の対局アプリが共有する画面部品。盤、棋譜、評価値グラフ、探索情報、規則設定、スタイルシート、および駒画像を含む |

利用者向けのガイドは[docs/user/ja/](docs/user/ja/README.md)（英語版は[docs/user/en/](docs/user/en/README.md)）に、競技規則書をはじめとする日本語の開発ドキュメントは[docs/](docs/)配下にまとめています。

## ビルド済みバイナリ

[GitHub Releases](https://github.com/stepney141/minase/releases)のうち`desktop-vX.Y.Z`タグのリリースでは、Windows、macOS、およびLinux（各x86_64とARM64）向けに6種類のデスクトップアプリ用ZIPパッケージを配布しています。エンジン`minase`と標準のNNUE評価ネットワークを同梱しており、展開するだけで初期設定なしに対局、検討、詰み探索、および局面編集を始められます。
動作要件、OS別の初回起動手順、および保存ファイルの場所は[デスクトップアプリ](docs/user/ja/desktop-app.md)を参照してください。

コマンドライン用のエンジン単体リリース（`vX.Y.Z`タグ）では、Windows、macOS、およびLinux向けの9種類のビルド済みエンジンバイナリを配布しています。
ターゲット一覧、`avx2`と`sse42`の選び方、チェックサム確認、初回起動時の警告対処、リリース時テストの対象範囲については[ビルド済みバイナリ](docs/user/ja/prebuilt-binaries.md)を参照してください。

## ビルド手順

両クレートともRust 2024エディションを使っており、`minase`エンジンにはRust 1.92以降、`minase-core`ライブラリにはRust 1.88以降が必要です。

```bash
git clone https://github.com/stepney141/minase.git
cd minase
cargo build --release
```

ビルドが終わると、エンジンの実行ファイルが`target/release/minase`に作られます。

## 使い方

`--protocol usi`（または`--protocol cecp`）で起動し、規則セット（`RuleSet`）と、[stepney141/minase-nets](https://huggingface.co/stepney141/minase-nets)からダウンロードした評価ネットワーク（`EvalFile`）の両方を設定します（USIでは`isready`の前に送ります）。

```bash
./target/release/minase --protocol usi
```

```text
usi
setoption name RuleSet value JCSA
setoption name EvalFile value /path/to/network.nnue
isready
```

ビルド済みバイナリでの起動方法、CECP（XBoard）での接続、秒読み設定、引き分けの評価値については[エンジンの使い方](docs/user/ja/engine-usage.md)を参照してください。プリセットや`RuleSet`・`RulesFile`の書き方、すべての規則オプションと修飾規則の一覧は[規則セット](docs/user/ja/rule-sets.md)にまとめています。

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

## ライセンス

`crates/minase-core`は[MIT License](crates/minase-core/LICENSE-MIT)で、`crates/minase`、`apps/desktop`、`apps/wasm`、および`packages/chushogi-ui`のコードとスタイルシートは[GNU General Public License第3版以降（GPL-3.0-or-later）](crates/minase/COPYING)で公開しています。エンジンとデスクトップアプリの実行バイナリ、およびブラウザ版のWebAssemblyビルドは`minase-core`をリンクしているため、結合した配布物にはGPL-3.0-or-laterが適用されます。

Hugging Face Hubの[stepney141/minase-nets](https://huggingface.co/stepney141/minase-nets)で配布している評価ネットワークは、デスクトップアプリの配布物に同梱する標準評価ネットワークを含め、[クリエイティブ・コモンズ 表示 4.0 国際 ライセンス（CC BY 4.0）](https://creativecommons.org/licenses/by/4.0/)のもとで公開しています。デスクトップアプリの配布物とブラウザ版に含まれる`packages/chushogi-ui/pieces/`の`ryoko_1kanji`のScalable Vector Graphics（SVG）駒画像は、[クリエイティブ・コモンズ 表示 - 継承 4.0 国際 ライセンス（CC BY-SA 4.0）](https://creativecommons.org/licenses/by-sa/4.0/)のもとで公開しています。`docs/`や`scripts/`を含むリポジトリ内のその他のファイルにはライセンスを付与しておらず、著作権者がすべての権利を留保します。
