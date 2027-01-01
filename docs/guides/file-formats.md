# ファイル形式の一覧

本書は、minaseのコード（`crates/`の各クレートおよび`apps/desktop/src-tauri`）がディスクに読み書きするファイル形式を一覧にする。
各形式のバイト配置と欄の仕様は、その形式を書き出すモジュールのdocコメントにあり、本書は形式ごとにその場所を示すだけである。
仕様をdocコメントに置くのは、形式を変えるコミットで仕様も同時に直せるようにするためである。
形式を追加、変更、または廃止するコミットでは、本書の該当行も同じコミットで直す。

## 掲載の範囲と表の読み方

形式一覧の各表は、次の規則で形式を整理している。

- **行の単位**：ディスク上のスキーマ（バイト配置または欄の構成）ごとに1行とする。同じスキーマを持つ複数のファイルは1行にまとめ、同じファイル名でもスキーマが違えば別の行にする。
- **掲載の対象外**：テストだけが使うファイル、標準出力と標準エラー、`scripts/`の補助スクリプトだけが読み書きするファイル、およびビルドした実行ファイルそのもの（`target/match-cache/`にキャッシュするエンジンを含む）は載せない。
- **識別と版**：形式を見分ける手がかりと版を書く。独自のバイナリ形式ではファイル先頭のマジックと版番号、JSONでは版の欄、NPZやtarのような汎用コンテナではコンテナの種類と、あれば中身の種別を示す欄を書き、どれも持たない形式は「なし」とする。
- **実行ファイル名の省略**：`minase`はエンジンと補助ツールの実行ファイル、`minase-trainer`は学習器と診断（`diag`サブコマンド）の実行ファイルである。書き手と読み手の欄では、節の中で実行ファイルが明らかなときは名前を省き、`pst train`のようにサブコマンドから書く。
- **山括弧の表記**：`<MNSD>`や`<番号>`のように山括弧で囲んだ部分は、実際のファイル名や番号に置き換わる。

## 教師データと重み

この節で扱う主な用語と形式の役割は次のとおりである。

- **教師データ**：自己対局や実戦棋譜の局面に、教師の探索値と対局結果を付けた学習用のデータである。
- **検証用データ**：実戦棋譜の手順と対局結果だけを持ち、探索値を持たない診断用のデータである。教師データと同じMNSDで、教師の種類を探索なしとして記録する。
- **重み**：エンジンの評価関数が読む整数の重みと、学習器が受け渡す浮動小数点の重みである。
- **PST、FM、およびNNUE**：PSTは駒の種類と位置ごとの点数表、FMは2駒の組の関係を補う補正、NNUEは差分更新できるニューラルネットの評価関数である。MNPTは、FMを持たない重みをFM節の次元0で、FMを持つ重みを次元32で表す。
- **NPZ**：NumPyの配列を名前つきで収めた無圧縮のZIPである。コンテナとNPYの配置は`crates/minase-trainer/src/nn/npz.rs`にある。

