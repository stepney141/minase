# 詰み探索の変更を測る手順

本書は、詰み探索（`crates/minase/src/search/mate/`）の変更について、既存の解答を失わないことを確かめ、解答能力、速度、およびメモリを基準と比べる手順を定める。
詰み探索は対局の棋力に影響しないので、採否は[棋力測定](sprt.md)ではなく、詰め中将棋の問題集を解いた結果で決める。
測定の道具は、[2026年12月27日の最終測定](../measurements/mate-search-examination/mate-search-examination-final.md)のディレクトリ[`mate-search-examination-final/`](../measurements/mate-search-examination/mate-search-examination-final/)にある。
内訳は、条件を実行する`measure.sh`と`measure.py`、2つの出力を比べる`verify.py`、集計表を作る`tables.py`、交互測定を行う`alternate.py`、および同測定の完了条件を判定した`gate.py`である。
この道具は、検討を行う探索目標`examine`の出力（`mate-note`と`mate-notes`の行）を読む。
余詰の行（`mate-cook`）を出していた2026年12月25日以前の版どうしを比べるときは、[2026年12月25日の基準の測定](../measurements/mate-search-tsume-repetition/mate-search-tsume-repetition-phase0.md)のディレクトリ[`mate-search-tsume-repetition-phase0/`](../measurements/mate-search-tsume-repetition/mate-search-tsume-repetition-phase0/)にある`cmp.py`と`verify.py regression`を使う。
「入力をそろえる」の節で述べる対照の入力を作る`control_corpus.py`も、同ディレクトリにある。
工程ごとの所要時間を測る`timing.patch`は、[2026年12月23日の基準の測定](../measurements/mate-search-verifier-lightening/mate-search-verifier-lightening-phase0.md)のディレクトリ[`mate-search-verifier-lightening-phase0/`](../measurements/mate-search-verifier-lightening/mate-search-verifier-lightening-phase0/)にあり、同日のソースを前提にしている。
工程ごとの訪問数の内訳を取る`diag.patch`は、[2026年12月19日の基準の測定](../measurements/mate-search-defence-graphs/mate-search-defence-graphs-phase0.md)のディレクトリ[`mate-search-defence-graphs-phase0/`](../measurements/mate-search-defence-graphs/mate-search-defence-graphs-phase0/)にある。
コマンド例の`compute`は、測定機で重い計算をメモリの上限つきで起動するコマンドである。
測定記録に同梱したスクリプトは凍結しているので、手順を変えるときは新しい測定のディレクトリへ複製してから直す。

## 入力をそろえる

作品の局面と手順はリポジトリに含めない。
入力は次のとおりである。
3,257手詰の作品「摩天楼」の`matenro.json`、300手を超える長編7作品の`long_problems.csv`、および古典詰め中将棋の作品集（`positions.csv`と`problems.csv`の組）は、[2026年12月16日の最終測定](../measurements/mate-search-shortest-scaling/mate-search-shortest-scaling-final.md)の「コマンドライン」節の手順で原典から作る。
固定局面集は、リポジトリの`docs/measurements/mate-search/mate-search-corpus-v1/corpus.json`である。
「摩天楼」の縮小版2問の`tail_problems.csv`は、作意の第857手と第1,657手の直前の局面を、着手の履歴を持たない問題図にして作る。
周期型の2,507手詰の作品の`periodic-2507.sfen`は、問題図の拡張SFENを1行に書いたファイルであり、SHA-256は[診断の記録](../measurements/adhoc/mate-cook-revisits-in-a-periodic-2507-ply-problem.md)にある。
固定局面集の**対照の入力**は、`control_corpus.py`で作る。
対照の入力は、固定局面集の各項目について、入力の着手列を適用した後の局面を拡張SFENで取り出して着手列を空にし、`RuleSet`の反復規則を`repetition:fourfold-draw`に置き換えたものである。
元の固定局面集は、338局面のうち326局面が着手列を持ち、反復規則に`repetition:forbid-any`や`repetition:forbid-fourth`を指定した局面を含む。
対照の入力は、詰み探索の反復の扱いが違う版どうしを比べるときに、入力の規則と履歴による差を取り除くために使う。
リポジトリに含めない入力は、一時ディレクトリではなく`data/`の下に置く。
`/tmp`に置いた入力は再起動で失われる。

## 基準と候補をビルドする

