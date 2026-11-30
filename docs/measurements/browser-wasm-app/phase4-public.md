# 公開URLでの対局、ソースとライセンスの表示の確認

## 目的

crates.ioで公開したminase 3.2.0に固定した対局アプリを、GitHub Pagesの公開URLをブラウザの新しいプロファイルでService Workerなしに開き、対象ブラウザのそれぞれで2つの評価関数（A型NNUEとPST＋FM）の対局と再戦ができ、画面からソースとライセンスの表示へたどれることを確かめる（[設計書](../../plans/archived/browser-wasm-app.md)の検証10）。

## コマンドライン

Linuxの2つのブラウザでは、別リポジトリ `minase-chushogi-wasm` の `scripts/e2e-play.mjs` を次のように実行した。このスクリプトはブラウザの新しいプロファイルで公開URLを開き、画面の正規の操作だけで対局する。

```console
npm run --silent e2e:play -- --mode public --url https://stepney141.net/minase-chushogi-wasm/ --browser chrome
npm run --silent e2e:play -- --mode public --url https://stepney141.net/minase-chushogi-wasm/ --browser firefox
```

`public` のモードは、1手50 ms、MultiPV 3、先読みありで、1局目の終局後に評価関数を替えて2局目を指す。対局の前後に `navigator.serviceWorker` の登録を数える。画面の「ソースとライセンス」から、ビルドしたコミット、minaseのタグと crates.io の版、および各ライセンスの表示へたどり、必須のリンク7件へのリクエストがHTTP 200を返すかを確かめる。

Androidの実機では、利用者が公開URL `https://stepney141.net/minase-chushogi-wasm/` を開き、「ソースとライセンス」の表示を確かめ、A型NNUEの対局と、評価関数をPST＋FMに替えた再戦を終局まで指した。

## エンジン

アプリは別リポジトリのコミット `27040252857f172a465b56a17a1fcd8b3f0eff6e` である。minaseはcrates.ioの3.2.0（タグ `v3.2.0`、コミット `0a45cadc7b82d733400e6a656753440018515bac`）を `default-features = false` とフィーチャ `embedded-pst-search` の設定で使い、minase-coreはcrates.ioの0.3.1を使う。NNUEはA型ネット（SHA-256 `415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9`）である。

## 環境

2026年11月29日に確かめた。Linuxのデスクトップ（Arch Linux、Intel Core Ultra 7 265KF）のChrome 158とFirefox 161、およびAndroidの実機（Galaxy Z Fold7）のChrome 158である。

## 結果

Linuxの2つのブラウザで、公開URLはHTTP 200を返し、対局画面が表示された。Service Workerの登録は対局の前後とも0件で、Service Workerによるページの制御もなかった。2つのブラウザで2局ずつ指した4局はすべて王駒を取って終局し、AIの時間切れとエラーはなかった。

| ブラウザ | 1局目 | 評価関数を替えた再戦 |
|---|---|---|
| Linux Chrome 158 | NNUE、36手 | PST＋FM、44手 |
| Linux Firefox 161 | PST＋FM、101手 | NNUE、69手 |

画面からは、ビルドしたコミット `2704025`、minase 3.2.0のタグとcrates.ioの版、minase-coreとchart.jsのMIT、A型ネットのCC BY 4.0の表示（作者、ライセンス、取得元のURLとリビジョン、改変していないこと）、駒の画像のCC BY-SA 4.0、およびアプリとエンジンのGPL-3.0-or-laterへたどれ、必須のリンク7件はすべてHTTP 200を返した。合否の対象外の補足リンクのうち、npmjsのshogigroundの紹介ページは、Cloudflareのボット対策によりスクリプトからの取得のリクエストにHTTP 403を返した。

Androidの実機では、利用者が、minase 3.2.0の表示とリンクを確かめ、NNUEの対局と、PST＋FMに替えた再戦を終局まで指せたと報告した。

各ブラウザの結果の全体は [linux-chrome.json](phase4-public/linux-chrome.json) と [linux-firefox.json](phase4-public/linux-firefox.json) にある。

## 結論

公開URLの対局アプリは、Service Workerを使わずに、対象の3つのブラウザで両方の評価関数の対局と再戦ができ、画面からソースとライセンスの表示へたどれる。
