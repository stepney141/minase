# minaseを無人で改善するループの借用機での通しの確認

## 目的

[minaseを無人で改善するループの設計書](../../plans/archived/unattended-improvement-loop.md)のフェーズ8のうち、時間単位で借りる外部のGPU計算機（以下、借用機）を用いる2項目を実行する。
対象はGoogle Colab（以下、Colab）およびvast.aiのそれぞれで1分岐1サイクルの学習から作業機での固定相手100ペア評価と終了処理までを通す確認であり、確保、割当とアカウントの照合、環境導入、生成前照合、学習、成果物回収、停止または削除の確認、予約の精算、および推論用の環境変数を自動設定した作業機評価が仕様どおりに動くことを確かめる。
あわせて、1サイクルの所要時間と、Colabの計算単位であるcompute unit（以下、CU）およびvast.aiの米ドル実費の消費量を実測する。

## コマンドライン

測定日は2026年12月24日（日本標準時）である。
確認はすべて`/tmp/minase-phase8-*`の下に隔離した作業用クローンと一時実行ディレクトリで実施し、本リポジトリの主ブランチ`master`の作業ツリーや`data/loop/`には一切触れなかった。
一時ディレクトリは記録と台帳の採取を終えた後にすべて削除した。

推論用の環境変数の自動設定を確かめるため、各実行は、作業機の推論用環境変数`ORT_DYLIB_PATH`、`LD_LIBRARY_PATH`、およびキャッシュ指定の`XDG_CACHE_HOME`を外した通常のシェル環境から起動した。
1サイクルの確認を行うため、一時クローン内の`scripts/loop/kinds/training.toml`で`cycles_per_branch = 1`を指定したうえで`loop.py start`を実行した。
続いて、対照となる分岐1本（`control-1`）に対して、`LoopRunner._run_training_kind`の内部処理である`colab_balance`、`rent_colab`、`rent`、および`evaluate`の各実処理と`LoopRunner.finish`を順に実行した。
主な開始コマンドは次のとおりである。

```console
# 1. vast.ai最安適合出品での1サイクル確認（p8-vast-1c）
env -u ORT_DYLIB_PATH -u LD_LIBRARY_PATH -u XDG_CACHE_HOME \
  python3 scripts/loop/loop.py start \
  --name p8-vast-1c \
  --deadline 2026-12-26T00:00:00+09:00 \
  --workstation-budget-hours 10 \
  --kind-limit training=10 \
  --bench-cpu 7 \
  --colab-budget-cu 0 \
  --vast-budget-usd 20 \
  --external-rl3-spent-usd 0 \
  --session-budget-usd 5 \
  --eval-file /mnt/synology_nas/minase/nnue/nets/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin \
  --hachu-bin /home/stepney141/board-games/hachu-debian/hachu \
  --notify-cmd /tmp/minase-phase8-notify.sh \
  --alphazero-root /mnt/synology_nas/minase/alphazero \
  --repo-root /tmp/minase-phase8-repo \
  --data-loop-dir /tmp/minase-phase8-vast

# 2. Colabでの1サイクル確認（G4、A100、およびL4の503確認後、代替GPUのT4でp8-colab-t4を実行）
env -u ORT_DYLIB_PATH -u LD_LIBRARY_PATH -u XDG_CACHE_HOME \
  python3 scripts/loop/loop.py start \
  --name p8-colab-t4 \
  --deadline 2026-12-26T00:00:00+09:00 \
  --workstation-budget-hours 10 \
  --kind-limit training=10 \
  --bench-cpu 7 \
  --colab-budget-cu 20 \
  --colab-gpu T4 \
  --vast-budget-usd 0 \
  --external-rl3-spent-usd 0 \
  --session-budget-usd 5 \
  --eval-file /mnt/synology_nas/minase/nnue/nets/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin \
  --hachu-bin /home/stepney141/board-games/hachu-debian/hachu \
  --notify-cmd /tmp/minase-phase8-notify.sh \
  --alphazero-root /mnt/synology_nas/minase/alphazero \
  --repo-root /tmp/minase-phase8-repo \
  --data-loop-dir /tmp/minase-phase8-colab-t4
```

両実行とも、ネットワーク接続ストレージ上の基準系列`/mnt/synology_nas/minase/alphazero/cycles-loop-rl3-base`（第100サイクルまで、4,161ファイル）を親とし、第101サイクルの自己対局生成および学習を行った。
作業機での固定相手100ペア評価では、両実行ともそれぞれの共有台帳から基本シード`2000000`が割り当てられ、同時対局数は`4`、競技規則は`lishogi`、最大手数は4,096手とした。

## エンジン

