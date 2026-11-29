# フェーズ1の同期探索のブラウザでの確認

## 目的

隔離のないページで、エンジンのwasmがA型ネットを読んで初期化でき、置換表1 MiB、深さ6の同期探索が合法な最善手を返すことと、初期化直後のwasmの線形メモリの大きさを、対象ブラウザのそれぞれで確かめる（設計書のフェーズ1の完了条件）。

## コマンドライン

新リポジトリ `minase-chushogi-wasm` のコミット `b78ec79963` をGitHub Actionsでビルドして配備した試験用のページ `https://stepney141.net/minase-chushogi-wasm/probe/` を、各ブラウザで開いた。ページはWorkerを1つ作り、同じオリジンからネットを取得してSHA-256を照合し、中将棋の初期局面を規則セット `L0,P0,R1,E0`、置換表1 MiB、深さ6で1回探索する。画面のスレッドでは規則照会用のwasmの `position_preview` に最善手を渡し、受理されれば合法とする。

nativeの比較は、minaseのコミット `0ec16f1bf9` のreleaseビルドに次の行を送った。

```console
usi
setoption name RuleSet value L0,P0,R1,E0
setoption name EvalFile value <A型ネット>
setoption name USI_Hash value 1
isready
usinewgame
position startpos
go depth 6
```

## エンジン

minaseはブランチ `browser-wasm-app` のコミット `0ec16f1bf9d2e09ecae4b56096bfcd3b13dd45ef`（`default-features = false`）、Rustは1.100.0、wasm-bindgenは0.2.130である。評価関数はA型ネット（3,573,868バイト、SHA-256 `415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9`）である。エンジンのwasmは585,773バイト、規則照会用のwasmは147,691バイトだった。

## 環境

2026年11月29日に測った。Linuxのデスクトップ（Arch Linux、Intel Core Ultra 7 265KF）のChrome 158.0.8127.88とFirefox 161.0、およびAndroidの実機（Galaxy Z Fold7）のChrome 158である。Androidの実機のOSの版は、Chromeが `navigator.userAgent` の版を伏せて `Android 10; K` と報告するので、ページからは分からない。Linuxの2つはローカルの静的サーバーでヘッドレスに、Linuxのデスクトップの Chromium は公開URLでも開いた。

## 結果

すべてのブラウザで、ネットの長さとSHA-256が一致し、JSPI（`WebAssembly.Suspending` と `WebAssembly.promising`）があり、隔離はなかった（`crossOriginIsolated` が偽）。

| ブラウザ | 最善手 | 評価値 | 深さ | ノード数 | 探索のミリ秒 | 初期化のミリ秒 | 初期化直後の線形メモリ（バイト） | 合法性 |
|---|---|---:|---:|---:|---:|---:|---:|---|
| Linux Chrome 158（ローカル） | 7j7h | 2 | 6 | 1,702 | 14.3 | 115.1 | 214,302,720 | 合法 |
| Linux Chromium 158（公開URL） | 7j7h | 2 | 6 | 1,702 | 13.6 | 303.4 | 214,302,720 | 合法 |
| Linux Firefox 161（ローカル） | 7j7h | 2 | 6 | 1,702 | 9 | 98 | 214,302,720 | 合法 |
| Android Chrome 158（公開URL） | 7j7h | 2 | 6 | 1,702 | 28.9 | 781.5 | 214,302,720 | 合法 |

探索の後も線形メモリは214,302,720バイト（約204.4 MiB）のままだった。nativeは同じ条件で `info depth 6 score cp 2 nodes 1702 ... pv 7j7h 6c7e 8i8h 5d5e 5i5h` と `bestmove 7j7h` を返し、wasmの結果と一致した。

ページ全体のメモリ（Androidの実機のレンダラーのプロセスの総PSS）は、`adb` の用意が整っていないので測っていない。利用者は2026年11月29日に、フェーズ2の測定までに用意すると答えた。

## 結論

隔離のないページで、対象の3つのブラウザのすべてでエンジンのwasmが初期化でき、深さ6の同期探索がnativeと同じ合法な最善手とノード数を返した。Androidの実機は約204 MiBの線形メモリで初期化できたので、「メモリ」の節の待機の条件には当たらない。
