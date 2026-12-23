# 調整に使うニューラルネットワークの短時間対局での1手あたりのシミュレーション回数の測定

## 目的

[対局用探索の係数を調整する設計書](../../plans/mcts-puct-spsa.md)のフェーズ1の前半として、調整に使うニューラルネットワーク（以下ネット）どうしを持ち時間各10秒に1手0.1秒を加算する短時間条件で同じ開始局面の先後を入れ替えて20ペア40局対局させ、1手あたりのシミュレーション回数の中央値`N`、引き分けの局数、およびペアの合計得点が1点以外になったペア数を求める。

## コマンドライン

エンジンと外部プログラムの通信規約であるUniversal Shogi Interface（USI）の入出力を対局ごとに別ファイルへ記録するため、この測定用の起動ラッパー`/tmp/mcts-puct-spsa-phase1/run-m-iolog.sh`を用意し、2026年12月22日にメモリ上限を課すラッパー`compute`の配下で次のコマンドを実行した。

```sh
#!/usr/bin/env bash
set -euo pipefail
LOG="/tmp/mcts-puct-spsa-phase1/iolog/engine-$(date +%s%N)-$$-$RANDOM.log"
exec /tmp/mcts-puct-spsa-phase1/m-target/release/minase --protocol usi --search mcts --io-log "$LOG" "$@"
```

```console
source tools/train/zero/env.sh
export XDG_CACHE_HOME=/tmp/mcts-puct-spsa-phase1/xdg-cache
/tmp/mcts-puct-spsa-phase1/m-target/release/minase match run \
  --run-dir data/matches/mcts-puct-spsa-stc-nodes \
  --seed 20261222001000 \
  --candidate /tmp/mcts-puct-spsa-phase1/run-m-iolog.sh \
  --baseline /tmp/mcts-puct-spsa-phase1/run-m-iolog.sh \
  --candidate-option NnModel=/mnt/synology_nas/minase/alphazero/experiments/rl2-c100-extra/run-3/train/model.onnx \
  --baseline-option NnModel=/mnt/synology_nas/minase/alphazero/experiments/rl2-c100-extra/run-3/train/model.onnx \
  --candidate-option NnCpPerLogit=1072.6529541015625 \
  --baseline-option NnCpPerLogit=1072.6529541015625 \
  --candidate-option NnBatchSize=16 \
  --baseline-option NnBatchSize=16 \
  --rules lishogi \
  --each time=10000+100 \
  --concurrency 2 \
  elo --pairs 20
/tmp/mcts-puct-spsa-phase1/m-target/release/minase match report \
  --run-dir data/matches/mcts-puct-spsa-stc-nodes > /tmp/mcts-puct-spsa-phase1/match-report.json
tools/train/zero/.venv/bin/python \
  docs/measurements/mcts-puct-spsa/mcts-puct-spsa-stc-nodes/analyze_iolog.py \
  --run-dir data/matches/mcts-puct-spsa-stc-nodes \
  --iolog-dir /tmp/mcts-puct-spsa-phase1/iolog \
  --report-json /tmp/mcts-puct-spsa-phase1/match-report.json \
  --out docs/measurements/mcts-puct-spsa/mcts-puct-spsa-stc-nodes/results.json
```

標準出力に記録された基本シードの行は`seed: 20261222001000`であった。

## エンジン

自己対局のため対局ハーネスの候補側と基準側の双方に同じエンジンを指定し、探索の変更を入れる前の基準コミット`46f0f331e3340f3cccbedd8f809f5e8f16f81e9b`（設計書のコミット`M`）の通常のリリースビルドを用いた。
実行ファイル`minase` 3.7.0のSHA-256は`db93926648ed73fec784b0a6a372b4935bec06187f4ffac66e01374b7f7066d5`であり、起動引数`--protocol usi --search mcts`でモンテカルロ木探索（MCTS）を選択した。

ネットには、[2回目の強化学習の系列](../../training/alphazero-rl-2/README.md)のサイクル100の重みに対し、そこまでの学習量と同量の追加学習を行った`/mnt/synology_nas/minase/alphazero/experiments/rl2-c100-extra/run-3/train/model.onnx`を両側に指定した。
実行ディレクトリの`manifest.json`に記録された両側の`network_sha256`は、いずれも`55d7be4daa5c6e4a04fb3307bb05dc234cdfe131bcbe49ef26dee36827e2b6f7`である。
規則には対局サイトlishogiの中将棋の規則に対応する規則セット`lishogi`（正規化後の規則コードは`L1,L2,P0,P3,R1,E1,E3`）を指定した。
また、両エンジンにはネットの価値を評価値へ換算する尺度`NnCpPerLogit=1072.6529541015625`と1回の推論に送る局面数の上限`NnBatchSize=16`を指定し、対局ハーネスからは評価値による投了を防ぐ上限値`ResignValue=99999`を送った。
ワーカー数と探索木の容量はエンジンの既定値である`Threads=1`と`USI_Hash=256`（256 MiB）とし、対局を始める前に同じ`NnBatchSize=16`でNVIDIAの推論ランタイムTensorRTのエンジンキャッシュを生成してから測定した。

## 環境

