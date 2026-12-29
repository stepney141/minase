# SPRTの拡張測定条件と運用リファレンス

本書は、[SPRTによる棋力測定の手引き](sprt.md) で定めた標準の段階ゲートを補完する、拡張測定条件と運用リファレンスをまとめる。
標準の原則、機能採否と非劣性の段階ゲート、完了基準ゲート、固定ノード数診断、異常時の裁定、および測定結果の記録は [SPRTによる棋力測定の手引き](sprt.md) にある。
本書のコマンドにある `<ネット>` は、NASに置いたネットのファイルの絶対パスである。

| 調べたいこと | 読む場所 |
|---|---|
| 外部エンジン（HaChu、haitaka-variants）と強さを比べる | [外部エンジンとの強さ比較](#外部エンジンとの強さ比較) |
| フェーズ完了時の進捗を固定ペア数のEloで記録する | [進捗記録の固定局数Elo](#進捗記録の固定局数elo) |
| 先読み（`--ponder`）や1手固定時間（`movetime=`）で測る | [先読みを対局条件に含める測定（--ponder）](#先読みを対局条件に含める測定--ponder)と[固定時間の思考制限による測定（movetime=）](#固定時間の思考制限による測定movetime) |
| 実行ディレクトリの構成、再開手順、終わった測定の圧縮と展開を調べる | [実行ディレクトリと再開](#実行ディレクトリと再開) |
| 保存記録からEloや校正指標を再集計し、時間制御を比較する | [保存記録の集計](#保存記録の集計) |
| コミット、バイナリ、USIオプション、CECP、MCTS、置換表容量の指定を調べる | [エンジンの指定方法](#エンジンの指定方法) |
| 必要標本数の目安、H1=10の来歴、モンテカルロ検証、固定局数Eloの推定を調べる | [統計的手続きの詳細](#統計的手続きの詳細) |
| 開始局面の作り方、再現性の契約、同時対局数の自動計算を調べる | [ペア対局と再現性](#ペア対局と再現性) |

## 拡張測定条件

### 外部エンジンとの強さ比較

#### HaChuとの時間制御比較

HaChuのような外部エンジンとの比較は、対等な時間制御のGSPRTで行う。
深さ固定では探索1段の意味がエンジンごとに異なるため、強さの比較には使わない。
規則はHaChuの既定設定に合わせ、対応するプリセット`hachu`（chu-shogi.md第33条第7項）を`--rules`で指定して、審判層とminase側の双方へ同じ規則を与える。
接続の前に、[外部エンジンは接続前に棋譜照合と着手転送で検証する](../lessons/verify-external-engine-before-cecp-match.md) に従う。

```console
cargo run --release --bin minase -- match run \
  --run-dir data/matches/<測定名> --seed <シード> \
  --candidate commit:<測定対象> --baseline "cecp:../hachu-debian/hachu" \
  --candidate-option EvalFile=<ネット> \
  --rules hachu --each time=60000+1000 gsprt
```

HaChuとの対局結果を判定へ採用する前に、次の2点を確認する。

- **拒否着手（`rejected_moves`）**：HaChuは `usermove` で受けた着手を自前の規則で検査し、不合法と判定すると `Illegal move` を返す。審判層が合法とした着手を相手エンジンが拒否した場合は拒否側の反則負けに算入されるため、採用前に0であることを必ず確認し、0でなければ規則の不一致を疑って当該局の着手列を再現して原因を調べる。
- **不正着手（`illegal_moves`）**：HaChuは反復の判定に直近の200局面しか使わないため、規則`repetition:forbid-any`の下でも200手より前の局面を再現する着手を指すことがある。審判層はこれを不正着手としてHaChuの反則負けに算入する（[記録](../measurements/mcts-rule-codes/mcts-rule-codes-hachu-smoke.md)）。

なお、HaChuが自玉の詰みを判定して着手を返さずに結果行だけを出した場合は、投了として当該局の負けに算入し、`engine_failures:` には数えない。

#### 深さ固定のHaChuを物差しにする測定

一方、深さを固定した外部エンジンは、同じ相手に対する成績の変化を追う物差しには使える。
成績の変化を追うには相手の強さが測定のたびに変わらないことが要るが、HaChuはノード数の制限を持たず、時間の制限では機械の速さと負荷で強さが変わるため深さを固定する。
HaChuは着手に乱数を使わないので、深さを固定すれば同じ局面と履歴に対して同じ手を指す。

AlphaZero型探索の強化学習の途中のネットの強さは、コミットと1手のノード数を固定したminaseのαβ探索との対局を主な指標とし、深さを3に固定したHaChuとの対局を副次の指標として測る。
HaChuの既定の規則には反復による引き分けも、駒が少なくなった局面の駒枯れの裁定もないため、双方が勝ちきれない終盤が長引き、手数上限によるペア破棄と200手より前の局面を再現するHaChuの不正着手が増える（[記録](../measurements/mcts-fixed-opponents/mcts-fixed-opponents-hachu-depth.md)）。

相手と対局の条件、拒否着手、不正着手、破棄ペアの扱い、および得点率が偏って相手の条件を改めるときに測定値の系列をつなぐ方法は、[ADR](../adr/measure-zero-networks-against-a-pinned-alphabeta-search-first-and-depth-3-hachu-second.md) にある。

対局の起動、集計、および拒否着手と不正着手の分類には、[固定の相手との対局のスクリプト](../measurements/mcts-fixed-opponents/mcts-fixed-opponents-scripts/) を使う。
ただし、このスクリプトはMCTSのエンジンに `NnCpPerLogit` を渡さないため、使えるのは `NnCpPerLogit` を宣言しない固定コミットのMCTSのエンジンに限られ、宣言する版のminaseはこのスクリプトでは `isready` でエラーになって終了する。

#### haitaka-variantsとの比較

[haitaka-variants](https://github.com/na2hiro/haitaka-variants)（将棋ったーの変則将棋を実装するエンジン、作業機では `../haitaka-variants` にある）の中将棋は、独自のJSONで局面と着手を受け渡す `haitaka_cli json` を入口に持つ。
2026年11月28日のコミット `dac35b84` からは `haitaka_cli usi` というUSIの入口も持つが、手作りの評価しか使わず、受け付けない着手を含む `position` の後の `go` には `bestmove resign` を返すため、審判層との規則の差が投了に紛れる。

このエンジンとの対局には、JSONの入口とUSIの間を中継するアダプタ `scripts/haitaka/haitaka_usi.py` を外部のUSIエンジンとして指定する。
アダプタは `json search` に `--nnue` を渡さないため、haitakaは手作りの評価で指す。
haitakaは規則を切り替えられないので、審判層とminase側には [chu-shogi.md](../rules/chu-shogi.md) 第10章の規則オプションのうちhaitakaの規則に最も近い組 `lion-counter:unconditional-non-lion+promotion:standard+lance-last-rank-rescue+repetition:fourfold-draw+exhaustion:none+royal-capture-only` を与える。
JSONの入口の探索は1手ごとの打ち切り時間、深さ、およびノード数だけを受け取って持ち時間を配分しないため、思考制限には `movetime=` を使う。

```console
(cd ../haitaka-variants && cargo build --release -p haitaka_cli --features chushogi)
cargo run --release --bin minase -- match run \
  --run-dir data/matches/<測定名> --seed <シード> \
  --candidate commit:<測定対象> \
  --baseline "python3 scripts/haitaka/haitaka_usi.py <haitaka_cliのパス>" \
  --candidate-option EvalFile=<ネット> \
  --rules lishogi+no-kirin-promotion-recapture+exhaustion:none --each movetime=1000,timemargin=200 elo --pairs <ペア数>
```

接続の前に、`scripts/haitaka/haitaka_rule_diff.py` でminaseとhaitakaの合法手と終局の判定を突き合わせる。
この規則セットとhaitakaの間に残る規則の差は、アダプタのdocコメントにある。

対局の結果は、規則の差が勝敗に入り込んでいないかを確かめてから読み、先例は [1手1秒の対局の記録](../measurements/adhoc/haitaka-movetime1000-elo.md) にある。

- **クラッシュ（`crashes`）と標準エラー**：審判層が合法とした着手をhaitakaが拒否した場合と、審判層が続行とする局面をhaitakaが終局と判定した場合は、アダプタが理由を標準エラーへ書いて終了し、ハーネスはhaitaka側のクラッシュとして数える。件数と標準エラーに出た理由を必ず確かめる。
- **不正着手（`illegal_moves`）**：先獅子の判定の差からhaitakaが審判層の認めない着手を指すこともあり得るため、haitaka側の不正着手も確かめる。
- **反復終局（`Repetition`）の分離**：haitakaは連続して王手をかけた場合を除いて反復を引き分けと読むが、規則`repetition:fourfold-draw`は王手でない攻撃的着手を繰り返した側も負けとするため、haitakaが引き分けのつもりで繰り返した対局がhaitakaの負けで終わることがある。これはhaitakaの規則の下での勝ちではないので、終局理由が `Repetition` の局数を王駒の捕獲による勝ちと分けて記録する。
- **資源の記録**：`haitaka_cli` はアダプタが手ごとに起動する子プロセスなので、ハーネスが記録するhaitaka側のCPU時間と最大常駐メモリはアダプタだけの値であり、探索の値を含まない。

### 進捗記録の固定局数Elo

各フェーズ完了時の強さの積み上がりは、固定ペア数のEloと95%信頼区間で記録する。
固定200ペアのEloは95%信頼区間の幅が約65 Eloあり、個々の変更の効果量を測る精度はない。
このため、変更ごとのEloは測らず、段階ごとの固定局数Eloだけを進捗指標とする。

```console
cargo run --release --bin minase -- match run \
  --run-dir data/matches/<測定名> --seed <シード> \
  --candidate commit:<新> --baseline commit:<旧> \
  --candidate-option EvalFile=<ネット> --baseline-option EvalFile=<ネット> \
  --rules JCSA --each depth=4 elo --pairs 200
```

全勝または全敗の標本ではロジスティックEloの点推定が無限大になる。
その場合は勝率と局数をそのまま記録し、必要なら1局あたり期待スコアの95%下限（rule of three）による下界を併記する。

### 先読みを対局条件に含める測定（`--ponder`）

`--ponder` は、USIの先読み（ponder）を対局進行に含める対局条件である。
ハーネスは予想手を返したエンジンにだけ相手の手番中の先読みをさせ、候補と基準に同じ手順を適用するため、時間制御と同じ対局条件であり機能比較のスイッチではない（送受信の手順は `crates/minase/src/harness/engine/ponder.rs` のdocコメントにある）。

指定条件、消費時間、および不合法な予想手の扱いは次のとおりである。

- **指定できる条件**：両エンジンが時間制御（`time=`）の場合にだけ指定でき、`depth` または `nodes` の制限、および `cecp:` のエンジンとの併用はエラーになる。
- **外れた先読みの停止時間**：外れた先読みを止める時間は、先読みをした側の消費時間に含まれる。
- **不合法な予想手**：反則負けにせず、先読みをさせずに件数だけを数える。

最終サマリの `ponder candidate:` 行と `ponder baseline:` 行は、予想手の出力数、不合法な予想手の数（欄 `illegal_predictions`）、先読みの開始の条件を満たした予想手の数（欄 `go_ponder`）、的中数、および着手数を出力する。
欄 `go_ponder` は、対局の記録に残った着手列から数え直した値であり、`go ponder` の送信に成功した回数ではない。
先読みの実装を変更する候補の採否では、候補の `illegal_predictions` が0であることも採用の条件にし、両者のCPU時間、`go_ponder` の値、および的中数を測定記録へ残す。

`--ponder` の測定が示すのは「同じ時計の下で、相手の手番中の計算も使える実装の強さ」であり、同じCPU時間あたりの効率ではない。
段階ゲートの標準コマンドは `--ponder` を含まず、`--ponder` は先読みの挙動を変える変更の採否と、先読みを使う運用条件での強さの確認に使う。

### 固定時間の思考制限による測定（`movetime=`）

`movetime=<ms>,timemargin=<ms>` は、USIのエンジンへ毎手 `go movetime <ms>` を送る1手固定時間の思考制限であり、時計の引数は送らない。
`timemargin` はハーネスの判定だけに使い、エンジンへは送らない。
`movetime` は1以上、`timemargin` は0以上の整数ミリ秒で、どちらも省略できない。

`go` の送信から `bestmove` の受信までの思考時間が `movetime` と `timemargin` の和を超えた手は時間切れ（`time_forfeits`）とし、和以下の手は受理する。
この判定はcutechessとfastchessの1手固定時間と同じである。
両ツールでは `timemargin` の既定値が0だが、`movetime` に達した時点で探索を打ち切るエンジンでも停止を検査する間隔と入出力の分だけ思考時間が `movetime` を超えるため、ハーネスは値の明示を求める。
`movetime=` は `time=` や `--ponder` と同じく候補と基準に同じ条件を与える対局条件であり、機能比較のスイッチではない。

STCとLTCは `go movetime` を送らないため、`go movetime` の探索だけに働く変更（lishogiのBotの通信対局や、開発用GUIで指す固定時間の対局）の効果は段階ゲートに現れない。
そのような変更は `movetime=` の短い条件で選別し、長い条件で判定する。
条件と順序は変更ごとの設計書で定め、振分けと採用の規則は段階ゲートのSTCとLTCに準じる（先例は [固定時間の探索の締切と途中結果](../plans/archived/movetime-deadline.md)）。

`movetime=` は `--ponder` および `cecp:` のエンジンとは併用できず、指定するとエラーになる。
CECPのエンジンに使う「1手固定時間」（[エンジンの指定方法](#エンジンの指定方法)）は、秒読みだけの時間制御として指定する別の思考制限である。

## 実行ディレクトリと再開

`minase match run` は、新しい測定では `--run-dir`、保存済み測定の再開では `--resume` のどちらか一方を必須とする。
`--run-dir` には存在しないパスを指定し、測定ごとに別のディレクトリを使う。
実行中のディレクトリは排他的にロックされるため、同じディレクトリを指定した別のrunnerまたは `minase match report` は起動に失敗する。
再開と監査には実行ディレクトリ全体が必要なので、個別のJSONを編集しない。

| ファイルまたはディレクトリ | 保存される内容 |
|---|---|
| `manifest.json` | 実行条件とエンジンバイナリのSHA-256 |
| `summary.json` | 累計実行時間と中断状態 |
| `invocations.json` | 起動ごとのrunnerと測定機 |
| `pairs/` | 確定した各ペアの結果と異常分類 |

中断した測定は、`--resume` に実行ディレクトリを指定して再開する。

```console
cargo run --release --bin minase -- match run \
  --resume data/matches/<測定名>
```

実行条件はすべて `manifest.json` から読むため指定し直さない。
`--resume` と同時に指定できるのは、`--target-pairs` と、記録された仮説との照合だけに使う `gsprt` の `--elo0` と `--elo1` だけであり、それ以外の条件の引数を同時に指定すると引数のエラーで終了する。

確定済みペアは再計算せず、欠番だけを実行してペア番号順に同じ統計へ取り込む。
GSPRTのペア数上限または固定局数Eloのペア数を増やして対局列を延長する場合は `--target-pairs <N>` を加え、`N` は直前の起動の目標より大きい値とする。

再開時の照合、互換性、および校正への影響は次のとおりである。

- **エンジンの同一性照合**：再開時には対局するエンジンの同一性を照合し、記録と異なれば明示的なエラーで終了する（照合項目は `crates/minase/src/bin/minase/match_runner/resume.rs` のdocコメントにある）。
- **runnerと測定機の変化**：runnerと測定機は照合しないため、作業ツリーの `minase` を再ビルドした後でも再開できる。起動の記録に複数のrunnerが現れた測定は、そのことを測定記録に書く。
- **記録形式の版**：記録形式の版が `minase` と異なる実行ディレクトリは再開できない。起動の記録を持たない版4の実行ディレクトリは、その測定を開始したrunnerで再開する。
- **校正対象からの除外**：時間制御の対局結果と逐次検定は再開後も有効だが、強制終了した測定は処理停止から記録更新までの時間を確定できないためスループット校正には使わない。同様に、起動ごとの測定機が異なる測定も校正用の指標の意味が定まらないため、`minase match report` の集計対象外とする。

### 終わった測定の圧縮

実行ディレクトリは `pairs/` のJSONで大きくなるため、ディスクが足りなくなったら、終わった測定を実行ディレクトリごとに `data/matches/<測定名>.tar.zst` へ圧縮する。
JSONのサイズは約20分の1になる。
全記録を読む診断が設計や既定値を決めた例（[反復負けの診断](../measurements/search-repetition/search-repetition-outcome-diag.md)、[投了閾値の診断](../audits/usi-resignation-diagnosis-2026-09-23.md)）があるので、終わった測定は削除せず圧縮して残す。
2026年10月31日以前に終わった247件は、2026年11月4日にこの形式へ圧縮した。

圧縮ではアーカイブを作り、内容が元と一致することを確かめてから元のディレクトリを消す。
実行中の測定と再開する予定の測定は圧縮しない。

```console
tar -I 'zstd -3 -T2 -q' -cf data/matches/<測定名>.tar.zst -C data/matches <測定名> \
  && tar -I 'zstd -d -q' -df data/matches/<測定名>.tar.zst -C data/matches <測定名> \
  && rm -rf data/matches/<測定名>
```

圧縮した測定は、`--resume`、`minase match report`、および `pairs/` を読むスクリプトではそのまま使えないため、先に元の場所へ展開する。

```console
tar -I 'zstd -d -q' -xf data/matches/<測定名>.tar.zst -C data/matches
```

`scripts/match/resign_diagnosis.py` のように `data/matches` を走査するスクリプトは、圧縮した測定をエラーを出さずにスキップする。
全記録を対象にする診断では、先にすべて展開し、対象の局数を確かめる。

## 保存記録の集計

`minase match report` は、同一時間制御の固定局数Eloで完了した実行ディレクトリから、Elo、95%信頼区間、異常件数、CPU時間、局時間、最大常駐メモリ、および校正用の2主指標をJSONで再計算する。

```console
cargo run --release --bin minase -- match report \
  --run-dir data/matches/<測定名>
```

集計の前提条件、対象外の条件、および欠測の扱いは次のとおりである。

- **集計対象外**：GSPRT、候補と基準で時間制御が異なる測定、固定深さまたは固定ノード数の測定、固定時間（`movetime=`）の測定、実行中の測定、強制終了を含む測定、起動ごとの測定機が異なる測定、および記録形式の版が `minase` と異なる実行ディレクトリは集計できず、条件を満たさなければエラーで終了する。
- **欠測の扱い**：エンジン異常などで資源を取得できない局があっても得点と異常件数は再集計され、欠測した資源に依存する指標だけが `null` になる（詳細は `crates/minase/src/bin/minase/match_report/report.rs` の `Report` のdocコメントにある）。集計を読む側も、欠測を0で補完したり、欠測局を除外して最大値または校正指標を計算したりしない。
- **校正測定の前提**：校正測定はLinux上で行い、両エンジンの `Threads`、各局のCPU時間と最大常駐メモリ、物理コア数、および実メモリ容量が保存されていることを前提とする。

時間制御の比較と校正用の2主指標は、機能採否の標準手順には含まれない診断用途であり、測定条件そのものを調べるときにだけ使う。
測定条件を比べる対戦カードは、[効果量が極端な対は測定条件の比較情報を持たない](../lessons/calibration-card-needs-contested-pair.md) に従って選ぶ。
`--ponder` の測定では先読みの探索時間もプロセスのCPU時間に含まれるため、CPU時間に依存する校正用の指標は `--ponder` なしの測定と比較できない。

時間制御を比較する場合は、比較対象に候補時間制御の実行ディレクトリ、`--compare-to` に基準時間制御の実行ディレクトリを指定する。
両方の実行は、時間制御を除く実行条件、測定機、および保存済みペア番号が一致していなければならない。

```console
cargo run --release --bin minase -- match report \
  --run-dir data/matches/<候補時間制御> \
  --compare-to data/matches/<現行時間制御>
```

## エンジンの指定方法

`--candidate` と `--baseline` には、エンジンを次の4つの形式で指定する。

| 形式 | 例 | 主な用途 |
|---|---|---|
| `commit:<hash>` | `commit:<ハッシュ>` | 標準の測定（コミット対コミットの比較） |
| 起動コマンド | `"target/release/minase --protocol usi"` | 未コミットの作業ツリー、外部のUSIエンジン |
| `random` | `random` | ハーネス自体のスモークテスト（真のElo差0の校正） |
| `cecp:<起動コマンド>` | `"cecp:../hachu-debian/hachu"` | CECP（XBoardプロトコル）の外部エンジンやCECP版minase |

### コミット指定（`commit:<hash>`）と起動引数

標準の測定では `commit:<hash>` の形式でコミットを指定する。
ハーネスは当該コミットを `git archive` で展開して `cargo build --release --bin minase` を実行し、成果物を `target/match-cache/` へキャッシュする（検証と再ビルドの規則は `crates/minase/src/harness/commit.rs` の `resolve_commit` のdocコメントにある）。

作業ツリーにある未コミットの変更はこの形式のビルドには含まれない。
また、ビルドには実行した作業ツリーの `.cargo/config.toml` の `rustflags` も連結されて適用されるため、ビルド設定を変えた後の比較は [教訓](../lessons/do-not-mix-builds-across-cargo-config-changes.md) に従う。

起動引数 `--protocol usi` は自動で付与される。
対局の規則は、新しい測定では `--rules <規則セット>` か `--rules-file <規則ファイル>` のどちらか一方で必ず指定する。
`--rules` の値の書き方（プリセット、プリセットの後に変える点を続けた差分指定、および完全指定）と規則ファイルの形式は、[USIの独自拡張](usi-extensions.md#規則セットの書き方)にある。
規則ファイルは起動時に1回だけ読まれ、有効な行を `+` でつないだ文字列は `--rules` の値と同様に扱われる。
`--resume` ではどちらも指定できず、`manifest.json` に記録した値を使うので、再開の時点で規則ファイルが残っている必要はない。

ハーネスは握手の後に、候補と基準の両方へ同じ文字列を `setoption name RuleSet value <値>` で送る。
送る文字列は、指定がプリセットだけ（`--rules JCSA` など）なら入力の原文であり、それ以外なら、規則オプションを決まった順に並べた完全指定の文字列（正準文字列）である。
各コミットのバイナリは、受け取った文字列をそれぞれの版の文法で解釈する。
正準文字列は規則オプションの表記を導入した版ならどれも受理するので、差分指定の実装より前の版を対戦相手にするときも、差分指定で規則を書ける。
プリセットだけを指定したときに原文を送るのは、次に述べる、規則オプションを導入する前の版と対戦できるようにするためである。
`manifest.json` は、指定の原文を `rules_source` に、正準文字列を `canonical_rules` に記録する。

規則オプションの表記（`lion-counter:protected+...`のように`+`で連結する書き方）を導入する前の版は、英字1文字と番号からなる規則コードをコンマで区切った列（`L0,P0,R1,E0`など）とプリセットだけを受理し、導入後の版は規則コードを受理しない。
このため、導入前の版と導入後の版を対戦させる測定では、両方の版にあるプリセットを、差分を付けずに単独で使う。
導入前の版を対戦相手にする場合、v3.0.0以降の版との対戦では`JCSA`と`lishogi`が、v2.6.0との対戦では`lishogi`だけが使える（v2.6.0は`JCSA`を旧名の`engine-default`で持つ）。
プリセットで表せない規則で比較したい場合は、候補と基準の両方を導入前の版にして、導入前のハーネスで測る。
導入後のハーネスは`--rules`の値を自分でも解釈し、規則コードの列を拒否するからである。
新旧の対応は[chu-shogi.md](../rules/chu-shogi.md)の付則にある。

`commit:` のエンジンに起動引数を足すときは、`--candidate-args` または `--baseline-args` に空白で区切った引数を指定する。
足した引数は `--protocol usi` の後に続き、`manifest.json` のエンジンの同一性に記録されて再開時に照合される（理由は [起動引数の拡張のADR](../adr/append-startup-arguments-to-commit-engine-specs.md)）。
引数の相対パスは `minase match run` を起動した作業ディレクトリから解決され、この2つの引数は `commit:` 以外の指定には使えず `--resume` とも併用できない。

規則を起動引数 `--rules` で受けていた版のコミットは、その引数がないと起動しない。
この版は規則オプションの導入前の版なので、現行のハーネスで対戦させる場合は共通のプリセットでしか規則を指定できず、対局の `--rules` と同じプリセットをエンジンの起動引数にも `--baseline-args '--rules lishogi'` のように足す。
それ以外の規則での測定は、導入前のハーネスで行う。

### 起動コマンドによる指定（作業ツリーと外部USIエンジン）

未コミットの作業ツリーや外部のUSIエンジンを測る場合は、パスと空白区切りの引数からなる起動コマンドで指定する。
たとえば `"target/release/minase --protocol usi"` のように書き、minase本体は `--protocol` の指定が必須なのでこの形式では必ず書く。
数時間を超える測定で作業ツリーのバイナリを使うときは、[長時間の生成は生成コミットを固定したworktreeで実行する](../lessons/pin-generation-binary-to-worktree.md) に従う。

### USIオプションと評価関数ネットの指定

USIオプションは `--candidate-option '名前=値'` と `--baseline-option '名前=値'` でそれぞれ繰り返し指定でき、最初の `=` で名前と値を分ける。
新規実行時にエンジンの宣言と照合して、受理した列は `manifest.json` に保存し再開時に復元する。
`--resume` との同時指定は、同じ値でも引数のエラーにする。

- **受理する型**：`spin` は宣言範囲の整数、`combo` は選択肢、`check` は `true` か `false`、`string` は指定した文字列を受理する。`cecp:` のエンジンへの指定は、名前だけを `feature option` の宣言と照合する。
- **拒否する指定**：名前と値に改行を含む指定、同じ側で名前が重複する指定、測定条件と資源管理が扱う予約名（`RuleSet`、`RulesFile`、`USI_Hash`、`ResignValue`、`Seed`、`Threads`）、未宣言の名前、未対応の型、および `random` への指定は拒否する。予約名と重複の照合ではASCIIの大小文字を区別しない。

αβ探索のminaseには、`--candidate-option EvalFile=<ネット>` と `--baseline-option EvalFile=<ネット>` でNNUEのネットを渡す。
`EvalFile` を宣言する版のminaseは指定がないと `isready` でエラーになって終了するため、ハーネスは対局を始める前に各エンジンを1回ずつ起動する段階（事前の起動）で止まる。
エンジンが `isready` で返すネットのチェックサムは `manifest.json` のエンジンごとの欄 `network_sha256` に記録され、再開時と各対局の開始時に照合される（[チェックサムの照合のADR](../adr/record-and-verify-the-network-checksum-reported-by-match-and-spsa-engines.md)）。

ネットを実行ファイルに埋め込んでいた版（[外部ファイル化のADR](../adr/archive/use-an-nnue-read-from-evalfile-as-the-only-search-evaluation.md) より前のコミット）は `EvalFile` を宣言しないので、その版を測る側には `EvalFile` を指定しない。
ハーネスはエンジンが宣言しないオプションを送る前に拒否するためであり、その側は埋め込んだネットで対局し `manifest.json` の `network_sha256` は `null` になる。

### スモークテスト用の `random`

ハーネス自体のスモークテストには `random` を指定する。
この指定では同一ビルドの `minase dev usi-random` が起動され、合法手から一様ランダムに着手する校正用エンジンとして動く。
`random` 同士の対局は、真のElo差が0であると分かっている唯一の対戦カードである。

### CECPエンジン（`cecp:<起動コマンド>`）

HaChuのようにUSIに対応していない外部エンジンとの比較には、`cecp:<起動コマンド>` の形式を使ってCECP（XBoardプロトコル）で対局するエンジンを起動する。
指定例は `"cecp:../hachu-debian/hachu"` であり、接続時のハンドシェイクと毎手の同期の手順は `crates/minase/src/harness/engine/cecp.rs` のモジュールのdocコメントにある。

思考制限の指定可否は次のとおりである。

- **指定できる思考制限**：`depth`、秒単位の時間制御、および1手固定時間（基本時間と加算が0で秒読みが整数秒の時間制御）の3種類である。
- **指定できない思考制限**：`nodes`、基本時間や加算を伴う秒読み、秒未満の値、およびUSI用の `movetime=` は指定できない。

HaChuは1手固定時間を指定すると指定値より短い時間で着手し、測定の詳細は [1手固定時間の測定記録](../measurements/hachu-condition-grid/hachu-grid-fixed1-2.md) にある。
外部エンジンに1手固定時間を与える測定では、[外部エンジンの固定時間は時間切れ判定との余裕を本測定前に見積もる](../lessons/fixed-time-forfeit-margin.md) に従う。

外部エンジンの規則はそのエンジンの側の設定に委ねられるため、`--rules` にはそのエンジンが実装する規則を指定する。
握手で `feature option="RuleSet ..."` を宣言するCECPのエンジン（minase自身をCECPで動かす場合）には、ハーネスが `new` の前に、USIのエンジンへ `RuleSet` の値として送るのと同じ文字列を `option RuleSet=<値>` として送る。

CECPのエンジンにも `--candidate-option` と `--baseline-option` を指定でき、ハーネスは `option RuleSet=` の後かつ `new` の前に `option <名前>=<値>` として送る。
名前はエンジンが `feature option` で宣言した名前と照合し、宣言にない名前は送る前に測定全体をエラーで止める。
CECPで動かすminaseには `--candidate-option EvalFile=<ネット>` のようにネットを渡す。
ハーネスは初期化の列の最後に `ping` を送って対応する `pong` を受けてから対局へ進むため、ネットを読む時間は最初の着手の消費時間に入らない。
CECPのエンジンも対局を始める前に1回ずつ同じ初期化の列で起動するため、ネットの指定の誤りは最初の対局より前に見つかる。

### AlphaZero型探索のMCTS

AlphaZero型探索のMCTSは、`--candidate-args '--search mcts'` で探索方式を選び、`--candidate-option 'NnModel=<ネットのファイル>'` でネットを指定する。
あわせて、`--candidate-option 'NnCpPerLogit=<勝率尺度>'` で探索値のセンチポーンへの換算と引き分けの値の勝率への換算に使う勝率尺度を指定する。
`NnCpPerLogit` を宣言する版のminaseは、この指定がないと `isready` でエラーになって終了する。

ネットのパスは `manifest.json` のオプションの欄に残り、ネットの内容はエンジンが `isready` で返すチェックサムを `manifest.json` のエンジンごとの欄 `network_sha256` に記録して再開時と各対局の開始時に照合する（理由は [チェックサムの照合のADR](../adr/record-and-verify-the-network-checksum-reported-by-match-and-spsa-engines.md)）。
同じパスのファイルを測定の途中で書き換えると次の対局の開始時に測定がエラーで止まるが、その局は反則負けにならず確定済みペアの記録は残るので、ファイルを元に戻して `--resume` で再開する。
ネットを埋め込んでいた版のαβ探索のエンジンのようにチェックサムを返さないエンジンでは、欄は `null` になる。

MCTSの推論にはONNX Runtimeが要るため、`tools/train/zero/setup.sh` で導入した環境の `tools/train/zero/env.sh` をbashで読み込んでから `minase match run` を起動する。
推論の設定は `--candidate-option NnBatchSize=64` や `--baseline-option NnBackend=cuda` のように指定でき、指定がなければMCTSは既定のTensorRTで推論してキャッシュを `$XDG_CACHE_HOME/minase/tensorrt` に置く。
`XDG_CACHE_HOME` が設定されていないとminaseは `isready` でエラーになって終了するため、測定の前に設定する。

TensorRTのエンジン（ネットをGPU向けに最適化したもの）の作成は、作業機の10ブロック128チャネルのネットで約11秒かかる。
キャッシュの鍵には、1回の推論の最大バッチ（`NnBatchSize`、既定256）が入る。
ハーネスは対局を始める前に候補と基準のエンジンを順に1回ずつ起動して `isready` まで進めるため、キャッシュはこの事前の起動で作られ、同時に始まる複数の局が同じエンジンを作り始めることはない。
事前の起動も応答の期限（`--response-timeout`、既定は120秒）に従うので、作成が期限を超えてエラーになる場合は期限を延ばすか、次のように対局と同じネット、勝率尺度、および最大バッチでエンジンを1回起動してキャッシュを先に作る。
`NnBatchSize` に対局と異なる値を与えるとキャッシュの鍵が変わるため、対局の事前の起動がエンジンを作り直す。

```console
source tools/train/zero/env.sh   # bashで実行する
printf 'usi\nsetoption name RuleSet value JCSA\nsetoption name NnModel value <ネットのファイル>\nsetoption name NnCpPerLogit value <勝率尺度>\nsetoption name NnBatchSize value <対局と同じ最大バッチ>\nisready\nquit\n' \
  | target/release/minase --protocol usi --search mcts
```

MCTSの `Threads` は1だけを受け付け、USIの `nodes` はシミュレーションの回数を表し、`depth` の制限は受け付けない。
同時対局数の自動計算はGPUを考慮しないため、MCTSを含む測定では `--concurrency` を明示する。
手順の確認の記録は [ハーネスでのMCTSの起動の記録](../measurements/alphazero-mcts/alphazero-mcts-harness-smoke.md) にある。

### 置換表容量と投了の無効化

置換表容量は `--candidate-hash` と `--baseline-hash` にMB単位で指定し、USIエンジンには `setoption name USI_Hash`、CECPエンジンには `memory` で伝える。
省略時はエンジンの既定値（minaseは `USI_Hash` の既定256 MB、CECPエンジンは `memory 256`）で走り、解決後の容量は `manifest.json` の `hash_mb` に記録されて再開時もこの値で対局する。
HaChuは受けた容量を2の冪へ丸めるため、CECPエンジンには2の冪だけを指定できる。

ハーネスは、USIエンジンの起動時に `setoption name ResignValue value 99999` を候補と基準の両方へ無条件に送り、エンジンの投了を無効にして対局を規則上の終局まで指させる（理由は [投了の無効化のADR](../adr/disable-resignation-in-strength-measurements.md)）。
このオプションを持たないコミットは、USIの慣例どおり未知のオプション名を無視する。

## 統計的手続きの詳細

ペンタノミアルGSPRTの要点、既定の仮説、判定境界、および停止条件は [SPRTによる棋力測定の手引き](sprt.md#統計的手続き) にある。
LLRの計算方式とfishtestの参照値による単体テストは `crates/minase/src/stats.rs` にある。

### H1=10の来歴と再検討条件

H1を5 Eloとしていた時期の測定は、`manifest.json` の `h1_elo` で識別できる（変更の経緯は [棋力測定の所要時間削減](../plans/archived/match-cost-reduction.md)）。
H1=10は恒久の値ではなく、新境界のLTCで `H0` となった候補が連続して3件出た時点、または段階計画が完了した時点で再検討する。

### 必要標本数の目安

実測のペア得点分散を σ²=0.10 に固定したWald近似では、判定までの期待ペア数は次のとおりとなる。

| 真のElo差 | 判定までの期待ペア数（σ²=0.10のWald近似） |
|---|---|
| 5 Elo（H0とH1の中間） | 約4,200ペア |
| 10 Elo（H1と同じ） | 約2,600ペア |
| 20 Elo | 約950ペア |
| 40 Elo | 約410ペア |

一方、置換表や静止探索のような数十Elo以上の効果は数十〜数百ペアで決着する。
計算方法と効果量別の表は、H1を決めた時点の試算として [棋力測定の所要時間削減](../plans/archived/match-cost-reduction.md#仮説h1を10-eloへ広げる) に残っている。

### モンテカルロ検証

検定全体の健全性は、合成結果によるモンテカルロ検証で確認する。
固定シードで各仮説を3,000回反復し、elo=0 での誤採用率が8%以下、elo=10 での検出率が90%以上であることを検査する。

この検証は通常のテスト実行から外し、検定式、仮説、正則化、判定境界、または停止規則を変更したときに次のコマンドで実行する。
通常実行の外部参照値と境界判定だけでは参照点以外での累積的な統計誤りを検出できないため、変更時にはモンテカルロ検証も完了させる。

```sh
cargo test --lib stats::tests::gsprt_monte_carlo_error_rates_match_documented_thresholds -- --ignored --exact
```

### 固定局数Eloの推定

固定局数Eloモードは、正規化ペア得点の平均と分散からEloの点推定と95%信頼区間を計算する。
観測単位はペアであり、分散はペンタノミアル度数から推定する。

## ペア対局と再現性

開始局面は、ペア番号ごとに決定的に派生したシードで初期局面から8〜12手（一様選択）をランダムに進めて作る。
同一開始局面で先後を入れ替えて2局対戦し、手番差のバイアスを除去する。
エンジンプロセスは局ごとに起動し直すため、置換表などの内部状態が局間に持ち越されることはない。

完全再現の契約と対象外の条件は次のとおりである。

- **完全再現の条件**：両エンジンを既定値の `Threads=1` で動かし、`depth` または `nodes` 制限で同じ `--seed` と引数を与えれば、経過時間の行を除く出力、ペンタノミアル度数、LLR、判定、および停止ペア番号は完全に再現される。`--concurrency N` のペア並列実行でも、LLRへの取り込みと出力はペア番号順に整列されるため、判定は並列度に依存しない。
- **`Threads>1` の対局**：共有置換表へのアクセス順がOSのスケジューリングに依存するため、固定深さまたは固定ノード数でも完全再現を保証しない。
- **時間制御と固定時間（`movetime=`）の対局**：着手時間の実測に依存するため完全再現の対象外であり、最終サマリの `time_forfeits` を必ず記録する。

シードを省略すると時刻から生成されるため、記録に残す測定では `--seed` を明示し、出力先頭の `seed:` 行とともに保存する。

同時対局数は、`--concurrency` の省略時に `minase match run` が「物理コア数から1を引き、候補と基準の `Threads` の大きい方で割った商」として自動計算する。
`--ponder` のときは両エンジンが同時に探索するため、除数を「`Threads` の大きい方の2倍」とする。
物理コア数またはどちらかの `Threads` が取得できない場合、および計算結果が1未満になる場合は、既定値を推測せずに明示エラーで終了するため `--concurrency` を明示する。
解決後の同時対局数は `manifest.json` へ記録され、再開時にはこの値を使う。