基準は候補を切り出したコミット、候補は変更を1件だけ当てたコミットとする。
複数の案を比べるときは、案ごとに基準から別のworktreeを作る。
どちらも`cargo build --release -p minase --bin minase`でビルドし、実行ファイルをworktreeの外へ複製して、SHA-256を記録する。
測定の途中でビルドし直すと実行ファイルが入れ替わるので、測定には複製した実行ファイルだけを使う。

## 条件を実行する

条件は`measure.py`の`CONDS`が定める。
[2026年12月16日の最終測定](../measurements/mate-search-shortest-scaling/mate-search-shortest-scaling-final.md)から引き継いだ13条件（S、V、N、A、B、C、D、C2、L、M、T、NS、MS）、「摩天楼」の縮小版を解く2条件（TAIL、TAILH）、および周期型の2,507手詰を訪問数の上限1億で検討まで解く条件Pの、計16条件がある。
条件ごとの入力、探索目標、置換表の容量、および打ち切りは、[2026年12月25日の基準の測定](../measurements/mate-search-tsume-repetition/mate-search-tsume-repetition-phase0.md)の記録の表にある。
このうち条件L、M、T、およびPは、最短手数の確定と本手順の復元の後の工程まで行う条件であり、その探索目標を環境変数`MSDG_COOK_GOAL`で選ぶ。
現行の版には`examine`を、余詰の行（`mate-cook`）を出していた以前の版には`shortest_and_cooks`を渡す。
16条件のほかに、次の3条件がある。

- **条件M0**は、条件Mの目標を`shortest`にした条件であり、検討を使わない経路の結果と速度を比べるために使う。
- **条件M16**は、条件Mの置換表を16 MiBにした条件であり、検討の結果が容量によらないことを確かめるために使う。
- **条件K2**は、受け方の王駒が2枚ある問題70問を、置換表256 MiB、1問あたり200万訪問で解く条件であり、王手の条件ごとの探索量を比べるために使う。入力は、作品集のうち受け方に醉象が1枚ある問題の醉象を太子に置き換えて作り、`MSDG_TWO_ROYALS`で渡す。

王手の条件（USIオプション`MateCheck`）は、環境変数`MSDG_MATE_CHECK`で選ぶ。
省略すると既定の`all_royals`になり、`measure.py`はオプションを送らない。

```console
MSDG_OUT_DIR=<出力先> MSDG_REFEREE=<基準の実行ファイル> MSDG_EVAL=<評価ネット> MSDG_REPLAY=<input または diagram> \
MSDG_COOK_GOAL=<examine または shortest_and_cooks> \
MSDG_MATENRO=<matenro.json> MSDG_LONG=<long_problems.csv> MSDG_TAIL=<tail_problems.csv> \
MSDG_CORPUS=<corpus.json> MSDG_POSITIONS=<positions.csv> MSDG_PROBLEMS=<problems.csv> \
MSDG_PERIODIC=<periodic-2507.sfen> \
compute bash measure.sh <出力タグ> <エンジンの実行ファイル> <論理CPUの番号（カンマ区切り）> <条件>...
```

`MSDG_REFEREE`は、返された手順を別プロセスで再生して確かめる審判の実行ファイルであり、基準の実行ファイルを渡す。
目標`examine`では、注記に添えられた手順も、同じ審判で問題図から再生して確かめる。
`MSDG_REPLAY`は、返された手順の再生の方法である。
`diagram`は、入力の着手列を適用した後の問題図の拡張SFENから、履歴なしで、反復規則`repetition:fourfold-draw`の審判で再生し、手順の中に同じ局面が2回現れないことも確かめる方法である。
局面の比較では、拡張SFENの手数の欄を除く。
詰み探索は問題図以降の同一局面の再出現を攻め方の失敗とするので（[chu-shogi.md](../rules/chu-shogi.md)第34条）、現行の版が返した手順はこの方法で再生する。
`input`は、入力の規則と着手列のもとで再生する方法であり、詰み探索が反復を対局の規則で裁定していた以前の版の手順に使う。
`<エンジンの実行ファイル>`は、その実行で測る基準または候補である。
論理CPUの番号は、問題を並行して解くプロセスの割り当て先であり、番号の数が並列数になる。
条件は大文字で、空白で区切って並べる。
出力は`<出力先>/<出力タグ>-cond-<条件の小文字>.json`と同名の`.csv`である。
同じ名前の出力がすでにあると、`measure.py`はエラーで止まり、`measure.sh`は後続の条件も実行しない。
やり直すときは出力タグを変えるか、古い出力を消す。
「解答の維持を比べる」の節で述べる比較のために、条件Cと条件C2を対照の入力で測るときは、`MSDG_CORPUS`に対照の入力を渡す。

