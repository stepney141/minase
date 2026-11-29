# 探索中の行の順序、停止と的中の遅延、およびwasmの線形メモリの確認

## 目的

実際のwasmを時刻つきのUSIの台本で駆動し、探索中に届く行の処理の順序（設計書の検証3）と、`stop` から `bestmove` までの遅延、`ponderhit` の後の締切の超過分、およびwasmの線形メモリの大きさ（検証5）を、対象ブラウザのそれぞれで両方の評価関数について確かめる。あわせて、照会の間隔、Web版の `ByoyomiMargin`、および `USI_Hash` の既定値と上限を決める。

## コマンドライン

新リポジトリ `minase-chushogi-wasm` のコミット `61e0d53` の試験用のページ `/script/` を、`?evaluation=nnue` と `?evaluation=pst` で開いた。Linuxの2つのブラウザは新リポジトリの `npm run check:browsers -- --page script --browser <chrome|firefox>` でヘッドレスに、Androidの実機は公開URL `https://stepney141.net/minase-chushogi-wasm/script/` を利用者が開いて測った。Web版の設定は、照会の間隔20 ms、`ByoyomiMargin` 100 ms、`USI_Hash` の既定値16 MiB、上限32 MiBである。

ページは次の3つを順に行う。

1. 設計書の「探索中に届く行の処理の順序」の表の7つの列と、`gameover` の後の `go depth 1` の拒否の確認を、10の場合に分けて流す。探索中の状態が `Running` の場合（例: `go ponder btime 0 wtime 0 byoyomi 1000` の実行中の `stop`）と、`AwaitingStop` の場合（例: `go ponder depth 1` が自然に終わって結果を保留した後の `stop`）の両方を含む。各場合で、`bestmove` と `readyok` の回数と順序、`info string error:` の有無、および `go is already running` の拒否を判定する。
2. `go ponder btime 0 wtime 0 byoyomi 1000` の150 ms後に `stop` を送り、`bestmove` を受けるまでの時間を20回測る。同じ `go ponder` の300 ms後に `ponderhit` を送り、送信側の同じ時計で「`bestmove` を受けた時刻−`ponderhit` を送った時刻−（1000 ms−`ByoyomiMargin`）」の正の部分を締切の超過分として20回測る。
3. 初期化の直後、既定の置換表を確保した `isready` の後、`USI_Hash` を上限の32にした `setoption` と `isready` を10回繰り返した各時点、およびWorkerを評価関数を替えて作り直した直後（NNUE、PST＋FM、NNUEの順）に、wasmの線形メモリのバイト数を記録する。

## エンジン

minaseはブランチ `browser-wasm-app` のコミット `2215f4c5f915f16be5c4140ab94524613d2776cb`（フィーチャ `embedded-pst-search` を有効、`default-features = false`）、Rustは1.100.0、wasm-bindgenは0.2.130である。NNUEはA型ネット（SHA-256 `415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9`）、PST＋FMはminaseに埋め込みの `nets/pst.bin` である。

## 環境

2026年11月29日に測った。Linuxのデスクトップ（Arch Linux、Intel Core Ultra 7 265KF）のChrome 158.0.8127.88とFirefox 161.0、およびAndroidの実機（Galaxy Z Fold7）のChrome 158である。

## 結果

6つの組（3つのブラウザと2つの評価関数）のすべてで、10の場合がすべて合格した。応答の重複と欠落はなかった。

`stop` から `bestmove` までの遅延と、`ponderhit` の後の締切の超過分（各20回、ms）は次のとおりである。

| ブラウザ | 評価関数 | `stop` の遅延の中央値 | `stop` の遅延の最大 | 締切の超過分の中央値 | 締切の超過分の最大 |
|---|---|---:|---:|---:|---:|
| Linux Chrome 158 | NNUE | 10.4 | 21.2 | 14.7 | 16.5 |
| Linux Chrome 158 | PST＋FM | 7.3 | 10.6 | 10.5 | 26.8 |
| Linux Firefox 161 | NNUE | 20 | 23 | 32 | 45 |
| Linux Firefox 161 | PST＋FM | 7 | 24 | 14 | 28 |
| Android Chrome 158 | NNUE | 20.6 | 22.7 | 17.3 | 37.5 |
| Android Chrome 158 | PST＋FM | 5.2 | 11.6 | 25.4 | 38.2 |

wasmの線形メモリ（バイト）は、6つの組のすべてで同じ値だった。

| 時点 | NNUE | PST＋FM |
|---|---:|---:|
| 初期化またはWorkerの作り直しの直後 | 215,220,224 | 205,586,432 |
| 既定の置換表（16 MiB）を確保した後 | 232,062,976 | 222,953,472 |
| `USI_Hash` 32の1回目の後 | 265,682,944 | 256,573,440 |
| `USI_Hash` 32の2〜10回目の後 | 299,302,912 | 290,193,408 |

上限での再設定を繰り返しても線形メモリは2回目以降増えず、「置換表以外のピーク＋2H MiB」の見積もりのとおりだった。Workerを作り直すと、線形メモリは初期化の直後の値に戻った。Androidの実機のページ全体のメモリ（レンダラーのプロセスの総PSS）は、`adb` の用意が整っていないので測っていない。

各組の結果の全体は [phase2-line-order-and-latency/](phase2-line-order-and-latency/) の `<ブラウザ>-<評価関数>.json` にある。

## 結論

探索中の行は、対象の3つのブラウザで両方の評価関数とも契約どおりに処理された。`stop` の遅延の最大は24 msで、照会の間隔20 msはそのまま採る。締切の超過分の最大は45 ms（Linux Firefox、NNUE）だったので、Web版の `ByoyomiMargin` は100 msとする。Androidの実機は線形メモリ約285 MiBまで動いたので、`USI_Hash` の既定値16 MiBと上限32 MiBを確定する。
