# NNUEの構造を読み込み時に選び、推論用にA型の直接出力を認める

## ステータス

承認済み。決定日は2026年12月13日。
[入力特徴集合と構造を列挙型で表し、tataraの形式に限る決定](archive/represent-nnue-feature-sets-and-structures-as-enums-and-select-the-structure-from-the-tatara-file.md)を置き換える。

## コンテキスト

局面の変化に応じて第1層の計算結果を更新するニューラルネットワーク（NNUE）では、どの行を足すかを入力特徴集合が定め、第1層の出力をどう評価値に変えるかを後段の構造が定める。
[以前の決定](archive/represent-nnue-feature-sets-and-structures-as-enums-and-select-the-structure-from-the-tatara-file.md)では、将棋用の学習器tataraに倣い、A型とLayerStackの組、およびHalfKP_vmとSimpleの組だけを扱うことにした。
そのため、[旧系列の評価関数を比べる計画](../plans/archived/direct-screlu-evaluation.md)で使う直接出力の重みは、A型と同じ特徴を使っていても、そのままでは読み込めなかった。

旧系列では第1層の出力を一定の範囲に収めて2乗し、重みを掛けて足した値に、駒の種類と升に応じた点数を加える。
この点数は、盤上の駒数に応じて中盤と終盤の間を補間する。
現行のLayerStackは2成分の積を複数の層に通し、駒の点数を補間しないので、ファイルを変換して重みの配列を並べ替えるだけでは旧系列の評価値を再現できない。
[旧版との照合](../measurements/direct-screlu-evaluation/direct-screlu-evaluation-compatibility.md)と[通常対局用の重みの選定](archive/use-the-selected-direct-network-for-play-and-search-comparisons.md)を経て、旧系列の計算を今後の探索でも使えるようにする必要が生じた。

## 決定

入力特徴集合は引き続き列挙型`FeatureSet`で表し、入力の仕様を`FeatureSet::spec`から取得する。
エンジンでは[重みファイルの先頭4バイトで構造を選び](../../crates/minase/src/eval/nnue/network/mod.rs)、読み込んだ重みを列挙型`Network`で表す。
従来の2つの組ではtataraの構造記述を引き続き照合し、新たにA型と直接出力（`Direct`）の組を表す`DSA1`形式を推論用に加える。
学習器は従来の2つの組だけを扱う。
旧形式の`MNUE`を読み込む処理はエンジンに組み込まない。
再現に必要な[2ファイルだけを変換するスクリプト](../measurements/direct-screlu-evaluation/direct-screlu-evaluation-compatibility/convert.py)を測定記録に残す。

## 検討した代案

`MNUE`を読み込めるようにすると、現在は別に管理している[探索用の駒価値](take-search-piece-values-from-the-v0-material-table.md)まで含む過去の形式を、今後のエンジンでも保守し続ける必要がある。
重みを使うたびに旧版の実行ファイルへ戻る案では、探索を固定した評価関数の比較ができない。
直接出力も学習器に加える案は、学習済みの重みを使う目的には不要だった。

## 結果

[直接出力の仕様](../../crates/minase/src/eval/nnue/network/direct.rs)に従い、エンジンは入力のハッシュ、配列の長さ、重みの対称性、整数の範囲などを検査し、違反があれば読み込みを打ち切る。
重みを指定する方法は[従来の`EvalFile`](search-with-an-evalfile-nnue-and-allow-the-embedded-pst-and-fm-only-in-the-browser-session.md)のままとし、取り違えや破損は[ファイル全体のSHA-256](identify-nnue-networks-by-the-sha256-of-the-whole-file.md)で検出する。
読み込んだ重みを表す`Network`と、形式の誤りを表す`FormatError`は、ともに公開する列挙型である。
両方に列挙子が増えたので、すべての列挙子を個別に処理する利用側のコードは変更を要する。
直接出力の重みは整数での評価と[一部の診断](../guides/nnue-training.md#学習した重みを診断する)に使えるが、現行の学習器では学習や量子化前後の比較はできない。
