# `unsafe`は学習器の3つの`gpu`モジュールのうち許可を明示したモジュールにだけ書き、lintで強制する

## ステータス

承認済み。決定日は2026年12月9日。

## コンテキスト

[`unsafe`を学習器のGPUの処理だけに許す決定](archive/allow-unsafe-only-in-the-trainer-gpu-code.md)は、Rustの安全性の検査を外す`unsafe`を、評価関数の学習器`minase-trainer`のモジュール`nnue::gpu`に限り、各ブロックに前提条件を書くと定めた。
その後、評価関数のネット（ニューラルネット）の構造ごとのGPUの処理が`nnue::layerstack::gpu`と`nnue::simple::gpu`に加わり、`unsafe`は3つのモジュールの7つのファイルに広がった。
2026年12月9日の[測定](../measurements/lint-reasons-msrv-and-trainer-unsafe/lint-reasons-msrv-and-trainer-unsafe-phase0-suppressions.md)では、`unsafe`ブロックは30個あり、すべてに`// SAFETY:`で始まる前提のコメントがあった。
一方、学習器のlintの表は`unsafe_code`を許していたので、どのファイルに`unsafe`を書いても検査は通った。規則は文書にあるだけで、範囲の外に`unsafe`を書く変更を止める検査がなかった。

決定を下した設計書は[lintの抑制の理由、最小対応版、および学習器のunsafeの範囲を検査で強制する設計書](../plans/archived/lint-reasons-msrv-and-trainer-unsafe.md)である。

## 決定

学習器の`unsafe`は、`nnue::gpu`、`nnue::layerstack::gpu`、および`nnue::simple::gpu`の3つのモジュールの中に限り、その中でも、ファイルの先頭に理由つきの`#![expect(unsafe_code, reason = "…")]`を置いて許可を明示したモジュールにだけ書く。
学習器のlintの表で`unsafe_code`を`deny`にし、clippyの`undocumented_unsafe_blocks`を有効にして、範囲の外の`unsafe`と、前提のコメントのない`unsafe`ブロックを、clippyの検査で失敗させる。
`minase`と`minase-core`は、ワークスペースのlintの表の`unsafe_code = "forbid"`を保つ。

## 検討した代案

3つの`gpu`モジュールの宣言`mod gpu;`に許可の属性を付ける案は採らなかった。モジュールの宣言に付けた属性は、そのモジュールの全部のファイルに及ぶ。各モジュールの中に`unsafe`が1か所以上あるので`#[expect]`は常に充足され、`unsafe`のない`nnue/gpu/ring.rs`のようなファイルに新しく`unsafe`を書いても通る。

`unsafe`ブロックを囲む最小の関数ごとに許可する案は採らなかった。許可の属性が関数の数だけ要り、前提のコメントをブロックごとに求める`undocumented_unsafe_blocks`と役割が重なる。

学習器もワークスペースのlintの表を継承し、ワークスペースの`unsafe_code`を`forbid`から`deny`へ下げる案は採らなかった。lintの表を1つにできるが、`minase`と`minase-core`でも属性を書けば`unsafe`が通るようになり、既存の保証を弱める。

学習器の`unsafe_code`を`forbid`にする案は成り立たない。`forbid`は、内側の属性による許可も禁じる。

許可するファイルの数を決定に書く案は採らなかった。ファイルを分けるたびに決定の置き換えが要る。

## 結果

許可を明示したモジュールとその子孫の外に`unsafe`を書くと、clippyが`unsafe_code`で失敗する。許可を明示したファイルから`unsafe`がなくなると、`unfulfilled_lint_expectations`が属性の削除を求める。
許可済みのモジュールに`unsafe`ブロックや子モジュールを足す変更と、新しいモジュールに理由つきの許可を足す変更は、検査では止まらない。前者は`undocumented_unsafe_blocks`が前提のコメントを求め、後者は属性の差分としてレビューに現れる。
`undocumented_unsafe_blocks`が確かめるのは、コメントの有無と位置だけである。書いた前提が正しいかは、レビューで確かめる。
学習器は`unsafe`を使うので、引き続きワークスペースのlintの表を継承せず、同じclippyのlintを自分の表に書き写す。