開始コミットは、vast.aiの学習工程である`p8-vast-1c`が`d47450c7f0a70db71e3ddc41938875177f0a8747`であり、その後の評価およびColabでの通しの確認である`p8-colab-t4`が`da882c6a57cd8875d028c0038549a51818166a3c`である。
後者は、vast.aiの初回評価時に実機で検出した不具合を修正したコミットであり、`XDG_CACHE_HOME`が未設定の環境でTensorRTのキャッシュ先オプション`NnCacheDir`が未指定になる問題を解消している。

固定相手100ペア評価では、学習済みネットを使うモンテカルロ木探索（以下、MCTS）の候補側に固定コミット`8e419486e7cf5c93bbefb4f856bc203f2213cd21`を用い、起動条件を`--search mcts`、`NnBatchSize=16`、探索上限800ノードとした。
従来のαβ探索を行う基準側には固定コミット`45d5db5498e1739b2307b3719891a1eec24f7fbd`を用い、起動条件を`--rules lishogi`、探索上限500ノードとした。
評価対象とした学習済みネットについて、暗号学的ハッシュ関数SHA-256による検査和は、`p8-vast-1c`の第101サイクルが`e30a8a674db13b379a445c518688fc69f2b523b791ba62ab83dc645973527a28`、`p8-colab-t4`の第101サイクルが`2a242b0d206e384823c48ffa518e43c1f7d3bfb3e83a72440eb90b159ff198b8`であった。
`start`時の設定検証に指定した標準評価関数ファイルと外部エンジンHaChuは、作業機での通しの確認（[測定記録](unattended-improvement-loop-local-verification.md)）と同一である。

## 環境

作業機は`whitebase`（Intel Core Ultra 7 265KF、物理20コア、主記憶30.9 GiB、GPUはNVIDIA GeForce RTX 3060 Ti 8,192 MiB）であり、確認の開始前に競合する対局やGPU計算が動いていないことを`pgrep`と`nvidia-smi`で確かめた。
Colabのコマンドラインツールは`google-colab-cli`の版`0.7.5`を用い、認証アカウントは`stepney141andi.c.i@gmail.com`、開始前のCU残高は3,294.17 CU、既存の割当は0件であった。
vast.aiの開始前の残高は44.33米ドル、既存のインスタンスは0台であった。

借用した計算機の仕様は次のとおりである。

- **vast.ai（`p8-vast-1c`）**：条件を満たす最安出品`58711170`（インスタンス`67659244`、セルビア所在）が自動選択された。GPUは`NVIDIA GeForce RTX 3060` 1基（GPUメモリ12,288 MiB、CUDAドライバ`595.91.07`）であり、CPUは論理8コアのうち7コアを利用可能なIntel Core i3-12100F、主記憶は64 GiB、時間単価は0.1078米ドル、予約見積もりは5.34米ドルであった。学習設定は本番の`training.toml`と同じ20ブロック256チャネルの1サイクル設定とし、精度はbfloat16形式の`bf16`、バッチサイズは1,024、マイクロバッチは256、目標局面数は1,000,000、リプレイバッファ上限は1,500,000局、チャンク数は20とした。
- **Colab（`p8-colab-t4`）**：日本標準時の2026年12月24日11時57分から15時29分にかけて、ColabのAPI`POST /tun/m/assign`は`G4`、通常版およびHigh-RAM版の`A100`、`L4`、ならびに`H100`のすべてに対して約31秒後にHTTP 503（`Service Unavailable`）を返した。一方、CPU機と`T4`は3.3〜3.5秒で即座に割り当てられたため、利用者の指示に従い代替機として`T4`で通しの確認を実施した。割り当てられた`T4`機の仕様は、endpointが`gpu-t4-s-usc1a0-19f9sk5enuxhv`、GPUが`Tesla T4` 1基（GPUメモリ15,360 MiB、CUDAドライバ`580.82.07`）、CPUがIntel Xeon 2.00 GHzの2 vCPU、主記憶が12 GiB、実測消費レートが1.32 CU/時であった。`T4`は`bf16`非対応かつ2 vCPUおよび主記憶12 GiBの環境であるため、隔離クローン内の一時設定に限り`T4`を許可し、学習設定を単精度浮動小数点の`fp32`、バッチサイズ256、マイクロバッチ64、目標局面数100,000、4チャンク、スレッド数2、同時対局数32とした。なお、リプレイバッファの転送規模は本番と同じ1,500,000局（4.3 GB相当）を維持しており、本番ブランチの`training.toml`は変更していない。

## 結果

### 実機確認で見つかり修正した3件の不具合