| 形式 | 識別と版 | 書き手 | 読み手 | 仕様 |
|---|---|---|---|---|
| MNSD（教師データと検証用データ） | `MNSD`、版4 | `minase data selfplay generate`、`minase data zero-selfplay`、`minase data lishogi games`、`minase data lishogi validation`、`minase-trainer diag pst-compare` | 学習器、AlphaZero型探索の学習器（拡張モジュール`minase_mnsd_reader`）、診断、`minase data selfplay inspect`、`minase-trainer fm scale --data`、`nnue bench-step` | `crates/minase/src/training/records.rs` |
| NNUEの重み（A型のLayerStack） | 版の番号`0x7AF32F21`と構造記述の文字列（tataraのLayerStackの形式） | `minase-trainer nnue train layerstack`、`nnue export-handcrafted` | エンジン（オプション`EvalFile`）、`minase data selfplay generate`と`data lishogi`（`--eval-file`）、診断 | `crates/minase/src/eval/nnue/network/layer_stack.rs` |
| NNUEの重み（HalfKP_vmのSimple） | 版の番号`0x7AF32F16`と構造記述の文字列（tataraのSimpleの形式） | `minase-trainer nnue train simple` | 同上 | `crates/minase/src/eval/nnue/network/simple.rs` |
| NNUEの重み（A型の直接出力） | 先頭4バイト`DSA1` | [旧系列の重みを変換するスクリプト](../measurements/direct-screlu-evaluation/direct-screlu-evaluation-compatibility/convert.py) | エンジン（オプション`EvalFile`）、`minase data selfplay generate`と`data lishogi`（`--eval-file`）、`diag nnue-distribution`、`diag nnue-moves` | `crates/minase/src/eval/nnue/network/direct.rs` |
| MNPT（PSTの重みとFMの補正） | `MNPT`、版4 | `minase-trainer pst train`、`fm train`、`joint train`、`fm quarter`、`fm scale` | エンジン、学習器、診断 | `crates/minase/src/eval/pst/format.rs` |
| PSTの浮動小数点の重み`pst-float.npz`（2配列） | NPZ、版なし | `minase-trainer pst train` | `joint train --pst-init`、`diag pst-compare` | `crates/minase-trainer/src/pst/npz.rs` |
| FMの浮動小数点の重み`fm-float.npz`（3配列） | NPZ、版なし | `minase-trainer fm train` | `joint train --fm-init` | `crates/minase-trainer/src/fm/npz.rs` |
| 同時学習の浮動小数点の重み`pst-float.npz`（5配列） | NPZ、版なし | `minase-trainer joint train` | `fm scale --float`、`joint train`、`diag pst-compare` | `crates/minase-trainer/src/joint/export.rs` |

### 教師ファイルの構成と識別子

MNSDは1局ごとに開始局面を1回だけ書き、以後は1手ごとに指した手、価値、印、および方策を並べる対局単位の形式であり、読み手は手順を再生して各局面を復元する。
教師の分類と検証集合は、MNSDのヘッダと対局の由来から決まる。
学習器に渡す教師データは付随ファイルを持たない。

`minase data selfplay generate`と`minase data zero-selfplay`は、出力先のディレクトリにMNSDのほか、再開時に照合する生成条件`config.json`、対局番号を固定の局数ごとに区切った塊のMNSDと集計JSON、および排他ロック用の空ファイルを置く。
`selfplay generate`は全塊がそろうと塊を1つの教師ファイル`teacher.mnsd`へ組み直し、学習器にはこのファイルを渡す。

出力先の構成と各ファイルの欄は、`crates/minase/src/bin/minase/selfplay_gen/output.rs`と`crates/minase/src/bin/minase/zero_selfplay/output.rs`のdocコメントにある。

MNSDのヘッダの`network_checksum`は、教師の生成に使った重みの識別子であり、`selfplay generate`では`--eval-file`で読んだNNUEのネットのファイル全体のSHA-256、`zero-selfplay`ではONNXネットのファイル全体のSHA-256、探索なしの検証用データでは全32バイトの0を保存する（[識別子のADR](../adr/identify-nnue-networks-by-the-sha256-of-the-whole-file.md)）。
MNSDとMNPTのヘッダは、規則セットを文字列ではなく、32バイトの規則欄に番号とビットで記録する。
規則欄の先頭4バイトは、対局規則を構成する4つの群（獅子、成り、反復、および駒枯れ）の選択を、それぞれ1から3の番号で表す。
続く5バイト目は7つの修飾規則の採否を1ビットずつ表し、残りの27バイトは0である。
番号とビットの割り当ては`crates/minase/src/binary_rules.rs`のコメントにある。
ヘッダはファイルの作成時に指定した規則セットの文字列そのものを保存しないため、`minase data selfplay inspect`などの読み手は、プリセットで指定して作ったファイルであっても、規則オプションを並べた正準の文字列を表示する。
なお、リポジトリに同梱するMNPTの3ファイル（`crates/minase/nets/`の`pst.bin`、`pst-init.bin`、および`nnue-epoch0-pst.bin`）は版3で作った重みであり、版4への移行時にヘッダの版番号と規則欄だけを書き換えた。
重みの本体と、その本体に対する検査和は変えていない。
LayerStackとSimpleのヘッダは、tataraの形式で版の番号、ネットの構造を表すハッシュ、および構造記述の文字列を持つ。
[直接出力のヘッダ](../../crates/minase/src/eval/nnue/network/direct.rs)には、`DSA1`に続いて第1層の幅、出力の倍率、入力特徴のハッシュと第1層の幅から求めた構造の照合値を記録する。
NNUEの重みの3形式とも、重みの内容を検査するチェックサムはヘッダにない。
重みの取り違えや破損は、ファイル全体のSHA-256を期待値と照合して見つける（[読み込み時に構造を選ぶADR](../adr/select-the-nnue-head-on-load-and-allow-direct-screlu-for-inference.md)）。
なお、2026年11月18日より前に作ったNNUE用の教師ファイルの`network_checksum`は、廃止したMNUE形式のネットのものである。

