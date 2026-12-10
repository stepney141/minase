# フェーズ0：30巻JCSA教師を用いた標準レシピv4の切り分け測定

## 目的

本章の目的は、[設計書](../../plans/archived/nnue-loss-and-layerstack-revision.md)のフェーズ0として、標準ネット`Gen3`において駒得で優勢な局面の寄せや終局までの近さを評価する力が弱い原因を、教師データの違いと学習構成の違いとに切り分けることである。
標準ネット`Gen3`とは、第1層出力の要素積、位置点数表（Piece-Square Table、以下`PSQT`）、および3層の全結合後段からなる`LayerStack`構造を、`lishogi`規則（裸玉負けを含む規則コード組）の教師129巻で学んだ現行の第3世代ネットを指す。
この原因を切り分けるため、2026年11月19日の[回復実験監査](../../audits/tatara-p-repair-2026-11-19.md)において日本中将棋連盟の標準規則`JCSA`の教師30巻（1巻あたり約7,500局を収めたファイル）を途中約3.93エポック学んだネット`new-25`、同じ30巻教師を標準レシピv4で新たに4.00エポック学んだネット`phase0-jcsa30-v4`、および129巻教師の標準ネット`Gen3`を比較する。
ここで標準レシピv4とは、約4エポック相当の8検証単位（以下`superbatch`）にわたり学習率を初期値から0.027倍まで余弦減衰させ、末端の重みを書き出す学習規約である。
静的評価の診断には[第3世代の比較監査](../../audits/gen3-network-against-v2-6-0-2026-12-06.md)と同じ優勢局面の固定集合と重回帰指標を用い、得られた結果をフェーズ1以降の改良方針の判断材料とする。

## コマンドライン

測定では、比較用の既存チェックポイントの形式変換、新規ネットの学習、および3つのネットに対する静的評価の重回帰を順に実行した。
まず`new-25`（`data/tatara-p-repair-20261119/new-25/nnue.bin`）は入力特徴集合の旧名称`P`をヘッダに持つため、重みと構造を変えずに特徴名称と検査和だけを2026年11月25日以降の現行名称`A`へ改めた`data/nnue-loss-and-layerstack-revision/phase0-new25-a.bin`を作成した。
この変換後のファイルのSHA-256検査和は`a66190f8b833386c7dfd871fe227a2dbdede62bc14e7a43aa92e8e1c2fa22850`である。

次に、`JCSA`規則セットの30巻教師を用い、`new-25`と同じ教師勝率尺度`K_t = 679.0293 cp`のもとで標準レシピv4による学習を実行した。
ここで単位`cp`は歩兵1枚の100分の1を表すセンチポーンであり、`K_t`は教師の探索値を勝率へ変換する際の1ロジットあたりの尺度を指す。
学習器はこの`K_t`から整数出力の除数`m = 12`（出力尺度`K_o = 8,128 ÷ 12 = 677.3333 cp`）を定め、`--data`には`book-00.mnsd`から`book-29.mnsd`までの全30巻を昇順に渡した。
訓練79,458,082局面とバッチ規模16,384に基づき、1`superbatch`が約0.5エポックとなるよう`--batches-per-superbatch`を2,425に設定した。

```console
systemd-run --user --scope -p MemoryMax=20G -p MemorySwapMax=0 \
  data/worktrees/nnue-loss-and-layerstack-revision/target/release/minase-trainer nnue train layerstack \
  --data data/tatara-p-repair-20261119/books/book-00.mnsd ... data/tatara-p-repair-20261119/books/book-29.mnsd \
  --rules JCSA --teacher-cp-per-logit 679.0293 --buckets 1 --lambda 1.0 \
  --batch 16384 --batches-per-superbatch 2425 --superbatches 8 \
  --lr-schedule cosine:8:0.027 --validation-superbatches 1 \
  --seed 2026120701 --device cuda --threads 16 \
  --output-dir data/nnue-loss-and-layerstack-revision/phase0-jcsa30-v4
```

学習後、`static_regression.py`（[付随ディレクトリ](nnue-loss-and-layerstack-revision-phase0-jcsa30/)）を用いて3つのネットの静的評価を重回帰した。
基準の`Gen3`には公開標準ネット（`/mnt/synology_nas/minase/nnue/nets/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin`）と規則`lishogi`を、`new-25`と`phase0-jcsa30-v4`には規則`JCSA`を渡した。

```console
python3 docs/measurements/nnue-loss-and-layerstack-revision/nnue-loss-and-layerstack-revision-phase0-jcsa30/static_regression.py \
  --binary data/worktrees/nnue-loss-and-layerstack-revision/target/release/minase \
  --rules JCSA \
  --eval-file data/nnue-loss-and-layerstack-revision/phase0-jcsa30-v4/nnue.bin
```

## 環境

本章では、実行した計算機環境、使用バイナリ、および入出力データの条件を示す。
計算は作業機（Intel Core Ultra 7 265KF、RAM 30 GiB、NVIDIA GeForce RTX 3060 Ti、Linux）上で2026年12月10日に実行し、開始前に進行中の対局測定やGPU計算プロセスがないことを確認した。
バイナリには、作業用ブランチ`nnue-loss-and-layerstack-revision`のコミット`7d1e0e27`からビルドした`minase-trainer`と`minase`を用いた。
前者のSHA-256検査和は`f5e4d4d55ce17cf5486123390aa154474c7934332b594b040ca3105bcd943b4a`、後者のSHA-256検査和は`b0048c6b1e10b9b1c0376c074cea1dc2892c6c8f4c0e0487c21dc3afcafff88f`である。

