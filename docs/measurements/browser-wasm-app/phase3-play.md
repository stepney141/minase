# 移植した対局画面で実際のwasmと対局できることの確認

## 目的

minase-gui から移植した人間対AIの画面で、実際のwasmを対象ブラウザのそれぞれで動かし、[設計書](../../plans/archived/browser-wasm-app.md)の検証6〜9を確かめる。検証6は両方の評価関数で対局を最後まで指せることと、秒読み1秒でもAIが時間切れにならないこと、検証7は規則照会の時間と中止の直後の再戦、検証8はネットの照合、検証9はJSPI（WebAssembly JavaScript Promise Integration）を持たないブラウザでの非対応の表示と、タブを背面に移したときの時間切れの判定である。

## コマンドライン

新リポジトリ `minase-chushogi-wasm` のコミット `6c31ff9`（画面はコミット `0fede5b` で移植した）をビルドし、Linuxの2つのブラウザでは `vite preview` で配ったサイトを `puppeteer-core` で動かした。対局の確認は `npm run e2e:play`（`scripts/e2e-play.mjs`）で行った。この道具は、設定欄の入力、ボタン、および盤の升のクリックという画面の正規の操作だけで対局し、人間の側の手は表示された移動先から乱数（シード1）で選ぶ。

| 確認 | モード | 主な条件 |
|---|---|---|
| 両方の評価関数、先読みとMultiPV、評価関数を替えた再戦 | `switch` | 1手50 ms、MultiPV 3、先読みあり。1局目の終局後に評価関数を替えて2局目を指す。Chromeは先手が人間でNNUE→PST＋FM、Firefoxは後手が人間でPST＋FM→NNUE |
| 中止の直後の再戦 | `restart` | 最初の `readyok` の前の中止、探索中の中止、先読み中の中止、人間の時間切れの4つの直後に新規対局を始める |
| 背面のタブ | `background` | 持ち時間10秒、秒読みなし。人間の手番で別のタブを前面にし、持ち時間を過ぎてから戻す |
| 秒読み1秒の連続対局 | `play` | Firefox、NNUE、持ち時間0秒、秒読み1秒、先読みあり、規則セットのプリセット `lishogi`、20局 |

規則照会の時間は試験用のページ `/preview/` で測った。ページは、あらかじめ用意した初期局面からの9,998手の合法な棋譜（`L0,P0,R1,E0`、駒を取らずに同じ局面を3回出さない手を乱数で選んだもの）を `position_preview` に10回渡し、1回の呼び出しで画面のメインスレッドが塞がる時間を測る。JSPIを持たないブラウザの確認は、Firefoxを設定 `javascript.options.wasm_js_promise_integration` を `false` にして起動して行った。Chrome 137以降にはJSPIだけを無効にする手段がないので、Chromeは `--jitless` でWebAssemblyごと無効にした。ネットの照合は、ビルドしたサイトのA型ネットの末尾から1,000バイト目の1ビットを反転し（長さ3,573,868バイトのまま、SHA-256は `55fbfc1d…`）、ローカルの静的サーバーで配ってChromiumで開いて確かめた。

Androidの実機では、利用者が公開URL `https://stepney141.net/minase-chushogi-wasm/` で次の3局を指し、`/preview/` を開いた。1局目はNNUEで先読みとMultiPV 3を使う対局、2局目はその終局後に評価関数をPST＋FMに替えた再戦、3局目はAIの思考中に別のアプリへ切り替えて約30秒置いてから戻った対局である。

## エンジン

minaseはブランチ `browser-wasm-app` のコミット `2215f4c5f915f16be5c4140ab94524613d2776cb`（フィーチャ `embedded-pst-search` を有効）、Rustは1.100.0、wasm-bindgenは0.2.130である。NNUEはA型ネット、PST＋FMは埋め込みの `nets/pst.bin` である。Web版の設定は、照会の間隔20 ms、`ByoyomiMargin` 100 ms、`USI_Hash` の既定値16 MiB、上限32 MiBである。

## 環境

2026年11月29日に測った。Linuxのデスクトップ（Arch Linux、Intel Core Ultra 7 265KF）のChrome 158.0.8127.88とFirefox 161.0、およびAndroidの実機（Galaxy Z Fold7）のChrome 158である。

## 結果

**検証6**: `switch` の4局はすべて王駒を取って終局し、AIの時間切れとエラーはなかった。手数は、ChromeがNNUEで40手、PST＋FMで80手、FirefoxがPST＋FMで61手、NNUEで27手だった。秒読み1秒の20局（Firefox、NNUE）はすべてAIの勝ちで終局し、手数は16〜80手、AIの時間切れは0件、エラーは0件だった。20局の条件にLinux FirefoxのNNUEを選んだのは、[検証5の測定](phase2-line-order-and-latency.md)で `ponderhit` の後の締切の超過分が最も大きかった組（45 ms）だからである。Androidの実機では、利用者が3局とも終局まで指せたと報告し、エラーや停止はなかった。

**検証7**: 9,998手のプレビューで画面のメインスレッドが1回の呼び出しで塞がる時間の最大は、Linux Chromeが54.5 ms、Linux Firefoxが66 ms、Androidの実機のChromeが103.1 msで、すべて200 ms以内だった。規則照会を専用のWorkerへ移す必要はない。`restart` の4つの場合は、ChromeとFirefoxの両方ですべて合格した。次の対局は正常に始まり、AIが合法な手を指し、エラーは出なかった。先読み中の中止では、前の対局の `bestmove`（Chromeは `bestmove 8i8h ponder 4c7f`）が `readyok` より前に届き、`GameController` の排出（`readyok` を受けるまでの応答を読み捨てる処理）で捨てられ、次の対局の着手にならなかった。

**検証8**: 1ビットを変えたネットでは、Workerの初期化が `network SHA-256 mismatch: expected 4150…, got 55fb…` で失敗し、画面はその理由を表示した。USIの初期化が完了しないので、規則セットの選択肢が埋まらず、対局を始められなかった。

**検証9**: JSPIを無効にしたFirefoxと、WebAssemblyを無効にしたChromeでは、トップページ（`/`）が対局画面の代わりに、非対応の理由と対応するブラウザの版を表示した。背面のタブの確認では、ChromeとFirefoxの両方で、約10.3秒の後に戻ると画面は人間の時間切れで終局を表示し、棋譜は増えず、エラーもなかった。この場合は先読みを使わないのでエンジンは人間の手番に探索しておらず、終局の後に `bestmove` は届かなかった。終局の後に届いた `bestmove` の読み捨ては、検証7の先読み中の中止で確かめた。

各場合の結果の全体は [phase3-play/](phase3-play/) にある。`switch-<ブラウザ>.json`、`restart-<ブラウザ>.json`、`background-<ブラウザ>.json`、`no-jspi-<ブラウザ>.json`、`byoyomi-20.json`、および `preview-linux-<ブラウザ>.json` である。Androidの `/preview/` の結果は `preview-android-chrome.json` にある。

## 結論

移植した対局画面は、対象の3つのブラウザで両方の評価関数とも対局を最後まで指せた。秒読み1秒でもAIの時間切れはなく、中止の直後の再戦で前の対局の応答は混入しなかった。規則照会は画面のスレッドのままでよい。