## 学習器の保存物

学習器`minase-trainer`は、`--output-dir`で指定したディレクトリに、設定、エポックごとの記録、終了報告、およびチェックポイントを書き出す。
チェックポイントは、学習を中断して再開するために保存するモデルと最適化器の状態であり、状態の配列と、進捗と設定を記したJSONの配列`meta`をNPZに収める。
再開時には、`meta`に収めた設定と現在の`config.json`を欄ごとに比べる。

NNUEの学習器が`--buckets`を2以上にしたときに作業ディレクトリへ書く一時ファイル（局面、検証局面、教師の勝率尺度の推定の入力、およびエポックごとのbucket）は、その実行だけが読み書きして終了時に削除する実行専用のファイルである。
保存形式ではないため表には載せない。
配置は`crates/minase-trainer/src/data/spill.rs`のdocコメントにあり、方針は[保存するファイル形式の版は1つにし、実行専用の一時ファイルだけは独自の配置を認める](../adr/keep-one-version-per-saved-format-and-allow-run-private-scratch-files.md)にある。

| 形式 | 識別と版 | 書き手 | 読み手 | 仕様 |
|---|---|---|---|---|
| NNUEのLayerStackのチェックポイント`latest.npz` | NPZ、`meta`の`kind = "layerstack"`、進捗は完了したsuperbatch数 | `nnue train layerstack` | `nnue train layerstack`（終了時の書き出しと`--resume`）、`diag nnue-removal --float` | `crates/minase-trainer/src/nnue/layerstack/checkpoint.rs` |
| NNUEのSimpleのチェックポイント`latest.npz` | NPZ、`meta`の`kind = "simple"`、進捗は完了したsuperbatch数 | `nnue train simple` | `nnue train simple`（終了時の書き出しと`--resume`）、`diag nnue-removal --float` | `crates/minase-trainer/src/nnue/simple/checkpoint.rs` |
| PSTのチェックポイント`latest.npz`、`best.npz` | NPZ、`meta`の`kind = "pst"` | `pst train` | `pst train`（終了時の書き出しと`--resume`） | `crates/minase-trainer/src/pst/checkpoint.rs` |
| FMのチェックポイント`latest.npz`、`best.npz` | NPZ、`meta`の`kind = "fm"` | `fm train` | `fm train`（終了時の書き出しと`--resume`） | `crates/minase-trainer/src/fm/checkpoint.rs` |
| 同時学習のチェックポイント`latest.npz`、`best.npz` | NPZ、`meta`の`kind = "joint"` | `joint train` | `joint train`（終了時の書き出しと`--resume`） | `crates/minase-trainer/src/joint/checkpoint.rs` |
| NNUEの学習の設定`config.json` | なし | `nnue train layerstack`、`nnue train simple` | 同じ命令の`--resume` | `crates/minase-trainer/src/nnue/train/record.rs` |
| PSTの学習の設定`config.json` | なし | `pst train` | `pst train --resume` | `crates/minase-trainer/src/pst/record.rs` |
| FMの学習の設定`config.json` | なし | `fm train` | `fm train --resume` | `crates/minase-trainer/src/fm/record.rs` |
| 同時学習の設定`config.json` | なし | `joint train` | `joint train --resume` | `crates/minase-trainer/src/joint/record.rs` |
| NNUEのsuperbatchの記録`training.jsonl` | なし | `nnue train layerstack`、`nnue train simple` | 同じ命令の`--resume` | `crates/minase-trainer/src/nnue/train/record.rs`の`SuperbatchRecord` |
| PSTのエポックの記録`training.jsonl` | なし | `pst train` | `pst train --resume` | `crates/minase-trainer/src/pst/record.rs`の`EpochRecord` |
| FMのエポックの記録`training.jsonl` | なし | `fm train` | `fm train --resume` | `crates/minase-trainer/src/fm/record.rs`の`EpochRecord` |
| 同時学習のエポックの記録`training.jsonl` | なし | `joint train` | `joint train --resume` | `crates/minase-trainer/src/joint/record.rs`の`EpochRecord` |
| NNUEの終了報告`summary.json` | なし | `nnue train layerstack`、`nnue train simple` | なし | `crates/minase-trainer/src/nnue/train/mod.rs`の`Summary` |
| PSTの終了報告`summary.json` | なし | `pst train` | なし | `crates/minase-trainer/src/pst/record.rs`の`Summary` |
| FMの終了報告`summary.json` | なし | `fm train` | なし | `crates/minase-trainer/src/fm/record.rs`の`Summary` |
| 同時学習の終了報告`summary.json` | なし | `joint train` | なし | `crates/minase-trainer/src/joint/record.rs`の`Summary` |

