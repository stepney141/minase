# 配布アーカイブに、生成した第三者ライセンス文書と、対応するソースコードのタグの案内を同梱する

## ステータス

承認済み。決定日は2026年12月28日。

## コンテキスト

エンジンのビルド済みバイナリを配布すると（[9系統で配布するADR](distribute-prebuilt-engine-binaries-for-nine-targets-built-with-explicit-cpu-baselines.md)）、ソースコードの配布では生じなかった義務が生じる。
エンジン`minase`はGPLの第3版またはそれ以降の版（GPL-3.0-or-later）で、ライブラリ`minase-core`はMITライセンスで配布している（[ライセンスのADR](license-library-under-mit-and-engine-under-gpl.md)）。
GPLの第3版（以下GPLv3）は、バイナリを配布する者に、対応するソースコードの提供を求める。
また、決定の時点でバイナリにリンクされている第三者クレートのライセンス（MIT、Apache-2.0、ISC、Unicode-3.0）は、著作権表示と許諾文を配布物に含めることを求める。

[第三者コードの監査](../audits/third-party-code-provenance-2026-09-28.md)の所見F1は、`crates/minase/src/stats.rs`の対数尤度比の計算の構成が、Michel Van den Berghの実装と一致することを指摘した。
同監査は、同じ作者がMITライセンスで公開しているvdbergh/pentanomialの著作権表示と許諾文を付ければ解消できると結論したが、処置は保留になっていた。

## 決定

各配布アーカイブに、`COPYING`（GPL-3.0-or-laterの本文）、`LICENSE-MIT-minase-core`、`NOTICE.txt`、`THIRD-PARTY-LICENSES.txt`、および利用案内`README-BINARY.txt`を同梱する。
`THIRD-PARTY-LICENSES.txt`は、`Cargo.lock`と各系統のRustターゲットから、ライセンス文書を生成する道具`cargo-about`で作る。
受け入れるライセンスの一覧は`scripts/release/dist/about.toml`に書き、一覧にないライセンスのクレートが依存に入ると、リリースのビルドが失敗する。
対応するソースコードは、GPLv3第6条d項に従い、公開リポジトリのURLとそのバイナリに対応するタグを`NOTICE.txt`とリリースの本文に書いて案内する。
所見F1は、vdbergh/pentanomialの著作権表示とMITの許諾文を、`crates/minase/src/stats.rs`のコメントと`NOTICE.txt`の両方に付けて解消する。

## 検討した代案

第三者クレートの許諾文を手で書いて保守する案は、依存の更新で記載が漏れるため採らなかった。

対応するソースコードを書面による申し出で提供する方式（GPLv3第6条b項）は、無償のネットワーク配布では不要な運用を増やすため採らなかった。

所見F1の著作権表示と許諾文を付けずに配布を始める案は、ライセンスのない実装を複製したという疑いを残したままバイナリを配ることになるため採らなかった。

## 結果

利用者は、配布アーカイブの同梱物だけで、適用されるライセンスと対応するソースコードの入手先を知ることができる。
依存クレートを足すか更新して新しいライセンスが入ると、リリースのビルドジョブが失敗するので、受け入れるかどうかをその時点で判断して`about.toml`を更新する必要がある。
対応するソースコードの案内はタグを指すので、バイナリを公開している間はそのタグを削除できない。