測定は開発と測定を兼ねる作業機`whitebase`で実行した。
CPUは物理20コア、論理20コアのIntel Core Ultra 7 265KF、物理メモリは33,218,715,648バイト（約30.9 GiB）、GPUはVRAM 8 GBのNVIDIA GeForce RTX 3060 Ti 1枚である。
同時対局数は`--concurrency 2`とし、他の対局測定、学習、およびGPUを使う計算をすべて止めたうえで、`compute`によるメモリ制限を課して走らせた。

## 結果

1局ごとに勝ちを1点、引き分けを0.5点、負けを0点とし、候補側から見た1ペア2局の合計得点（0、0.5、1、1.5、2点の5段階）ごとのペア数をペンタノミアル度数と呼ぶ。
20ペア40局の対局結果と資源消費を、実行ディレクトリの`manifest.json`、`summary.json`、`pairs/`、`minase match report`の出力、および[results.json](mcts-puct-spsa-stc-nodes/results.json)から次の表にまとめる。

| 項目 | 値 |
|---|---|
| 総ペア数と有効ペア数 | 20ペア中17ペア有効、破棄3ペア |
| ペンタノミアル度数 `[0, 0.5, 1, 1.5, 2]` | `[1, 5, 5, 5, 1]` |
| Elo差と95%信頼区間 | `0.00` Elo（`[-86.73, +86.73]` Elo） |
| 得点が1点以外のペア数 | 17有効ペア中12ペア（時間切れを含む2ペアを除くと15ペア中10ペア） |
| 40局の終局内訳 | 反復による引き分け18局、審判による勝ちの裁定（`adjudicated_win`）17局、手数上限4,096手による打ち切り3局、時間切れ2局 |
| 異常件数（`engine_failures`） | 不正着手`illegal_moves=0`、クラッシュ`crashes=0`、応答タイムアウト`timeouts=0`、時間切れ`time_forfeits=2`、拒否着手`rejected_moves=0` |
| 1局あたりの最大常駐メモリ | 3,333,697,536バイト（同時2局の保守的上限は2倍の6,667,395,072バイト） |
| 累計の経過時間（`active_wall_time_ns`） | 3,768.62秒（`3,768,620,652,765`ナノ秒、毎時16.24有効ペア） |

ペア7、ペア8、およびペア18の3ペアを破棄したのは、いずれも片方の対局が既定の手数上限（`--max-ply`の4,096手）に達して打ち切られたためであり、エンジンの異常によるものではない。
一方、時間切れ（`time_forfeits`）の2局は、ペア12の第1局では基準側が後手番の3,369手目、ペア14の第2局では基準側が先手番の602手目で発生した。
対局記録と`--io-log`のファイル名に記録したナノ秒単位の起動時刻を突き合わせたところ、ペア12の第1局では残り時間182.00ミリ秒に対して71回のシミュレーションに実測213.75ミリ秒（エンジンの報告では`time 205`ミリ秒）を要していた。
ペア14の第2局でも、残り時間182.13ミリ秒に対して根の1回だけの評価に実測203.31ミリ秒（エンジンの報告では`time 201`ミリ秒）を要していた。
どちらの時点でも、並行して動くもう一方の対局ワーカーで直前の対局を終えた2つのエンジンプロセス（各約1.6 GiBのCUDAおよびTensorRTのコンテキストを保持）が1.1〜1.4秒前に終了してGPUのコンテキストを解放しており、単一のGPU上でのコンテキスト解放に伴う約200ミリ秒の推論待ちが、初期の持ち時間を使い切って1手ごとの加算時間だけで指し継ぐ段階の残り時間を超えたことが原因である。
なお、後続フェーズで行う同時摂動確率近似（SPSA）による係数調整の本番セッションは、時計を使わず1手のシミュレーション回数を`--each nodes=N`で固定して行うため、この時間切れの影響を受けない。

時間切れで終わった2局を除き、正常に終了した38局の計60,071手番は、すべて欠落なく`--io-log`のセッションと1対1に照合できた。
各手番について、`info string`で始まる説明行を除いた最後の`nodes`の報告値をシミュレーション回数として集計し、あわせて長い持ち時間の条件（各60秒に1手0.2秒加算）に相当する診断用の回数`round(2.5 × N)`を求めた結果を次の表に示す。

| 統計量 | 1手あたりのシミュレーション回数 |
|---|---:|
| 集計した手番数（正常に終了した38局） | 60,071 |
| 平均 | 799.0 |
| 最小 | 1 |
| 10%点 | 505.0 |
| 25%点 | 617.0 |
| 中央値（50%点） | 764.0 |
| 75%点 | 929.0 |
| 90%点 | 1,054.0 |
| 最大 | 15,462 |
| 四捨五入した中央値 `N` | 764 |
| 長い持ち時間相当の診断回数 `round(2.5 × N)` | 1,910 |

40局のうち引き分けは18局にとどまり、設計書が定める「40局すべてが引き分けなら以後のフェーズへ進まず報告する」という停止条件には該当しなかった。
また、有効17ペアのうち12ペア（時間切れの2ペアを除いても15ペア中10ペア）でペア得点が1点以外となっており、同じネットどうしの対局でも勝敗の差が十分に現れている。

## 結論

停止条件に該当せず勝敗の差も確認できたため、1手あたりのシミュレーション回数の固定値を`N = 764`、長い持ち時間相当の診断回数を`1,910`と確定し、正常に終了した38局の60,071手番を標本としてフェーズ1後半の実装前の診断へ進む。
