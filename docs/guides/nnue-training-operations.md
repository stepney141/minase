# NNUE学習の応用運用とリファレンス

本書は、中将棋エンジンminaseのNNUE（差分更新可能なニューラルネットワーク）学習における応用運用とリファレンスを定める。
具体的には、vast.aiを使った教師生成と世代反復、中断した学習の再開、メモリに収まらない大規模データの学習、学習器変更時の検査と計測、オプション一覧、および標準レシピの設定と根拠を扱う。
標準レシピとローカルでの基本的な学習手順は、[NNUEの学習と診断の手順](nnue-training.md)にある。
設計書とROADMAPへの登録、コマンドを実行する作業ディレクトリ、および`minase-trainer`が指す実行ファイルの[前提](nnue-training.md#前提)は、本書の手順にもそのまま適用される。

| したいこと | 読む場所 |
|---|---|
| vast.aiで教師ファイルを生成する | [vast.aiで教師ファイルを生成する](#vastaiで教師ファイルを生成する) |
| 世代反復の世代を続けて作る | [連続生成スクリプトで世代を作る](#連続生成スクリプトで世代を作る) |
| 中断した学習を再開する | [中断した学習を再開する](#中断した学習を再開する) |
| メモリに収まらない教師データで学習する | [メモリに収まらない教師データで学習する](#メモリに収まらない教師データで学習する) |
| 学習器のコードを変更した | [学習器を変更したとき](#学習器を変更したとき) |
| 引数や固定値を調べる | [オプション一覧](#オプション一覧)と[引数で変えられない固定値](#引数で変えられない固定値) |
| 標準レシピの根拠を調べる | [標準レシピの設定と根拠](#標準レシピの設定と根拠) |
| 計算式、保存物の項目、方式の理由を調べる | [詳細の置き場所](#詳細の置き場所) |

## vast.aiで教師ファイルを生成する

教師ファイルは、計算機を時間単位で借りられる市場vast.aiの中断可能インスタンスを最低入札額で借りて生成する（[ADR](../adr/rent-interruptible-instances-at-the-minimum-bid-for-teacher-generation.md)）。
作業機の制御スクリプト`scripts/vast/nnue/teacher_generation.py`が生成機を1台ずつ借り、確定した塊を60秒おきに回収する。
生成機が止められた場合は、スクリプトが別の機械を借りて続きから生成する（[ADR](../adr/generate-teacher-files-on-one-rented-machine-and-continue-from-collected-chunks-on-another.md)）。
仕様の詳細はスクリプトのdocコメントにある。

### 起動前の確認と実行コマンド

借りる前に`vastai show user`が残高を返すことを確かめ、2段階認証の要求で失敗すれば`vastai tfa login`でログインし直す。
制御スクリプトは、作業機のセッションが終わっても動き続けるように`systemd-run --user`のサービスとして起動する。
次は第N世代の教師ファイルを番号0から生成する例であり、`<最後の番号>`は1世代の本数から1を引いた値である。
引数名の`book`は、教師ファイル1本を指す。

```sh
systemd-run --user --unit=<サービス名> --setenv=PATH="$PATH" -p WorkingDirectory=<worktree> \
  /bin/bash -c "exec python3 scripts/vast/nnue/teacher_generation.py run --run-dir <実行ディレクトリ> \
    --repo <リポジトリ> --ref <生成コミットを含む参照> --commit <生成コミット> --minase-bin <検査に使うminase> \
    --eval-file <教師生成に使うネット> \
    --generation <N> --first-book 0 --last-book <最後の番号> --seed-base <番号0のシード> --seed-book-step 100000 \
    --games 7500 --nodes 20000 --random-moves 0 --max-ply 4000 --hash-mb 16 --chunk-games 250 \
    --rental interruptible --max-price <時間単価の上限> --deadline <UTCの絶対期限> \
    --max-cost <累計費用の上限> --max-rentals <借りる回数の上限> >> <ログ> 2>&1"
```

### 出力の受け渡しとシードの照合

受け入れの検査に通った教師ファイルと生成ログは、実行ディレクトリの`gen-<N>/teacher/`と`gen-<N>/logs/`に置かれる。
連続生成スクリプトで学習するときは、これらを連続生成スクリプトの実行ディレクトリの同じ位置へハードリンクで置く。
その世代の教師がすべてそろっていれば、連続生成スクリプトは教師を生成しない。
この状態で`--train-place generator`と`--offer <学習機の出品>`を指定するとGPUつきの学習機を借りて学習と診断だけを行い、`--train-place local`を指定すると作業機で学習する（[連続生成スクリプトで世代を作る](#連続生成スクリプトで世代を作る)）。

連続生成スクリプトは、第N世代の番号iの教師ファイルのシードを`seed_base + seed_generation_step × N + seed_book_step × i`として照合する。
そのため、制御スクリプトの`--seed-base`にはこの式でiを0とした値（`seed_base + seed_generation_step × N`）を渡し、`--seed-book-step`には連続生成スクリプトと同じ`seed_book_step`を渡す。

生成するエンジンには、同じ世代の連続生成スクリプトで指定したコミットを使う。
`--eval-file`には、生成機で動かすエンジンが読み込める[重みファイル](file-formats.md#教師データと重み)を指定する。
[第3世代までの反復](../plans/archived/nnue-generation-iteration.md)では、共有ストレージに置いた第N−1世代のネットを使った。
第1世代の生成には、世代反復の出発点となるv0のネットを使った。
指定したコミットのエンジンが対応していれば、同じ引数でLayerStackとSimpleに加えてA型の直接出力も指定できる（[読み込み時に構造を選ぶADR](../adr/select-the-nnue-head-on-load-and-allow-direct-screlu-for-inference.md)）。

### 記録する局面の間引き

`--record-one-in <k>`と`--cheap-nodes <n>`を両方渡すと、生成器は手ごとに抽選して約k分の1の手だけを`--nodes`のノード数で探索して探索値を記録する。
残りの手は`--cheap-nodes`のノード数で探索して指し、探索値を記録しない（[記録する局面の間引きの設計書](../plans/archived/sparse-teacher-recording.md)）。
kは2以上、nは1以上`--nodes`未満であり、片方だけは渡せない。
ただし、標準の生成はこれら2つの引数を渡さない（[ADR](../adr/do-not-play-unrecorded-teacher-moves-with-cheap-searches.md)）。

制御スクリプトと連続生成スクリプトは2つの値を生成器へ渡し、受け入れる教師の生成ログの値と照合する。
省略した実行では、2つの値を持つ生成ログの教師を受け入れない。
生成ログの`searched_positions_full`、`searched_positions_cheap`、`searched_positions_opening`と、同じ接尾辞の`searched_nodes_*`は、本探索、安い探索、および開始局面の選別の探索の回数とノード数である。
それぞれの和が`searched_positions`と`searched_nodes_total`になる。

### 停止、再開、および費用の目安

- 途中で止めるときは、`systemctl --user kill --kill-whom=main --signal=SIGTERM <サービス名>`で主プロセスに終了シグナルを送る。
  制御スクリプトは最後の回収と生成機の削除の確認を行ってから終わる。
  `systemctl --user stop`は90秒で強制終了するため使わない。
- 同じ引数で起動し直すと、受け入れ済みの教師ファイルを飛ばして続きを生成する。
  累計費用、絶対期限、および借りる回数の上限は実行ディレクトリに保存され、起動し直しても初期化されない。
- 費用を残高の差で記録するときは、削除した機械の課金が数分遅れて反映されるため、残高が変わらなくなるまで待ってから読む。
- 2026年11月14日の試行では、EPYC 7B13機で教師ファイル1本あたり約27.9分、約0.44米ドルであった（[測定記録](../measurements/interruptible-teacher-generation/interruptible-teacher-generation-trial.md)）。

## 連続生成スクリプトで世代を作る

連続生成スクリプト`scripts/vast/nnue/generation_chain.py`は、世代ごとに、足りない教師の生成、教師の検査、学習、駒除去差分の診断、ネットの保管、およびエンジンでの動作確認を続けて行う。
引数の一覧は`python3 scripts/vast/nnue/generation_chain.py run --help`で確かめる。

標準レシピv4では、[標準レシピ](nnue-training.md#標準レシピ)で計算したB、`--superbatches 8`、および`--lr-schedule cosine:8:0.027`を渡し、`--validation-patience`を渡さない。
1回の実行で指定できるBは1つであるため、教師量が変わる場合は世代ごとに計算して実行する。
世代反復での求め方は、[世代反復の設計書](../plans/archived/nnue-generation-iteration.md#世代の手順)にある。

### 構造の指定と第0世代および較正

- `--structure layerstack`はA型の学習器を、`--structure simple`はHalfKP_vmの学習器を選ぶ。
- `--gen0-network`には、`nnue export-handcrafted`で書き出したv0のネットを渡す。
  スクリプトは、このネットを第0世代のネットとして`gen-0/generation.json`に記録する。
- 第1世代の教師が`--calibration-books`の本数だけそろうと、スクリプトは番号の小さいほうからその本数の教師で`data calibrate`を実行し、結果を実行ディレクトリの`calibration.json`に置く。
  第1世代の最初の4本からK_tを求める標準の手順では、`--calibration-books`に4を渡す。
- スクリプトは較正の結果の`teacher_cp_per_logit`をK_tとして`gen-0/generation.json`に書き、以後の世代の記録にも同じ値を書く。
  `classes`が1項目でないか、`at_search_bound`が`true`なら止まる。

### 学習器への引き渡しとコミット管理

スクリプトは学習に際し、記録したK_tを`--teacher-cp-per-logit`に、規則セット`lishogi`を`--rules`に渡す。
`--batch`、`--batches-per-superbatch`、`--superbatches`、`--validation-superbatches`、`--validation-patience`、`--train-subsample`、`--device`、`--lr-schedule`、および`--lambda`は学習器の同名の引数へ渡す。

`--train-seed`と`--train-threads`は、学習器の`--seed`と`--threads`へ渡す。
`--train-threads`には、標準レシピの`--threads`と同じく16か、[学習する](nnue-training.md#学習する)の「スレッド数を決める」の手順で選んだ値を渡す。

`--ref`と`--commit`は、教師の生成器と教師ファイルのヘッダの照合に使うコミットを指す。
`--trainer-ref`と`--trainer-commit`は、学習機で学習器をビルドするコミットを指す。
同じコミットで学ぶ場合も、両方を明示して渡す。
借りた機械では生成と学習が1つの作業ツリーを使うため、2つのコミットを分けられるのは、その世代の教師がすべてそろっていてスクリプトが教師を生成しない場合だけである。
教師の生成が残っている状態で異なるコミットを指定すると、スクリプトは機械を借りる前に止まる。

`--train-place local`では`--trainer-bin`の実行ファイルをそのまま使うため、その実行ファイルを`--trainer-commit`からビルドしておく。
世代の記録`gen-<N>/generation.json`には、`commit`に加えて`trainer_commit`が書かれる。
また、スクリプトは学習を始めるときに、学習器のコミットと実行する場所によらない学習の引数を`gen-<N>/train-request.json`に書く。
同じ実行ディレクトリを別の条件で起動し直すと記録と一致せずに止まるため、別の条件で終えた学習の成果物を使うことはない。
学習の成果物をほかの実行ディレクトリへ移すときは、`train-request.json`も一緒に移す。

### 完了検査とネットの保管

`--validation-patience`を渡さない実行では、学習器は最後の重みを書き出す。
スクリプトは世代を記録する前に`train/training.jsonl`を読み、最後の検証損失が更新後の検証損失の最小値の1.02倍を超えている場合、または更新後の検証損失もしくは最終superbatchの検証損失が欠落している場合は、世代を記録せずに止まる。
この閾値の根拠は、[学習の長さと書き出すネットのADR](../adr/train-the-nnue-for-four-epochs-decaying-the-learning-rate-to-the-end-and-export-the-last-network.md)にある。

学習の`summary.json`の`status`が`candidate`でなければ止まる。
学習の後は、その世代の教師だけで駒除去差分の診断を行い、報告を`gen-<N>/removal.json`に書く。
最後に、ネットをSHA-256の名前で`--network-store`へ置き、エンジンに`setoption name RuleSet value lishogi`、`setoption name EvalFile value <ネット>`、`isready`を順に送った後の`bench depth <--bench-depthの値>`が完走することを確かめる。
この確認が通ってから、`gen-<N>/generation.json`に世代の完了を記録する。

### 学習機を借りて実行する場合

教師がすべて作業機にある世代を`--train-place generator`と`--offer`で実行すると、スクリプトは指定した出品を学習機として借りる。
コードと教師を学習機へ送り、コミットを展開して学習器をビルドしてから、学習と診断を行う。
結果を作業機へ取得した後に学習機を止めて削除し、ネットの保管と`bench`は作業機で行う。

学習機の停止期限は`--training-wait-hours`に世代の数を掛けた時間であり、教師の転送、ビルド、学習、および診断をこの時間に収める。
学習機の作業プロセスは、学習が終わるまで`--idle-limit-hours`の自己停止を行わず、学習が終わらないまま作業機との接続が絶えた場合は停止期限で学習機が止まる。
学習機で行った各ステップのログは`gen-<N>/training-logs/`に取得される。
その中の`train.rusage.json`にある`max_rss_kib`は学習器プロセスの最大常駐メモリ（単位はKiB）であり、学習機を削除した後も読める。

## 中断した学習を再開する

中断した学習を再開するときは、最初と同じコマンドに、`--output-dir`と同じパスで`--resume <出力ディレクトリ>`を加える。
再開時に変えられる引数は、`--superbatches`、`--validation-superbatches`、`--time-limit-hours`、`--threads`、`--validation-sample`、`--bucket-positions`、`--scratch-dir`の7つだけである。
ただし、検証で重みを選ぶ場合は検証間隔も固定する。
`--batches-per-superbatch`と`--lr-schedule`は学習率の進み方を変えるため、変更できない。

`--superbatches`と`--time-limit-hours`は、再開前を含む総量で指定する。
`--superbatches`を完了済みの数より小さくするとエラーになり、大きくすると完了した学習からさらに続きを学習できる。
変更が許された引数以外の設定、入力ファイル（パスとファイル全体のSHA-256）、前処理の結果、またはデバイスが異なると、エラーになり再開できない。
構造、規則セット、およびK_tも、照合する設定に含まれる。

学習器は最後に確定した`latest.npz`から復元し、エポックの途中であれば同じ並べ替えを作り直して続きの局面から学習する。
`training.jsonl`の確定していない行は捨て、前の実行の`nnue.bin`と`summary.json`は再開の始めに消す。
これらにより、止めずに通した学習と同じネットになる。
再開の履歴は`config.json`の`resumes`に残るため、測定記録に再開の回数と変更した上限を書く。
なお、学習器が構造ごとのサブコマンドに分かれる前に保存したチェックポイントからは再開できない。

## メモリに収まらない教師データで学習する

既定の`--buckets 1`は、全局面を圧縮表現でメモリに持ち、毎エポック全体を並べ替える。
メモリに収まらないときは、`--buckets <B>`（2以上）、`--bucket-positions <上限>`、`--scratch-dir <ディレクトリ>`を指定する。
Bが2以上なら、局面を一時ファイルへ書き出し、エポックごとにB個のbucketへ無作為に振り分ける。
bucketを1つずつメモリへ読んで並べ替えるため、全局面が一様に並べ替わる（[ADR](../adr/shuffle-the-whole-training-set-per-epoch-with-rao-sandelius-buckets.md)）。

### 値の選び方

Nを訓練局面の数として、次の基準で値を決める。

`--buckets <B>`は、次の3つの合計が使える実メモリに収まるように選ぶ。

- 学習プロセスの固定メモリとして、ネット、最適化器、GPUのドライバなどが消費する容量を見込む。
- bucket 1つ分のメモリとして、局面1つにつき一時表現の138バイトと順列の8バイトを見込む。
- 先行して組み立てるバッチとして、最大`2 × --threads`個を保持し、`--batch 16384`のバッチ1個につき約32 MBを見込む（[測定記録](../measurements/nnue-trainer-gpu-speedup/nnue-trainer-gpu-speedup-speed.md)）。

その他の引数と入出力の目安は次のとおりである。

- `--bucket-positions <上限>`には、`N/B + 6√(N/B)`以上を指定する（この上限を超える確率は約10⁻⁹）。
  超えると学習器が局面数を示して止まるため、値を増やしてやり直す。
- `--scratch-dir`には、訓練局面1つにつき約300バイトの空きを用意する。
  一時ファイルは測定機の空き容量の4分の1までとする（2026年10月17日の利用者の決定）。
- 1エポックの読み書きは一時表現の総量の約3倍であり、時間への影響は[B=16の測定記録](../measurements/out-of-core-shuffle/out-of-core-shuffle-time-memory.md)にある。

### 一時ファイルの後始末

一時ファイルは`<scratch-dir>/nnue-<UNIX秒>-<プロセスID>-<連番>/`に作られ、正常終了時と、学習器が捕捉した異常終了時に消える。
強制終了や電源断で残ったものは、再開にも別の学習にも使えない。
`lock`のプロセスIDが`ps -p <ID>`で実行中でないことを確かめてから、ディレクトリごと`rm -r`で消す。

## 学習器を変更したとき

### 学習器を検査する

学習器を変更したら、学習の前にGPUなしの検査とGPUありの検査を通す。

#### GPUなしの検査

```sh
cargo fmt --all --check
nice -n 19 cargo clippy -j 2 --workspace --all-targets -- -D warnings
nice -n 19 cargo test -j 2 -p minase-trainer
```

#### GPUありの検査

GPUを載せた機械で次を実行する。

```sh
nice -n 19 cargo test -j 2 -p minase-trainer -- --ignored gpu_ --test-threads=1
for STRUCTURE in layerstack simple; do
  nice -n 19 cargo run -j 2 -p minase-trainer -- nnue check-equivalence "$STRUCTURE" \
    --batch 4096 --seed 71 --teacher-cp-per-logit 1072.65 --lambda 1.0
done
```

`check-equivalence`は、合成した局面で、GPUのカーネルの順伝播、損失、勾配、および3回の更新がCPUの参照実装と一致することを確かめる。
第1層の幅は構造ごとに256で固定である。
`--teacher-cp-per-logit`は合成した局面の教師値の換算に使うだけなので、次の制約を満たす正の有限な値ならよく、例の値は学習器のテストが使う値と同じである。
制約は、8,128を`--teacher-cp-per-logit`の値で割って四捨五入した整数（学習器が整数の出力を換算する除数に使う）が、1以上`i32`の最大値（2,147,483,647）以下に収まることである。
GPUとCPUの比較に使う許容差（|GPU−CPU| ≤ 1e-6 ＋ 1e-5×|CPU|）は、`crates/minase-trainer/src/nnue/gpu/mod.rs`の`ATOL`と`RTOL`にあり、2つの構造のコマンドが同じ値を使う。

`gpu_`のテストは、これに加えて次の3つを確かめる。

- CUDAでエポックの途中から再開した学習が、止めずに通した学習と一致する。
- `--validation-superbatches`によらず学習の軌跡が変わらない。
- CUDAで1 superbatchを学んだ結果が、CPUで学んだ結果と同じ許容差の中で一致する。

#### CUDAのライブラリがない環境の検査

学習器は、CUDAの実行時コンパイラNVRTCがなければ`CompilerUnavailable`を、NVIDIAのドライバがなければ`DriverUnavailable`を返す。
この2つのエラーはライブラリがない環境でしか確かめられないため、`crates/minase-trainer/src/nnue/gpu/tests.rs`の3件のテストを`#[ignore]`で通常の実行から外し、GitHub ActionsのCIで`scripts/ci/run_cuda_environment_tests.sh`が名指しして実行する。
同じスクリプトは、2つの構造（LayerStackとSimple）の実際のGPUカーネルのソースがNVRTCでコンパイルできることを確かめる2件のテストも実行する。
この2件はNVRTCがあればGPUがなくても動くが、NVRTCのない環境では失敗するので、同じく`#[ignore]`で通常の実行から外してある。

```sh
scripts/ci/run_cuda_environment_tests.sh
```

スクリプトはまず、NVRTCもドライバもないランナーの環境のままで2件を実行し、`compile_sources`が`CompilerUnavailable`を、`Device::new(0)`が`DriverUnavailable`を返すことを確かめる。
続いて、`tools/train/zero/uv.lock`が固定する`nvidia-cuda-nvrtc`のwheelを取得してSHA-256を照合し、一時ディレクトリへ展開したNVRTCだけを`LD_LIBRARY_PATH`に足して残りの3件を実行する。
そのうちの1件は、コンパイルが成功したうえで`Device::new(0)`が`DriverUnavailable`を返すことを確かめる。
NVRTCの有無を調べるべき箇所でドライバの有無を調べる取り違えは、この状態でだけ検出できる。
残りの2件は、実際のカーネルのコンパイルを確かめる`nnue::layerstack::gpu::tests::cuda_sources_compile_with_nvrtc`と`nnue::simple::gpu::tests::cuda_sources_compile_with_nvrtc`である。

ライブラリがないことを確かめる3件は、CUDAとドライバのある作業機では失敗するため、スクリプトの全体は作業機では実行しない。
カーネルのソース（`crates/minase-trainer/kernels/`）を変えたときは、カーネルのコンパイルを確かめる2件のテストだけを、作業機で次のコマンドによって名指しして実行する。
作業機には導入済みのNVRTCがあるので、wheelの取得は要らない。

```sh
cargo nextest run -p minase-trainer --lib --run-ignored only -- --exact \
    nnue::layerstack::gpu::tests::cuda_sources_compile_with_nvrtc \
    nnue::simple::gpu::tests::cuda_sources_compile_with_nvrtc
```

また、スクリプトは実行の前に5件の名前がテストの一覧にあることを確かめ、名前が変わったためにテストが1件も実行されないまま成功することを防ぐ。
テストの名前を変えるときは、スクリプト側の名前も合わせて変える。

### GPUでの1更新の時間を測る

学習器の速度に関わる変更をしたときは、`nnue bench-step`で1更新の時間を、バッチの供給、入力の転送、GPUの計算に分けて測る。
性能の採否は実GPUの測定で決め、CUDAのコンパイルやGPUなしのテストの結果から速度を推定しない。

```sh
for STRUCTURE in layerstack simple; do
  CARGO_NET_OFFLINE=true nice -n 19 cargo run --release -j 2 -p minase-trainer -- nnue bench-step "$STRUCTURE" \
    --batch 16384 --steps 20 --seed 71 --teacher-cp-per-logit 1072.65 \
    --threads 6 --profile --lambda 1.0 --data <MNSDファイル>
done
```

- この例には訓練集合が16,384局面以上必要である。
  訓練集合を使い切ると並べ替え直して続けるため、更新の回数に比例した局面数は要らず、検証集合も使わない。
- `--steps`は2以上とし、省略すると10になる。
  `--lambda`は学習と揃える。
- `--profile`は、順伝播、逆伝播、および最適化器の時間の内訳を表示する。
  `--device cpu`と併用すると、逆伝播の時間に順伝播の時間も含まれる。
- GPUメモリの出力のうち、`device_array_bytes`は学習器が確保した配列のバイト数であり、`gpu_memory_used_bytes`は確保した後のデバイス全体の使用量である。
  後者は他のプロセスの確保も含み、Simpleでは学習と検証の配列の内訳も出力する。
- 測る区間は`crates/minase-trainer/src/nnue/layerstack/bench.rs`と`simple/bench.rs`にある。

Simpleの1更新の時間は、第1層の行のうち、学習の初めからその時点までに更新を要する印が付いた行の割合で変わる（[ADR](../adr/skip-unchanged-simple-first-layer-rows-in-adamw-and-gradient-clearing.md)）。
学習の途中の状態で測るときは、`nnue bench-step simple`に`--checkpoint <学習の出力>/latest.npz`を加える。
重み、最適化器の状態、および学習率と重み減衰はチェックポイントのものを使い、第1層の幅と`--teacher-cp-per-logit`がチェックポイントと異なればエラーになる。
このとき出力される`skip_estimate`は、測った更新でAdamWと勾配の消去を省ける割合を示す。

## オプション一覧

各サブコマンドの引数名、既定値、および必須条件は`minase-trainer <サブコマンド> --help`で確認する。
引数の値域と式の正本はコードのdocコメントにあり、`--resume`のときに変えられる引数は[中断した学習を再開する](#中断した学習を再開する)にある。

| サブコマンド | 用途 | 引数と式の定義（`crates/minase-trainer/src/`以下） |
|---|---|---|
| `nnue train layerstack`、`nnue train simple` | A型のLayerStackまたはHalfKP_vmのSimpleの学習（両者は同じ引数をとる） | `nnue/train/args.rs`、`nnue/options.rs`、`nnue/schedule.rs`、`data/subsample.rs` |
| `nnue export-handcrafted` | 手書き評価関数v0をtatara形式のLayerStackとして書き出す | `nnue/handcrafted.rs` |
| `data calibrate` | 教師ファイルから教師の勝率尺度K_tを推定する | `data/` |
| `nnue check-equivalence <構造>`、`nnue bench-step <構造>`（`<構造>`は`layerstack`または`simple`） | GPU計算とCPU参照の一致照合、および1更新の所要時間の計測 | `nnue/layerstack/`および`nnue/simple/`の`commands.rs`と`bench.rs` |
| `diag nnue-distribution`、`diag nnue-removal`、`diag nnue-moves` | 評価分布、駒除去差分、および合法手の評価差の診断 | `diagnostics/` |

最適化器AdamWの引数群、学習率の予定、および訓練集合の間引きについては、次の決まりに注意する。

- パラメータは`ft`群と`head`群に分かれ、群ごとに学習率`--lr-ft`、`--lr-head`と重み減衰`--weight-decay-ft`、`--weight-decay-head`を指定する。
  `ft`群はLayerStackでは第1層の重みとPSQT、Simpleでは第1層の実の行と特徴分解の仮想行であり、`head`群は第1層のバイアスと後段の全パラメータである。
- `--lr-schedule`は、`constant:<c>`、`exponential:<半減期superbatch>:<下限>`、`cosine:<総長superbatch>:<下限>`の3形式をとる。
  ここで決まる同じ倍率を両群の学習率と重み減衰の両方に掛ける（値域と計算式は`--help`および`crates/minase-trainer/src/nnue/schedule.rs`を参照）。
- `--train-subsample`（`games:<k>:<r>`または`positions:<k>:<r>`）による訓練集合の間引きは、先読み教師などの前処理の後にだけ適用され、検証集合は間引かない。
  `<k>`と`<r>`の指定方法と計算式は、`--help`および`crates/minase-trainer/src/data/subsample.rs`にある。

### 引数で変えられない固定値

次の値を変えるにはソースの変更が必要である。
表の場所は`crates/minase-trainer/src/`からの相対パスであり、LayerStackの値は`nnue/layerstack/`に、Simpleの値は`nnue/simple/`にある。

| 項目 | 値 | 場所 |
|---|---|---|
| AdamWの係数 | β1=0.9、β2=0.999、ε=1e-8 | `nn/adam.rs` |
| 第1層の幅 | 256 | 各構造の`model.rs`の`H` |
| 初期値（LayerStack） | 第1層の重みは±√(1/13,680)の一様分布であり、13,680はA型の入力特徴の数である。後段の重みは±0.01の一様分布、バイアスは0とする。PSQTはv0の駒割を出力の換算の尺度K_o（[教師の勝率尺度](nnue-training.md#教師の勝率尺度--teacher-cp-per-logit)）で割った値とし、王駒と先獅子の行は0とする | `nnue/layerstack/model.rs` |
| 初期値（Simple） | 第1層を含む全ての重みとバイアスは±0.01の一様分布、特徴分解の仮想行は0 | `nnue/simple/model.rs` |
| 更新後の切り詰め（第1層） | LayerStackは重みとバイアスを±224/127とする。Simpleは実の行と仮想行の重みをそれぞれ±112/127、バイアスを±224/127とする | 各構造の`model.rs`の`Parameter::limit` |
| 更新後の切り詰め（後段） | LayerStackの幅16の層の重みは区分ごとの組と共有の組をそれぞれ±127/128とする。それ以外の後段の重みと、出力のバイアスを除く後段のバイアスは±127/64とし、出力のバイアスとPSQTは切り詰めない | 各構造の`model.rs`の`Parameter::limit` |
| 量子化の型と尺度 | 第1層は16ビット整数で尺度127、後段の重みは8ビット整数で尺度64、後段のバイアスとPSQTは32ビット整数で尺度127×64＝8,128とし、範囲を超える値はエラーで止める | 各構造の`export.rs` |

## 標準レシピの設定と根拠

対局で測ってから決める残りの項目は、[標準学習レシピの候補](../proposals/archived/nnue-standard-recipe-candidates.md#対局で測ってから決める項目)にある。
表の根拠にある第1世代と第2世代は、[中断した世代反復](../plans/archived/nnue-generation-reset.md)の世代である。
表のSTCは持ち時間10秒、1手ごとの加算0.1秒の対局で行う逐次検定であり、`H1`は候補が強いと判定されたこと、`H0`は強いとは言えないと判定されたことを表す（[棋力測定の手引き](sprt.md)）。

| 項目 | 値 | 根拠 |
|---|---|---|
| 教師の量 | 第n世代は1億局面に相当する本数k（2026年11月の世代反復では43）のn倍のファイル、1ファイル7,500局、1手2万ノード | 第2世代の教師では、37ファイルがその半分に対してSTCで`H1`（得点率63.2%）となり、まだ頭打ちではない（[記録](../measurements/nnue-generation-reset/nnue-generation-reset-gen2-volume.md)）。自己生成で育てたSaplingとAstraは世代を追って1世代の量を増やした（[調査の付録](../research/teacher-generation-strong-engines/zero-chess-and-variants.md)）。局面数をそろえると対局の多い教師が`H1`（得点率56.5%）になるため、量は対局数で定める（[記録](../measurements/nnue-generation-reset/nnue-generation-reset-gen2-diversity.md)）。 |
| リプレイバッファ | その世代の教師だけで学ぶ | 直前の世代の教師を併用した学習はSTCで`H0`だった（[記録](../measurements/nnue-standard-recipe/nnue-standard-recipe-window-stc.md)）。 |
| λ | 1.0 | 終盤に勝敗を25%混ぜると勝敗の予測誤差は小さくなったが、直接対局で棋力の改善は確認できなかった（[終盤の比較](../measurements/adhoc/tatara-p-generalization.md#終盤に勝敗を混ぜた効果)）。 |
| 構成 | A型のLayerStack（第1層の幅256、後段の区分1つ）に、区分1つのPSQTを並べた構造 | 2026年11月15日にエンジンの開発者が、A型もtataraの枠組みへ載せ替え、重みをtataraの形式にすると決めた（[ADR](../adr/compose-p-as-a-tatara-layerstack-with-a-psqt-and-halfkp-vm-as-a-simple-network.md)）。 |
| 最適化手法 | AdamW（β1=0.9、β2=0.999、ε=1e-8） | Stockfishの本番と同じ値である（[調査メモ](../research/nnue-training-recipes.md)）。 |
| 基準の学習率 | `ft`群と`head`群をどちらも0.001 | 0.001は先行の初期値の範囲内である。PSQTはtataraと同じく第1層と同じ`ft`群に入れ、第1層の学習率を使う。載せ替える前の構造が持っていた線形の経路（駒と升ごとの点数を駒数で序盤と終盤の間で補間する部分）の学習率0.03はcp単位の値であり、ネットの出力の単位で表すPSQTへはそのまま移せない（詳細は[ADR](../adr/compose-p-as-a-tatara-layerstack-with-a-psqt-and-halfkp-vm-as-a-simple-network.md)）。 |
| 学習の長さ | 8 superbatch（約4エポック） | 検証損失の最小は、訓練局面が2,370万〜2億600万の学習で1.5〜2.7エポックにあり、更新回数よりエポック数のほうが一定に近い。学習率を4エポックで下げきった学習の検証損失は、3.0エポックで最小になり、2.67エポックから4.0エポックまで横ばいだった（[診断の測定](../measurements/adhoc/nnue-early-stop-diagnosis.md)）。長く学び続けると検証損失と棋力が悪化するため（[測定記録](../measurements/adhoc/tatara-p-generalization.md)）、これより延ばさない。 |
| 書き出すネットと停止 | 8 superbatchを最後まで学び、最後の重みを書き出す。検証損失による停止は使わない | v3の停止の規則（連続2回改善しなければ止める）は、検証損失の揺れ（標準偏差で約0.5%）より小さい差で止まる時点を決めており、選ばれる時点が学習のシードで変わった（同じ診断の測定）。最後の重みを使う条件のネットは、v3の条件のネットにSTCで`H1`を取った（[判定の記録](../measurements/nnue-decay-to-end/nnue-decay-to-end-gen1-stc.md)、[ADR](../adr/train-the-nnue-for-four-epochs-decaying-the-learning-rate-to-the-end-and-export-the-last-network.md)）。 |
| 学習率の予定 | 学習の長さと同じ8 superbatchを期間とする余弦減衰で、下限は初期値の0.027倍とする | v3は期間を390,656更新としていたが、学習は約1.4万〜3.1万更新で止まり、学習率は初期値の0.98倍より下がらなかった。期間を学習の長さに合わせると、検証損失が約2.5%下がった（同じ診断の測定）。下限は旧レシピと同じ値である（[旧レシピの根拠](../adr/archive/train-the-nnue-for-64-or-80-superbatches-by-the-generation-volume-and-export-the-last-network.md)）。 |
| 損失 | 勝率の差の2乗 | bullet、tatara、variant-nnue-pytorchが2乗を、nnue-pytorch、Stockfish、tanuki-が勝率の差のべき乗を使う（同じ調査メモ）。指数は調整していない基本の形の2とする。 |
| 教師の勝率尺度 | 第1世代の教師の最初の4本から`data calibrate`で一度だけ求めたK_tを、全世代の学習に`--teacher-cp-per-logit`で明示して渡す | 調べた13件の実装のうち11件が、手で決めた定数か一度推定して固定した値を使う（[調査メモ](../research/win-rate-scale-k-prior-art.md)）。tataraの形式は実数の勝率尺度の欄を持たないため、前の世代のネットから引き継がず引数で渡す（[ADR](../adr/separate-the-nnue-teacher-win-rate-scale-from-the-output-scale.md)）。 |
| 重み減衰 | どの層にも掛けない | nnue-pytorch、tatara、tanuki-、variant-nnue-pytorchが0である（[調査メモ](../research/nnue-training-recipes.md)）。 |
| バッチ | 16,384局面 | 先行の多くと同じ値である。 |
| 学習のスレッド数 | 16。GPUかCPUが基準の作業機より強力な機械では、短い学習で速さを比べて選ぶ | 基準の作業機（RTX 3060 Ti、20コア）では、4スレッドは供給律速で毎秒約70万局面、16スレッドは毎秒約106万局面だった（[記録](../measurements/adhoc/layerstack-backward-coalesce.md)）。 |
| 検証 | 約0.5エポックごとに全検証対局で測り、最後の検証損失が更新後の最小値の1.02倍を超えたネットは使わない | 最後の重みが訓練局面への適合で悪化していないことを確かめるためである。1.02倍は運用上の値で、診断の測定で4エポックまで学んだ3つの学習（1.004〜1.014倍）を通し、対局を4分の1に絞って適合を進ませた学習（1.021倍）を止める。世代ごとに比を記録して見直す。 |

## 詳細の置き場所

| 知りたいこと | 場所 |
|---|---|
| ネットの構造と推論の計算式 | [NNUEの評価関数の手引き](evaluation-nnue.md) |
| 学習の目的関数 | [NNUEの学習の目的関数](evaluation-nnue-objective.md) |
| 採否の判定 | [棋力測定の手引き](sprt.md) |
| 世代反復の手順（第3世代で中断した反復の設計書） | [世代反復の設計書](../plans/archived/nnue-generation-iteration.md) |
| 引数の既定値と値域の定義 | `crates/minase-trainer/src/nnue/`の`options.rs`、`train/args.rs`、`schedule.rs` |
| 学習ループと保存物の各項目 | `crates/minase-trainer/src/nnue/train/mod.rs`と`train/record.rs` |
| 構造ごとの式、初期化、切り詰め、量子化 | `crates/minase-trainer/src/nnue/layerstack/`と`nnue/simple/` |
| チェックポイントの形式 | `crates/minase-trainer/src/nnue/layerstack/checkpoint.rs`と`nnue/simple/checkpoint.rs`の`Checkpoint` |
| 学習データの形式、教師値、検証集合の分け方 | `crates/minase/src/training/`と`crates/minase-trainer/src/data/`（PSTとFMの学習器と共通） |
| 方式を選んだ理由 | ADRの[学習器の構成](../adr/split-the-nnue-trainer-into-a-shared-loop-and-structure-backends.md)、[構造と量子化](../adr/compose-p-as-a-tatara-layerstack-with-a-psqt-and-halfkp-vm-as-a-simple-network.md)、[教師の勝率尺度](../adr/separate-the-nnue-teacher-win-rate-scale-from-the-output-scale.md)、[学習の後に補正しないこと](../adr/use-each-trained-nnue-outside-git-for-the-next-generation.md)、[カーネルの書き方](../adr/write-trainer-kernels-in-cuda-cpp-via-nvrtc.md)、[第1層の勾配](../adr/backpropagate-the-first-layer-through-a-reverse-index.md)、[AdamWの式](../adr/use-pytorch-adamw-with-bias-correction.md)、[教師と損失](../adr/train-the-nnue-on-search-value-teachers-with-the-squared-win-rate-difference.md)、[学習の長さと書き出すネット](../adr/train-the-nnue-for-four-epochs-decaying-the-learning-rate-to-the-end-and-export-the-last-network.md)、[端数バッチの扱い](../adr/drop-the-tail-batch-of-each-nnue-training-epoch.md) |
