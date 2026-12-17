# lintの抑制には理由を必須にし、`#[allow]`ではなく`#[expect]`で書く

## ステータス

承認済み。決定日は2026年12月9日。

## コンテキスト

コンパイラ`rustc`と静的検査の道具clippyの警告（lint）を、特定の項目についてだけ抑える属性`#[allow(…)]`は、2026年12月8日の時点で、ワークスペースの3つのcrate（合法手生成のライブラリ`minase-core`、エンジン`minase`、および評価関数の学習器`minase-trainer`）に54件あった。
lintの水準は、`Cargo.toml`の`[lints]`の表で決める。`minase-core`と`minase`はルートの`Cargo.toml`の`[workspace.lints]`を継承し、学習器は`unsafe`を使うために継承せず、同じclippyのlintを自分の`[lints]`の表に書き写している。
このうち、属性の中の`reason = "…"`に理由を書いたものは1件だけで、残りは理由がないか、行末のコメントに理由があった。
[テスト運用の手引き](../guides/testing-operations.md#ignoreで除外するテスト)は、テストを通常の実行から外す`#[ignore]`に理由を求めてclippyの`ignore_without_reason`で強制しているが、lintの抑制には同じ検査がなかった。

`#[allow]`は、抑えているlintが発火しなくなっても何も報告しない。
規則を変える前に行った[測定](../measurements/lint-reasons-msrv-and-trainer-unsafe/lint-reasons-msrv-and-trainer-unsafe-phase0-suppressions.md)では、54件のうち8件が、どの構成でも発火しないまま残っていた。
同じ測定で、フィーチャやターゲットの違いによって発火が変わる抑制は、条件つきの属性`#[cfg_attr(条件, allow(…))]`で書かれた3件だけであり、条件のない抑制で発火が変わるものは0件だった。

CIのclippyは`--workspace --all-targets`の1つの構成だけを検査していた。
この構成では、テストのビルドがフィーチャ`invariants`を有効にするので、`#[cfg(not(feature = "invariants"))]`の側のコードと、既定でないフィーチャ（`search-stats`、`tuning`、`embedded-pst-search`）でだけコンパイルされるコードは検査されなかった。

決定を下した設計書は[lintの抑制の理由、最小対応版、および学習器のunsafeの範囲を検査で強制する設計書](../plans/archived/lint-reasons-msrv-and-trainer-unsafe.md)である。

## 決定

ワークスペースと学習器のlintの表でclippyの`allow_attributes_without_reason`と`allow_attributes`を有効にし、lintの抑制は理由を書いた`#[expect(…, reason = "…")]`で書く。
`#[expect]`は、その範囲でlintが1度も発火しなければ`unfulfilled_lint_expectations`を報告するので、不要になった抑制はclippyの失敗として現れる。
clippyは、CIと手元のマージ前の検査で、`--workspace --all-targets`、`--workspace --lib --bins`、`-p minase --all-targets --features search-stats,tuning`、および`-p minase --all-targets --features embedded-pst-search`の4つの構成で実行する。

## 検討した代案

理由の記入をレビューに任せる案は採らなかった。54件のうち53件に属性の中の理由がなく、レビューでは止まっていなかった。

理由の必須化（`allow_attributes_without_reason`）だけを採り、`#[allow]`を残す案は採らなかった。発火しなくなった抑制が残り続ける問題が解決しない。
この案を採る条件として、`#[expect]`にできない外側の抑制が5か所を超えることを、測定の前に定めてあった。構成によって発火が変わる抑制は、発火しない構成で`unfulfilled_lint_expectations`が出るので`#[expect]`にできず、`#[expect(clippy::allow_attributes)]`を添えた`#[allow]`で残すことになり、この形が増えると規則の例外が増えるからである。測定の結果は0か所だった。

引数の多い関数への`too_many_arguments`をワークスペース全体で許す案は採らなかった。発火しない抑制が4件あり、残す理由も、公開APIの形、スレッドごとの借用の分割、探索の再帰、およびテストの補助に分かれる。一律に許すと、この区別が失われる。
clippyの設定ファイルの`too-many-arguments-threshold`を上げる案は、閾値の根拠を説明できないので採らなかった。
引数を構造体にまとめる案は、対象に探索で最も頻繁に実行される関数が含まれ、速度の測定が要るので、この決定の範囲に入れなかった。

clippyの検査を1つの構成のままにする案は採らなかった。検査されない構成で`#[expect]`が充足されなくなっても、検出できない。

## 結果

抑制を足すときは、理由を書かなければclippyが失敗する。抑制が不要になったときも、clippyが失敗して属性の削除を求める。
条件が真のすべての構成で発火する抑制は、`#[cfg_attr(条件, expect(…, reason = "…"))]`で書く。条件のない抑制で構成によって発火が変わるものは、コードを直して抑制を消すか、理由つきの`#[allow]`に`#[expect(clippy::allow_attributes, reason = "…")]`を添える。この書き方は、ルートの`Cargo.toml`の`[workspace.lints.clippy]`のコメントにある。
探索の係数表`crates/minase/src/search/params.rs`の中の属性は、理由を含めて1行に収める。係数の調整の結果をソースへ反映するコマンド`minase spsa apply`が、係数表の中の属性を1行として読み飛ばすからである。
clippyの構成が1つから4つに増えたので、CIの`rust`ジョブと手元の検査の所要時間が延びる。
ワークスペースの表と学習器の表には同じlintを書き写しており、2つの表の一致を確かめる検査は置いていない。食い違いが起きたときに検査を足す。