訪問数で打ち切る条件（V、N、A、C、C2、L、M、M0、M16、K2、NS、TAIL、TAILH、P）は、結論、訪問数、および手順が負荷によって変わらないので、高効率コアで並行して実行してよい。
時間で打ち切る条件（S、MS、B、D、T）は、ほかの重い処理と重ならない性能コアで実行する。
条件SとMSは1プロセス、条件B、D、およびTは5並列とする。
置換表1,024 MiBの条件（B、L、M、T、NS、TAIL、P）は審判プロセスと合わせて1ワーカーあたり約1.8 GiB、置換表4,096 MiBの条件MSは探索スタックと審判プロセスを含めて最大約7.5 GiBを使うため、`compute.slice`のメモリ上限を超えないよう同時に動かすワーカー数を絞る。
長い実行は、`systemd-run --user --slice=compute.slice --unit=<名前>`で起動する。
このユニットは対話シェルの`PATH`を引き継がないので、ユニットの中で`compute`や`cargo`を呼ぶときは、`systemd-run`に`-E PATH="$PATH"`を渡す。

## 解答の維持を比べる

現行の版どうしを比べるときは、条件ごとのJSONを`verify.py identical`で比べる。

```console
python3 -B verify.py identical <基準のJSON> <候補のJSON> --out <出力のJSON>
```

比べる項目は、問題と置換表の容量の組ごとの、時間と常駐メモリを除く探索統計、工程の進捗、最短手数の行（`mate-shortest`）、返した手順、および検討の注記の行（`mate-note`）と集計の行（`mate-notes`）である。
探索木を変えない変更では、訪問数で打ち切る全条件で`passed`になることを確かめる。
検討の結果が置換表の容量によらないことは、条件Mと条件M16の双方で集計の行が`status=complete`の問題について、`checkmate`の行、注記の行、および集計の行が一致することで確かめる。
`gate.py`は、この確認を含む[検討の機能を加えた設計書](../plans/archived/mate-search-examination.md)の完了条件を、余詰の行を出していた版を基準にして判定したスクリプトであり、閾値は同設計書のものに固定している。

以下の`cmp.py`と`verify.py regression`は、余詰の行を出していた以前の版どうしを比べる道具である。

`cmp.py`は、基準と候補の条件ごとのJSONを問題ごとに比べる。

```console
python3 cmp.py <出力先> <基準のタグ> <候補のタグ（カンマ区切り）> <条件（小文字、カンマ区切り）>
```

1行に、条件、候補、問題数、探索統計と手順が一致した問題数（`identical`）、基準が得て候補が得なかった段階の一覧（`lost`）、その逆の一覧（`gain`）、両者が確定した結論または最短手数の食い違いの一覧（`conflict`）、および異常のあった問題の数（`bad`）を出す。
段階は、検証済みの結論、最短手数の確定、本手順の復元、および余詰の判定の4つである。
`lost`または`conflict`が空でない候補と、`bad`が0でない候補は採用しない。
探索木を変えない変更では、条件Mと条件C2で`identical`が問題数と等しいことを確かめる。

`cmp.py`は条件Mではこれに加えて、最短手数の確定までの訪問数合計（`S`）と本手順の復元までの訪問数合計（`L`）およびそれぞれの基準比、ならびに余詰段階だけの訪問数の差（`cooks_delta`）も出力する。

全16条件をそろえた後の判定は、`verify.py`で行う。

```console
python3 -B verify.py regression <基準の出力先> <候補の出力先> <基準のタグ> <候補のタグ> --out <出力のJSON> \
  [--corpus-base-tag <対照の入力で測った基準のタグ>] [--include-cond-d]
```

`verify.py regression`は、16条件すべての出力がそろっていることを前提に、異常、食い違い、および損失がないことと、条件Mの本手順復元までの訪問数合計が基準の105%以下であることを調べる。
時間で打ち切る条件B、D、およびTでは、基準が240秒以内に得た段階を候補が保つことを調べる。
出力のJSONの`passed`が真でない候補は採用しない。
`improvements`は、条件NS、MS、TAIL、およびTAILH（`--include-cond-d`指定時は条件Dの検証済み結論も含む）で新たに得た段階と、条件Mで新たに終えた余詰の判定の一覧であり、`visits_s`と`visits_l`は条件Mの工程別訪問数の集計である。
`cond_p`は、条件Pで候補が余詰の判定まで終えたかどうかと、最短手数の確定までの訪問数の基準比であり、`passed`の判定には含まれない。

