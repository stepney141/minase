# nnue-teacher-without-adjudication-training-launch

## 目的

[3処理を外した教師の設計書](../../plans/archived/nnue-teacher-without-adjudication.md)のフェーズ1として、候補のネット、フェーズ6のシード2のネット、および切り分けの各群のネットを学ぶために、世代反復の第3世代の記録を上書きしない別々の実行ディレクトリで学習を起動する方法を定め、その方法で学習機（学習のために借りるGPUつきの計算機）を借りる直前まで進むことを確かめる。
あわせて、第3世代の学習で連続生成スクリプト`scripts/vast/nnue/generation_chain.py`が、指定した出品（vast.aiの貸出枠）を照会結果に見つけられずに5回止まった原因を調べる。

## コマンドライン

学習は、付随ディレクトリの[`train.sh`](nnue-teacher-without-adjudication-training-launch/train.sh)で起動する。

```console
train.sh <実行名> <生成の参照> <教師のディレクトリ> <生成ログのディレクトリ> <B> <学習のシード> \
  <学習のスレッド数> <学習待ちの上限（時間）> <時間単価の上限> <CPUスレッド数の下限> [--offer <学習機の出品ID>]
```

`<B>`は、学習の進行の単位superbatchの1つあたりの重みの更新回数であり、求め方は後に述べる。
以下、教師ファイル`book-<番号>.mnsd`の1つを「本」と数える。

`train.sh`は、実行ディレクトリ`data/nnue-teacher-without-adjudication/train-<実行名>`がなければ次の前提を置き、連続生成スクリプトを`systemd-run --user`のサービスとして起動する。

- 世代反復の実行ディレクトリ`data/nnue-generation-iteration`から、`gen-1/generation.json`と`gen-2/generation.json`をコピーする。連続生成スクリプトは開始世代より前の世代の記録を要求し、第2世代の記録から、本のヘッダの照合に使う第2世代のネットのSHA-256（`736227ca…`）と、学習に渡す教師の勝率尺度K_t（733.1159421542734 cp、cpは歩兵1枚の価値の100分の1）を読む。
- `gen-0/generation.json`はコピーしない。第0世代の記録のコミットは`--commit`と一致しなければならないので、連続生成スクリプトが`--commit`と`--gen0-network`から新しく作る。
- 教師のディレクトリの`book-*.mnsd`129本を`gen-3/teacher/`へ、同名の生成ログを`gen-3/logs/`へハードリンクで置く。連続生成スクリプトは、各本のヘッダを照合し、生成ログの`recorded_positions`を記録局面数として読む。
- 判定のエンジン（参照`refs/nnue-teacher-without-adjudication/judge`）の実行ファイルを`bin/minase`へコピーする。学習の後にエンジンの動作の試験`bench`を学んだネットで行うために使う。

`<生成の参照>`は、本のヘッダの生成コミットと一致するコミットを指す参照であり、連続生成スクリプトの`--ref`と`--commit`になる。
学習器には、第3世代と同じく参照`refs/nnue-decay-to-end/trainer`が指すコミットを使う。標準レシピv4の引数（8 superbatch、学習率の予定`cosine:8:0.027`、`--validation-patience`なし、`--lambda 1.0`）も第3世代の`train-generation.sh`と同じである。
変わるのは、実行ディレクトリ、`--ref`と`--commit`、1 superbatchの更新回数B、および学習のシード（`--train-seed`）だけである。
Bは、第3世代の付随ディレクトリの[`recipe_values.py`](../nnue-generation-iteration/nnue-generation-iteration-gen3-training/recipe_values.py)に`<生成ログのディレクトリ>`を渡して求める。

本書の学習の実行名と引数は次のとおりとする。

| 実行名 | 学ぶネット | 生成の参照 | 教師と生成ログ | 学習のシード |
|---|---|---|---|---|
| `candidate-seed1` | 候補のネット（フェーズ4） | `refs/nnue-teacher-without-adjudication/generation` | 候補の教師 | 1 |
| `candidate-seed2` | 候補の教師のシード2のネット（フェーズ6） | `refs/nnue-teacher-without-adjudication/generation` | 候補の教師 | 2 |
| `gen3-seed2` | 第3世代の教師のシード2のネット（フェーズ6） | `refs/nnue-generation-iteration/iteration` | `data/nnue-generation-iteration/gen-3/teacher`と`logs` | 2 |
| `group-a-candidate` | 打ち切りの単独の効果の候補の群（フェーズ6） | `refs/nnue-teacher-without-adjudication/generation` | 後処理した候補の教師 | 1 |
| `group-a-control` | 打ち切りの単独の効果の対照の群（フェーズ6） | `refs/nnue-generation-iteration/iteration` | 後処理した第3世代の教師 | 1 |
| `group-check` | 王手の除外の単独の効果の候補の群（フェーズ6） | `refs/nnue-generation-iteration/iteration` | 後処理した第3世代の教師 | 1 |

フェーズ6の群の本を作る後処理の道具は、設計書のとおりフェーズ6に入ると決まってから作る。
その道具は、本のヘッダの生成コミット、シード、ネットのSHA-256、規則セット、および探索のノード数を元の本のまま残し、本ごとに、数え直した記録局面数を`recorded_positions`に書いた生成ログを出力する。
連続生成スクリプトとBの計算は、どちらもこの欄を読むので、後処理の結果がBに反映される。

## エンジン