終了報告は、学習が途中で失敗した場合や、同時学習の開始時の量子化検査に通らなかった場合には、`status`と`reason`を中心とする少数の欄だけを持つ。
欄の構成は同じ`Summary`のdocコメントにある。

## AlphaZero型探索の学習器の保存物

AlphaZero型探索の学習器`minase_zero`（`tools/train/zero/minase_zero/`）は、`init`と`train`の出力先に、チェックポイント、ONNXのネット、および終了報告を書き出す。
ONNXのネットはONNXが形式を定めるため表に載せない。

| 形式 | 識別と版 | 書き手 | 読み手 | 仕様 |
|---|---|---|---|---|
| チェックポイント`checkpoint.pt` | PyTorchの`torch.save`の辞書、版なし | `minase_zero init`、`train` | `minase_zero train`（`--init`と`--resume`）、`fixture-eval` | `tools/train/zero/minase_zero/train.py`のdocstring |
| 終了報告`summary.json` | なし | `minase_zero init`、`train` | なし | `tools/train/zero/minase_zero/train.py`のdocstring |

### 試験用フィクスチャの生成条件

試験用の小さな自己対局のファイル`tools/train/zero/fixtures/zero-selfplay-small.mnsd`は、規則セット`lishogi`で生成したMNSDである。
2026年11月16日に、学習器が`lishogi`のファイルだけを受け付けるようにした変更（[ADR](../adr/archive/read-lishogi-mnsd-into-the-zero-trainer-and-build-control-planes-in-a-rust-extension.md)）にあわせて、コミット`46ce05ff`の生成器で作り直した。

生成に使った条件と内容は次のとおりである。

- **ネット**：`minase_zero init --blocks 1 --channels 8 --seed 20261116`で作った、1ブロック8チャネルのランダム初期化のネットを使った。
- **生成器の引数**：`--nn-backend cpu --seed 20261038 --start-position initial --games 32 --chunk-games 32 --target-positions 100000000 --simulations 32 --resign-threshold 0 --threads 1 --devices 1 --games-per-thread 32`を与えた。出力された`chunk-00000.mnsd`を`tools/train/zero/fixtures/zero-selfplay-small.mnsd`として置いた。
- **規模と内容**：32局、4,401局面で、全局が王手限定の3手以内の勝ちで終わっている。
- **シードの選定理由**：検証集合と訓練の診断の標本が基本シードと対局番号だけで決まるため、基本シードを作り直す前のファイルと同じ20261038にした。

このファイルは版3で生成した。
MNSDの版4への移行時に、ヘッダの先頭40バイトの中にある版番号と規則欄だけを書き換え、対局の記録は生成時のまま残した。

