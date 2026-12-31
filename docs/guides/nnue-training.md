# NNUEの学習と診断の手順

本書は、中将棋エンジンminaseの評価関数NNUE（差分更新可能なニューラルネットワーク）を、学習器`minase-trainer`で学習、検査、診断するための標準レシピとローカルでの手順を定める。
学習器は、将棋のNNUE学習器tataraに倣い、ネットの構造ごとにサブコマンドを分けている。
`nnue train layerstack`は、王の位置を使わない入力特徴集合A型を、第1層の出力どうしの積と2段の隠れ層を持つtataraのLayerStackで学ぶ。
`nnue train simple`は、自玉の升ごとに別の重みを引く入力特徴集合HalfKP_vmを、両視点の第1層の出力を連結して隠れ層へ通すtataraのSimpleで学ぶ。

2つのサブコマンドは同じ引数をとり、学習したネットをtataraの形式で書き出す。
ネットの構造と推論の計算式は[NNUEの評価関数の手引き](evaluation-nnue.md)に、学習の目的関数は[NNUEの学習の目的関数](evaluation-nnue-objective.md)にある。
設計判断の記録（ADR、architecture decision record）は`docs/adr/`に、vast.aiでの運用やオプション一覧などのリファレンスは[NNUE学習の応用運用とリファレンス](nnue-training-operations.md)にある。

