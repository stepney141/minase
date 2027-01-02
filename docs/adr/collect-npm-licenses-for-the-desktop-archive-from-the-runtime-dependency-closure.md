# デスクトップアプリの配布物に収めるnpmのライセンスは、apps/desktopの実行時依存の閉包から集める

## ステータス

承認済み。決定日は2027年1月1日。

## コンテキスト

デスクトップアプリの配布物は、画面に含まれるnpmパッケージのライセンス本文を`THIRD-PARTY-LICENSES-NPM.txt`に収める（[配布形式のADR](distribute-the-desktop-app-as-six-per-cpu-zip-packages-under-independent-desktop-tags.md)）。
共通の画面部品とブラウザ版をminaseのリポジトリへ統合する前は、`apps/desktop/package-lock.json`にある開発用でない全パッケージを列挙していた。
ルートのnpm workspacesへ移すと、ルートの`package-lock.json`にはworkspace自身の項目と、workspaceを指すリンクの項目が加わる。
これらの項目はライセンス式と版を持たないので、全パッケージを列挙する方式はここで失敗する。
ルートの`package-lock.json`にはブラウザ版の依存も入るので、全パッケージを列挙する方式では、ブラウザ版だけが使うパッケージがデスクトップアプリの配布物に混ざる。

## 決定

`scripts/release/desktop_dist.py`は、ルートの`package-lock.json`の`apps/desktop`の項目を起点に、`dependencies`と`peerDependencies`をたどって到達するパッケージの集合（以下、閉包）だけを対象にライセンスを集める。
依存先は、参照元の配下の`node_modules`から親の階層へ順に探して解決し、workspaceを指すリンクは実体のディレクトリへ読み替えて、共通の画面部品の`LICENSE`と駒画像のライセンス文を読む。
閉包の中に`optionalDependencies`を持つパッケージ、解決できない依存、許可していないライセンス式、または空のライセンス本文が現れたときは、このスクリプトは配布物を作らずに失敗する。

## 検討した代案

ルートの`package-lock.json`にある開発用でない全パッケージを列挙する方式を続ける案は、上記のとおりworkspaceの項目で失敗し、ブラウザ版だけの依存が混ざるため採らなかった。

## 結果

配布物に収まるのは、デスクトップアプリの画面が実際に依存するnpmパッケージのライセンスだけになる。
閉包の計算はルートの`package-lock.json`だけで行えるので、依存パッケージをインストールしないCIのジョブでも、閉包の内容とライセンス式を検査できる。
デスクトップアプリの実行時依存に`optionalDependencies`を持つパッケージを加えるときは、この収集の方式を見直す必要がある。