## 取り込み、診断、および重みの変換の報告

| 形式 | 識別と版 | 書き手 | 読み手 | 仕様 |
|---|---|---|---|---|
| lishogiの取り込みの報告（`--report`） | なし | `minase data lishogi games`、`data lishogi openings` | なし | `crates/minase/src/bin/minase/lishogi_import/filter.rs`の`Report` |
| PSTの比較診断の報告`report.json` | なし | `minase-trainer diag pst-compare` | なし | `crates/minase-trainer/src/diagnostics/pst_compare.rs`の`Report` |
| 診断の標本の通し番号`diagnostic-indices-*.npy` | NPY 1.0 | `minase-trainer diag pst-compare` | なし | `crates/minase-trainer/src/diagnostics/pst_sample.rs`の`write_indices` |
| 評価値の分布の診断の報告（`--output`で指定） | なし | `minase-trainer diag nnue-distribution` | なし | `crates/minase-trainer/src/diagnostics/nnue_distribution.rs`の`Report` |
| 駒除去差分の診断の報告（`--output`で指定） | なし | `minase-trainer diag nnue-removal` | なし | `crates/minase-trainer/src/diagnostics/nnue_removal.rs`の`Report` |
| 合法手の評価差の診断の報告（`--output`で指定） | なし | `minase-trainer diag nnue-moves` | なし | `crates/minase-trainer/src/diagnostics/nnue_moves.rs`の`Report` |
| FMの補正を縮める変換の報告`<出力の拡張子を除いた名前>.quarter.json` | なし | `minase-trainer fm quarter` | なし | `crates/minase-trainer/src/fm/convert.rs`の`QuarterReport` |
| FMの倍率を焼き込む変換の報告`<出力の拡張子を除いた名前>.scale.json` | なし | `minase-trainer fm scale` | なし | `crates/minase-trainer/src/fm/convert.rs`の`ScaleReport` |
| 教師の勝率尺度の較正ファイル（`--output`で指定） | `format = "minase-trainer-teacher-calibration"` | `minase-trainer data calibrate` | `pst train`、`fm train`、`joint train`、`diag pst-compare`（`--teacher-cp-per-logit`）。NNUEの学習は較正した値を数値で`--teacher-cp-per-logit`に渡し、このファイルを読まない | `crates/minase-trainer/src/data/calibration.rs` |

## 対局ハーネスとSPSAの実行ディレクトリ

対局ハーネス`minase match run`とSPSA（同時摂動確率近似による探索係数の調整）`minase spsa`は、測定ごとの実行ディレクトリに条件と結果を書き、中断からの再開や集計ではそのファイルを読む。

| 形式 | 識別と版 | 書き手 | 読み手 | 仕様 |
|---|---|---|---|---|
| 対局ハーネスの実行条件`manifest.json` | `format_version = 9` | `minase match run` | `minase match run --resume`、`minase match report` | `crates/minase/src/bin/minase/match_runner/storage.rs` |
| 対局ハーネスの起動の記録`invocations.json` | なし | `minase match run` | `minase match run --resume`、`minase match report` | `crates/minase/src/bin/minase/match_runner/storage.rs` |
| 対局ハーネスの累計実行時間`summary.json` | なし | `minase match run` | `minase match run --resume`、`minase match report` | `crates/minase/src/bin/minase/match_runner/storage.rs` |
| 対局ハーネスのペアの記録`pairs/<番号>.json` | なし | `minase match run` | `minase match run --resume`、`minase match report` | `crates/minase/src/harness/records/mod.rs` |
| SPSAの実行条件`manifest.json` | なし | `minase spsa` | `minase spsa --resume`、`minase spsa apply` | `crates/minase/src/bin/minase/spsa_runner/storage.rs` |
| SPSAの起動の記録`invocations.json` | なし | `minase spsa` | `minase spsa --resume` | `crates/minase/src/bin/minase/spsa_runner/storage.rs` |
| SPSAの反復の記録`iterations/<番号>.json` | なし | `minase spsa` | `minase spsa --resume`、`minase spsa apply` | `crates/minase/src/bin/minase/spsa_runner/storage.rs` |
| 対局用バイナリの検査和`target/match-cache/<キー>/minase.sha256` | なし | `minase match run`、`minase spsa` | 同じコマンド | `crates/minase/src/harness/commit.rs` |
| コミットを展開する一時アーカイブ`target/match-cache/.source-*.tar` | tar | `minase match run`、`minase spsa` | 同じコマンド | `crates/minase/src/harness/commit.rs` |
| 排他ロック用の空ファイル`.match_runner.lock`、`.build.lock` | なし | `minase match run`、`minase spsa` | 同じコマンド、`minase match report`、および`minase spsa apply`がロックを取るだけで、内容は読まない | `crates/minase/src/harness/storage.rs`、`crates/minase/src/harness/commit.rs` |