| したいこと | 読む場所 |
|---|---|
| 学習を実行する | [標準レシピ](#標準レシピ)と[手順](#手順) |
| 学習後に自己対局の結果からA型の駒位置表を補正し、効果を調べる | [駒位置表を補正する手順](nnue-fit-correction.md) |
| vast.aiで教師ファイルを生成する | [vast.aiで教師ファイルを生成する](nnue-training-operations.md#vastaiで教師ファイルを生成する) |
| 世代反復の世代を続けて作る | [連続生成スクリプトで世代を作る](nnue-training-operations.md#連続生成スクリプトで世代を作る) |
| 中断した学習を再開する | [中断した学習を再開する](nnue-training-operations.md#中断した学習を再開する) |
| メモリに収まらない教師データで学習する | [メモリに収まらない教師データで学習する](nnue-training-operations.md#メモリに収まらない教師データで学習する) |
| 学習器のコードを変更した | [学習器を変更したとき](nnue-training-operations.md#学習器を変更したとき) |
| 引数を調べる | [オプション一覧](nnue-training-operations.md#オプション一覧) |
| 標準レシピの根拠を調べる | [標準レシピの設定と根拠](nnue-training-operations.md#標準レシピの設定と根拠) |
| 計算式、保存物の項目、方式の理由を調べる | [詳細の置き場所](nnue-training-operations.md#詳細の置き場所) |

## 前提

- 学習を始める前に、[設計書の型](../plans/README.md)に従って目的と基準コミットを定め、[ROADMAP](../ROADMAP.md)に状態を登録する。
- コマンドは、明記した箇所を除いてリポジトリのルートで実行する。
- 本書の`minase-trainer`は、`cargo build --release -p minase-trainer`でビルドした`target/release/minase-trainer`を指す。

## 標準レシピ

標準レシピv4では、教師を対局単位で訓練用と検証用に分け、訓練用の局面を約4エポック学ぶ。
1エポックは訓練集合をひととおり学ぶ期間であり、superbatchは指定した回数のバッチ更新をまとめる単位である。
1 superbatchを約0.5エポックに設定し、8 superbatchで学習を終える。
学習率は学習の終わりまでに初期値の0.027倍まで余弦の形で下げ、学び終えた最後の重みを棋力測定に送る。

検証は約0.5エポックごとに行い、量子化前の勝率の平均二乗誤差である検証損失を記録する。
検証用の対局は、重みを選ぶためではなく、最後の重みが悪化していないかを見張るために使う。
学習の後に、最後の検証損失が、重みの更新を始めてから測った検証損失の最小値の1.02倍を超えていないことを確かめる（見張りの条件）。
この基準を超えていれば、そのネットは使わずに原因を調べ、検証損失が最小だった時点の重みへ差し替えることはしない。

最後の重みを整数化した後、別の開始局面を使った対局で棋力を判定する。
前の世代のネットで教師を生成して次の世代のネットを学習する世代反復では、`scripts/vast/nnue/generation_chain.py`がこの手順を続けて実行する（[連続生成スクリプトで世代を作る](nnue-training-operations.md#連続生成スクリプトで世代を作る)）。

### 学習するネットの構造

標準レシピが学ぶA型のネットは、A型の入力を受けるLayerStackに、駒と升ごとの点数を足す表PSQT（piece-square table）を並べた構造である。
第1層の幅は256であり、LayerStackの後段とPSQTはどちらも、局面の進行度などに応じて重みの組を切り替える区分を1つだけ持つ。
構造を選んだ理由は[構造のADR](../adr/compose-p-as-a-tatara-layerstack-with-a-psqt-and-halfkp-vm-as-a-simple-network.md)にある。

HalfKP_vmのネットは、`nnue train layerstack`を`nnue train simple`に替え、同じ引数で学ぶ。
ただし、約4エポックという学習の長さはA型で測って決めた値であり、HalfKP_vmでは測っていない。
HalfKP_vmは、自陣の王将の升（王将がなければ太子の升）に応じて第1層の行を選び、両陣営の王将を入力の駒から除いて太子を駒として含める。
Simpleは、両視点の幅256の第1層の出力を連結した512成分を、幅32、幅32、出力1の層へ通す256x2-32-32の構造である。

Simpleの学習器は、tataraの特徴分解と同じく、学習の間だけ王の位置によらない13,392行の仮想行を第1層に足し、書き出しのときに実の行へ畳み込む。
HalfKP_vmの第1層は964,224行あり、幅256ではファイルの中で約494 MBを占める。
HalfKP_vmをバッチ16,384局面で学ぶと、学習器がGPUに確保する配列が約3.94 GiBになり、RTX 3060 Tiで測ったデバイスの使用量の増分は4.26 GBだった。

### 実行コマンド

```sh
# 学習
minase-trainer nnue train layerstack \
  --data <教師...> --rules lishogi --teacher-cp-per-logit <K_t> \
  --output-dir <新規または空のディレクトリ> \
  --lambda 1.0 \
  --batch 16384 --batches-per-superbatch <B> --superbatches 8 \
  --lr-schedule cosine:8:0.027 --validation-superbatches 1 \
  --seed 1 --device cuda --threads 16

# 診断
minase-trainer diag nnue-removal \
  --float <学習の出力>/latest.npz --net <学習の出力>/nnue.bin \
  --data <教師...> --sample 10000 --seed 1 --output <新規の報告.json>
```

#### 入力と規則と勝率尺度

- `--data`には、その世代の教師だけを指定する。
  第n世代の教師は、1億局面に相当する本数kのn倍の教師ファイルである。
  kは世代反復の第1世代の最初の4本から測り、2026年11月の世代反復では43だった（[記録](../measurements/nnue-generation-iteration/nnue-generation-iteration-gen1-training.md)）。
- `--rules`には、教師の生成器と同じ規則セット`lishogi`（対局サイトLishogiに近い対局条件の規則オプションの組）を渡す。
  学習器はすべての教師ファイルのヘッダの規則セットがこれと一致することを確かめ、一致しなければ学習を始めずに止まる。
- `--teacher-cp-per-logit`には、教師の探索値を勝率へ換算する尺度K_tを数値で渡す。
  単位は1ロジットあたりのcp（センチポーン、評価値の単位で歩兵1枚の100分の1）である。
  K_tは第1世代の教師の最初の4本から一度だけ求め、全世代に同じ値を渡す（求め方は[学習データと初期値を用意する](#学習データと初期値を用意する)にある）。

#### 更新回数と学習率の予定

1 superbatchの更新回数Bは、訓練局面数Mと1エポックの更新回数Uから計算する。
floorを整数への切り捨て、ceilを整数への切り上げとすると、U＝floor(M / 16,384)、B＝ceil(U / 2)である。
間引く場合のMには、抽出後の局面数を用いる。
例えば訓練79,458,082局面なら、U＝4,849、B＝2,425となる。

既に使った教師では、同じ教師の`config.json`からMとUを直接読める。
Mは`preprocessing.training_positions`（間引いた場合は`preprocessing.train_subsample.training_positions_after`）にあり、Uは`preprocessing.updates_per_epoch`にある。
初めて使う教師では約5%の対局を検証に充てるため、生成時の適格局面数の95%に訓練局面の抽出率を掛けて見積もり、学習記録の`epochs`で実際の間隔を確認する。

`--superbatches 8`と`--lr-schedule cosine:8:0.027`は、教師の量によらず同じ値を渡す。
これにより、学習の長さと学習率を下げる期間がどちらも8 superbatch（約4エポック）になる。
`--validation-patience`は渡さない。
渡すと、学習率を下げている途中で検証損失が指定した回数だけ連続して最小値を更新しなかった（横ばいまたは悪化した）時点で学習が止まる（なお、指定時は`--superbatches`が`--validation-superbatches`の整数倍でなければ引数検査で拒否される）。

更新に使える局面数が限られる場合は、すべての棋譜から局面を抽出する。
例えば`--train-subsample positions:4:0`は各訓練局面を約1/4の割合で採り、検証対局をすべて残す。
追加で生成する教師は異なるシードの対局から集める。
全局面を使える場合に間引くことの棋力上の利点は未確認である。

#### スレッド数の目安

`--threads`は教師のバッチを組むワーカーの数であり、標準は16とする。
学習器はバッチを組む処理をGPUの更新と並行させるため、学習の速さはバッチの供給とGPUの更新のうち遅いほうで決まる（[ADR](../adr/build-nnue-training-batches-with-resident-ordered-workers.md)）。

| 機械の条件 | 目安と実測 |
|---|---|
| 基準の作業機（RTX 3060 Ti、Core Ultra 7 265KFの20コア） | 4スレッドは供給律速で毎秒約83万局面、8スレッドでGPU更新律速となり毎秒約136万局面、16スレッドでも同じ速さ（[測定記録](../measurements/nnue-trainer-gpu-speedup/nnue-trainer-gpu-speedup-final.md)） |
| 物理コア数が18に満たない機械 | 物理コア数から2を引いた数を使う |
| GPUまたはCPUが基準機より強力な機械 | [学習する](#学習する)の「スレッド数を決める」の手順で16以上から選ぶ |
| vast.aiのRTX 5080とCore Ultra 9 285K（24コア）機 | 16スレッドで毎秒約221万局面、22スレッドで毎秒約281万局面であり、22スレッドでも供給律速だった |
| vast.aiのRTX 5090を載せた生成機 | 実績は32スレッド |

#### 出力の保管と追加診断

学習で出力された`nnue.bin`については、ファイル全体のSHA-256を求め、NASの`/mnt/synology_nas/minase/nnue/nets/`に`<SHA-256の16進数>.bin`の名前で置く。
エンジンにはオプション`EvalFile`でこのファイルを渡し、gitにはコミットしない。
上のコマンド例では診断として駒除去差分だけを示したが、採否の測定の前に[残りの2つの診断](#学習した重みを診断する)も行う。

### 止める条件

| 段階 | 次のときに中止する |
|---|---|
| 学習 | `summary.json`の`status`が`candidate`でない。 |
| 学習の後 | `training.jsonl`の最後のsuperbatchの`validation_loss`が、superbatchが1以上の行の`validation_loss`の最小値の1.02倍を超えている（見張りの条件）。 |
| 診断 | 終了コードが0以外である。 |
| NASへ置いた後 | エンジンに`setoption name RuleSet value lishogi`、`setoption name EvalFile value <NASのネット>`、`isready`を順に送った後の、`bench depth 5`が完走しない。`bench`は、将棋のエンジンとGUIの通信規約USIにminaseが足した独自のコマンドである。 |

### v4方式の背景

v3までは、検証損失が2回続けて最小値を更新しなければ学習を止め、最小だった時点の重みを使っていた。
しかしこの方式では、学習率がほとんど下がらないうちに学習が止まり、止まる時点が検証損失の揺れで決まっていた（[診断の測定](../measurements/adhoc/nnue-early-stop-diagnosis.md)）。

[A型の世代反復](../plans/archived/nnue-generation-iteration.md)の第1世代の教師43本を使った比較では、v4の条件で学んだネットがv3の条件で学んだネットに対して、短時間対局の逐次検定で`H1`（候補が有意に強いという判定）を取った。
棋力差は+21.0 Eloであり、95%信頼区間は+6.6〜+35.5だった（[判定の記録](../measurements/nnue-decay-to-end/nnue-decay-to-end-gen1-stc.md)、[ADR](../adr/train-the-nnue-for-four-epochs-decaying-the-learning-rate-to-the-end-and-export-the-last-network.md)）。

一方、同じ教師を長く学び続けるとネットは弱くなる。
A型を同じ教師ファイル30本で学習したところ、2.83エポック以降は訓練損失が下がり続けても検証損失は悪化し、8.02エポックのネットは2.83エポックのネットに対局で負けた（[測定記録](../measurements/adhoc/tatara-p-generalization.md)）。
このため、学習の長さは約4エポックより延ばさない。

## 手順

次の順に進める。

1. [学習データと初期値を用意する](#学習データと初期値を用意する)
2. [試走する](#試走する)
3. [学習する](#学習する)
4. [結果を確認する](#結果を確認する)
5. [学習した重みを診断する](#学習した重みを診断する)
6. [採否を測定して記録する](#採否を測定して記録する)

### 学習データと初期値を用意する

#### 学習データ

教師データの形式と生成の手順は、NNUEより前の評価関数であるPSTとFMの学習器と共通である。
PSTはNNUEのPSQTと同じく駒と升ごとの点数の表だけからなる評価関数であり、FMは2駒の関係を補う因子分解機である。

[PSTとFMの学習手順](pst-training.md)の2節と3節に従って、minaseの教師データの形式MNSDのファイルを生成し、`--data`に入力順で指定する。
教師の分類（後述）の番号は初出順に付く。
世代反復の教師ファイルをvast.aiで生成するときは、[vast.aiで教師ファイルを生成する](nnue-training-operations.md#vastaiで教師ファイルを生成する)に従う。
MNSDは対局の手順を記録しているため、学習器は開始時に全ファイルの手順を再生して局面を復元し、その所要時間は`config.json`の`preprocessing_seconds`に残る。

#### 初期値とv0のネット

学習器は前の世代のネットを読まず、重みを毎回`--seed`の乱数から初期化する。
LayerStackのPSQTはA型の入力特徴ごとに1行を持ち、手書きの評価関数v0の駒割を出力の換算尺度K_o（後述）で割った値から始める。
そのうち王駒の行と、先獅子の対象の升を表す行は0とする。
王駒は王将と太子であり、先獅子は獅子の取り合いを制限する中将棋の規則である。
その他の初期化の分布は[引数で変えられない固定値](nnue-training-operations.md#引数で変えられない固定値)にある。

第1世代の教師は、v0を表したネット（以下、v0のネット）を`EvalFile`で渡したエンジンで生成する。
v0のネットは次のコマンドで書き出す。

```sh
minase-trainer nnue export-handcrafted --output <新規のパス>
```

v0のネットはA型のLayerStackであり、第1層と後段の重みとバイアスがすべて0で、PSQTにv0の駒割と位置評価を持つ。
後段の寄与がないため、このネットを`EvalFile`で渡すと探索はv0の評価で動く。
書き出しには勝率尺度の引数がなく、整数の出力をcpへ換算する除数`fv_scale`は1に固定する。
K_tはv0のネットが生成した教師から求めるため書き出しの時点では決まっておらず、後段を持たないこのネットは除数を1にしてもv0の評価値を正確に再現するからである。
コマンドは既存のパスを拒否し、書き出した後に読み直して検査してから、パス、`fv_scale`、およびファイル全体のSHA-256を1行ずつ標準出力へ書く。

#### 教師値

`--lambda`は、教師値のうち探索値が占める割合λであり、残りを対局結果が占める。
自己対局を使う標準レシピでは1.0とする。
λは自己対局のデータにだけ適用され、実戦対局のデータでは常に0である。

終盤の比較実験では、残り25枚以下だけλ＝0.75にして追加学習した（[終盤の測定](../measurements/adhoc/tatara-p-generalization.md)）。
`--lambda 0.75`を指定すると全局面に適用される。
また、標準の学習は、同じ対局の先の局面の探索値を割引率で混ぜる先読み教師を使わない。
比較で使うときは、`--lookahead-gamma`と`--lookahead-plies`を同時に指定する。

#### 教師の勝率尺度（`--teacher-cp-per-logit`）

`--teacher-cp-per-logit`は必須の引数であり、K_tを正の有限な数で渡す。
世代反復では、K_tを第1世代の教師の最初の4本から次のコマンドで一度だけ求め、全世代の学習に同じ値を渡す。

```sh
minase-trainer data calibrate --data <第1世代の番号0〜3の教師> --output <新規の較正.json>
```

出力のJSONの`classes`には、教師の分類ごとに1項目が並ぶ。
分類とは、生成コミット、生成に使ったネットのSHA-256、探索の規模、規則セット、由来、および先読みの条件がすべて同じ教師の組である。
第1世代の4本は同じ条件で生成するため、`classes`は1項目になり、その項目の`teacher_cp_per_logit`の値を`--teacher-cp-per-logit`に渡す。

同じ項目の`at_search_bound`が`true`なら、推定値がK_tを推定する範囲（50〜4,000 cp）の端に達しているため、その値を使わない。
連続生成スクリプトも、この場合は止まる。
較正は学習と同じ検証分割で訓練集合を選び、先読み教師を使う比較では先読み教師の引数も学習と揃える。
訓練データの量や間引き方を変える比較でも、すべての学習に同じK_tを渡せば教師値が同じに保たれる。

学習器は、K_tから、ネットの整数の出力をcpへ換算する除数m＝round(8,128÷K_t)と、出力の換算尺度K_o＝8,128÷mを求める。
ここで8,128は後段の出力の量子化の尺度127×64であり、例えばK_t＝679.03 cpならm＝12、K_o＝677.33 cpとなる。
損失は`[σ(K_o y / K_t) − σ(s / K_t)]²`であり、yはネットの実数の出力、sは教師の探索値、σはシグモイド関数である（[ADR](../adr/separate-the-nnue-teacher-win-rate-scale-from-the-output-scale.md)）。

mは、書き出すネットの構造記述に`fv_scale`として書く。
mが1以上の32ビットの整数にならないK_tは、学習を始める前に拒否する。
例えば、K_tが16,256 cpを超えるとmが0になり、換算を定義できない。
使った値は、`config.json`の`preprocessing`の`teacher_cp_per_logit`と、`architecture`の`K_t`、`m`、`K_o`に残る。

### 試走する

本番の前に教師1ファイルを使った短い学習で試走し、前処理、更新、検証、保存が最後まで通ることを確かめる。
`--batches-per-superbatch`を小さくすると、1 superbatchの更新回数を減らして短く試せる。

```sh
for STRUCTURE in layerstack simple; do
  minase-trainer nnue train "$STRUCTURE" \
    --data <1ファイル> --rules <教師の規則セット> --teacher-cp-per-logit <K_t> \
    --lambda 1.0 \
    --batch 16384 --superbatches 1 --batches-per-superbatch 100 \
    --lr-schedule cosine:1:0.027 --validation-superbatches 1 --seed 1 \
    --output-dir "/tmp/nnue-trial-${STRUCTURE}"
done
```

- `--rules`には、教師ファイルのヘッダと同じプリセットの名前（例えば`lishogi`）か、規則オプションを`+`で連結した列を渡す。
- GPUのない機械やCPUの参照実装を試すときは、`--device cpu --threads 2`を加える。

### 学習する

本番では標準レシピのコマンドに全入力を並べ、`--time-limit-hours`で累積時間の上限を決める。
測定機を他の作業と共用するときは、`--threads`を明示して他の作業の分のコアを残す。

#### スレッド数を決める

学習の速さは、教師からバッチを組んで供給する処理とGPUでの更新のうち遅いほうで決まり、供給はスレッド数にほぼ比例して速くなる。
GPUかCPUが基準の作業機より強力な機械では、本番の前にスレッド数を変えながら次の短い学習を走らせ、学習の速さを比べる。
`--threads`には、16から8ずつ増やした値を、物理コア数から2を引いた数を上限として順に渡す。
測る間は、同じ機械のBotや対局の測定を止める（[教訓](../lessons/compare-trainer-speed-with-co-resident-load-stopped-and-gpu-bound-threads.md)）。

```sh
minase-trainer nnue train layerstack \
  --data <教師4ファイル> --rules <教師の規則セット> --teacher-cp-per-logit <K_t> \
  --lambda 1.0 --batch 16384 --superbatches 1 --batches-per-superbatch 2000 \
  --lr-schedule cosine:1:0.027 --validation-superbatches 1 --seed 1 --device cuda \
  --threads <N> --output-dir <新規の出力先>
```

出力先の`training.jsonl`から、`superbatch`が1の行にある`training_positions_per_second`を読み、その最大値の97%以上になる最も小さいスレッド数を本番に使う。
基準の作業機で教師43本を使うと、1つのスレッド数を試す1回の実行に約1.5分（前処理約55秒、学習約24秒、検証2回で約5秒）かかり、16スレッドでは毎秒約136万局面だった。

標準レシピの長さである教師43本、2,890更新×8 superbatchの学習時間は、基準の作業機の16スレッドで次のとおりだった。
LayerStackは約5.7分（学習260秒、検証9回で23秒）だった。
Simpleは約15.7分（学習685秒、検証9回で26秒）だった。

#### 学習の長さと書き出すネット

`--superbatches`と`--batches-per-superbatch`の積が総更新回数である。
標準レシピでは8 superbatchを最後まで学び、最後の重みを書き出す。
`--validation-patience`を指定した場合だけ、検証損失が改善しなくなった時点で早く止まる。

どの更新も`--batch`の局面数ちょうどで行う。
エポックごとに並べ替えた訓練局面のうち、最後に残る`--batch`未満の端数は、そのエポックでは学ばない。
端数だけのバッチで更新すると、勾配が不正確なまま通常の大きさの更新になり、直後の検証損失が跳ねるからである（[測定記録](../measurements/adhoc/nnue-early-stop-diagnosis.md)）。
訓練局面が1バッチに満たない教師は、学習を始める前にエラーになる。
なお、superbatchの境界はエポックの途中に来てもよい。

検証は、学習前、指定した間隔ごと、および予定した最後のsuperbatchで行う。
更新0回の測定は初期値との比較に使い、候補は更新後の重みから選ぶ。

#### 主な調整用オプション

引数の値域と式は[オプション一覧](nnue-training-operations.md#オプション一覧)にある。

- `--lr-schedule`は学習率の予定を指定する。
  余弦の総長Tと指数減衰の半減期hの単位はsuperbatchであり、途中で止まっても減衰期間を縮めない。
- `--validation-superbatches`は検証の間隔を指定する。
  検証1回の時間は検証局面の数に比例し、教師43本（検証4,956,611局面）を16スレッドで評価すると、基準の作業機では約2.6秒、RTX 5080の機械では約1.5秒である。
  検証のバッチも`--threads`のワーカーで組むため、スレッドが少ないと検証の時間も長くなる。

### 結果を確認する

#### 保存物

| ファイル | 内容 |
|---|---|
| `nnue.bin` | 選んだチェックポイントを量子化した、エンジンが読むtatara形式の重みである。 |
| `latest.npz` | 最後に確定した重みと最適化器の状態であり、中断からの再開に使う。 |
| `best.npz` | `--validation-patience`を指定したときに保存する、検証損失が最小になった重みと最適化器の状態であり、駒除去差分の診断に使う。 |
| `summary.json` | 状態、停止理由、実行した更新回数、選択時点と停止時点の検証損失、量子化誤差、および駒除去差分の符号反転の割合を記録する。 |
| `training.jsonl` | 学習前の検証とsuperbatchごとの学習曲線を記録し、1行目は更新0回の検証である。 |
| `config.json` | 引数、構造とK_t、m、K_o（`architecture`）、入力、前処理の結果、および再開の履歴を記録する。 |

#### 確かめること

まず、`summary.json`の`status`が`candidate`であることを確かめる。
`selected_superbatch`が指す`training.jsonl`の行から採用候補のエポック数を読み、`selected_validation_loss`と量子化誤差を記録する。
`completed_steps`は停止までの更新回数であり、検証で早く止まると`planned_steps`より小さくなる。

`summary.json`の`quantization`には、最大`--validation-sample`個の検証局面で、実数の評価と書き出したネットの整数の評価を比べた結果が入る。
ここには差の平均絶対値`mean_absolute_cp`、符号つきの平均`mean_signed_cp`、最大値`max_absolute_cp`、および層ごとの飽和の割合が並ぶ。
飽和の割合は、活性化の前の値が0以下か1以上になった成分の割合である。

飽和の割合の欄名は、LayerStackでは`ft_saturation`、`l1_square_saturation`、`l1_linear_saturation`、`l2_saturation`であり、Simpleでは`ft_saturation`、`l1_saturation`、`l2_saturation`である。
量子化誤差に合否の閾値はなく、棋力は対局で判断する。
誤差が大きい原因を調べるときは、整数化の段を1つずつ適用して、誤差の大きい段を特定する（[教訓](../lessons/check-quantization-scale-against-the-win-rate-scale.md)）。

`summary.json`の`removal_sign`には、同じ検証局面から王駒以外の盤上の駒を1枚ずつ除き、書き出したネットで評価し直した差の符号が、v0の駒価値の差と逆になった除去の割合が入る（[ADR](../adr/drop-the-piece-removal-auxiliary-loss-from-the-nnue-trainer.md)）。
欄は、局面数`positions`、除去の数`removals`、評価を定義できない除去の数`terminal_removal_count`、および反転の集計`reversals`である。
`reversals`の内訳は、件数`count`、対象の数`total`、割合`fraction`、差の平均絶対値`mean_absolute_cp`、および最大値`max_absolute_cp`である。

Simpleでは王将が入力にないため除去せず、王将のない側の最後の太子を除く除去は評価を定義できないため`terminal_removal_count`に数えて集計から除く。
この記録にも閾値はなく、`status`に影響しないが、候補が対局で負けた場合の原因の手がかりにする。

`training.jsonl`では、更新の不足や過学習がないかを点検する。
学習前の行を除くすべての行に訓練損失と学習率の倍率があり、エポック数はすべての行にある。
検証損失は検証を行った行にあり、検証を行わなかった行では`null`になる。
GPUメモリの欄はGPU全体の使用量であり、他のプロセスの確保も含む。
損失は勝率の差の2乗であるため、二値交差エントロピーで学んだ過去の学習の損失とは値を比べられない。

構造に固有の統計は`training.jsonl`の`statistics`にある。
LayerStackでは、PSQTの初期値からの移動量`psqt_movement`がすべての行にある。
検証を行った行には、引き分けを除く局面でネットの出力の符号が勝敗と一致した割合`sign_accuracy`、PSQTを除いた後段の出力の標準偏差`nonlinear_std_cp`、および層ごとの飽和の割合もある。
Simpleでは、層ごとの飽和の割合だけが検証を行った行にある。

#### 失敗と時間切れの扱い

学習器は、`summary.json`の`status`が`candidate`のときだけ終了コード0で終わり、次の場合は終了コード1で終わる。

- 学習を始める前に、引数、入力、または再開の条件を満たさない場合である。
  教師ファイルの規則セットが`--rules`と異なる場合も、これにあたる。
- 予定の更新を終える前に時間の上限に達した場合であり、`status`は`incomplete`になる。
  `nnue.bin`は書き出さず、確定済みの`latest.npz`があれば残すため、[中断した学習を再開する](nnue-training-operations.md#中断した学習を再開する)の手順で続きを学習する（学習前の初回検証も完了していない場合はチェックポイントを作らない）。
  時間切れの実行は候補として使わない。
- 学習の途中か書き出しで処理を続けられなくなった場合であり、`status`は`error`になり、`summary.json`の`reason`に原因が入る。

書き出しの失敗には、量子化した値が格納先の整数型の範囲を超えた場合と、書き出したネットがエンジンの読み込みの検査に通らなかった場合がある。
学習器は範囲を超えた値を切り詰めずに止まるため、`reason`に示された配列の名前と要素の番号から原因を調べる。

### 学習した重みを診断する

採否の測定の前に、評価値の分布、駒除去差分、および合法手の評価差の3つの診断を行う。
3つの診断はLayerStackとSimpleの両方に使える。
[推論専用のA型の直接出力](evaluation-nnue.md#全体の構成)（`Direct`）に使えるのは、評価値の分布と合法手の評価差の診断だけである。
駒除去差分の診断には量子化前の重みも必要であり、現行の学習器で扱えない直接出力には使えない。
いずれの診断もCPUで動き、`--output`に指定した新規のJSONへ報告を書く。
`--output`が既にあれば、何も計算せずに終わる。

入力や統計が条件を満たさなければ、報告を書かずに終了コード1で終わる。
計算どうしの照合に失敗したときだけは、`error`を含む報告を保存してから終了コード1で終わる。
報告の各項目の定義は`crates/minase-trainer/src/diagnostics/`に、診断を設けた経緯は[NNUEの完全代替](../plans/archived/nnue-replacement.md)にある。
評価値の分布と合法手の評価差は、NNUEより前の評価関数PSTとFMを合わせたPST＋FMを基準にし、その重みファイルの形式をMNPTと呼ぶ。

#### 評価値の分布

基準と候補を同じ標本で評価し、散らばりと相関を比べる。

```sh
minase-trainer diag nnue-distribution \
  --pair <比較名> <基準のMNPT> <候補の重みファイル> \
  --data <データ...> --sample <標本数> --seed <シード> \
  --output <報告.json>
```

- 基準には次元32のFMを持つMNPT版4を、候補には量子化した整数のネット（LayerStack、Simple、または直接出力）を指定する。
- 標本は全局面から抽出し、`--sample`は2以上で全局面数以下とする。
- `--pair`は複数回指定でき、すべての組を同じ標本で比べる。
- 報告の`pairs`の`verdict`で、標準偏差の比が0.9以上1.1以下に収まるかをまず確かめる。
- 収まらないときは、盤上の駒数で分けた`by_phase_q`と、基準の評価値の絶対値で分けた`by_baseline_absolute_cp`で、どの帯で散らばりが変わったかを確かめる。

#### 駒除去差分

検証集合の局面から駒を1枚ずつ除いたときの評価の変化を、量子化の前後で比べる。
除く駒は、LayerStackでは王駒以外の駒であり、Simpleでは王将以外の駒である。

```sh
minase-trainer diag nnue-removal \
  --float <出力ディレクトリ>/latest.npz --net <出力ディレクトリ>/nnue.bin \
  --data <データ...> --sample <標本数> --seed <シード> \
  --output <報告.json>
```

- `--sample`は1以上で検証集合の局面数以下とする。
- `--float`と`--net`には、同じ学習で出力されたファイルの組を指定する。
  標準レシピでは`latest.npz`が`nnue.bin`の量子化前のモデルであり、`--validation-patience`を指定して学習した場合は`best.npz`を渡す。
  2つのファイルの構造、第1層の幅、および除数mが一致しなければ、報告を書かずに終わる。
- 報告の`reversals`は、v0の駒割で求めた参照の除去差分と、整数のネットの除去差分とで、符号が反転した件数と割合であり、駒損を有利と評価する傾向の目安になる。
- Simpleでは、王将のない側の最後の太子を除いた局面は静的評価を定義できないため、終局の除去として`terminal_removal_count`に数え、差分の集計から除く。
- 量子化前の評価で、累算値から行を引く一括の計算と、除去後の局面から計算し直した値との差が上限の1e-6 cpを超えると、`error`を含む報告を保存して終了コード1で終わる。その場合は学習器の不具合として調べる。

#### 合法手の評価差

指定した局面のすべての合法手について、着手による評価の変化をNNUEとPST＋FMで比べる。

```sh
minase-trainer diag nnue-moves \
  --net <出力ディレクトリ>/nnue.bin --base <PST＋FMの重み> \
  --positions <局面のMNSD> --output <報告.json>
```

- `--base`には、次元32のFMを持つMNPT版4を与える。
- `--positions`には、ヘッダの規則セットが`lishogi`（`lion-counter:unconditional-non-lion+kirin-promotion-recapture+promotion:standard+lance-last-rank-rescue+repetition:fourfold-draw+exhaustion:immediate-bare-king+royal-capture-only`）と同じ規則であるMNSDを指定し、由来が合成のMNSDも指定できる。
- 終局する着手は静的評価に渡さず、終局として`terminal_count`に数え、差分の集計から除く。
- 片方のモデルにしかない合法手があると、`error`を含む報告を保存して終了コード1で終わる。その場合は規則か局面の復元の不一致として調べる。

### 採否を測定して記録する

まず、候補のネットをNASに`<SHA-256の16進数>.bin`の名前で置く。
対局の実行器`minase match run`で、候補と基準の両方に同じコミットを指定し、候補に`--candidate-option EvalFile=<候補のネット>`、基準に`--baseline-option EvalFile=<基準のネット>`を渡して、[段階ゲート](sprt.md#機能採否の段階ゲートstcとltc)で採否を決める。
この測定のためにコミットを作る必要はない。

基準には候補と比べたいネットを渡し、標準のネットは[NNUEの評価関数の手引き](evaluation-nnue.md)に記している。
構造や大きさの違うネットを比べるときや、対局に使う機械でほかの処理がCPUを使っていて時間制御の対局を始められないときは、段階ゲートの前に1手のノード数を固定して対局し、同じ探索量での強さを確かめられる（[探索量をそろえた診断](sprt.md#探索量をそろえた診断固定ノード数)）。
固定ノード対局の診断は採否の根拠にしない。
また、検証損失、符号一致率、および診断の値の改善だけを、棋力が向上した根拠にしない。

結果は`docs/measurements/<設計書名>/<実験名>-training.md`にまとめ、どの設計書も計画していなければ`adhoc/`に置く。
記録には、学習器のコミット、コマンドライン全体、入力のパスと記録数、重みのファイル全体のSHA-256（NASのファイル名と同じ値）、停止理由、`summary.json`の量子化誤差、および診断の要点を書く。

## 応用運用とリファレンス

vast.aiを使った教師生成、世代反復の自動化、中断した学習の再開、外部メモリでの大規模学習、学習器変更時の検査と計測、オプション一覧、および標準レシピの根拠は、[NNUE学習の応用運用とリファレンス](nnue-training-operations.md)にまとめている。
以下に主な項目と参照先を示す。

### vast.aiで教師ファイルを生成する

vast.aiの中断可能インスタンスを最低入札額で借り、作業機の制御スクリプト`scripts/vast/nnue/teacher_generation.py`で塊を60秒おきに回収しながら教師ファイルを生成する。
起動コマンド、シードの照合、間引き設定の扱い、安全な停止と再開の手順は、[vast.aiで教師ファイルを生成する](nnue-training-operations.md#vastaiで教師ファイルを生成する)にある。

### 連続生成スクリプトで世代を作る

連続生成スクリプト`scripts/vast/nnue/generation_chain.py`は、世代ごとの教師生成、検査、学習、駒除去差分の診断、ネットの保管、および`bench`による動作確認を続けて実行する。
標準レシピv4での引数、コミットの指定方法、および学習機を借りて実行する手順は、[連続生成スクリプトで世代を作る](nnue-training-operations.md#連続生成スクリプトで世代を作る)にある。

### メモリに収まらない教師データで学習する

全局面をメモリに保持できない規模の教師データでは、`--buckets`を2以上にして一時ファイルへ書き出し、bucket単位で読み込んで一様に並べ替える。
`--buckets`と`--bucket-positions`の計算式、`--scratch-dir`の容量基準、および異常終了後の一時ファイルの後始末は、[メモリに収まらない教師データで学習する](nnue-training-operations.md#メモリに収まらない教師データで学習する)にある。

### 学習器を変更したとき

学習器のコードを変更したら、GPUなしの検査、GPUありの等価性検査とテスト、および学習器の速度に関わる変更をしたときの`nnue bench-step`による1更新の所要時間計測を行う。
CIで実行するCUDAライブラリ不在環境の検査を含む手順の詳細は、[学習器を変更したとき](nnue-training-operations.md#学習器を変更したとき)にある。

### 標準レシピの設定と根拠

標準レシピv4で採用した教師の量、リプレイバッファ、λ、ネット構成、最適化手法、学習率、学習の長さ、検証条件などの設定値と、先行実装の調査や実測に基づく根拠は、[標準レシピの設定と根拠](nnue-training-operations.md#標準レシピの設定と根拠)の一覧表にまとめている。
オプションの定義箇所や引数で変えられない固定値も、[オプション一覧](nnue-training-operations.md#オプション一覧)と[詳細の置き場所](nnue-training-operations.md#詳細の置き場所)から参照できる。
