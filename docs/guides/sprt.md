# SPRTによる棋力測定の手引き

本書は、Minaseのエンジン変更の効果を自己対局で測定する標準手順を定める。
本書は、測定の実行者（人間およびエージェント）向けの運用規約と手順だけを記す。
対局ハーネスと統計の仕様は、`crates/minase/src/harness/`、`crates/minase/src/bin/minase/match_runner/`、`crates/minase/src/bin/minase/match_report/`、および`crates/minase/src/stats.rs`のdocコメントにある。
方式を選んだ理由と棄却した代案は[ADR](../adr/README.md)にある。
本書の手順に関わる主なADRは、[コミット対コミットの測定](../adr/compare-commits-as-separate-engine-processes-and-pin-networks-by-checksum.md)、[ペンタノミアルGSPRT](../adr/judge-adoption-by-pentanomial-gsprt.md)、[段階ゲート](../adr/screen-at-stc-and-decide-at-ltc.md)、[H1の値](../adr/set-gsprt-h1-to-10-elo-and-judge-non-improving-changes-by-noninferiority.md)、および[再開](../adr/resume-from-the-manifest-and-accept-rebuilt-tuning-commits.md)である。

| したいこと | 読む場所 |
|---|---|
| 機能変更の採否を短時間（STC）と長時間（LTC）の2段階ゲートで測る | [原則](#原則)と[機能採否の段階ゲート（STCとLTC）](#機能採否の段階ゲートstcとltc) |
| 棋力の向上を目的としない変更について、10 Elo以上弱くなっていないか（非劣性）を判定する | [非劣性の段階ゲート](#非劣性の段階ゲート) |
| 評価関数のネットを、探索速度の差を除いて同じ探索量で比べる | [探索量をそろえた診断（固定ノード数）](#探索量をそろえた診断固定ノード数) |
| 外部エンジンと強さを比べる、または固定局数Elo、先読み（`--ponder`）あり、1手固定時間（`movetime=`）で測る | [測定の種類と標準コマンド](#測定の種類と標準コマンド) |
| 中断した測定を再開する、または終わった測定の圧縮や展開を行う | [実行ディレクトリと再開](#実行ディレクトリと再開) |
| 保存記録からEloや資源と時間制御の校正指標を再集計する | [保存記録の集計](#保存記録の集計) |
| コミット、バイナリ、外部エンジンの指定形式を調べる | [エンジンの指定方法](#エンジンの指定方法) |
| 時間切れやエンジン異常が出たときの裁定を確かめる | [異常時の裁定](#異常時の裁定) |
| 測定記録に残す必須項目を確かめる | [測定結果の記録](#測定結果の記録) |

## 原則

測定はfishtestと同じメタ的な構造に従う。
テストは「旧エンジンのコミット」と「新エンジンのコミット」の2つで定義し、対局ハーネス`minase match run`は差分の内容（どの機能が追加されたか）を一切知らずに、勝敗だけから効果を判定する。
したがって、探索、評価、時間管理など棋力に影響し得る変更は、機能ごとの比較スイッチをハーネスへ追加するのではなく、変更をコミットとして確定させたうえでコミット対コミットの対局にかける。

NNUEのネットはコミットに含まれず、エンジンはオプション`EvalFile`で指定したファイルを読む。
ハーネスは、候補と基準のそれぞれに`--candidate-option EvalFile=<パス>`と`--baseline-option EvalFile=<パス>`でネットを渡し、エンジンが報告したファイル全体のSHA-256を`manifest.json`に記録して固定する（[ADR](../adr/compare-commits-as-separate-engine-processes-and-pin-networks-by-checksum.md)）。
探索や時間管理の変更を測るときは、両側に同じネットを渡す。
特に理由がなければ、[NNUEの評価関数の手引き](evaluation-nnue.md#探索の測定に使う標準のネット)にある、いまの標準のネットを使う。
学習したネットどうしを比べるときは、両側に同じコミットを指定し、別々のネットを渡す。
以下の標準コマンドの`<ネット>`は、NASに置いたネットのファイルの絶対パスである。

## 測定の種類と標準コマンド

### 機能採否の段階ゲート（STCとLTC）

新機能の採否は、機能実装コミットと直前コミットの対等条件GSPRTを、短時間の選別と長時間の最終測定の2段階で実行して判定する。
短時間条件`time=10000+100`を**STC**（short time control）と呼ぶ。
長時間条件`time=60000+200`を**LTC**（long time control）と呼ぶ。
どちらも秒読みは使わない。
STCはfishtestの標準値と同じであり、LTCの加算0.2秒は片側の総思考時間をfishtestのLTCと同程度にする値である（選定理由は[LTCの加算のADR](../adr/set-ltc-increment-to-200-ms.md)）。
思考制限は`--each`で両エンジンに同一条件を与える。
固定深さと固定ノード数は、探索速度を除いた診断に限定し、採否の根拠には使わない（診断の手順は[探索量をそろえた診断（固定ノード数）](#探索量をそろえた診断固定ノード数)にある）。
STCとLTCは別の測定として扱い、測定名と実行ディレクトリを接尾辞`-stc`と`-ltc`で分ける。

測定を始める前に、変更の種類に応じて次の教訓を確かめる。

- どの測定でも、[測定機で重い計算を始める前に進行中の測定を確認する](../lessons/check-running-measurements-before-cpu-load.md)に従う。
- 探索の改良では、[採否測定の条件で改良が発動することを実装前に確認する](../lessons/measure-feature-activation-before-sprt.md)と[保守的な適用除外は実装直後に除外率を測ってから確定する](../lessons/measure-conservative-guard-coverage.md)に従う。
- 時間管理の変更では、[時間管理を変える前に保存記録から時計を再構成する](../lessons/reconstruct-clock-from-match-records.md)、[打ち切り上限は残り時間の割合でも抑える](../lessons/cap-hard-limit-by-remaining-fraction.md)、[予算の機構を変えたら総思考時間と使い残しを現行と比べる](../lessons/compare-total-time-usage-before-sprt.md)、および[スモークテストの指標は破棄局とエンジンの起動直後の手を分けて見る](../lessons/separate-discarded-games-and-engine-startup-in-smoke-metrics.md)に従う。

STCの標準コマンドは次のとおりである。

```console
cargo run --release --bin minase -- match run \
  --run-dir data/matches/<測定名>-stc --seed <シード> \
  --candidate commit:<新コミット> --baseline commit:<旧コミット> \
  --candidate-option EvalFile=<ネット> --baseline-option EvalFile=<ネット> \
  --rules JCSA --each time=10000+100 gsprt --max-pairs 3000
```

STCの判定は、次の振分け規則で扱う。

- `decision: H1`（候補が有意に強い）は、候補をLTCへ進める。
- `decision: H0`（elo=10の改善があるとは言えない）は、候補を採用しない。
- 上限3,000ペアに達した`decision: pending`は、停止時点の対数尤度比LLRが0以上ならLTCへ進め、負なら進めない。

候補の棄却はSTCでもLTCでも起こるが、採用の決定はLTCの判定だけが下し、STCの通過を採用の根拠にしない。
棄却した候補の扱いは、[不採用の比較候補はマージの前に戻し、採用候補との差分を確かめる](../lessons/revert-rejected-candidates-before-merge.md)に従う。
枝刈りの候補を捨てる前には、[不採用の枝刈りは数え方を点検し、係数を調整し直してから捨てる](../lessons/retune-rejected-pruning-before-discarding.md)に従う。

LTCの標準コマンドは次のとおりである。

```console
cargo run --release --bin minase -- match run \
  --run-dir data/matches/<測定名>-ltc --seed <シード> \
  --candidate commit:<新コミット> --baseline commit:<旧コミット> \
  --candidate-option EvalFile=<ネット> --baseline-option EvalFile=<ネット> \
  --rules JCSA --each time=60000+200 gsprt
```

LTCのシードは、STCの基本シードからペア数以上離れた未使用の値とする（[隣接シードで対局が重複する教訓](../lessons/derive-seed-adjacent-collision.md)）。
`decision: H1`であり、かつエンジン異常、時間切れ、および拒否着手が0件の場合だけ採用する（測定機の外部要因による時間切れの扱いは「異常時の裁定」の節にある）。
拒否着手とは、審判層が合法とした相手の着手を、エンジンが受け付けなかった反則である。
LTCの`decision: pending`は、同じ実行ディレクトリを`--resume`で再開し、`--target-pairs`でペア数上限だけを引き上げて対局列を延長する（再開手順は後述）。

時間管理の変更、`Threads`の変更、STCの到達深さでは発火しない機構のように、短時間条件では効果が原理的に現れない変更は、省略の理由を測定開始前に設計書へ記録したうえで、STCを省略してLTCへ直行できる。
結果を見た後の経路変更は認めない。

採否の判定では、次の規則を守る。

- 判定保留の候補を裁量で採用しない。`pending`の扱いは、STCでは振分け規則、LTCでは`--resume`による延長だけとする。
- シードを変えて再試行しない。
- STCとLTCの結果を合算しない。
- 信頼区間または固定局数Eloを、採用の根拠として読み替えない。
- 完了済みの測定に遡って規則を適用しない。
- 同じ着想のパラメータ違いを、LTCの結果を見てから同じ主張へ追加しない。パラメータ違いはSTCまでに1つへ絞る。

段階ゲートの時間制御で開始する最初の測定で、時間切れ、エンジン異常、または拒否着手が1件でも出た場合は、測定を停止して原因を調査する。

### 非劣性の段階ゲート

棋力の向上を目的としない変更の採否は、非劣性の段階ゲートで判定する（[非劣性の判定を定めるADR](../adr/set-gsprt-h1-to-10-elo-and-judge-non-improving-changes-by-noninferiority.md)）。
対象は、探索値や規則の正しさを回復する修正、速度を上げる変更、資源の使用量を減らす変更、および実装を単純にする変更である。
前節の段階ゲート（以下、標準の段階ゲート）と非劣性の段階ゲートのどちらを使うかは、変更の目的から決め、測定を始める前に理由とともに設計書へ記録する。
選んだ段階ゲートは、測定の結果を見た後に替えない。
非劣性の段階ゲートが確かめるのは、候補が基準より10 Elo以上弱くはないことであり、候補が基準より強いことではない。
標準の段階ゲートの対立仮説は+10 Eloなので、強さを変えない変更は、正しい修正であってもほとんどの場合`H0`になる。
これまでに非劣性で判定した変更には、探索値の正しさを回復する修正（[null moveより後の局面だけで反復を検出するADR](../adr/detect-repetition-only-after-latest-null-move.md)）と、探索を速くする変更をまとめた版（[対局用MCTSの探索のADR](../adr/search-mcts-games-by-puct-with-a-collection-side-nn-cache-and-overlapped-inference.md)）がある。

非劣性の段階ゲートは、時間制御、STCのペア数の上限、シードの決め方、および異常時の扱いを標準の段階ゲートと同じにし、`gsprt`サブコマンドの仮説だけを、H0はelo=−10、H1はelo=0に替える。
STCのコマンドは次のとおりである。

```console
cargo run --release --bin minase -- match run \
  --run-dir data/matches/<測定名>-stc --seed <シード> \
  --candidate commit:<新コミット> --baseline commit:<旧コミット> \
  --candidate-option EvalFile=<ネット> --baseline-option EvalFile=<ネット> \
  --rules JCSA --each time=10000+100 gsprt --elo0 -10 --elo1 0 --max-pairs 3000
```

LTCのコマンドは、標準の段階ゲートのLTCのコマンドの`gsprt`を`gsprt --elo0 -10 --elo1 0`に替えたものであり、シードはSTCの基本シードからペア数以上離した未使用の値にする。
判定は次のように読む。

- `decision: H1`は、候補が基準より10 Elo弱いという仮説（H0）を名目の誤り率5%（α=0.05）で退けたことを意味する。
  STCでは候補をLTCへ進め、LTCでは、エンジン異常、時間切れ、および拒否着手が0件の場合に採用する。
- `decision: H0`は、候補が基準と同じ強さであるという仮説（H1）を名目の誤り率5%（β=0.05）で退けたことを意味し、候補を採用しない。
- STCが上限3,000ペアに達した`decision: pending`は、標準の段階ゲートと同じく、停止時点のLLRが0以上ならLTCへ進め、負なら進めない。
  LTCの`decision: pending`は、`--resume`と`--target-pairs`で延長する。

採用した場合、測定記録と設計書には結論を「許容差10 Eloの非劣性」と書き、候補が基準より強いとは書かない。
非劣性の判定は10 Elo未満の低下を否定しないので、非劣性で採用する変更を重ねると、小さな低下が積み上がり得る。
標準の段階ゲートで不採用（`H0`、またはSTCの上限到達時にLLRが負）となった候補を、非劣性の段階ゲートで測り直さない。

これまでの測定と設計書には、`--elo0`と`--elo1`を指定せずに非劣性を判定するものもある。
これらは、比較の基準にするコミットを候補（`--candidate`）、変更を含むコミットを基準（`--baseline`）に置いて既定の仮説で対局させ、`H0`を採用の条件にする（例：[null moveの修正のLTC](../measurements/search-bug-fixes/search-bug-fixes-null-move-noninferiority-ltc.md)、[AlphaZero型探索の統括計画](../plans/alphazero.md)の到達の判定）。
入れ替えた形で既定の仮説から求めたLLRは、この節の形（変更を含むコミットを候補に置き、H0をelo=−10、H1をelo=0とする形）で同じ対局結果から求めたLLRと、符号だけが逆になる。
したがって、入れ替えた形の`H0`は、この節の形の`H1`に当たる。
入れ替えた形では、STCの振分け規則もLLRの符号を逆にして読み、上限到達時にLLRが負だった変更をLTCへ進める。
読み違えを避けるため、新しく計画する非劣性の測定では、変更を含むコミットを候補に置く`--elo0 -10 --elo1 0`の形を使う。

### 完了基準ゲート

探索部マイルストーンの完了基準は、凍結ベースラインへの有意な勝ち越しである。
凍結ベースラインは**コミット0045833のバイナリにdepth=1を指定したもの**に固定されている（確定の経緯は [plans/match-harness.md](../plans/archived/match-harness.md)）。

```console
cargo run --release --bin minase -- match run \
  --run-dir data/matches/<測定名> --seed <シード> \
  --candidate commit:<測定対象> \
  --baseline commit:0045833 --baseline-limit depth=1 \
  --each depth=4 gsprt
```

ベースライン側だけ`--baseline-limit`で深さ1へ上書きする非対称条件が、このゲートの定義である。
コミット0045833は、握手で`Threads`と`USI_Hash`を宣言せず、規則を起動引数で受ける版なので、現行のハーネスでは起動できない。
このゲートを測り直すときは、当時のハーネスを使う。

### 外部エンジンとの強さ比較

HaChuのような外部エンジンとの比較は、対等な時間制御のGSPRTで行う。
深さ固定では探索1段の意味がエンジンごとに異なるため、強さの比較には使わない。
規則はHaChuの既定設定（chu-shogi.md第33条第7項、`L1,L3,P0,P5,P6,R2,E1,E2`）に合わせ、審判層とminase側の双方へ同じ規則を与える。
接続の前に、[外部エンジンは接続前に棋譜照合と着手転送で検証する](../lessons/verify-external-engine-before-cecp-match.md)に従う。

```console
cargo run --release --bin minase -- match run \
  --run-dir data/matches/<測定名> --seed <シード> \
  --candidate commit:<測定対象> --baseline "cecp:../hachu-debian/hachu" \
  --candidate-option EvalFile=<ネット> \
  --rules L1,L3,P0,P5,P6,R2,E1,E2 --each time=60000+1000 gsprt
```

HaChuは`usermove`で受けた着手を自前の規則で検査し、不合法と判定すると`Illegal move`を返す。
審判層が合法とした着手を相手エンジンが拒否した場合は、拒否した側の反則負け（`rejected_moves`）として算入する。
HaChuが自玉の詰みを判定して着手を返さずに結果行だけを出した場合は、投了として当該局の負けに算入し、`engine_failures:`には数えない。
判定の採用前に、`rejected_moves`が0であることを必ず確認する。
0でない場合は規則の不一致が疑われるため、当該局の着手列を再現して原因を調べる。
HaChuの側の不正着手（`illegal_moves`）も確認する。
HaChuは反復の判定に直近の200局面しか使わないので、規則R2の下でも、200手より前の局面を再現する着手を指すことがあり、審判層はこれを不正着手としてHaChuの反則負けに算入する（[記録](../measurements/mcts-rule-codes/mcts-rule-codes-hachu-smoke.md)）。

一方、深さを固定した外部エンジンは、同じ相手に対する成績の変化を追う物差しには使える。
成績の変化を追うには、相手の強さが測定のたびに変わらないことが要る。HaChuはノード数の制限を持たず、時間の制限では機械の速さと負荷で強さが変わるので、深さを固定する。
HaChuは着手に乱数を使わないので、深さを固定すれば、同じ局面と履歴に対して同じ手を指す。
AlphaZero型探索の強化学習の途中のネットの強さは、コミットと1手のノード数を固定したminaseのαβ探索との対局を主な指標とし、深さを3に固定したHaChuとの対局を副次の指標として測る。
HaChuの既定の規則には、反復による引き分けも、駒が少なくなった局面の駒枯れの裁定もないので、双方が勝ちきれない終盤が長引く。その結果、手数の上限に達してペアごと破棄する対局と、上に述べた200手より前の局面を再現するHaChuの不正着手が増える（[記録](../measurements/mcts-fixed-opponents/mcts-fixed-opponents-hachu-depth.md)）。
相手と対局の条件、拒否着手、不正着手、および破棄ペアの扱い、ならびに得点率が偏って相手の条件を改めるときに測定値の系列をつなぐ方法は、[ADR](../adr/measure-zero-networks-against-a-pinned-alphabeta-search-first-and-depth-3-hachu-second.md)にある。
対局の起動、集計、および拒否着手と不正着手の分類には、[固定の相手との対局のスクリプト](../measurements/mcts-fixed-opponents/mcts-fixed-opponents-scripts/)を使う。
このスクリプトはMCTSのエンジンに`NnCpPerLogit`を渡さないので、使えるのは`NnCpPerLogit`を宣言しない、固定したコミットのMCTSのエンジンだけである。`NnCpPerLogit`を宣言する版のminaseは、このスクリプトでは`isready`でエラーになって終了する。

[haitaka-variants](https://github.com/na2hiro/haitaka-variants)（将棋ったーの変則将棋を実装するエンジン、作業機では`../haitaka-variants`にある）の中将棋は、独自のJSONで局面と着手を受け渡す`haitaka_cli json`を入口に持つ。
2026年11月28日のコミット`dac35b84`からは`haitaka_cli usi`というUSIの入口も持つが、この入口は手作りの評価しか使わず、受け付けない着手を含む`position`の後の`go`には`bestmove resign`を返すので、審判層との規則の差が投了に紛れる。
このエンジンとの対局には、JSONの入口とUSIの間を中継するアダプタ`scripts/haitaka/haitaka_usi.py`を、外部のUSIエンジンとして指定する。
アダプタは`json search`に`--nnue`を渡さないので、haitakaは手作りの評価で指す。
haitakaは規則を切り替えられないので、審判層とminase側には、[chu-shogi.md](../rules/chu-shogi.md)第10章の規則コードのうちhaitakaの規則に最も近い組`L1,P0,P3,R1,E1,E2`を与える。
JSONの入口の探索は1手ごとの打ち切り時間、深さ、およびノード数だけを受け取り、持ち時間を配分しないので、思考制限には`movetime=`を使う。

```console
(cd ../haitaka-variants && cargo build --release -p haitaka_cli --features chushogi)
cargo run --release --bin minase -- match run \
  --run-dir data/matches/<測定名> --seed <シード> \
  --candidate commit:<測定対象> \
  --baseline "python3 scripts/haitaka/haitaka_usi.py <haitaka_cliのパス>" \
  --candidate-option EvalFile=<ネット> \
  --rules L1,P0,P3,R1,E1,E2 --each movetime=1000,timemargin=200 elo --pairs <ペア数>
```

接続の前に、`scripts/haitaka/haitaka_rule_diff.py`でminaseとhaitakaの合法手と終局の判定を突き合わせる。
この規則セットとhaitakaの間に残る規則の差は、アダプタのdocコメントにある。

対局の結果は、規則の差が勝敗に入り込んでいないかを確かめてから読む。
まず、`crashes`の件数と、標準エラーに出た理由を確かめる。
審判層が合法とした着手をhaitakaが拒否した場合と、審判層が続行とする局面をhaitakaが終局と判定した場合は、アダプタが理由を標準エラーへ書いて終了し、ハーネスはhaitakaの側のクラッシュとして数えるからである。
先獅子の判定の差からhaitakaが審判層の認めない着手を指すこともあり得るので、haitakaの不正着手（`illegal_moves`）も確かめる。
次に、終局理由が`Repetition`の局数を、王駒の捕獲による勝ちと分けて記録する。
haitakaは連続して王手をかけた場合を除いて反復を引き分けと読むが、規則R1は王手でない攻撃的着手を繰り返した側も負けとするので、haitakaが引き分けのつもりで繰り返した対局が、haitakaの負けで終わることがある。
この勝ちは、haitakaの規則の下での勝ちではない。
資源の記録にも注意が要る。`haitaka_cli`はアダプタが手ごとに起動する子プロセスなので、ハーネスが記録するhaitakaの側のCPU時間と最大常駐メモリはアダプタだけの値であり、探索の値を含まない。
先例は[1手1秒の対局の記録](../measurements/adhoc/haitaka-movetime1000-elo.md)にある。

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

### 探索量をそろえた診断（固定ノード数）

評価関数のネットどうしを比べるときは、段階ゲートとは別に、1手のノード数を固定した対局で、同じ探索量から得られる強さを診断できる。
時間制御の対局が測るのは同じ持ち時間から得られる強さであり、ネットの構造や大きさが違うと、評価の質の差と探索速度の差が1つの勝敗に混ざる。
ノード数を固定した対局は探索速度の差を除くので、時間制御で負けた候補について、同じ探索量でも弱いのか、探索が遅い分だけ負けているのかを分けて読める。
この診断は採否の根拠にならず、採否は段階ゲートのSTCとLTCで決める（[段階ゲートのADR](../adr/screen-at-stc-and-decide-at-ltc.md)）。

```console
cargo run --release --bin minase -- match run \
  --run-dir data/matches/<測定名> --seed <シード> \
  --candidate commit:<コミット> --baseline commit:<同じコミット> \
  --candidate-option EvalFile=<候補のネット> --baseline-option EvalFile=<基準のネット> \
  --rules <規則セット> --each nodes=20000 --concurrency <同時対局数> elo --pairs 200
```

`--rules`には、そのネットの判定に使う規則セットを与える（学習したネットの判定は`lishogi`、[ADR](../adr/play-self-play-and-judge-trained-networks-under-the-lishogi-rule-set.md)）。
1手20,000ノードは、NNUEの教師の生成に使うノード数であり、[第3世代のネットとv2.6.0の比較](../measurements/adhoc/diag-v301fix-vs-v260-haitaka-rules-nodes20000.md)でも使った値である。
別のノード数を使うときは、その値と理由を設計書または測定記録に書く。

両エンジンが`Threads=1`で、エンジン異常と応答タイムアウトがなければ、ノード数を固定した対局の結果は機械の負荷に左右されず、同じシードで完全に再現される（[ペア対局と再現性](#ペア対局と再現性)）。
したがって、学習、教師生成、またはlishogiのBotが同じ機械で動いていて時間制御の対局を始められない間にも、この診断は実行できる。
構造が同じで教師や学習の条件だけが違うネットどうしの比較も、結果が機械の負荷に左右されないので、時間制御の対局を始められない間にこの診断にかけられる。
ただし、`--concurrency`は省略せずに指定する。
省略すると物理コア数から1を引いた値になり、並行して動く時間制御の測定やほかの処理からCPUを奪うほか、大きなネットでは実メモリを超えるおそれがある。
同時対局数は、[測定機で重い計算を始める前に進行中の測定を確認する](../lessons/check-running-measurements-before-cpu-load.md)に従って空きコア数以内に、[対局と並行する処理はメモリの上限を課したサービスで動かす](../lessons/cap-memory-of-work-beside-a-running-match.md)に従って空きメモリに収まる値にする。

結果はEloと95%信頼区間で読む。
区間の全体が正なら「候補が強い」、全体が負なら「候補が弱い」とし、区間が0を含むときは優劣の向きを未確定として、同じ探索量での差が信頼区間の範囲に収まることだけを記録する。
固定200ペアの区間の幅は、これまでのペア得点の分散では約65 Eloが目安である。
ノード数を固定した測定は`minase match report`の集計対象ではないので、値は`minase match run`の最終サマリから記録する。
段階ゲートの判定と合わせた読み方は、次の表のとおりである。
表の「採用」はLTCの`H1`を、「不採用」はSTCまたはLTCの`H0`と、STCの上限到達時にLLRが負だった場合を指す。

| ノード数固定 | 段階ゲート | 読み方と次に調べること |
|---|---|---|
| 候補が強い | 採用 | 同じ探索量でも同じ持ち時間でも候補が強い。 |
| 候補が強い | 不採用 | 同じ探索量では強いが、同じ持ち時間では10 Eloの向上を示せなかった。探索速度の低下が、同じ探索量での強さの差を打ち消した可能性がある。`bench`の毎秒の探索ノード数と、対局記録の手数帯ごとの完了深さを基準と比べる。 |
| 候補が弱い | 採用 | 探索速度の向上が、同じ探索量での弱さを補った可能性がある。 |
| 候補が弱い | 不採用 | 同じ探索量でも弱い。学習、量子化、および評価値の尺度を、[NNUEの学習の手引き](nnue-training.md)の診断で調べる。 |
| 未確定 | 採用または不採用 | ノード数固定の対局からは向きを読めない。段階ゲートの判定と、`bench`の毎秒の探索ノード数の比を並べて記録する。 |

この表が示すのは次に調べる方向であり、原因の確定ではない。
1手のノード数を固定した対局と時間制御の対局では、1手の探索量の水準も手ごとの配分も違うからである。
ノード数を固定した対局の勝敗は、段階ゲートへ進む条件にも、候補を捨てる条件にもしない。
ノード数固定で負けた候補を捨てると、評価は粗いが軽くて速い構造を、時間制御で測る前に落とすからである。
また、ノード数固定での勝ちは、静的評価の精度が高いことを直接には示さない。
ネットを替えると手の並べ替えと枝刈りの働き方も変わり、同じノード数で読む探索木が変わるからである。

#### 探索速度の比でノード数を配る

探索速度の違うネットを速度の差も含めて比べたいが、同じ機械でCPUを使う処理が動いていて時間制御の対局を始められないときは、探索速度の比に合わせて、両エンジンに別々のノード数を与える。
この対局は、探索速度の差が勝敗にどれだけ効くかを、機械の負荷に左右されずに見積もる診断であり、時間制御の対局の代わりにはならない。
手順は次のとおりである。

1. 対局に使うのと同じ機械とコミットのminaseで、2つのネットの`bench`の毎秒の探索ノード数（NPS）を、次のコマンドで交互に3回ずつ測る。
   このコマンドは、1回の実行で3反復の中央値の行を出力する。
   性能コアへの固定は[速度比較のbenchは性能コアへ固定して測る](../lessons/pin-bench-to-performance-core.md)に従う。
2. 各回の実行で出た中央値の行のNPSから、ネットごとに3回の中央値を取り、遅い側の値を速い側の値で割って比`r`を求める。
3. 速い側に基準のノード数`N`（標準は20,000）、遅い側に`N × r`を四捨五入したノード数を、`--candidate-limit`と`--baseline-limit`で与える。

```console
printf 'setoption name RuleSet value JCSA\nsetoption name EvalFile value %s\nisready\nbench depth 9 repetitions 3\nquit\n' <ネット> \
  | taskset -c <性能コアの論理CPU> <対局と同じコミットのminase> --protocol usi
```

`bench`の深さは9にする。
深さが浅いと、局面ごとの初期化の固定費が経過時間の大半を占め、同じ深さでの探索ノード数が違うネットの間では、NPSの比が探索速度の比からずれるからである（[深さ5での記録](../measurements/nnue-loss-and-layerstack-revision/nnue-loss-and-layerstack-revision-phase2-selection.md)）。
求めたノード数を使う対局のコマンドは次のとおりである。

```console
cargo run --release --bin minase -- match run \
  --run-dir data/matches/<測定名> --seed <シード> \
  --candidate commit:<コミット> --baseline commit:<同じコミット> \
  --candidate-option EvalFile=<候補のネット> --baseline-option EvalFile=<基準のネット> \
  --rules <規則セット> \
  --candidate-limit nodes=<候補のノード数> --baseline-limit nodes=<基準のノード数> \
  --concurrency <同時対局数> elo --pairs 200
```

この対局の結果を読むときは、次の3点に注意する。
第1に、比`r`は機械、ビルド、同時に動く処理、および局面によって変わる。
たとえば、NNUEの入力特徴集合の1つであるHalfKP_vmは、ある視点で番号付けの基準にする王駒が動くと、その視点の第1層を全再計算するので、王駒がよく動く局面では遅くなる（[NNUEの評価関数の手引き](evaluation-nnue.md#累算器と差分更新)）。
第2に、ノード数の制限では、エンジンが時計を見て思考時間を配分する処理が働かない。
第3に、性能コアに固定して測った比が、性能コアと高効率コアの両方で動く実際の対局での比と一致するかは、確かめていない。
測定記録には、比の値、比を測った機械とコマンド、および両側のノード数を書く。

### 先読みを対局条件に含める測定（`--ponder`）

`--ponder`は、USIの先読み（ponder）を対局進行に含める対局条件である。
ハーネスは予想手を返したエンジンにだけ相手の手番中の先読みをさせ、候補と基準に同じ手順を適用するので、`--ponder`は時間制御と同じ対局条件であり、機能比較のスイッチではない（送受信の手順は`crates/minase/src/harness/engine/ponder.rs`のdocコメントにある）。
`--ponder`は両エンジンが時間制御（`time=`）の場合にだけ指定でき、`depth`または`nodes`の制限、および`cecp:`のエンジンとの併用はエラーになる。
外れた先読みを止める時間は、先読みをした側の消費時間に含まれる。
不合法な予想手は反則負けにせず、先読みをさせずに件数だけを数える。

最終サマリの`ponder candidate:`行と`ponder baseline:`行は、予想手の出力数、不合法な予想手の数、`go ponder`の送信数、的中数、および着手数を出力する。
先読みの実装を変更する候補の採否では、候補の`illegal_predictions`が0であることも採用の条件にし、両者のCPU時間、`go ponder`の送信数、および的中数を測定記録へ残す。

`--ponder`の測定が示すのは「同じ時計の下で、相手の手番中の計算も使える実装の強さ」であり、同じCPU時間あたりの効率ではない。
段階ゲートの標準コマンドは`--ponder`を含まない。
`--ponder`は、先読みの挙動を変える変更の採否と、先読みを使う運用条件での強さの確認に使う。

### 固定時間の思考制限による測定（`movetime=`）

`movetime=<ms>,timemargin=<ms>`は、USIのエンジンへ毎手`go movetime <ms>`を送る、1手の思考時間を固定した思考制限である。
時計の引数は送らない。
`timemargin`はハーネスの判定だけに使い、エンジンへは送らない。
`movetime`は1以上、`timemargin`は0以上の整数ミリ秒で、どちらも省略できない。
思考時間（`go`の送信から`bestmove`の受信まで）が`movetime`と`timemargin`の和を超えた手は時間切れ（`time_forfeits`）とし、和以下の手は受理する。
この判定はcutechessとfastchessの1手固定時間と同じである。
両ツールでは`timemargin`の既定値が0だが、`movetime`に達した時点で探索を打ち切るエンジンでも、停止を検査する間隔と入出力の分だけ思考時間が`movetime`を超えるので、ハーネスは値の明示を求める。
`movetime=`は`time=`や`--ponder`と同じく候補と基準に同じ条件を与える対局条件であり、機能比較のスイッチではない。

STCとLTCは`go movetime`を送らないので、`go movetime`の探索だけに働く変更（lishogiのBotの通信対局、開発用GUIで指す固定時間の対局）の効果は段階ゲートに現れない。
そのような変更は、`movetime=`の短い条件で選別し、長い条件で判定する。
条件と順序は変更ごとの設計書で定め、振分けと採用の規則は段階ゲートのSTCとLTCに準じる（先例は[固定時間の探索の締切と途中結果](../plans/archived/movetime-deadline.md)）。
`movetime=`は`--ponder`、および`cecp:`のエンジンとは併用できず、指定するとエラーになる。
CECPのエンジンに使う「1手固定時間」（「エンジンの指定方法」の節）は、秒読みだけの時間制御として指定する別の思考制限である。

## 実行ディレクトリと再開

`minase match run`は、新しい測定では`--run-dir`、保存済み測定の再開では`--resume`のどちらか一方を必須とする。
`--run-dir`には存在しないパスを指定し、測定ごとに別のディレクトリを使う。
ハーネスはそのディレクトリに、実行条件の`manifest.json`、累計実行時間と中断状態の`summary.json`、起動ごとのrunnerと測定機の`invocations.json`、および確定した各ペアの`pairs/`を保存する。
実行中のディレクトリは排他的にロックされるので、同じディレクトリを指定した別のrunnerまたは`minase match report`は起動に失敗する。
再開と監査には実行ディレクトリ全体が必要なので、個別のJSONを編集しない。

中断した測定は、`--resume`に実行ディレクトリを指定して再開する。
実行条件はすべて`manifest.json`から読むので指定し直さない。
`--resume`と同時に指定できるのは、`--target-pairs`と、記録された仮説との照合だけに使う`gsprt`の`--elo0`と`--elo1`であり、それ以外の条件の引数を同時に指定すると引数のエラーで終了する。

```console
cargo run --release --bin minase -- match run \
  --resume data/matches/<測定名>
```

確定済みペアは再計算せず、欠番だけを実行して、ペア番号順に同じ統計へ取り込む。
GSPRTのペア数上限または固定局数Eloのペア数を増やして対局列を延長する場合は、`--target-pairs <N>`を加える。
`N`は直前の起動の目標より大きくなければならない。

再開時には対局するエンジンの同一性を照合し、記録と異なれば明示的なエラーで終了する。
照合の項目は`crates/minase/src/bin/minase/match_runner/resume.rs`のdocコメントにある。
runnerと測定機は照合しないので、作業ツリーの`minase`を再ビルドした後でも再開できる。
起動の記録に複数のrunnerが現れた測定は、そのことを測定記録に書く。
記録形式の版が`minase`と異なる実行ディレクトリは再開できない。
起動の記録を持たない版4の実行ディレクトリは、その測定を開始したrunnerで再開する。

時間制御の対局結果と逐次検定は再開後も有効だが、強制終了した測定は処理停止から記録更新までの時間を確定できないため、スループット校正には使わない。
同様に、起動ごとの測定機が異なる測定も、校正用の指標の意味が定まらないので`minase match report`の集計対象外とする。

### 終わった測定の圧縮

実行ディレクトリは`pairs/`のJSONで大きくなるので、ディスクが足りなくなったら、終わった測定を実行ディレクトリごとに`data/matches/<測定名>.tar.zst`へ圧縮する。
JSONのサイズは約20分の1になる。
全記録を読む診断が設計や既定値を決めた例（[反復負けの診断](../measurements/search-repetition/search-repetition-outcome-diag.md)、[投了閾値の診断](../audits/usi-resignation-diagnosis-2026-09-23.md)）があるので、終わった測定は削除せず、圧縮して残す。
2026年10月31日以前に終わった247件は、2026年11月4日にこの形式へ圧縮した。

圧縮では、アーカイブを作り、内容が元と一致することを確かめてから元のディレクトリを消す。
実行中の測定と、再開する予定の測定は圧縮しない。

```console
tar -I 'zstd -3 -T2 -q' -cf data/matches/<測定名>.tar.zst -C data/matches <測定名> \
  && tar -I 'zstd -d -q' -df data/matches/<測定名>.tar.zst -C data/matches <測定名> \
  && rm -rf data/matches/<測定名>
```

圧縮した測定は、`--resume`、`minase match report`、および`pairs/`を読むスクリプトではそのまま使えないので、先に元の場所へ展開する。

```console
tar -I 'zstd -d -q' -xf data/matches/<測定名>.tar.zst -C data/matches
```

`scripts/match/resign_diagnosis.py`のように`data/matches`を走査するスクリプトは、圧縮した測定をエラーを出さずにスキップする。
全記録を対象にする診断では、先にすべて展開し、対象の局数を確かめる。

## 保存記録の集計

`minase match report`は、同一時間制御の固定局数Eloで完了した実行ディレクトリから、Elo、95%信頼区間、異常件数、CPU時間、局時間、最大常駐メモリ、および校正用の2主指標をJSONで再計算する。
GSPRT、候補と基準で時間制御が異なる測定、固定深さまたは固定ノード数の測定、固定時間（`movetime=`）の測定、実行中の測定、強制終了を含む測定、および起動ごとの測定機が異なる測定は集計対象外であり、条件を満たさなければエラーで終了する。
記録形式の版が`minase`と異なる実行ディレクトリは集計できない。
エンジン異常などで資源を取得できない局があっても得点と異常件数は再集計され、欠測した資源に依存する指標だけが`null`になる（欠測の扱いの詳細は`crates/minase/src/bin/minase/match_report/report.rs`の`Report`のdocコメントにある）。
集計を読む側も、欠測を0で補完したり、欠測局を除外して最大値または校正指標を計算したりしてはならない。
校正測定はLinux上で行い、両エンジンの`Threads`、各局のCPU時間と最大常駐メモリ、物理コア数、および実メモリ容量が保存されていることを前提とする。

```console
cargo run --release --bin minase -- match report \
  --run-dir data/matches/<測定名>
```

時間制御の比較と校正用の2主指標は、機能採否の標準手順には含まれない診断用途であり、測定条件そのものを調べるときにだけ使う。
測定条件を比べる対戦カードは、[効果量が極端な対は測定条件の比較情報を持たない](../lessons/calibration-card-needs-contested-pair.md)に従って選ぶ。
`--ponder`の測定では先読みの探索時間もプロセスのCPU時間に含まれるので、CPU時間に依存する校正用の指標は`--ponder`なしの測定と比較できない。
時間制御を比較する場合は、比較対象に候補時間制御の実行ディレクトリ、`--compare-to`に基準時間制御の実行ディレクトリを指定する。
両方の実行は、時間制御を除く実行条件、測定機、および保存済みペア番号が一致していなければならない。

```console
cargo run --release --bin minase -- match report \
  --run-dir data/matches/<候補時間制御> \
  --compare-to data/matches/<現行時間制御>
```

## エンジンの指定方法

`--candidate`と`--baseline`には、エンジンを次の4つの形式で指定する。

標準の測定では、`commit:<hash>`の形式でコミットを指定する。
ハーネスは当該コミットを`git archive`で展開して`cargo build --release --bin minase`を実行し、成果物を`target/match-cache/`へキャッシュする。
キャッシュの検証と再ビルドの規則は、`crates/minase/src/harness/commit.rs`の`resolve_commit`のdocコメントにある。
作業ツリーにある未コミットの変更は、この形式のビルドには含まれない。
ビルドには実行した作業ツリーの`.cargo/config.toml`の`rustflags`も連結されて適用されるので、ビルド設定を変えた後の比較は[教訓](../lessons/do-not-mix-builds-across-cargo-config-changes.md)に従う。
起動引数`--protocol usi`は自動で付与される。
対局の規則は、新しい測定では`--rules`で必ず指定する。
ハーネスは、`--rules`の値を入力原文のまま、握手の後に`setoption name RuleSet value <値>`で両エンジンへ送り、各コミットのバイナリがそれぞれの版の規則コードとして解釈する。
`--resume`では`--rules`を指定できず、`manifest.json`に記録した値を使う。
`commit:`のエンジンに起動引数を足すときは、`--candidate-args`または`--baseline-args`に空白で区切った引数を指定する。
足した引数は`--protocol usi`の後に続き、`manifest.json`のエンジンの同一性に記録されて、再開時に照合される（理由は[起動引数の拡張のADR](../adr/append-startup-arguments-to-commit-engine-specs.md)）。
引数の相対パスは、`minase match run`を起動した作業ディレクトリから解決される。
この2つの引数は`commit:`以外の指定には使えず、`--resume`とも併用できない。

規則を起動引数`--rules`で受けていた版のコミットは、起動引数`--rules`がないと起動しない。
この版のコミットを対戦相手にする測定では、その側に`--baseline-args '--rules L0,P0,R1,E0'`のように起動引数を足し、`match run --rules`にも同じコード列を渡す。
規則セット名`JCSA`は`engine-default`から改名したものであり、この版のバイナリは受理しないので、名前ではなくコード列で指定する。
規則コードP0とE0を導入する前のコミットは、コード列の指定も拒否するので、そのコミットを対戦相手とする測定は当時のハーネスで行う。

未コミットの作業ツリーや外部のUSIエンジンを測る場合は、パスと空白区切りの引数からなる起動コマンドで指定する。
たとえば`"target/release/minase --protocol usi"`のように書く。
minase本体は`--protocol`の指定が必須なので、この形式では必ず書く。
数時間を超える測定で作業ツリーのバイナリを使うときは、[長時間の生成は生成コミットを固定したworktreeで実行する](../lessons/pin-generation-binary-to-worktree.md)に従う。

USIオプションは`--candidate-option '名前=値'`と`--baseline-option '名前=値'`でそれぞれ繰り返し指定でき、最初の`=`で名前と値を分ける。
名前と値に改行を含む指定と、同じ側で名前が重複する指定は拒否する。
測定条件と資源管理が扱う`RuleSet`、`USI_Hash`、`ResignValue`、`Seed`、`Threads`は予約名であり、予約名と重複の照合ではASCIIの大小文字を区別しない。
新規実行時にエンジンの宣言と照合し、`spin`は宣言範囲の整数、`combo`は選択肢、`check`は`true`か`false`、`string`は指定した文字列を受理する一方、未宣言の名前、未対応の型、および後述の`random`への指定は拒否する。
`cecp:`のエンジンへの指定は、名前だけを`feature option`の宣言と照合する（後述）。
受理した列は`manifest.json`に保存して再開時に復元し、`--resume`との同時指定は同じ値でも引数のエラーにする。

αβ探索のminaseには、`--candidate-option EvalFile=<ネット>`と`--baseline-option EvalFile=<ネット>`でNNUEのネットを渡す。
`EvalFile`を宣言する版のminaseは、指定がないと`isready`でエラーになって終了するので、ハーネスは対局を始める前に各エンジンを1回ずつ起動する段階（事前の起動）で止まる。
エンジンが`isready`で返すネットのチェックサムは`manifest.json`のエンジンごとの欄`network_sha256`に記録され、再開時と各対局の開始時に照合される（[チェックサムの照合のADR](../adr/record-and-verify-the-network-checksum-reported-by-match-and-spsa-engines.md)）。
ネットを実行ファイルに埋め込んでいた版（[外部ファイル化のADR](../adr/archive/use-an-nnue-read-from-evalfile-as-the-only-search-evaluation.md)より前のコミット）は`EvalFile`を宣言しないので、その版を測る側には`EvalFile`を指定しない。
ハーネスはエンジンが宣言しないオプションを送る前に拒否するからである。
その側は埋め込んだネットで対局し、`manifest.json`の`network_sha256`の欄は`null`になる。

ハーネス自体のスモークテストには`random`を指定する。
この指定では同一ビルドの`minase dev usi-random`が起動され、合法手から一様ランダムに着手する校正用エンジンとして動く。
`random`同士の対局は、真のElo差が0であると分かっている唯一の対戦カードである。

HaChuのようにUSIに対応していない外部エンジンとの比較には、`cecp:<起動コマンド>`の形式を使う。
この形式は、CECP（XBoardプロトコル）で対局するエンジンを起動する。
指定例は`"cecp:../hachu-debian/hachu"`である。
接続時のハンドシェイクと毎手の同期の手順は、`crates/minase/src/harness/engine/cecp.rs`のモジュールのdocコメントにある。
指定できる思考制限は、`depth`、秒単位の時間制御、および1手固定時間の3種類である。
1手固定時間は、基本時間と加算が0で秒読みが整数秒の時間制御として指定する。
USIのエンジンへ`go movetime`を送る`movetime=`とは別の指定であり、`cecp:`のエンジンには`movetime=`を指定できない。
`nodes`、基本時間や加算を伴う秒読み、および秒未満の値は指定できない。
HaChuは1手固定時間を指定すると、指定値より短い時間で着手する。
測定の詳細は[1手固定時間の測定記録](../measurements/hachu-condition-grid/hachu-grid-fixed1-2.md)にある。
外部エンジンに1手固定時間を与える測定では、[外部エンジンの固定時間は時間切れ判定との余裕を本測定前に見積もる](../lessons/fixed-time-forfeit-margin.md)に従う。
外部エンジンの規則はそのエンジンの側の設定に委ねられるため、`--rules`にはそのエンジンが実装する規則を指定する。
握手で`feature option="RuleSet ..."`を宣言するCECPのエンジン（minase自身をCECPで動かす場合）には、ハーネスが`new`の前に`option RuleSet=<--rulesの値>`を送る。
CECPのエンジンにも`--candidate-option`と`--baseline-option`を指定でき、ハーネスは`option RuleSet=`の後、`new`の前に`option <名前>=<値>`として送る。
名前はエンジンが`feature option`で宣言した名前と照合し、宣言にない名前は送る前に測定全体をエラーで止める。
CECPで動かすminaseには、`--candidate-option EvalFile=<ネット>`のようにネットを渡す。
ハーネスは初期化の列の最後に`ping`を送り、対応する`pong`を受けてから対局へ進むので、ネットを読む時間は最初の着手の消費時間に入らない。
CECPのエンジンも、対局を始める前に1回ずつ同じ初期化の列で起動するので、ネットの指定の誤りは最初の対局より前に見つかる。

AlphaZero型探索のMCTSは、`--candidate-args '--search mcts'`で探索方式を選び、`--candidate-option 'NnModel=<ネットのファイル>'`でネットを指定する。
あわせて、`--candidate-option 'NnCpPerLogit=<勝率尺度>'`で、探索値のセンチポーンへの換算と引き分けの値の勝率への換算に使う勝率尺度を指定する。
`NnCpPerLogit`を宣言する版のminaseは、この指定がないと`isready`でエラーになって終了する。
ネットのパスは`manifest.json`のオプションの欄に残る。
ネットの内容は、エンジンが`isready`で返すチェックサムをハーネスが`manifest.json`のエンジンごとの欄`network_sha256`に記録し、再開時と各対局の開始時に照合する（理由は[チェックサムの照合のADR](../adr/record-and-verify-the-network-checksum-reported-by-match-and-spsa-engines.md)）。
同じパスのファイルを測定の途中で書き換えると、次の対局の開始時に測定がエラーで止まる。
その局は反則負けにならず、それまでに終わったペアの記録は残るので、ファイルを元に戻して`--resume`で再開する。
ネットを埋め込んでいた版のαβ探索のエンジンのようにチェックサムを返さないエンジンでは、欄は`null`になる。
MCTSの推論にはONNX Runtimeが要るので、`tools/train/zero/setup.sh`で導入した環境の`tools/train/zero/env.sh`をbashで読み込んでから`minase match run`を起動する。
推論の設定は`--candidate-option NnBatchSize=64`や`--baseline-option NnBackend=cuda`のように指定でき、指定がなければMCTSは既定のTensorRTで推論し、TensorRTのエンジン（ネットをGPU向けに最適化したもの）のキャッシュを`$XDG_CACHE_HOME/minase/tensorrt`に置く。
`XDG_CACHE_HOME`が設定されていないとminaseは`isready`でエラーになって終了するので、測定の前に設定する。
TensorRTのエンジンの作成は、作業機の10ブロック128チャネルのネットで約11秒かかり、キャッシュの鍵には1回の推論の最大バッチ（`NnBatchSize`、既定256）が入る。
ハーネスは、対局を始める前に候補と基準のエンジンを順に1回ずつ起動して`isready`まで進めるので、TensorRTのエンジンのキャッシュはこの事前の起動で作られ、同時に始まる複数の局が同じエンジンを作り始めることはない。
事前の起動も応答の期限（`--response-timeout`、既定は120秒）に従うので、TensorRTのエンジンの作成が期限を超えてエラーになる場合は、期限を延ばすか、次のように対局と同じネット、勝率尺度、および最大バッチでエンジンを1回起動してキャッシュを先に作る。
`NnBatchSize`に対局と異なる値を与えると、キャッシュの鍵が変わるので、対局の事前の起動がエンジンを作り直す。

```console
source tools/train/zero/env.sh   # bashで実行する
printf 'usi\nsetoption name RuleSet value JCSA\nsetoption name NnModel value <ネットのファイル>\nsetoption name NnCpPerLogit value <勝率尺度>\nsetoption name NnBatchSize value <対局と同じ最大バッチ>\nisready\nquit\n' \
  | target/release/minase --protocol usi --search mcts
```

MCTSの`Threads`は1だけを受け付け、USIの`nodes`はシミュレーションの回数を表し、`depth`の制限は受け付けない。
同時対局数の自動計算はGPUを考慮しないので、MCTSを含む測定では`--concurrency`を明示する。
手順の確認の記録は[ハーネスでのMCTSの起動の記録](../measurements/alphazero-mcts/alphazero-mcts-harness-smoke.md)にある。

置換表容量は`--candidate-hash`と`--baseline-hash`にMB単位で指定し、USIエンジンには`setoption name USI_Hash`、CECPエンジンには`memory`で伝える。
省略時はエンジンの既定値（minaseは`USI_Hash`の既定256 MB、CECPエンジンは`memory 256`）で走り、解決後の容量は`manifest.json`の`hash_mb`に記録され、再開時にはこの値で対局する。
HaChuは受けた容量を2の冪へ丸めるため、CECPエンジンには2の冪だけを指定できる。

ハーネスは、USIエンジンの起動時に`setoption name ResignValue value 99999`を候補と基準の両方へ無条件に送り、エンジンの投了を無効にして対局を規則上の終局まで指させる（理由は[投了の無効化のADR](../adr/disable-resignation-in-strength-measurements.md)）。
このオプションを持たないコミットは、USIの慣例どおり未知のオプション名を無視する。

## 統計的手続き

判定はペンタノミアルGSPRTによる。
同一開始局面で先後を入れ替えたペア対局は2局間に相関があるため、局単位ではなく候補側のペア得点合計（0、0.5、1、1.5、2）の5分類度数で対数尤度比（LLR）を計算する。
LLRの計算方式は`crates/minase/src/stats.rs`のdocコメントが定め、fishtestの参照値による単体テストも同じファイルにある。

仮説と誤り率は次のとおり固定する。
Eloの写像はロジスティック（`s = 1/(1+10^(-elo/400))`）、H0はelo=0、H1はelo=10、α=β=0.05である。
採否の測定は、この既定の仮説を使う。
例外は次の2つである。
1つ目は、段階ゲートを通った2つの候補のどちらを採るかを決める直接対局であり、`gsprt`サブコマンドの`--elo0`と`--elo1`で対称な仮説（例：`--elo0 -5 --elo1 5`）を指定する。
既定の仮説では`H0`が「候補が10 Elo以上強いとは言えない」ことしか示さず、基準側が強いことを意味しないので、2つのどちらを採るかの判定に使えないからである。
2つ目は、利用者が設計書ごとに決める非劣性での判定であり、H0をelo=−10、H1をelo=0とする（[非劣性の段階ゲート](#非劣性の段階ゲート)）。
指定した仮説は`manifest.json`の`mode`に記録され、再開時は記録された値を使う。α、β、および判定境界は変わらない。
H1を採用する境界は`log((1-β)/α) ≈ +2.944`、H0を採用する境界は`log(β/(1-α)) ≈ -2.944`である。
ハーネスは1ペア取り込むごとにLLRを再計算する。
停止は原則としてLLRの境界交差によって起こる。ペア数上限（`--max-pairs`、既定100,000）はfishtestと同様の暴走保険であり、到達時は判定保留として報告する。
ただしSTCで指定する上限3,000ペアは暴走保険ではなく段階ゲートの振分け規則であり、到達時の判定保留は停止時点のLLRの符号によってLTCへ進むかどうかを決める。
H1を5 Eloとしていた時期の測定は、`manifest.json`の`h1_elo`で識別できる（変更の経緯は [棋力測定の所要時間削減](../plans/archived/match-cost-reduction.md)）。
H1=10は恒久の値ではなく、新境界のLTCで`H0`となった候補が連続して3件出た時点、または段階計画が完了した時点で再検討する。

必要標本数の目安は次のとおりである。
判定までの期待ペア数は、実測のペア得点分散をσ²=0.10に固定したWald近似では、真のElo差がH0とH1の中間（5 Elo）にある場合に約4,200ペア、H1と同じ10 Eloの場合に約2,600ペア、20 Eloの場合に約950ペア、40 Eloの場合に約410ペアとなる。
一方、置換表や静止探索のような数十Elo以上の効果は数十〜数百ペアで決着する。
計算方法と効果量別の表は、H1を決めた時点の試算として[棋力測定の所要時間削減](../plans/archived/match-cost-reduction.md#仮説h1を10-eloへ広げる)に残っている。

検定全体の健全性は、合成結果によるモンテカルロ検証で確認する。
固定シードで各仮説を3,000回反復し、elo=0での誤採用率が8%以下、elo=10での検出率が90%以上であることを検査する。
この検証は通常のテスト実行から外し、検定式、仮説、正則化、判定境界、または停止規則を変更したときに、次のコマンドで実行する。
通常実行の外部参照値と境界判定だけでは、参照点以外での累積的な統計誤りを検出できないため、変更時にはモンテカルロ検証も完了させる。

```sh
cargo test --lib stats::tests::gsprt_monte_carlo_error_rates_match_documented_thresholds -- --ignored --exact
```

固定局数Eloモードは、正規化ペア得点の平均と分散からEloの点推定と95%信頼区間を計算する。観測単位はペアであり、分散はペンタノミアル度数から推定する。

## ペア対局と再現性

開始局面は、ペア番号ごとに決定的に派生したシードで初期局面から8〜12手（一様選択）をランダムに進めて作る。
同一開始局面で先後を入れ替えて2局対戦し、手番差のバイアスを除去する。
エンジンプロセスは局ごとに起動し直すため、置換表などの内部状態が局間に持ち越されることはない。

両エンジンを`Threads=1`で動かし、同じ`--seed`と引数を与えれば、出力（経過時間の行を除く）、ペンタノミアル度数、LLR、判定、および停止ペア番号は完全に再現される。
`Threads=1`はエンジンの既定値である。
`--concurrency N`のペア並列実行でも、LLRへの取り込みと出力はペア番号順に整列されるため、判定は並列度に依存しない。
この完全再現契約は、`Threads=1`かつ`depth`または`nodes`制限の対局に限る。
`Threads>1`では、共有置換表へのアクセス順がOSのスケジューリングに依存するため、固定深さまたは固定ノード数でも完全再現を保証しない。
時間制御と固定時間（`movetime=`）の対局も着手時間の実測に依存するため、完全再現の対象外である。
時間制御と固定時間の対局では、最終サマリの`time_forfeits`を必ず記録する。
シードを省略すると時刻から生成されるので、記録に残す測定では`--seed`を明示し、出力先頭の`seed:`行とともに保存する。

同時対局数は、`--concurrency`の省略時に`minase match run`が「物理コア数から1を引き、候補と基準の`Threads`の大きい方で割った商」として自動計算する。
`--ponder`のときは両エンジンが同時に探索するので、除数を「`Threads`の大きい方の2倍」とする。
物理コア数またはどちらかの`Threads`が取得できない場合、および計算結果が1未満になる場合は、既定値を推測せずに明示エラーで終了するため、`--concurrency`を明示する。
解決後の同時対局数は`manifest.json`へ記録され、再開時にはこの値を使う。

## 異常時の裁定

エンジンの不正着手（`bestmove`が審判層の合法手にない）、クラッシュ（プロセス終了またはパイプ切断）、応答タイムアウト（`--response-timeout`、既定120秒）は、いずれも起こしたエンジンの当該局の反則負けとして統計へ算入される。
時間制御対局では、ハーネスが両エンジンの時計を管理して毎手`go btime`などで残り時間を送り、着手時間が残り時間と秒読みの和を超えた場合も同様に反則負け（`time_forfeits`）として算入する。
固定時間（`movetime=`）の対局では、思考時間が`movetime`と`timemargin`の和を超えた手を同じく時間切れとして算入する。
バグで落ちるエンジンは弱いエンジンとして測るというfastchessおよびfishtestと同じ思想である。
最終サマリの`engine_failures:`行に理由別件数が出るため、測定結果を採用する前に必ず確認し、0でない場合はまず異常の原因を調査する。
手数上限（`--max-ply`、既定4096）への到達だけは実力と無関係な打ち切りとして、当該ペアごと破棄され件数報告される。

時間切れが測定機の外部要因（カーネルのOOM killer、他プロセスのクラッシュなど）で生じた疑いがある場合は、`journalctl`とペアの保存時刻で原因を確かめる。
測定記録には、思考時間とエンジンが報告した完了時刻の乖離、候補側と基準側の時間切れの件数、および該当ペアを除いて計算し直したLLRを書く。
該当ペアを除いたLLRは、`manifest.json`の`mode`に記録された`h0_elo`と`h1_elo`を、`crates/minase/src/stats.rs`の`gsprt_llr_with_hypotheses`へ渡して計算する。
外部要因が両側に対称に及び、該当ペアを除いてもLLRが判定境界を越えている場合は、測定をやり直さずに採用してよいかをプロジェクトとして判断し、その結論をADRに記録する。
判断を待つ間は、暫定の基準として後続の測定を進めてよい。
先例は [棋力向上段階6のIIRのLTC](../measurements/strength-stage6/strength-stage6-iir-ltc.md) であり、約33秒の停止で時間切れが11件（候補6件、基準5件）出たが、該当ペアを除いてもLLRは+3.11で判定境界を越えていたため、採用した。

## 測定結果の記録

測定は、終了した時点で直ちに`docs/measurements/<設計書名>/<測定名>.md`へ1測定1ファイルで記録し、設計書からは測定名でリンクする。
`<設計書名>`はその測定を計画した設計書のファイル名から`.md`を除いたものであり、どの設計書も計画していない測定は`docs/measurements/adhoc/`に置く。
置き場所の決め方と見出しの順序は、docs/plans/README.md の「測定記録」節が定める。
記録には、シードを含むコマンドライン全体、両エンジンのコミットハッシュ、両エンジンの`network_sha256`（`manifest.json`の値）、ペンタノミアル度数、LLRと判定、破棄ペア数と異常件数、および経過時間を含める。
固定局数Eloの測定では、LLRと判定の代わりにEloと信頼区間を記録する。
実行条件とエンジンバイナリのSHA-256は`manifest.json`、起動ごとのrunnerと測定機は`invocations.json`、確定済みの結果と異常分類は`pairs/`、再開を含む累計実行時間は`summary.json`を正とする。
標準出力の`elapsed`は当該起動だけの経過時間であり、再開した測定の累計時間には`summary.json`の`active_wall_time_ns`を使う。
固定局数の時間制御測定では`minase match report`のJSONを保存記録から再計算した集計値として使い、標準出力の最終サマリだけに依存しない。

並列測定では、CPU型、物理コア数、論理コア数、候補と基準のワーカー数、`USI_Hash`、同時対局数、時間制御、および`time_forfeits`も記録する。
外部エンジンを含む測定では、そのエンジンの版（ソースのコミットとビルド手順）と規則オプションの設定も記録する。
