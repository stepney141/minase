# フェーズ1の継ぎ目がnativeの探索を変えないことの確認

## 目的

フェーズ1でminaseに入れた継ぎ目（フィーチャ `native` による切り分け、バイト列からのネットの読み込み、時計の公開、およびスレッドを使わない探索入口）が、nativeのαβ探索の結果と速さ、PV-MCTSの探索の結果、およびUSIの探索中の行の扱いを変えないことを、設計書の検証2の手順で確かめる。

## コマンドライン

αβ探索の比較は、worktree `data/worktrees/browser-wasm-app` で次のように実行した。`$NET` はA型ネット（`minase-nnue-sfnn_a_256x16x32_psqt-lishogi-20261124-41502087.nnue`）である。

```console
B=c0653770cd808e85798930c2344c1ed2147ed3b5
taskset -c 3 python3 scripts/bench/bench_compare.py --reference $B --baseline $B --parent $B \
  --depth 5 --threads 1 --eval-file $NET
taskset -c 3 python3 scripts/bench/bench_compare.py --reference $B --baseline $B --parent $B \
  --depth 5 --threads 1 --rounds 5 --eval-file $NET
taskset -c 3,7 python3 scripts/bench/bench_compare.py --reference $B --baseline $B --parent $B \
  --depth 5 --threads 2 --eval-file $NET
```

PV-MCTSの比較は、[デバッグの手引き](../../guides/debugging.md)の手順で、`bench nodes 1`、`bench nodes 800 batch 1`、`bench nodes 800 batch 256` の3つの条件を分岐元と候補のreleaseビルドに送り、`elapsed-ms` と `sps` の値を伏せて比べた。

USIの探索中の行の比較は、[usi_check.py](phase1-native-regression/usi_check.py) を分岐元と候補の実行ファイルに対して実行した。`Threads` を1と2にして、時計つきの `go` が自然に終わる場合、時計つきの `go` の0.3秒後の `stop`、`go infinite` の0.3秒後の `stop`、`go ponder btime 0 wtime 0 byoyomi 1000` の0.3秒後の `ponderhit`、および `go infinite` の0.3秒後の `quit` を流し、`bestmove` の行数、終了コード、および `error` を含む行を数えた。

## エンジン

候補はブランチ `browser-wasm-app` のコミット `0ec16f1bf9d2e09ecae4b56096bfcd3b13dd45ef`、分岐元（照合の参照、速度の基準、および直前の版）はmasterのコミット `c0653770cd808e85798930c2344c1ed2147ed3b5` である。どちらも `.cargo/config.toml` のrelease設定（`target-cpu=native`）でビルドした。USIの比較の規則セットは `L0,P0,R1,E0`、`USI_Hash` は16である。

## 環境

CPUはIntel Core Ultra 7 265KF（20コア、20論理CPU）、OSはArch Linux（カーネル6.18.65）、Rustは1.100.0である。2026年11月29日に測った。測定中は、別の作業のPV-MCTSのプロファイル（`profile_replay.py`、約1.2コアとGPU）が同じ機械で動いていた。

## 結果

`Threads=1` のαβ探索では、15局面のすべてで深さ、ノード数、最善手、評価値が参照と一致した（`MATCH`、終了コード0）。
速度は次のとおりである。親比は1回目が分解能の幅の内側で「1−分解能」を上回り、`--rounds 5` の2回目では親比が1を上回った。

| 実行 | 交互測定の回数 | 親比（nps） | 親の分解能 | 基準比 | 参照比 |
|---|---:|---:|---:|---:|---:|
| 1回目 | 3 | 0.9841 | 1.67% | 0.9869 | 0.9929 |
| 2回目 | 5 | 1.0029 | 20.59% | 0.9955 | 0.9918 |

2回目の親の分解能20.59%は、親の5回のうち1回（806,088 nps）が他の4回（990,380〜1,011,229 nps）より低かったためであり、同じ機械で動いていた別の処理の影響と考える。候補の5回の幅は2.06%だった。

`Threads=2` のαβ探索は、同じ分岐元のコミットを3つの役に与えても基準、参照、および親のノード数が互いに異なり（51,054、61,023、54,544）、局面ごとの一致は判定に使えなかった。`Threads>1` で固定深さの結果が再現しないことは `team.rs` の冒頭に書かれた既知の性質である。

PV-MCTSの `bench` は、3つの条件のすべてで、両方の実行が終了コード0で終わり、15局面の行と終端の行があり、`info string error:` の行がなく、`elapsed-ms` と `sps` を伏せた1,490行が全行一致した。
手引きの `sed` の式は1行に1つの値しか伏せないので、`elapsed-ms` と `sps` が並ぶ要約の行で差が出た。全置換（`g`）を付けて比べた。

USIの比較では、`Threads` の1と2の両方で、5つの場合のすべてで分岐元と候補が同じだった。`stop`、`ponderhit`、および自然な終了では `bestmove` が1回返り、`quit` では `bestmove` を返さずに終了コード0で終わった。`error` を含む行はなかった。

## 結論

フェーズ1の継ぎ目は、nativeの `Threads=1` のαβ探索の結果、PV-MCTSの探索の結果、およびUSIの探索中の行の扱いを変えず、速度の低下は測定の揺れの範囲に収まった。