借用機の実機確認を通じて、単体テストやモックでは検出しにくかった次の3件の不具合を発見し、確認の途中で修正してブランチへ反映した。

1. **サイクル実行子のモジュール解決と仮想環境同期（コミット`793f1723`）**：`colab_rental._run_cycle`がリポジトリ直下を作業ディレクトリとして`python -m minase_zero`を起動していたことと、`scripts/vast/zero/cycle_worker.py`が`tools/train/zero`を`sys.path`へ追加していなかったことにより、通常シェルから`minase_zero`を読み込めない不具合があった。あわせて、`env.sh`未読込のシェルから`uv run --frozen`を呼ぶとネイティブ拡張の再同期が走る問題もあったため、モジュール解決を直したうえで`--no-sync`を付けて既存の`.venv`を使う形へ修正した。
2. **Colab APIのHTTP 503の分類とエラー詳細の欠落（コミット`d47450c7`）**：Google ColabがGPU在庫不足時に返すHTTP 503（`Service Unavailable`）が`classify_new_failure`の割当拒否に含まれておらず、曖昧な作成失敗として即座に調査待ちへ入っていた。割当一覧が空であることを確認したうえでのHTTP 503を割当拒否へ分類し、終了コードと標準エラー出力の末尾を例外メッセージへ含めるように修正した。
3. **固定相手評価での`NnCacheDir`未指定（コミット`da882c6a`）**：`XDG_CACHE_HOME`が未設定の通常シェルではMCTSのTensorRTキャッシュ先が空になり、`commit:8e419486 --search mcts`が起動時に終了した。`scripts/loop/zero_eval.py`と`scripts/loop/runner.py`でキャッシュ先ディレクトリ`<評価ディレクトリの親>/trt-cache`を作成したうえで、オプション`--candidate-option NnCacheDir=<評価ディレクトリの親>/trt-cache`を明示するように修正した。

### vast.aiでの1サイクルの通しの確認（`p8-vast-1c`）

`p8-vast-1c`は本番と同じ1,000,000局面設定で第101サイクルを完走し、作業機での100ペア評価と`finish`まで異常なく完了した。
`start`は118.04秒で完了し、`tools/train/zero/env.sh`から`ORT_DYLIB_PATH`と3つの共有ライブラリディレクトリのみを抽出して`config.json`へ保存した。
学習工程の総所要時間は6,892.58秒（1時間54分53秒）であった。
まず環境導入、`check_outputs.py`による生成前照合（CPUおよびTensorRTの半精度浮動小数点FP16出力とPyTorch出力の照合）、およびリプレイバッファの転送を実行した。
その後の所要時間は、1,976局を20チャンクで回した自己対局が4,044.15秒で約67.4分、学習が1,198.73秒で約20.0分、サイクル後の出力照合が80.74秒であった。
成果物を回収した後にインスタンス`67659244`の停止と削除を確認し、`vastai show instances --raw`でも残存台数が0台であることを確かめた。
共有台帳の予約5.34米ドルは実費0.2187米ドルで精算され、未精算予約は0.00米ドルとなった。

続けて、`ORT_DYLIB_PATH`、`LD_LIBRARY_PATH`、および`XDG_CACHE_HOME`をすべて外した環境で固定相手100ペア評価を実行したところ、3,694.94秒（1時間1分35秒）で100ペアすべてが有効に完走した。
破棄ペア数とエンジン異常はいずれも0件であり、候補側の1ペア2局の合計得点（0、0.5、1、1.5、2点）ごとのペア数を示すペンタノミアル度数は`[69, 2, 27, 0, 2]`であった。
得点率は16.0%で評価許容範囲の10%から90%に収まり、`control-1`の判定は選別通過を示す`screened`となった。
続く`finish`は1.05秒で完了し、振り返り`retrospective.md`の生成と実行状態`completed`を確認した。

### Colabでの割当拒否経路の確認と`T4`での1サイクルの通しの確認（`p8-colab-t4`）

まず`G4`の`p8-colab-g4`、`A100`の`p8-colab-a100`、および`L4`の`p8-colab-l4`の3種別で実行したところ、いずれも3回連続のHTTP 503に対して毎回0.00 CUで予約を精算した。
3回目の失敗時には`three consecutive Colab allocation failures today`を記録してColabを無効化したうえで通知し、調査待ちへ遷移して残存割当0件かつ消費0.00 CUのまま安全に終了した。
この結果、同日3回連続失敗時の保護経路が実機で期待どおりに動くこともあわせて確認できた。

