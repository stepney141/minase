# デバッグの手引き

本書は、minaseの不具合を調べる開発者（人間とエージェント）が、症状を再現し、原因の局面と処理まで絞り込み、修正を確かめるまでの標準手順を定める。
各手順が使う道具の出典と、他のエンジンとの比較は[エンジン開発のデバッグ手法の調査](../research/engine-debugging-survey.md)にあり、道具を追加する計画は[デバッグ機能の整備](../plans/archived/debugging-tools.md)にある。
本書は、リポジトリに実装済みの道具だけを記す。

| したいこと | 読む場所 |
|---|---|
| 調査用のUSI独自コマンド、起動引数、Cargoフィーチャの一覧を見る | [調査用の道具](#調査用の道具) |
| 局面、ランダム対局、自己対局の測定、lishogiの対局、並列探索の不具合を再現する | [再現の手段](#再現の手段) |
| 合法手生成や局面遷移の不具合を絞り込む | [合法手生成と着手の実行](#合法手生成と着手の実行) |
| 探索（αβ、PV-MCTS）の不具合を絞り込む | [探索](#探索) |
| 評価関数の不具合を絞り込む | [評価関数](#評価関数) |
| 通信プロトコルや外部接続の不具合を絞り込む | [プロトコルと外部接続](#プロトコルと外部接続) |
| 時間切れや時間管理の原因を絞り込む | [時間切れと時間管理](#時間切れと時間管理) |
| パニックや異常終了の原因を絞り込む | [パニックと異常終了](#パニックと異常終了) |
| 修正後の回帰テストと一致確認を行う | [修正の確認](#修正の確認) |

## 原則

不具合の調査は、再現、絞り込み、確認の3段階で進める。
再現できない不具合は原因を確かめられないので、最初に再現の手段を確保する。
絞り込みでは、同じ計算を2通りに行って最初に食い違う箇所を探す。
minaseの道具の多くは、この照合の形をとる（差分更新と全再計算、最適化した実装と素朴な参照実装、2つのコミットのbench出力など）。
修正の後は、修正を外すと失敗する回帰テストを残す（[教訓](../lessons/confirm-regression-test-fails-without-fix.md)）。

調査を始める前に、[教訓の索引](../lessons/README.md)の該当する節を読む。
過去に同じ症状で詰まった記録があれば、その「以後の規則」から始める。

## 調査用の道具

minaseは、通常の対局と測定には使わない調査用の道具を、USIの独自コマンド、起動引数、およびCargoフィーチャとして持つ。
各道具の契約は、独自コマンドが`crates/minase/src/protocol/usi.rs`の`UsiProtocol::handle_diagnostic`のdocコメントに、`--io-log`が`crates/minase/src/bin/minase/io_log.rs`のdocコメントに、探索統計の項目が`SearchStats`のdocコメントにある。
道具の方式を選んだ理由は、[局面、評価、置換表の表示をUSIの独自コマンドにする](../adr/show-position-evaluation-and-tt-as-usi-commands.md)、[入出力の記録を起動引数で有効にする](../adr/record-protocol-io-with-a-launch-argument.md)、[整合検査をフィーチャ`invariants`に置く](../adr/enable-invariant-checks-in-tests-by-feature.md)、および[探索統計をフィーチャ`search-stats`で数える](../adr/count-search-statistics-behind-a-feature.md)の各ADRにある。
PV-MCTSの道具の理由は、[根の候補手ごとの統計](../adr/print-pv-mcts-root-move-statistics-once-at-the-end-of-search-through-verbosemovestats.md)、[探索木の検査](../adr/validate-the-pv-mcts-tree-under-the-invariants-feature-at-the-end-of-each-search.md)、および[`bench`を起動した探索の方式に従わせる](../adr/run-bench-with-the-launched-search-and-detect-pv-mcts-regressions-with-a-hash-evaluator.md)の各ADRにある。

| 道具 | 使い方 | 用途 |
|---|---|---|
| `d` | USIで`position`の後に送る | 駒を漢字で書いた盤面、拡張SFEN、手番、手数、対局の状態、先獅子と成り権の保留、2つのZobristキーを表示する。表示の前に局面の不変条件を検査する。 |
| `eval` | αβ探索ではUSIで`RuleSet`と`EvalFile`を設定し、`isready`と`position`の後に送る。 | 手番側から見た静的評価と、読み込んだ評価関数の構造に応じた内訳を表示する。 |
| `tt` | USIで`go`の後に送る | 置換表に残る現局面と全子局面の項目（深さ、境界の種類、評価値、最善手）を表示する。 |
| `perft <深さ> [divide]` | USIで`position`の後に送る | 現局面から指定した深さまでの合法手の経路数を、深さごとに数える。`divide`を付けると、根の合法手ごとの内訳を出す。 |
| `random-play [games <N>] [seed <S>] [game <K>] [max-ply <N>] [verify-all] [verbose]` | USIで`RuleSet`の設定の後に送る | ランダムな合法手で対局を進め、毎手、局面の不変条件と合法手の適用を検査する。 |
| `bench [depth <N>] [threads <N>] [repetitions <N>]` | αβ探索で起動したminaseに、`RuleSet`と`EvalFile`を設定して`isready`を送った後にUSIで送る | 固定の局面集をαβ探索で探索し、局面ごとの深さ、ノード数、最善手、評価値と、全体の毎秒ノード数を出す。 |
| `bench [nodes <N>] [batch <N>]` | `--search mcts`で起動したminaseにUSIで送る。規則の設定も`isready`も要らない | 同じ局面集を、ネットの代わりに文字列のハッシュで方策と価値を決める評価器を使って、PV-MCTSで固定の回数だけ探索し、局面ごとの最善手、停止理由、主変化、および根の候補手ごとの統計を出す。 |
| `VerboseMoveStats` | `--search mcts`で起動したminaseに`setoption`で`true`を送る | 探索が終わるたびに、根の要約と根の候補手ごとの訪問回数、勝率の和、平均の勝率Q、事前確率、ネットの勝率、および確定した勝敗を`info string movestats`の行で出す。 |
| `--io-log <パス>` | `minase`の起動引数 | 受け取った行と送った行を、起動からの経過ミリ秒付きでファイルへ記録する。 |
| フィーチャ`invariants` | `cargo test`では常に有効。他のビルドでは`--features invariants` | 着手の実行と取消しのたびに局面を全検査し、探索中の評価のたびに差分更新の値を全計算と照合する。PV-MCTSの探索木は、探索の終わり、自己対局の各手の決定の前、および木の付け替え（次の手で探索木を引き継ぐ処理）の前後に全節点を検査する。失敗すると診断を出してパニックする。 |
| フィーチャ`search-stats` | `--features search-stats`でビルドして`bench`を送る | ノードの種類、置換表の照会と打ち切り、βカット、最善手の順位を数えて`bench`が出力する。 |

`eval`、`tt`、`perft`、`random-play`、および`bench`の出力は、各行が`info string`で始まり、`info string end`の行で終わる。
`d`の出力は、StockfishとYaneuraOuに合わせて接頭辞のない素の行であり、`rights-zobrist`の行で終わる。
盤面の各升は、後手の駒に`^`、成駒に`+`を付けた漢字1文字で書き、空升を`・`とする。
成駒は成った後の駒種の漢字で書くので、金将の成駒は`+飛`、歩兵の成駒は`+金`と表示される。
どのコマンドも、受け付けなかった場合は`info string error:`で始まる1行だけが返り、終端の行は出ない。
探索中に送ったコマンドは、探索が終わってから処理される。

`perft`、`random-play`、および`bench`をスクリプトから実行するときは、`minase --protocol usi`を起動して標準入力へコマンドと`quit`を渡し、終了コードが0であることと、出力に終端の行`info string end`があることの両方で成功を判定する。
引数の誤りはエラーの行を出すだけでエンジンを終了しないので、終了コードだけでは検出できない。
不変条件の違反のような実行時の失敗では、エラーの行を出して終了コード1で終わる。
これらを独自コマンドにした理由は[ADR](../adr/run-engine-diagnostics-as-usi-commands-on-the-prepared-session.md)にある。

## 再現の手段

再現の手段は、不具合が現れた場面ごとに異なる。

**局面の再現**：USIの`position sfen`は、盤面と手番の2欄に先獅子の升と手数を加えた4欄、または成り権の保留を加えた5欄の拡張SFENだけを受理し、2欄SFENを拒否する。
先獅子の状態がない局面は、2欄SFENの末尾に`- 1`を付けて4欄にする（例：`position sfen <盤面> b - 1`）。
着手列が分かっている場合は、`position startpos moves ...`または`position sfen ... moves ...`で局面を作る。
着手列で作った局面を別のセッションで再現するときは、`d`が表示する拡張SFENを`position sfen`へ写す。

**ランダム対局**：USIの独自コマンド`random-play`は、ランダムな合法手で対局を進め、毎手`Position::validate`で局面の不変条件（ビットボードと盤配列の一致、Zobristキーと全再計算の一致など）を検査する。
失敗すると、`info string error: random-play invariant failure: <内容>`に続けて、規則、シード、局番号、手数、問題の手、直前の局面のSFEN、および全手順を`info string`の行で出し、終了コード1で終わる。
失敗した局は、同じ`seed`と`game`で単独に再現できる。

```console
printf 'setoption name RuleSet value JCSA\nrandom-play seed 1 games 10000\nquit\n' \
  | cargo run --release --bin minase -- --protocol usi
printf 'setoption name RuleSet value JCSA\nrandom-play seed 1 game 4213 verify-all verbose\nquit\n' \
  | cargo run --release --bin minase -- --protocol usi
```

`verify-all`を付けると、ランダムに選んだ1手だけでなく、各手番の全合法手を1手ずつ対局の複製へ適用し、生成した合法手が着手として拒否されないことを確かめる。
`random-play`は、最後に受け付けた`RuleSet`の規則で対局するので、規則による差を疑うときは、`RuleSet`に該当するコード列を与える。
`--features invariants`を付けてビルドすると、着手の実行と取消しの内部でも毎回局面を検査する。
この場合は、不変条件が壊れた最初の着手の直後に、理由、手、差分更新と全再計算の両方のZobristキー、および升ごとの駒コードの生データを出して止まる。

```console
printf 'setoption name RuleSet value JCSA\nrandom-play seed 1 games 1000\nquit\n' \
  | cargo run --release --features invariants --bin minase -- --protocol usi
```

規則セットを横断して確かめるときは、[ランダム対局の設計書](../plans/archived/random-play.md)が完了の検証に使った代表9規則セットで各300局を走らせる。
反復規則の3系統には`L0,P0,R1,E0`、`L0,P0,R2,E0`、および`L0,P0,R3,E0`を使う。
獅子、成り、および終局の規則の裁定の処理を通すには、`lishogi`、`L0,L3,P0,R1,E0`、`L0,P1,R1,E0`、`L0,P2,R1,E0`、`L0,P0,P4,R1,E0`、および`L0,P0,R1,E2`を使う。

```console
for rules in L0,P0,R1,E0 L0,P0,R2,E0 L0,P0,R3,E0 lishogi L0,L3,P0,R1,E0 \
    L0,P1,R1,E0 L0,P2,R1,E0 L0,P0,P4,R1,E0 L0,P0,R1,E2; do
  printf 'setoption name RuleSet value %s\nrandom-play seed 1 games 300\nquit\n' "$rules" \
    | target/release/minase --protocol usi || break
done
```

この9セットは、設計書の完了後にchu-shogi.md第13版で追加されたL4、P5、およびP6を含まない。
これらの規則を疑うときは、HaChuの既定設定に対応する`L1,L3,P0,P5,P6,R2,E1,E2`のように、該当するコードを含む組を加える。

**自己対局の測定**：`minase match run`の実行ディレクトリの`pairs/NNN.json`は、各局の開始局面の着手列と全着手を保存している。
両エンジンが`Threads=1`で、思考制限が`depth`または`nodes`の対局は完全に再現できる（[sprt.md](sprt.md)の「ペア対局と再現性」）。
時間制御の対局は着手時間の実測に依存するので、同じ対局は再現できない。
その場合は、保存された着手列を`position ... moves ...`へ与えて問題の局面を作り、局面単位で調べる。

**lishogiの対局**：lishogiの対局は、棋譜の着手列を`position ... moves ...`へ与えて再現する。
途中の局面から始まる対局の開始局面は、lishogi APIの`initialSfen`欄にある（[USIとlishogi系拡張の調査](../research/protocols/usi-lishogi.md#lishogi-botブリッジ)）。
規則の裁定がlishogiと食い違う対局は、`scripts/lishogi/fetch_lishogi_replays.py`の対局一覧へ加えて固定データを作り直すと、`crates/minase-core/tests/lishogi_replay.rs`が合法性と終局の裁定を照合する回帰テストになる。

**並列探索**：`Threads`が2以上の探索は、共有置換表へのアクセス順がスケジューリングに依存するので、固定深さでも再現しない。
まず`Threads=1`で同じ症状が出るかを確かめ、出れば単一スレッドの問題として調べる。
出なければ並列の問題であり、修正の確認には回帰テストを10回以上連続で通す（[教訓](../lessons/repeat-concurrency-regression-tests.md)）。

## 症状ごとの絞り込み

### 合法手生成と着手の実行

合法手の過不足、不正な局面への遷移、Zobristキーの不一致は、次の順で調べる。

1. chu-shogi.mdの該当条文を読み、期待する挙動を条文から決める。実装の出力を正としない。
2. `random-play`を`verify-all`付きで多数局走らせ、失敗する局と手数を見つける。Zobristキーや盤面の不整合が疑われるときは、`--features invariants`付きでビルドして、壊れた最初の着手で止める。
3. 失敗した局面を`position`で設定し、`perft <深さ> divide`で根の手ごとの件数を出す。
4. 条文から数えた期待値と食い違う手を`position`の着手列に足して1手進め、深さを1減らして`divide`を繰り返し、誤りのある局面と手まで絞り込む。

```console
printf 'setoption name RuleSet value JCSA\nposition sfen <拡張SFEN>\nperft 3 divide\nquit\n' \
  | cargo run --release --bin minase -- --protocol usi
```

`perft`は、`position`で設定した局面を、現局に適用中の規則で数える。
`RuleSet`には、不具合が出た対局と同じ規則セットを与える。
`position sfen`には、`d`が表示する拡張SFENをそのまま与えられ、先獅子の状態と成り権の保留も復元される。
perftの数値は、テストの正しさの基準にしない（[ADR](../adr/verify-movegen-without-perft-counts.md)）。
perftはdivideによる絞り込みと速度の計測に使う。

HaChuの規則との食い違いは、`scripts/hachu/hachu_replay.py`でHaChuの自己対局の棋譜をminaseへ再生して照合する。
このスクリプトはminaseをCECPで起動する。minaseはCECPでも`option EvalFile=`でネットを受け取らないと対局を始めないので、`hachu_replay.py`の`--eval-file`にネットのファイルを渡す。

### 探索

探索の不具合は、結果の誤り（明らかに悪い手、詰みの見落とし、評価値の異常）と、挙動の意図しない変化に分かれる。

**αβ探索の挙動の変化の検出**：αβ探索で探索木を変えないはずの変更（高速化、リファクタリング）は、USIの独自コマンド`bench`の局面ごとのノード数、最善手、評価値が変更前と完全に一致することで確かめる。
`bench`は、省略時には1スレッドの固定深さの探索であり、同じバイナリでは実行のたびに同じノード数を返す。
規則は規則セット`JCSA`に固定で、局面、置換表、およびhistory表はbench専用のものを使うので、セッションの対局と設定には影響しない。
評価には`isready`で準備したネットを使うので、`bench`の前に`RuleSet`と`EvalFile`を設定して`isready`を送る。
`RuleSet`の値は`bench`の結果に影響しないが、`isready`が要求する。
比べる2つの版には同じネットのファイルを渡し、特に理由がなければ[NNUEの評価関数の手引き](evaluation-nnue.md#探索の測定に使う標準のネット)にある、いまの標準のネットを使う。
`<ネット>`はネットのファイルの絶対パスである。

```console
printf 'setoption name RuleSet value JCSA\nsetoption name EvalFile value %s\nisready\nbench depth 5\nquit\n' <ネット> | target/release/minase --protocol usi
```

`scripts/bench/bench_compare.py`は、作業ツリーのbenchを参照コミット（`--reference`）のbenchと全行で照合し、不一致があれば終了コード1で報告する。
`--baseline`と`--parent`は速度の比を求める比較先であり、挙動の一致だけを確かめるときは3つとも同じ比較先のコミットを与える。
このスクリプトは、`--eval-file`で指定したネットを、作業ツリーと比較先のすべての版に`EvalFile`として送る。
ネットを埋め込んでいた版は、宣言していない`EvalFile`を無視して埋め込みのネットで探索する。

```console
scripts/bench/bench_compare.py --reference master --baseline master --parent master --depth 5 --eval-file <ネット>
```

ノード数が変わった場合は、変更に探索木を変える箇所が含まれている。
探索木を変える変更の採否は、[sprt.md](sprt.md)の棋力測定で決める。

**PV-MCTSの挙動の変化の検出**：PV-MCTSの探索の結果を変えないはずの変更は、`--search mcts`で起動したminaseの`bench`の出力が、経過時間`elapsed-ms`、速度`sps`、および木の使用量`tree-bytes`の値を除いて、変更前のコミットの出力と全行一致することで確かめる。
この`bench`は、ネットの代わりに文字列のハッシュで方策と価値を決める評価器で、固定の15局面を固定の回数だけ探索する。
局面ごとの最善手と主変化に加えて、根の全候補手の訪問回数と勝率の和を出すので、探索木のどの深さで訪問の配分や値が変わっても、打ち消し合わない限り出力に現れる。
2つのコミットは同じ機械と同じ設定でreleaseビルドし、根の評価だけの`nodes 1`、1葉ずつ評価する`nodes 800 batch 1`、および既定の`nodes 800 batch 256`の3つの条件で比べる。
浮動小数点の計算は機械や数学ライブラリで変わり得るので、機械をまたいだ一致は求めない。

```console
printf 'bench nodes 800 batch 256\nquit\n' | target/release/minase --protocol usi --search mcts > after.raw
sed -E 's/(elapsed-ms|sps|tree-bytes) [0-9]+/\1 */g' after.raw > after.txt
diff before.txt after.txt
```

比べる前に、両方の実行が終了コード0で終わり、`info string error:`の行がなく、15局面の`info string position`の行と最後の`info string end`の行があることを確かめる。
両方が同じエラーで止まった場合にも、出力の全行は一致してしまうからである。
出力の最初の行（`info string bench mcts`）は、手を選ぶ式PUCTの係数と方策の温度を記録するので、係数の既定値を変えるコミットとの比較で差が出たときは、まずこの行を比べる。
`--features invariants`でビルドしたminaseの`bench`は、各局面の探索の終わりに探索木の全節点を検査し、検査に通れば通常のビルドと同じ出力を返す。
αβ探索の`bench`を比べる`scripts/bench/bench_compare.py`は、PV-MCTSの`bench`を扱わない。

**探索結果を変えないと申告したコミットの照合**：コミットの件名の種別は、そのコミットが探索結果を変えるかどうかの申告でもある（CONTRIBUTING.md）。
CIのジョブ`bench-unchanged`は、pushとプルリクエストのたびに、探索結果を変えないと申告したコミットでつながる範囲の最初と最後について、αβ探索とPV-MCTSの`bench`の出力が一致することを`scripts/bench/check_bench_unchanged.py`で確かめる。
αβ探索は各コミットのテスト用の固定ネットで深さ16の`bench`を、PV-MCTSは上の3つの条件の`bench`を実行し、比べるコミットはリポジトリの外の一時ディレクトリでビルドする。
手元では、開始と終了のコミットを渡して同じ照合を実行できる。

```console
python3 scripts/bench/check_bench_unchanged.py <開始> <終了>
```

検査が失敗したときは、`--direct`を付けて2つのコミットを直接比べ、範囲を狭めて原因のコミットを探す。

```console
python3 scripts/bench/check_bench_unchanged.py --direct <コミット1> <コミット2>
```

原因のコミットが探索結果を意図して変えていたなら、件名を書き直さず、後のコミットのメッセージの本文に訂正の行`Changes-search-results: <完全なハッシュ>`を書く。
この検査の一致は、`bench`が探索した局面、指定した深さ、および比べたビルドの構成では、2つの版を区別できなかったことを示すだけである。固定ネットの`bench`では、枝刈りの係数を変えても出力が変わらない場合がある（[フェーズ2の記録](../measurements/test-policy-enforcement/test-policy-enforcement-phase2-parent-comparison.md)）。

**PV-MCTSが選んだ手の調査**：対局でPV-MCTSが不自然な手を指したときは、`setoption name VerboseMoveStats value true`を送ってから同じ局面を探索するか、このオプションを有効にして`--io-log`で記録した対局のログから、その手を選んだ探索の表を読む。
表の書式は[USIの独自拡張の手引き](usi-extensions.md)の「根の候補手ごとの統計」の節にあり、勝率を表す欄（`value-sum`、`q`、`value`）はどれも根の手番側から見た値である。
先頭の行が選ばれた手で、訪問回数の多い手ほど、探索が長く読んだ手である。
`q`は探索で平均した勝率、`value`はその手の後の局面をネットが1回だけ評価した勝率なので、両者の差が大きい手は、探索がネットの評価を覆した手である。
`prior`が大きいのに訪問回数が少ない手は、探索がネットの方策の評価を覆した手である。
要約の`reused`が正なら、前の手の探索木を持ち越しており、`simulations`より多い訪問が根の辺に積まれている。

**PV-MCTSの探索木の検査**：探索木の統計の更新を誤っても、探索はエラーで止まらず、手の選び方が変わるだけなので、誤りが表に出にくい。
`--features invariants`でビルドしたminaseと`cargo test`では、探索の終わり、自己対局の各手の決定の前、および木の付け替えの前後に、探索木の全節点を検査する。
各節点の訪問回数、勝率の和、仮想損失（評価を待つ経路を一時的に負けとして数え、次の選択が同じ葉へ集まるのを避ける値）、事前確率、確定した勝敗、および使用量が条件を満たさなければ、条件と経路を含む診断でパニックする。
条件の一覧と許す丸めの幅は、`crates/minase/src/search/mcts/tree/validate.rs`の`Tree::validate`のdocコメントにある。
探索の終わりの検査は途中で打ち消し合った誤りを見逃し得るので、葉の選択、評価待ちの葉への衝突、および評価を中止した選択の取り消しの処理を変えるときは、その途中の状態で`Tree::validate`を呼ぶ単体テストも書く。

**結果の誤りの調査**：問題の局面を`position`で与え、`go depth N`の`info`行で深さごとの評価値と読み筋を追う。
評価値が特定の深さで急変するなら、その深さで初めて探索される変化に原因がある。
読み筋の手を1手ずつ`position ... moves`へ足して同じ手順を繰り返すと、誤りのある局面まで下りられる。

**置換表による木の閲覧**：ある手が選ばれなかった理由は、探索の後に置換表を辿って調べる。
置換表は探索の後もエンジンが保持しているので、同じプロセスで次の手順を繰り返す。

1. `usinewgame`と`position`で局面を与えて、`go depth N`で探索する。`Threads`は既定の1のままにする。2以上でも閲覧はできるが、表の内容がワーカーの実行順に依存し、同じ手順を繰り返しても同じ表にならない。
2. `tt`を送り、現局面の項目と、合法手ごとの子局面の項目（深さ、境界の種類、子局面の手番側から見た評価値、最善手）を読む。選ばれなかった手の子局面の値と深さを、選ばれた手のものと比べる。
3. 調べたい手を`position ... moves`の末尾に足して1手進め、再び`tt`を送る。子局面の最善手（反駁手）を辿ると、その手の評価を決めた変化まで下りられる。

`position`を送り直しても置換表は消えないが、`usinewgame`と規則の変更は置換表を空にし、別の`go`は内容を上書きするので、閲覧の途中ではこれらを送らない。
表示される値は照会の時点で表に残っている項目であり、直前の探索が最後に保存した値とは限らない（深い項目は浅い探索の結果で上書きされない）。
項目の最善手は評価値と別の語に保存されるので、評価値と同じ探索に由来するとは限らない。

**探索内部の計測**：静止探索の割合、置換表の一致率、βカットの割合など、探索の健全性を示す回数は、`--features search-stats`でビルドしたminaseの`bench`で数える。
統計は局面ごとの行とサマリの後に`stats:`の行で出力され、回数と、分母が0でない比が並ぶ。
測定用の`target/release`を上書きしないよう、別のターゲットディレクトリでビルドする。

```console
CARGO_TARGET_DIR=target/stats cargo build --release --features search-stats --bin minase
printf 'setoption name RuleSet value JCSA\nsetoption name EvalFile value %s\nisready\nbench depth 5\nquit\n' <ネット> | target/stats/release/minase --protocol usi
```

変更の前後で統計を比べるときは、同じ深さと1スレッドで両方の`bench`を実行し、回数の比だけを読む。
速度は計測コードなしのバイナリで測り直す（[教訓](../lessons/shared-probe-counter-distorts-threads.md)）。
特定の改良の発動回数のように固定項目にない回数は、`crates/minase/src/search/stats.rs`の項目の宣言へ項目を1つ足し、該当箇所に加算を書いたパッチで数える。
合算と出力は宣言から自動で生成される。
パッチは、その診断を計画した設計書の名前のディレクトリへ`docs/measurements/<設計書名>/<測定名>/diagnostic.patch`として記録に残し、masterへは入れない。
記録の例は[段階8の発動率の診断](../measurements/strength-stage8/strength-stage8-activation-diag.md)にある。
改良を採否測定に出す前の発動率の確認は、[教訓](../lessons/measure-feature-activation-before-sprt.md)に従う。

**置換表**：置換表の手は、使う前に`is_legal_move`で合法性を確かめているので、鍵の衝突で不正な手が指されることはない。
置換表が効いていない疑いがあるときは、置換表を照会するノードの割合を先に数える（[教訓](../lessons/qsearch-dag-without-tt.md)）。

### 評価関数

通常のαβ探索を調べるときは、まず対局時と同じ評価関数を読み込んだことを確かめる。
`EvalFile`に対局で使った[重みファイル](evaluation-nnue.md#重みファイル)を指定し、`isready`への応答にある`network_sha256`の値を対局記録と照合する。
別の重みを指定すると、評価値だけでなく探索中に手を調べる順序も変わることがある。

次に、駒の配置から計算した値を保持する累算器の更新を確かめる。
`--features invariants`を付けてビルドし、不具合が出た局面の探索や固定局面の`bench`で再現を試みる。
[探索中の累算器の検査](../../crates/minase/src/eval/search.rs)では、着手ごとの差分だけを反映した結果と、局面全体から計算し直した結果を照合する。
不一致があれば、局面を識別するZobristキー、探索開始からの手数、両方の累算器の内容を出して停止する。

局面自体の静的評価を調べるには、`position`で局面を与え、[`eval`](usi-extensions.md#eval)を送る。
出力の`structure`が`LayerStack`なら、12行12列の表で各升の駒が評価にどれだけ寄与したかを調べる。
`Direct`なら線形の項`linear`と非線形の項`nonlinear`を分けて調べる。
`Simple`では全結合層の出力`dense`と除数`fv-scale`を確かめる。
[左右鏡映で重みを共有する](evaluation-nnue.md#左右鏡映による重みの共有)ネットでは、駒の配置と先獅子の位置を左右に反転した局面でも静的評価が一致する。

計算が正しくても、学習で得た重みに[検証損失からは分からない駒の価値の歪み](../lessons/validation-loss-hides-material-distortion.md)が残ることがある。
[学習した重みを診断する手順](nnue-training.md#学習した重みを診断する)に従い、初期配置や対局中の局面から駒を1枚取り除く前後で、駒を失った側の評価がどれだけ変わるかを調べる。
駒と升の組ごとに点数を持つ旧方式については、[従来の評価関数の学習手順](pst-training.md)を参照する。

### プロトコルと外部接続

プロトコルの不具合は、エンジンを手で起動してコマンドを送り、応答を読んで調べる。
以下では、`/path/to/network.nnue`を評価関数の重みファイルの絶対パスに置き換える。

```console
net=/path/to/network.nnue
printf 'usi\nsetoption name RuleSet value JCSA\nsetoption name EvalFile value %s\nisready\nposition startpos\nmoves\nstate\neval\ngo depth 4\n' "$net" \
  | cargo run --release --bin minase -- --protocol usi
```

探索中に`quit`を受けると、minaseは探索の結果を捨てて終了する。
探索の結果を読むときは、上の例のように`quit`を送らずに入力を閉じるか、`bestmove`を受け取ってから`quit`を送る。

独自コマンド`moves`は現局面の全合法手を返し、`state`は規則、局面、対局の状態を返す（[USIとlishogi系拡張の調査](../research/protocols/usi-lishogi.md#minase固有のusi拡張)の「minase固有のUSI拡張」）。
エラーは`info string error:`で始まる行で返り、探索の停止理由は`info string stop`の行で返る。
未知のコマンドには`info string error: unknown command <語>`が返る。
ただしUSI原典の`debug`と`register`は応答なしで無視される。

対局ハーネスは子エンジンの標準エラーを端末へそのまま流すが、プロトコルの送受信は保存しない。
GUI、lishogiのBotブリッジ、または対局ハーネスとの間でだけ起きる不具合は、`minase`を`--io-log <パス>`付きで起動させて、エンジン側の送受信を記録する。
ログの各行は`<経過ミリ秒> <向き> <行>`の形であり、向きはエンジンが受け取った行が`>`、送った行が`<`である。
ログのファイルは新規に作られ、同じパスのファイルが既にあると起動はエラーになるので、起動ごとに別のパスを与える。
対局ハーネスは局ごとにエンジンを起動し直すので、起動コマンドに固定のパスを書くと2局目の起動が失敗する。
ハーネスの対局で起きた不具合は、保存された着手列から問題の局面を作り、エンジンを手で起動して`--io-log`付きで再現する。

対局ソフトのXBoardは、Chess Engine Communication Protocol（CECP）でminaseと通信する。
接続を確かめるには、コマンド`xboard`で持ち時間を設定し、minase同士で1局指させる。
先に`cargo build --release --bin minase`でエンジンをビルドする。
次の例では、`net`に評価関数の重みファイルの絶対パスを指定する。
Xディスプレイがない場合は、次の例の`xboard`を`xvfb-run -a xboard`に替えて仮想ディスプレイ上でXBoardを起動する。

```console
net=/path/to/network.nnue
xboard -variant chu \
  -fcp "target/release/minase --protocol cecp" -firstOptions "RuleSet=JCSA,EvalFile=$net" \
  -scp "target/release/minase --protocol cecp" -secondOptions "RuleSet=JCSA,EvalFile=$net" \
  -tc 1 -inc 1 -mg 1 -autoCallFlag true -testLegality false \
  -saveGameFile mm.pgn -debugMode true -nameOfDebugFile mm.debug
```

`-firstOptions`と`-secondOptions`には、各エンジンが接続時に宣言するオプションの値をコンマで区切って指定する。
XBoardは対局開始を告げる最初の`new`より前に、規則セットを`option RuleSet=JCSA`、重みファイルを`option EvalFile=<絶対パス>`として送る。
どちらかが欠けると、minaseは最初の`new`でエラーを出して終了する。
`-tc 1 -inc 1`は持ち時間1分と1手ごとの加算1秒、`-mg 1`は対局数1を表す。
中将棋の合法手の判定をエンジンに任せるため、`-testLegality false`でXBoard側の検査を無効にする。
時間切れの検出には`-autoCallFlag true`を書き、値を取らない`-autoflag`の後に`true`などを書かない（[xboardの教訓](../lessons/xboard-autoflag-argtrue.md)）。

対局後は、通信記録の`mm.debug`で時間切れと`Illegal move`がともに0件であることを確かめる。
同じ記録でXBoardから両エンジンへ送られた2つの`result`行を探し、それぞれの勝敗が棋譜`mm.pgn`の`Result`欄と一致することも確認する。

XBoardで外部エンジンとの接続を試すときは、`-scp`をそのエンジンの起動コマンドに替え、`-secondOptions`を相手が受け付けるオプションに合わせる。

外部との接続の不具合は、次の教訓の手順で切り分ける。

- 外部エンジンを`cecp:`で接続する前の検証は、[外部エンジンの検証の教訓](../lessons/verify-external-engine-before-cecp-match.md)に従う。
- lishogiのBotブリッジからの起動は、[ブリッジ経由の起動の教訓](../lessons/verify-bridge-launch-path.md)に従って配備と同じ環境で確かめる。

### 時間切れと時間管理

時間切れは、保存済みの実行ディレクトリから時計を再構成して、手数帯ごとの残り時間と思考時間を数えて調べる（[教訓](../lessons/reconstruct-clock-from-match-records.md)）。
`scripts/match/clock_profile.py`がこの集計を行う。

```console
scripts/match/clock_profile.py data/matches/<測定名> --budget quadruple-soft
```

`--budget`は、再構成で使う時間予算の式を`quadruple-soft`、`quadruple-main`、`target`、`total`、`byoyomi-opening`から選ぶ（定義は`scripts/match/clock_budget_stats.py`）。

対局ハーネスの外（lishogiやGUI）で起きた時間切れは、`--io-log`の記録から`go`を受けた時刻と`bestmove`を送った時刻の差を読み、エンジン側の思考時間を確かめる。
この差が`go`で渡された残り時間に収まっていれば、遅れはエンジンの外（通信やブリッジ）にある。

超長手数の対局でだけ起きる時間切れは、1手あたりの固定費が手数とともに増えていないかを確かめる（[教訓](../lessons/per-move-overhead-grows-with-game-length.md)）。
時間管理を変更したときの確認は、[打ち切り上限の教訓](../lessons/cap-hard-limit-by-remaining-fraction.md)と[総思考時間の教訓](../lessons/compare-total-time-usage-before-sprt.md)に従う。

### パニックと異常終了

パニックは、`RUST_BACKTRACE=1`を付けて再現させ、呼び出し履歴を得る。
releaseプロファイルはデバッグ情報を持たないので、行番号が必要なときは、デバッグ情報付きのビルドを別のターゲットディレクトリに作る。
別のディレクトリにするのは、測定に使う`target/release`のバイナリを上書きしないためである。

```console
CARGO_PROFILE_RELEASE_DEBUG=line-tables-only CARGO_TARGET_DIR=target/debuginfo \
  cargo build --release --bin minase
RUST_BACKTRACE=1 target/debuginfo/release/minase --protocol usi
```

対局ハーネスは、エンジンのクラッシュと応答タイムアウトを`engine_failures:`の行に理由別に数える（[sprt.md](sprt.md)の「異常時の裁定」）。
0件でない測定は、採否に使う前に当該局の着手列を再現して原因を調べる。

## 修正の確認

修正は、次の3点を確かめてから採用する。

1. 修正を一時的に外すと失敗する回帰テストを追加する（[教訓](../lessons/confirm-regression-test-fails-without-fix.md)）。規則に関わるテストは、期待値をchu-shogi.mdの条文から導き、条文の番号をテストに書く。`cargo test`は整合検査（フィーチャ`invariants`）を常に有効にして走るので、テストの中の着手と探索も全検査を受ける。
2. 探索木を変えないはずの修正は、`bench`の局面ごとのノード数が変わらないことを`scripts/bench/bench_compare.py`で確かめる。
3. 探索木を変える修正のうち、棋力に影響し得るものは、[sprt.md](sprt.md)の手順で採否を決める。