連続生成スクリプトは、本書のブランチの作業ツリー`data/worktrees/nnue-teacher-without-adjudication`（minase 3.2.0）の`scripts/vast/nnue/generation_chain.py`を使う。
第3世代の学習の後にこのスクリプトへ入った変更は、一部の手だけを記録し、記録しない手を少ないノード数で指す生成の引数（`--record-one-in`と`--cheap-nodes`）の追加とテストの整理であり、この2つの引数を省けば、照合する生成ログの欄は第3世代の時点と同じである。
判定のエンジンと生成用のコミットは、どちらも反復のコミットから作ったので、生成ログにこの2つの欄を書かない。

生成用のコミットは`227e8e867646cf22a3f5cd9b9988b303e2d229bb`であり、Gitの参照`refs/nnue-teacher-without-adjudication/generation`が指す。
生成用のコミットは、判定のエンジンのコミットに、生成器から3処理を外す変更（`crates/minase/src/bin/minase/selfplay_gen/`の`play.rs`、`output.rs`、`opening.rs`、および`output/tests.rs`）だけを加えたものであり、その生成器は次のように振る舞う。
王手を受けている局面は、詰みの帯（探索値が詰みを示す局面）、戦術的な局面（最善手が捕獲または成りの局面）、および再出現（同じ対局で再び現れた局面）のどれにも当たらなければ記録局面になる。
開始局面は、ランダムな手の途中で終局しなかった最初の候補を採り、空の置換表と履歴の表から一度だけ探索して最初の手に使い、その後は対局の終わりまで表を引き継ぐ。
対局は規則による終局か手数の上限まで指す。
生成ログの`rejected_openings`、`excluded_check`、および`win_reason_evaluation_adjudication`の欄は残り、常に0になる。
このコミットでは、`cargo build --release --bin minase`、`cargo fmt --all --check`、および`cargo test -p minase --bin minase`（205件が成功）が通った。
`cargo clippy --workspace --all-targets -- -D warnings`は、判定のエンジンと同じ既知の4件だけを報告する。

## 環境

確認は2026年12月4日に作業機（Intel Core Ultra 7 265KF、物理20コア、論理20コア）で行った。
vast.aiのコマンドラインツールは`vastai` 1.12.0である。

## 結果

### 起動の確認

第3世代の教師を使う実行名`dryrun-gen3-seed2`で、`--offer`を付けずに起動した。

```console
train.sh dryrun-gen3-seed2 refs/nnue-generation-iteration/iteration \
  data/nnue-generation-iteration/gen-3/teacher data/nnue-generation-iteration/gen-3/logs 9565 2 16 6 0.6 16
```

連続生成スクリプトは、第0世代の記録を作り、第1世代と第2世代の記録を受け入れ、129本のヘッダと生成ログを照合し、第2世代の記録からK_tを読んだ後に、「学習できる生成機がありません。--offerを指定して学習機を借りられます」と出力して止まった。
出力の「生成機」は、連続生成スクリプトが借りて管理する機械の呼び名であり、学習だけを行う場合は学習機を指す。
この停止位置は学習機を借りる直前であり、それより前の前提の記録と引数の照合はすべて通った。
確認の後、この実行ディレクトリは削除した。
`recipe_values.py`を第3世代の生成ログに当てるとBは9,565になり、第3世代の学習の記録の値と一致した。

### 出品が見つからない原因

連続生成スクリプトは、`--offer`を指定すると、`vastai search offers`を1回だけ呼び、その照会結果に指定の出品がちょうど1件含まれなければ、関数`select_offer`で止まる。
第3世代の学習の照会条件（CPUコア数16以上、信頼度0.97以上、上り100 Mbps以上、ディスク60 GB以上、期間1日以上、時間単価0.6米ドル以下、機械のGPUとCPUをすべて1人に貸す出品）で、同じ照会を数秒の間隔で続けて実行し、返った出品のIDの集合を比べた。

| 試行 | 1回の照会の件数 | 照会の和集合の件数 | 照会の共通部分の件数 |
|---|---|---:|---:|
| 8回、5秒間隔 | 238〜244 | 352 | 175 |
| 6回、3秒間隔 | 238〜242 | 344 | 172 |

6回の試行では、ある照会に現れ、次の照会で消え、その後の照会で再び現れた出品が81件あった。
1回だけ現れた出品の中には、信頼度0.998、上り428.6 Mbps、時間単価0.388米ドルのように、どの条件の境界からも離れた出品もあった。
数秒の間に借りられて戻ったとは考えにくく、vast.aiの照会は、条件を満たす出品の一部だけを返し、その一部が照会ごとに変わると判断した。
照会の件数の上限`--limit 1000`は、返る件数より十分大きいので原因ではない。
出品のIDを条件に加えた照会（`id=<出品ID>`）は、照会結果に現れた出品についても0件を返し、ID指定で確実に取り出す方法にはならなかった。

連続生成スクリプトが5回止まり、同じ引数でやり直すと借りられたことは、この振る舞いと整合する。
本書の学習で同じ停止が起きたら、同じ引数で起動し直す。
停止は機械を借りる前に起きるので、費用はかからない。

## 結論

`train.sh`は、第3世代の記録を上書きしない専用の実行ディレクトリに前提の記録と本を配置し、学習機を借りる直前まで連続生成スクリプトを進められる。連続生成スクリプトが出品を見つけられずに止まる原因は、vast.aiの照会が条件を満たす出品の一部だけを照会ごとに変えて返すことであり、起動し直せば借りられる。