教師集合である`data/tatara-p-repair-20261119/books/book-00.mnsd`〜`book-29.mnsd`の30巻は、学習器の前処理により訓練79,458,082局面と検証4,153,303局面に分割された。
学習器は8回の`superbatch`（計19,400更新、4.0008エポック）で終了し、`summary.json`は健全性検査の通過を表す`status: "candidate"`を記録した。
学習後の`nnue.bin`（SHA-256 `3d456c9a5cf227c9d3fcb26472e96f2994c0656fa3e7e3f6c1f588ad6514e679`）はネットワーク接続ストレージ（NAS）へ保管したうえで、将棋エンジン通信手順Universal Shogi Interface（以下USI）の`bench depth 5`を実行し、15局面を計38,951ノード探索して異常が0件であることを確認した。

## 結果

### 学習と検証の推移

`phase0-jcsa30-v4`の前処理には42.9秒、学習と検証には289.8秒（合計332.7秒）を要した。
検証損失は更新前の`0.018834`から最後の第8`superbatch`まで単調に低下し、最終検証損失と最小検証損失はいずれも`0.001759`（比`last_val_loss / min_val_loss = 1.0000`）であった。
書き出した整数ネットについて10,000局面の標本で実数推論との差を調べると、平均絶対誤差は15.90 cp、最大絶対誤差は105.76 cpであった。
さらに盤上の駒を1枚ずつ除いて評価値変化の符号を確かめる診断では、手書き評価`v0`の駒割と符号が逆転する割合が0.4719%（560,259件中2,644件）であった。
以上のとおり、学習は最終`superbatch`まで過学習や発散なく収束し、整数化および駒除去時の挙動にも異常は見られなかった。

### 優勢局面の静的評価回帰

[第3世代の比較監査](../../audits/gen3-network-against-v2-6-0-2026-12-06.md)と同じ固定局面集`positions.json`（全12,127局面）から、駒得差が`lead >= 3,000 cp`かつ`teacher-like-values.json`で種別が`cp`である4,366局面、および`lead >= 3,000 cp`の全4,621局面を抽出し、静的評価の重回帰を行った。
説明変数`[1, lead, own_near, enemy_near, plies_to_end]`に対して総評価値`eval`、線形の`PSQT`項`psqt / fv_scale`、および後段の非線形項`dense / fv_scale`を最小二乗法で回帰した。
下表では、総評価値の駒得差`lead`に対する回帰係数`per_material`で各係数を割り、相手玉の近傍3升以内にある攻め駒1枚あたりの寄与`near`、その内訳である線形成分`L`と非線形成分`N`、および終局までの残り手数が10手減ることによる寄与`10ply`を示す。

| 対象ネット（n = 4,366、`lead >= 3,000 cp`の`cp`局面） | 平均評価値（cp） | `per_material` | `near`（cp） | `L`（cp） | `N`（cp） | `10ply`（cp） | 決定係数 `R^2` |
|---|---:|---:|---:|---:|---:|---:|---:|
| `Gen3`（129巻`lishogi`、標準レシピv4、`K_t=733.12, m=11`） | +7,008.85 | 1.1795 | +50.32 | +25.04 | +25.28 | +55.08 | 0.9331 |
| `new-25`（30巻`JCSA`、3.93エポック、`K_t=679.03, m=12`） | +8,804.34 | 1.3334 | +41.46 | +45.72 | −4.26 | +85.86 | 0.8946 |
| `phase0-jcsa30-v4`（30巻`JCSA`、標準レシピv4、`K_t=679.03, m=12`） | +8,825.30 | 1.3197 | +54.74 | +33.57 | +21.17 | +78.31 | 0.8970 |

参考として`lead >= 3,000 cp`の全4,621局面で計測すると、`Gen3`は`near = +51.69`および`10ply = +58.49`、`new-25`は`near = +25.69`および`10ply = +87.34`、`phase0-jcsa30-v4`は`near = +38.37`および`10ply = +79.56`であった。
したがって、`phase0-jcsa30-v4`は`new-25`に比べて後段の非線形成分`N`を正側へ回復させたものの、`near`全体としては`Gen3`とほぼ同じ低い水準にとどまった。

## 結論

同じ30巻`JCSA`教師を標準レシピv4で学んだ`phase0-jcsa30-v4`でも相手玉の近傍の寄せを表す`near`は低く、この弱さの原因は30巻教師から129巻教師への変更ではなく、学習損失、勝率尺度、および`LayerStack`の構造側にあることが切り分けられた。
`phase0-jcsa30-v4`の平均評価値（+8,825.30 cp）と`10ply`（+78.31 cp）は`new-25`に近く`Gen3`を上回ったが、4,366局面の`near`は+54.74 cp（線形`L = +33.57`、非線形`N = +21.17`）にとどまり、`Gen3`の+50.32 cpと大差がなかった。
また、標準レシピv4で学習率を最後まで減衰させることで`new-25`の負の非線形成分（`N = −4.26`）は正側へ戻ったものの、`lead >= 3,000 cp`の全4,621局面における`near`（`phase0-jcsa30-v4`で+38.37 cp、`Gen3`で+51.69 cp）は旧公開版`v2.6.0`の+148.54 cpに大きく及ばない。
この切り分けにより、現行の129巻教師の上で損失関数、教師勝率尺度、および第1層以降の`LayerStack`構造を順に検証する設計書の前提が確認されたため、計画どおりフェーズ1へ進む。