## テキストの入力と出力

| 形式 | 識別と版 | 書き手 | 読み手 | 仕様 |
|---|---|---|---|---|
| 開始局面一覧 | なし | `minase data lishogi openings` | `minase data selfplay generate --openings` | `crates/minase/src/bin/minase/lishogi_import/mod.rs` |
| lishogiの棋譜のNDJSON | なし | lishogiのAPI（`scripts/lishogi/fetch_lishogi_games.py`が保存する） | `minase data lishogi games`、`data lishogi openings` | `crates/minase/src/bin/minase/lishogi_import/input.rs` |
| SPSAの係数ファイル | なし | 利用者が用意する（`minase spsa params`が行を標準出力へ書く） | `minase spsa` | `crates/minase/src/bin/minase/spsa_runner/params.rs` |
| SPSAが既定値を書き戻すマクロ`parameters!` | なし | `minase spsa apply` | `minase spsa apply` | `crates/minase/src/bin/minase/spsa_runner/apply.rs` |
| エンジンの入出力の記録（`--io-log`） | なし | `minase --io-log` | なし | `crates/minase/src/bin/minase/io_log.rs` |

## AlphaZero型探索のネットの照合

ネット入力の符号化と方策ラベルをPythonの学習器と照合する固定局面集と、ネットの出力をPyTorch、ONNX Runtime、およびTensorRTの間で照合するための推論結果である。
照合の手順は[ネットの出力の照合の手引き](alphazero-network-check.md)にある。
ONNXネット本体とTensorRTエンジンのキャッシュは、ONNXとONNX Runtimeが形式を定めるため載せない。

