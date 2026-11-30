# 推論と葉の収集の重ね合わせ（2段のパイプライン）の速さ

## 目的

[設計書](../../plans/archived/mcts-search-gpu-speedup.md)のフェーズ4として、推論を別のスレッドで行い、その間に探索のスレッドが次のバッチを集めて符号化する版が、NNキャッシュだけを入れた版より毎秒のシミュレーション数を増やすかを、STCの再生で比べ、まとめた候補に入れるかを決める。

## コマンドライン

測定日は2026年11月29日である。
[衝突の予算の選別](mcts-search-gpu-speedup-collision.md)と同じ[run.sh](mcts-search-gpu-speedup-collision/run.sh)を、リポジトリの最上位で次のように実行した。
探索のプロセスはコア10〜15に固定される。

```console
source tools/train/zero/env.sh
export XDG_CACHE_HOME=$HOME/.cache
bash docs/measurements/mcts-search-gpu-speedup/mcts-search-gpu-speedup-collision/run.sh <出力ディレクトリ> cache=<キャッシュの版> pipe=<重ね合わせの版>
BATCHES=256 bash docs/measurements/mcts-search-gpu-speedup/mcts-search-gpu-speedup-collision/run.sh <出力ディレクトリ> cache=<キャッシュの版> pipe=<重ね合わせの版>
BATCHES="16 64" bash docs/measurements/mcts-search-gpu-speedup/mcts-search-gpu-speedup-collision/run.sh <出力ディレクトリ> cache=<キャッシュの版> pipe=<重ね合わせの版>
```

1行目を1回（バッチの上限16、64、256）、2行目を3回、3行目を1回、この順に行った。
各回で、同じバッチの上限について2つの版を続けて測る。
出力は本記録と同名のディレクトリの[first/](mcts-search-gpu-speedup-pipeline/first/)と[round1/](mcts-search-gpu-speedup-pipeline/round1/)〜[round4/](mcts-search-gpu-speedup-pipeline/round4/)にある。

## エンジン

キャッシュの版はブランチ`mcts-search-gpu-speedup`のコミット8c993ed7（[NNキャッシュの測定](mcts-search-gpu-speedup-cache-batch.md)で採った版）である。
重ね合わせの版はコミット440ff7c0であり、8c993ed7に、探索のスレッドでの符号化（219c6d9c）と推論と収集の重ね合わせ（56e89574）を加え、選別で採らなかった衝突の予算と仮想訪問を取り除いた版である。
どちらも`cargo build --release --bin minase`でビルドした。
ネット、勝率尺度、推論の方式、および規則は[フェーズ1の計測](mcts-search-gpu-speedup-profile.md)と同じである。

## 環境

作業機（Intel Core Ultra 7 265KF、20コア20スレッド、GPUはNVIDIA GeForce RTX 3060 Ti 8 GB）で、13時57分から15時30分ごろまでに行った。
同じ機械でlishogiのBot（CPUのαβ探索）が動いていた。
1回目の測定（first）の間だけ、別の作業のビルドと`bench`が断続的に走っていた。
測定の前に`nvidia-smi --query-compute-apps`で、GPUを使うほかの計算のプロセスがないことを確かめた。

## 結果

表の値は1秒あたりのシミュレーション数である。

| 回 | バッチの上限 | キャッシュの版 | 重ね合わせの版 | 比 |
|---|---:|---:|---:|---:|
| first | 16 | 7,965 | 8,061 | 1.012 |
| first | 64 | 8,417 | 7,876 | 0.936 |
| first | 256 | 9,800 | 10,079 | 1.028 |
| round1 | 256 | 9,842 | 10,020 | 1.018 |
| round2 | 256 | 9,844 | 10,074 | 1.023 |
| round3 | 256 | 9,814 | 10,025 | 1.022 |
| round4 | 16 | 7,955 | 8,142 | 1.024 |
| round4 | 64 | 8,685 | 9,112 | 1.049 |

バッチの上限256の3回の値の幅は、キャッシュの版で30、重ね合わせの版で54であり、差の約210より十分小さかった。
バッチの上限64の1回目だけが遅かったが、同じ条件の2回目は4.9%速く、1回目には別の作業の負荷が重なっていた。
重ね合わせの版では、平均バッチが上限256で102から94へ、64で53.6から49.0へ小さくなった。推論中のバッチの葉にも衝突するためである。

重ね合わせの版で探索のスレッドが推論の結果を待った時間（`wait-us`）は、推論のスレッドがネットを実行した時間（`infer-us`）の94〜99%であり、探索の経過時間の84〜89%だった。
探索のスレッドの処理が隠せるのは推論以外の時間だけで、GPUの推論が律速していることを示す。

## 結論

推論と葉の収集の重ね合わせは、STCの再生で毎秒のシミュレーション数を既定のバッチの上限256で約2%、16と64で2〜5%増やし、増分は測定の幅を超えたので、まとめた候補に入れる。
作業機のRTX 3060 Tiでは推論が時間の約9割を占めるので、増分は推論以外の処理の割合にとどまる。推論の速いGPUでは推論以外の割合が大きく、増分も大きくなると考えられる（推測）。
