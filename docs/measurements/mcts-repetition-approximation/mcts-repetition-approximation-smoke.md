# MCTSの反復の近似を証明として扱わない変更のスモークテスト

## 目的

非劣性の段階ゲートに先立ち、[設計書](../../plans/archived/mcts-repetition-approximation.md)の実装コミットを着手前の`master`と短時間対局（short time control、以下STC）と同じ条件の4ペア8局で対局させ、クラッシュ、応答タイムアウト、不正着手、拒否着手、および時間切れが発生しないことと、引き分けに偏らず勝敗がつくことを確かめる。

## コマンドライン

リポジトリの最上位ディレクトリで推論用の環境変数を読み込んだうえで、次のコマンドを実行した。

```console
source tools/train/zero/env.sh
export XDG_CACHE_HOME=/home/stepney141/.cache
compute data/worktrees/mcts-repetition-approximation/target/release/minase match run \
  --run-dir data/matches/mcts-repetition-approximation-smoke --seed 20261221000000 \
  --candidate commit:a2bb38566576215210c8d9178efac9120658c8b0 \
  --baseline commit:4f78abe3a9d8cdceeda8f279a98884507f775097 \
  --candidate-args "--search mcts" --baseline-args "--search mcts" \
  --candidate-option NnModel=/home/stepney141/board-games/minase/data/nets/rl1-cycle-0032-u8f16.onnx \
  --candidate-option NnCpPerLogit=1072.6529541015625 \
  --candidate-option NnBatchSize=16 \
  --baseline-option NnModel=/home/stepney141/board-games/minase/data/nets/rl1-cycle-0032-u8f16.onnx \
  --baseline-option NnCpPerLogit=1072.6529541015625 \
  --baseline-option NnBatchSize=16 \
  --rules JCSA --each time=10000+100 --concurrency 2 elo --pairs 4
```

乱数シードには、開始手順の重複を避けるため後続のSTCの基本シード`20261221001000`から1,000離した未使用の値`20261221000000`を指定し、標準出力の`seed:`行にも`seed: 20261221000000`と記録された。

## エンジン

候補はブランチ`mcts-repetition-approximation`のコミット`a2bb38566576215210c8d9178efac9120658c8b0`であり、基準はブランチ作成前の`master`のコミット`4f78abe3a9d8cdceeda8f279a98884507f775097`である。
両エンジンともモンテカルロ木探索（Monte Carlo tree search）を指定する`--search mcts`で起動した。
推論にはNVIDIAのTensorRTによる半精度浮動小数点数（FP16）を用い、バッチ幅`NnBatchSize`を16、勝率から評価値への換算尺度`NnCpPerLogit`を1072.6529541015625とした。
評価ネットワークには、1回目の強化学習のサイクル32の重みを現行の入出力形式へ変換した`data/nets/rl1-cycle-0032-u8f16.onnx`を両側へ指定した。
`manifest.json`に記録された両側の`network_sha256`は、いずれも`1c3c0589885b65b38f1fb37bd219b41e552a178d2862f7218b4338816f4c0a37`である。

対局ハーネスには、当該ブランチの作業用ディレクトリでリリースビルドした`minase` 3.7.0を用いた。
規則は日本中将棋連盟の規則セットである`JCSA`（正規化規則列`L0,P0,R1,E0`）、手数上限`max_ply`は4,096手、応答タイムアウトは120秒、思考制限は持ち時間10秒に1手0.1秒加算の`time=10000+100`である。

## 環境

測定は作業機`whitebase`で2026年12月21日8時53分から8時58分にかけて実施した。
計算機のCPUはIntel Core Ultra 7 265KFで物理20コアと論理20コアを備え、物理メモリは33,218,715,648バイト（約30.9 GiB）、GPUはVRAM 8,192 MiBのNVIDIA GeForce RTX 3060 Tiである。
候補と基準のワーカー数`Threads`はいずれも1、探索木の容量上限を設定する`USI_Hash`はいずれも既定の256 MiB、同時対局数は2である。
測定中は他の対局測定、学習プロセス、およびlishogiのBotは稼働していなかった。

## 結果

4ペア8局すべてが有効ペアとして完走した。
1局ごとに勝ちを1点、引き分けを0.5点、負けを0点とし、`minase match report`のJSON出力、`summary.json`、および`pairs/`から集計した値を次の表に示す。

| 項目 | 値 |
|---|---|
| 有効ペア数 | 4 |
| 破棄ペア数 | 0 |
| ペンタノミアル度数（候補のペア得点0、0.5、1、1.5、2点） | `[0, 1, 1, 1, 1]` |
| 候補の得点率 | 62.5%（8局で5.0点） |
| 推定Eloと95%信頼区間 | +88.74 Elo（`[-106.71, +379.62]`） |
| 不正着手（`illegal_moves`） | 0件 |
| クラッシュ（`crashes`） | 0件 |
| 応答タイムアウト（`timeouts`） | 0件 |
| 時間切れ（`time_forfeits`） | 0件 |
| 拒否着手（`rejected_moves`） | 0件 |
| 累計実行時間（`active_wall_time_ns`） | 289,625,776,979ナノ秒（289.6秒） |

全8局の終局事由は、詰みが4局、王駒の捕獲が2局、反復による引き分けが2局であった。
1局あたりの手数は最小411手、中央値473.0手、最大629手であった。
1手あたりの思考時間の最大値は候補が164.4ミリ秒、基準が173.2ミリ秒であった。

## 結論

候補コミット`a2bb3856`は4ペア8局のスモークテストでクラッシュ、応答タイムアウト、不正着手、拒否着手、および時間切れがすべて0件であり、引き分けに偏らず勝敗がつく対局進行を確認できたため、同一条件で非劣性の段階ゲートのSTCへ進む。