| 形式 | 識別と版 | 書き手 | 読み手 | 仕様 |
|---|---|---|---|---|
| 固定局面集`crates/minase/tests/fixtures/nn-positions.jsonl` | なし | USIの独自コマンド[`nn-fixture`](usi-commands.md#nn-fixture) | minaseのテスト、学習器の`fixture-eval`、学習器の試験 | `crates/minase/src/diagnostics/nn_fixture.rs` |
| 固定局面集の推論の結果（出力先を指定） | なし | USIの独自コマンド[`nn-eval`](usi-commands.md#nn-eval)、学習器の`fixture-eval` | `tools/train/zero/nn_compare.py` | `crates/minase/src/diagnostics/nn_eval.rs` |

## 学習の系列の記録

学習の系列のディレクトリ`docs/training/<系列名>/`に置く、系列の定義と進捗図の元になる値である。
置き場の規則は[学習の系列の記録](../training/README.md)にある。

道具`tools/train/progress/series_progress.py`の`collect`が、系列の定義と引数で渡した強化学習実行器の系列記録を読んで3つのCSVを書く。
`plot`はこれら3つのCSVだけを読んで進捗図`progress.png`を書く。
進捗図はPNGが形式を定めるため表に載せない。

`collect`が読む各入力の欄の仕様は、次の場所にある。

- **系列の記録の欄**：実行器`tools/train/zero/minase_zero/runner.py`、学習器`train.py`、および生成器`crates/minase/src/bin/minase/zero_selfplay/output.rs`の説明にある。
- **固定相手との対局集計`summary.json`の欄**：集計スクリプト`docs/measurements/mcts-fixed-opponents/mcts-fixed-opponents-scripts/summarize.py`のdocstringにある。
- **固定検証用データの診断JSONの欄**：`tools/train/zero/minase_zero/external.py`のdocstringにある。

| 形式 | 識別と版 | 書き手 | 読み手 | 仕様 |
|---|---|---|---|---|
| 系列の定義`series.toml` | なし | 人またはエージェント | `series_progress.py collect` | `tools/train/progress/series_progress.py`のdocstring |
| サイクルごとの値`cycles.csv` | なし | `series_progress.py collect --cycles-record`。1回目の強化学習の系列では一度だけの変換 | `series_progress.py plot` | `tools/train/progress/series_progress.py`のdocstring |
| 固定の相手との対局の値`strength.csv` | なし | `series_progress.py collect` | `series_progress.py plot` | `tools/train/progress/series_progress.py`のdocstring |
| 固定の検証用データの診断の値`validation.csv` | なし | `series_progress.py collect` | `series_progress.py plot` | `tools/train/progress/series_progress.py`のdocstring |

## デスクトップアプリの保存物

デスクトップアプリ`minase-desktop`（`apps/desktop/src-tauri`）は、棋譜ファイルと設定ファイルをディスクに読み書きする。
どちらの形式も、読み込み時は全階層のJSONオブジェクトで重複キーと未知フィールドを拒否し、書き出し時は同一ディレクトリ内の一時ファイルへ出力してから改名して置き換えることでアトミックに保存する（[正準棋譜のADR](../adr/store-canonical-game-records-as-flat-node-json-files-without-os-wide-json-file-associations.md)、[永続化のADR](../adr/persist-desktop-settings-profiles-and-game-indices-as-versioned-json-in-os-app-data-directories.md)）。

| 形式 | 識別と版 | 書き手 | 読み手 | 仕様 |
|---|---|---|---|---|
| 正準棋譜（`.json`） | `format = "minase-chu-kifu"`、`schema_version = 1` | `minase-desktop` | `minase-desktop` | `apps/desktop/src-tauri/src/kifu.rs` |
| デスクトップ設定`net.stepney141.minase/settings.json` | `schema_version = 1`（`data`欄に設定本体を格納） | `minase-desktop` | `minase-desktop` | `apps/desktop/src-tauri/src/persistence.rs` |

## 同じ名前で中身が違うファイル

次のファイルは、同じ名前で別の形式を持つ。
読むときは、どのコマンドの出力ディレクトリにあるかで形式を見分ける。

| ファイル名 | 書き手 | 違いと見分け方 |
|---|---|---|
| `manifest.json`、`invocations.json` | 対局ハーネス、SPSA | それぞれの実行ディレクトリにある。SPSAの`manifest.json`は版の欄を持たず、係数とSPSAの設定を持つ。 |
| `summary.json` | 対局ハーネス、4種の学習器、`minase_zero` | 対局ハーネスでは累計実行時間と中断状態だけを持ち、学習器では学習の終了報告である。欄は学習器ごとに異なり、`minase_zero`でも`init`と`train`で欄が異なる。 |
| `config.json`、`training.jsonl` | 4種の学習器、教師生成器（`config.json`のみ） | 4種の学習器がそれぞれ書き、欄は学習器ごとに異なる。`config.json`は教師の生成器`minase data selfplay generate`と`minase data zero-selfplay`の出力先にもあり、こちらは生成条件を持つ。 |
| `pst-float.npz` | PSTの学習器、同時学習 | PSTの学習器が書くと2つの配列、同時学習が書くと5つの配列を持つ。PSTの2つの配列だけを使う読み手は、5つの配列を持つファイルからも同じ名前の2つの配列を読む。 |
| `latest.npz`、`best.npz` | NNUEの2つの構造（LayerStackとSimple、`latest.npz`のみ）、PST、FM、同時学習 | 収める配列と`meta`の進捗の欄は学習器ごとに異なり、`meta`の`kind`で学習器を見分ける。NNUEの学習器は、tataraの枠組みへ載せ替える前の学習器のチェックポイントを読まない。 |
