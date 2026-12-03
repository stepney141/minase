# 基点のDDPテストの時間の内訳

基点は `e473d33598004e6c7a6b712c8da182543a5bf01c`、対象は `tests.test_fabric.FabricSettingsTests.test_ddp_keeps_bucket_order_and_broadcasts_rank_zero_buffers` である。
点検時は教師生成18ワーカーの負荷で、親が子プロセスに与えた180秒の期限に達していた。
今回も教師生成を止めずに実行した。

## 確認した経路

親は `tools/train/zero/tests/test_fabric.py` から `torch.distributed.run --standalone --nproc-per-node 2 -m tests.fabric_cleanup_worker FabricDDPTests` を起動する。
`tests/cli.py` の `run_command` は子の標準出力と標準エラーをパイプに取り、`communicate(timeout=180)` で完了を待つ。
ワーカーは `training_fabric("cpu", "fp32")` でGlooのプロセス群を開始し、1パラメータと1バッファだけを持つ `Probe` を `fabric.strategy.setup_module` に渡す。
DDPの構築後にランクごとに別のバッファ値を入れ、1回の順伝播でランク0の値が配られることを確認してプロセス群を破棄する。
「bucket order」は `find_unused_parameters` の設定値で確認し、複数の勾配バケットを用いる順序そのものは実行しない。
ここでは `train_new`、`compile_training`、`torch.compile`、逆伝播、およびONNX書き出しは呼ばない。
したがって、このテスト固有の経路ではネットのコンパイル時間は発生しない。
PyTorchやFabricのインポートにかかる時間は、コンパイル時間と区別する。

## 計り方

[zeroの環境](README.md#zeroの環境)を用意し、作業ツリーのルートで次を実行する。

```bash
h="$PWD/docs/measurements/test-granularity-fixes/test-granularity-fixes-phase0/python"
(cd tools/train/zero && source ./env.sh && cd ../../.. &&
    PYTHONDONTWRITEBYTECODE=1 python3 "$h/ddp_timing.py")
```

`ddp_timing.py` は同じテストを直列で3回、新しい `unittest` プロセスで起動する。
すべて `nice -n 10` と `CUDA_VISIBLE_DEVICES=` を使い、3回目だけ `TORCH_CPP_LOG_LEVEL=INFO` と `TORCH_DISTRIBUTED_DEBUG=INFO` を設定する。
観測器はテストと本番のソース、起動引数、Glooの設定、および180秒の期限を変えない。
親の `Popen.communicate` のパイプ読み出しに時刻を付け、`/proc` から子とランクの出現、状態、プロセスのCPU ticksを1秒間隔で記録する。
出力の時刻は親が読み取ったときの時刻であり、バッファされた書き込みの時刻ではない。
`py-spy` は `PATH` にないため使用していない。

## 実行結果

生の出力は `logs/ddp-1.log`〜`logs/ddp-3.log`、時系列は対応する `*.timeline.log` にある。
初回の計時器は `unittest.main` がテスト名を `__main__` 内で探したためワーカーを起動しなかった。
その出力は `logs/ddp-launcher-error-*.log` に残し、DDPの試行回数と成否に含めない。

教師生成は計時前後とも18ワーカーで、計時の直後に本体を含む19スレッドと `nice` 値10を確認した（負荷の記録）。
`os.sched_getaffinity` が返したCPU数は20だった。
3回とも対象のテストを1件実行し、すべて成功した。

| 試行 | ログ設定 | 1分負荷平均 | 親プロセス全体 | `unittest` の時間 | 子への `communicate` |
|---|---|---:|---:|---:|---:|
| 1 | 既定 | 19.32 | 11.192秒 | 7.015秒 | 7.015秒 |
| 2 | 既定 | 19.55 | 11.399秒 | 6.921秒 | 6.920秒 |
| 3 | INFO | 19.62 | 11.003秒 | 6.730秒 | 6.728秒 |

次の表の値は、観測器の開始を0とした秒数である。
実際のランク起動は `/proc` に出現した時刻以前であり、観測の誤差は最大で約1秒ある。

| 試行 | 子を起動し待機開始 | 両ランクを観測 | 先のランクの初期化開始 | 後のランクの初期化開始 | 2ランク登録完了 | 両ランクが成功を表示 | 親が子の終了を観測 |
|---|---:|---:|---:|---:|---:|---:|---:|
| 1 | 3.511 | 6.012 | 9.235 | 9.364 | 9.370 | 9.405 | 10.526 |
| 2 | 3.814 | 6.024 | 9.512 | 9.544 | 9.551 | 9.573 | 10.734 |
| 3 | 3.800 | 6.023 | 9.447 | 9.487 | 9.492 | 9.515 | 10.528 |

子を起動してから両ランクの登録完了まで5.69〜5.86秒かかり、成功した試行ではこの区間が子の時間の大半を占めた。
3回目は子の起動から約1.61秒で最初のTCPStoreが起動し、約1.65秒で2番目のTCPStoreが起動した。
両ランクが初期化開始を出すまでの差は32〜129ミリ秒で、遅いランクの開始から登録完了までは5〜7ミリ秒だった。
INFOの試行では、登録完了から2ミリ秒以内に両ランクのDDP構築の表示があり、順伝播とプロセス群の破棄を含むワーカーの成功表示は登録完了の23ミリ秒後だった。
各試行で両ランクの成功表示から親が子の終了を観測するまでに約1.0〜1.2秒あった。
時系列の `rank pids=[]` は観測器がワーカーの `-u` を考慮していなかったためであり、同じログの `process appeared` には両ランクがある。
したがって、この3試行のランク別CPU ticksは採取できなかった。

## 期限超過の切り分け

この3試行では点検時の180秒超過を再現していない。
成功時の内訳から、点検時にも起動、初期化、または待ち合わせの同じ段が遅かったとは断定できない。
次に期限超過を捕まえたときは、子がランクを発行したか、どちらのランクが初期化を始めていないか、Glooの登録が終わったか、登録後にDDPの構築と順伝播のどちらに止まったかを同じ時系列で区別する。
ランクが現れた後に出力が止まる場合は、ランク別CPU ticksに加えて、親、torchrun、および両ランクのスタックを期限前に採取すると、インポートと集団通信の待機、およびワーカー終了後の回収待ちを区別できる。
今回のテストには学習のコンパイル経路がないので、この切り分けにInductorの待ち時間を含めない。

なお、補助の別テスト `FabricTests.test_preclip_gradients_are_independent_of_world_size` は未変異で2ランクの子が180秒を超えた。
こちらは `gradient_worker` が `compile_training` を呼ぶ別経路であり、対象のDDPの失敗や原因の証拠には数えない（GC18の未変異ログ）。