`--corpus-base-tag`を付けると、条件Cと条件C2の基準だけを、そのタグの出力（対照の入力で測った基準）から読む。
入力の反復規則と履歴によって結果が変わる以前の版を基準にして比べるときに使う。

入力の規則と履歴が結果を変えないことは、同じ版を元の入力と対照の入力で測り、`verify.py identical`に`--ignore-input`を付けて比べて確かめる。

```console
python3 -B verify.py identical <元の入力で測ったJSON> <対照の入力で測ったJSON> --ignore-input --out <出力のJSON>
```

比べる項目は、問題と置換表の容量の組ごとの、時間と常駐メモリを除く探索統計、工程の進捗、エンジンが出力した最短手数の行（`mate-shortest`）と余詰の行（`mate-cook`）、および返した手順である。
元の入力と対照の入力では規則の文字列と着手列が違うので、`--ignore-input`を付けて、これらを比べる対象から外す。

## 速度とメモリを比べる

速度と最大常駐メモリは、`alternate.py`で基準と候補を同じ性能コアで交互に各5回実行して比べる。

```console
compute taskset -c <コア> python3 -B alternate.py <条件> --core <コア> --input <入力> \
  --base <基準の実行ファイル> --candidate <候補の実行ファイル> --referee-engine <基準の実行ファイル> \
  --eval-file <評価ネット> --out <出力のJSON> --from search --to return \
  --base-replay <input または diagram> --candidate-replay <input または diagram> [--same-tree] [--problem <問題>]
```

`--from search`は表の確保と初期化を終えた時点、`--from request`は`go mate`を送る直前を起点にする。
表の確保や初期化を変える案は`--from request`で測る。
探索木を変えない案には`--same-tree`を付け、実行のたびに、基準と候補の探索統計と手順が一致することを確かめる。
`--base-replay`と`--candidate-replay`は、基準と候補のそれぞれが返した手順の再生の方法であり、意味は`MSDG_REPLAY`と同じである。
途中の工程で終える測り方（`--to shortest`など）をするときは、`timing.patch`を測るコードに合わせて直し、基準と候補のそれぞれに当ててビルドした実行ファイルを使う。
返答まで測る`--to return`では、このパッチは要らない。

出力のJSONの`summary`は、時間と最大常駐メモリの中央値、最小、および最大であり、`decision`は指標ごとの判定である。
基準の中央値から候補の中央値を引いた値を改善量、基準の最大値と最小値の差を測定の幅とする。
時間の改善量が幅を超え、かつ最大常駐メモリの悪化が幅以内のときに`adopted_for_speed`が真になり、時間または最大常駐メモリの少なくとも一方の改善量が幅を超えもう一方の悪化が幅以内のときに`adopted`が真になる。
速度を採否の条件にする測定では`adopted_for_speed`を使う。
条件Mの全問を1コアで10回実行すると、約1時間40分かかる。
同じ時間帯に他のコアで重い探索やビルドを並行させるとメモリの帯域競合で測定の幅が数秒から数十秒へ広がるため、採否に使う交互測定は他の重い処理を止めた状態で実行し、基準と候補は必ず同じ性能コアで交互に測る。
複数の交互測定を別々のコアで同時に走らせる場合は、1回の所要時間がほぼ同じ測定どうしに限る。
所要時間の違う測定を並べると、先に終わった測定の分だけ残りの測定の後半の回が速くなり、基準の5回の幅が広がる（[交互測定の教訓](../lessons/run-alternating-timings-alone-and-check-the-shared-memory-slice-first.md)）。
`compute.slice`はほかの作業と共有しているので、始める前に`compute.slice`の`memory.current`を確かめ、自分の全ジョブとの合計が`MemoryHigh`を超えない並列数にする。

複数の候補の採否指標を1つの表にまとめるときは、[2026年12月24日の単独測定](../measurements/mate-search-verifier-lightening/mate-search-verifier-lightening-candidates.md)のディレクトリにある`summarize_candidates.py`を使う。
このスクリプトは、比較元と候補のタグの組ごとに、条件別の一致数、喪失と獲得、最短手数の確定までの進捗の一致、条件Mの訪問数の比、長編4作品の本手順復元の訪問数、および交互測定の中央値と幅をJSONに出力する。
検証器の処理ごとの時間の比率は、[2026年12月23日の基準の測定](../measurements/mate-search-verifier-lightening/mate-search-verifier-lightening-phase0.md)のディレクトリにある`profile_phase0.py`で、フレームポインタつきの実行ファイルを`perf record`にかけて求める。