続いて代替機`T4`で実施した`p8-colab-t4`は、`start`から1サイクル学習、回収、割当解除、精算、固定相手100ペア評価、および`finish`まで単一実行で完走した。
`start`は121.45秒で完了し、`config.json`への推論環境変数保存とColabアカウントの固定を確認した。
学習工程の総所要時間は4,103.89秒（1時間8分24秒）であった。
接続には`-s`を付けない`colab --config <ファイル> ssh --proxy-mode`を用い、準備、学習、および回収の間でOpenSSHの制御ソケット（`ControlPath`）を共有したため、HTTP 429の接続競合を一度も起こさずに完了した。
工程の内訳を見ると、`colab-setup.sh`による環境導入に約10分（うち`minase`のリリースビルドが3分55秒）を要し、続けて4.3 GBのリプレイバッファ転送と`check_outputs.py`による生成前照合を実行した。
その後の所要時間は、198局を4チャンクで回した自己対局が887.88秒で約14.8分、学習が1,585.07秒で約26.4分、サイクル後の出力照合が158.32秒であった。
成果物の回収後にendpoint `gpu-t4-s-usc1a0-19f9sk5enuxhv`を`unassign`で解除し、同一アカウント`stepney141andi.c.i@gmail.com`の割当一覧が0件であり、`assignments_count == 0`であることを確認したうえで精算した。
予約2.3333 CUに対し、実測レート1.32 CU/時と実稼働時間から算出した確定消費は1.5023 CU、照合用に記録した残高前後差は1.4928 CU（差0.0094 CU、終了後残高3,292.68 CU）であり、未精算予約は0.00 CUであった。

続けて、同一プロセス内で推論用の環境変数を自動設定して固定相手100ペア評価を実行したところ、3,218.82秒（53分39秒）で100ペアすべてが有効に完走した。
破棄ペア数とエンジン異常はいずれも0件であり、ペンタノミアル度数は`[78, 0, 22, 0, 0]`、得点率は11.0%で評価許容範囲に収まり、`control-1`の判定は`screened`となった。
続く`finish`は0.01秒で完了し、振り返り`retrospective.md`に確定消費1.50 CU、未精算予約0.00 CU、貸し手`colab`、およびGPU`T4`が正しく出力された。

| 項目 | vast.ai（`p8-vast-1c`） | Colab（`p8-colab-t4`） |
|---|---|---|
| 借用GPU | NVIDIA GeForce RTX 3060（12,288 MiB） | Tesla T4（15,360 MiB、代替機） |
| 学習規模 | 1,000,000局面（1,976局、bf16） | 100,000局面（198局、fp32） |
| `start`所要時間 | 118.04秒 | 121.45秒 |
| 学習工程の総時間 | 6,892.58秒 | 4,103.89秒 |
| 自己対局 / 学習 / 照合 | 4,044.15秒 / 1,198.73秒 / 80.74秒 | 887.88秒 / 1,585.07秒 / 158.32秒 |
| 確定消費 / 未精算予約 | 0.2187米ドル / 0.00米ドル | 1.5023 CU（残高差1.4928 CU） / 0.00 CU |
| 終了後の残存資源 | 0台 | 0件（同一アカウント確認済み） |
| 固定相手100ペア評価時間 | 3,694.94秒 | 3,218.82秒 |
| 有効ペア / 破棄 / 異常 | 100 / 0 / 0 | 100 / 0 / 0 |
| 得点率（ペンタノミアル） | 16.0%（`[69, 2, 27, 0, 2]`） | 11.0%（`[78, 0, 22, 0, 0]`） |
| 最終判定と状態 | `screened` / `completed` | `screened` / `completed` |

## 結論

vast.aiの最安適合出品である`RTX 3060` 1基（本番規模1,000,000局面）と、Colabの代替GPUである`T4`（縮小規模100,000局面）の双方で、借用機を用いた一連の工程が完走することを確かめた。
具体的には、確保、1サイクル学習、最終ネットの照合、回収、停止または削除の確認、精算、推論用の環境変数と`NnCacheDir`を自動設定した作業機での固定相手100ペア評価、および`finish`による終了確認までが仕様どおりに動作した。
あわせて、実機確認で顕在化した3件の不具合（サイクル実行子のモジュール解決と仮想環境同期、Colab HTTP 503の分類、および`NnCacheDir`未指定）を修正し、Colabの`G4`、`A100`、および`L4`で同日3回連続の在庫不足が発生した際の0.00 CUでの精算と無効化経路も実機で確認した。

一方、2026年12月24日時点ではColabの`G4`、`A100`、および`L4`がいずれもHTTP 503で確保できなかった。
このため、本番の`training.toml`に記したこれら3種別の20ブロック256チャネル設定での1サイクルの見込み時間は未再測定のままであり、在庫回復後の最初の本番実行で実測値を確認する必要がある。