## 工程ごとの内訳を取る

訪問数が何に使われているかは、`diag.patch`を当てた診断用のビルドで、環境変数`MSDG_DIAG=1`を設定して実行すると取れる。
探索核と検証器の工程ごとの訪問数と時間、3つの表（置換表、記録表、下界表）の占有量と登録を断った理由、および上界を下げる工程の分岐別の展開数が、出力のJSONの各問題の`diag`に入る。
診断用のビルドは速度を歪めるので、時間の比較には使わない。
`diag.patch`は作った時点のソースを前提にしているので、探索核を変えた後は、変更後のコードに合わせて差分を直してから当てる。

探索核が攻め方の節点を展開した回数と、そのとき生成した候補手の数は、`mate-search-examination-final/`の`candidates.patch`を当てたビルドで、環境変数`MSE_DIAG=1`を設定して実行すると取れる。
受け方の王駒が2枚以上ある局面の分も別に数えるので、王手の条件（`MateCheck`）による候補手の数の違いを比べられる。

## 最短手数の証明を証明書に残す

製品の詰み探索が最短手数を確定できない長編では、[分岐ごとの証明書の道具](../measurements/mate-search-branch-certificates/mate-search-branch-certificates-tool/)を使って、最短手数の証明を証明書のファイルに残し、独立した検査器で検査し直せる。
この道具は製品に含まれず、測定記録と一緒に凍結してある（[製品に入れない決定](../adr/keep-per-branch-shortest-mate-certificates-in-a-tool-outside-the-product.md)）。
証明は、根からの攻めの戦略を示す上界の証明書と、検証済みの詰みの手順から攻め方が外れる王手（別の王手）ごとに下界を示す分岐の証明書からなる。
用語、形式、および検査の規則は[フェーズ2の記録](../measurements/mate-search-branch-certificates/mate-search-branch-certificates-phase2.md)にある。
この道具が製品のソースに当てる差分（`product/measurement.patch`）は、製品のコミット`d84f0d7f`の内容を前提にしている。
差分は、詰み探索が対局の状態（`Game`）と履歴を受け取っていた時点の処理に依存するので、詰み探索の入力を問題図の局面に改めた後のソースには当たらない。
下の手順では、製品のソースをコミット`d84f0d7f`から展開して使う。

手順は次のとおりである。

1. 製品のソースをリポジトリの外へ展開し、道具の`product/prepare.sh`（使い方はスクリプトの冒頭にある）で測定専用の差分を当てて、展開先でビルドする。上界の証明書を作る`mate-upper-certificate`と、手順5が使う`mate-bounded-query`ができる。
2. `mate-upper-certificate`に問題図のSFENを渡し、上界の手順と上界の証明書を作る。
3. `branch-certificates init`で、検査器に上界の証明書を検査させ、分岐の一覧を持つ目録を作る。
4. `branch-certificates all --round <番号>`を、番号を1から増やし、引数の訪問数と頂点数の上限を上げながら繰り返す。合格した分岐の証明書は巡回のたびに確定し、後の巡回は未解決の分岐だけを試す。
5. 未解決の分岐が残ったら、`branch-certificates bounded`を実行する。`mate-bounded-query`が返した履歴なしの上限つきdf-pnの不詰を、検査器が検査できる証明書に作り直す。
6. `branch-certificate-checker verify`を実行する。出力の`complete`が`true`のときだけ、上界が最短手数であることが証明されている。

生成部と検査器は、同じコミットからビルドしたものをそろえて使う。
巡回（手順4と手順5）を途中で止めた場合は、同じコマンドをもう一度実行すると、確定済みの証明書を検査し直してから続きを試す。
頂点数の上限を大きくした巡回はメモリを14 GiB近くまで使うので、`compute`を通し、ほかの測定と同時に動かさない。

## 記録する

結果は[測定記録の規約](../plans/README.md#測定記録)に従って`docs/measurements/<設計書名>/`へ書く。
基準と候補のコミット、実行ファイルのSHA-256、条件ごとの論理CPUと並列数、並行して動いていた処理、損失と獲得の一覧、および交互測定の中央値と幅を含める。
局面文字列を除いた個票（CSV）を同梱し、作品の局面と手順は同梱しない。
