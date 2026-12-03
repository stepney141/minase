# フェーズ0の資源測定の手順

`targets.tsv` は設計書の4範囲、69候補の測定対象である。
`scope` は設計書の範囲、`candidate` は候補番号、`crate` はCargoパッケージ、`target` は `lib`、`bin:<名前>`、`test:<名前>`（統合テスト）のいずれかである。
`features` は `default` または追加のフィーチャ名、`test` はハーネスが受け取る完全名である。
GC24だけはRustのテストではないが、設計書では「棋譜と測定記録の生成と再開」の11候補に含まれるので、`crate=python`、`target=test_select_validation_games` としてPython標準の `unittest` で測る。
除外したのはzeroと同梱のPythonの8候補（GC16〜GC23）である。

## 対応表の根拠

候補番号と範囲は `docs/plans/archived/test-granularity-fixes.md` の「適用範囲」の表に従った。
点検の `plans.md`、`protocol-harness.md`、`search-eval.md`、`core-trainer-python.md` の「テスト」欄にある対象に、各範囲の基点の変異で使った検査を加えた。
プロトコル、棋譜、学習器は各 `mutations.md` の「対象のテストと同じ判断を確かめた追加テスト」と `cases.py` の基点の選択、探索は `search-eval/mutations.md` の「基点で実行するテスト」と `selections.tsv` の選択を使った。
点検が「別契約なので残す」と記述したテストは、基点の変異で使っていない限り追加していない。
どちらの一覧にも載るテストは1行にまとめた。

- GH04は `protocol-harness.md` の当該行で行番号だけが挙がる「同じ固定費」の例と、既定の置換表を小さくできる実探索の例を含む。GH05も同表で行番号だけが挙がる盤、規則および表示の例を含む。
- GH06の「他のrandom着手テスト」は基点の変異一覧と同じく `usi_random::tests` の7件を指す。GH18とGC01の一部、GH26の冒頭や数表だけを指す記述も、テスト内の部分だけは別プロセスで起動できないので、テスト関数全体を測る。
- GP07、GS07、GS16には、フィーチャ `tuning` の `tuning_parameters_in_isolated_process` の特定シナリオが対応する。本表では呼び出し先の補助関数やシナリオを独立したテストとして数えず、通常どおり親のテストを丸ごと起動する。この値には、候補が指さないシナリオの費用も含まれる。
- GS09の順位の統計は `search-stats` を必要とするため、統計と調整のテストだけを `search-stats,tuning` のバイナリで測る。GS05の `accumulator_counts_include_all_workers_and_exclude_previous_runs` は既定のバイナリにも含まれる。変異の探索の一覧では補助を含めて一様にフィーチャを有効にしているが、資源測定では既定で存在するテストを既定のバイナリで測る。
- GC15の `core-trainer-python.md` の「ほか `is_generated` を使う名指しの着手」には、`lion_capture.rs` で `is_generated` を直接呼ぶテストをすべて含めた。合法手の集合だけを主張するテストには広げていない。

## 計時と操作の数え方

Rustのテストは Cargo が作ったテストバイナリを `--exact --test-threads=1 <完全名>` で起動する。
GC24には `python3 -B -m unittest -v <完全名>` を使う。
1件ずつ順に、`nice -n 10` の下で、まず `/usr/bin/time -v` で測る。
経過秒はGNU timeの経過時刻を秒に直した値であり、最大常駐メモリのMBは点検の実測と同じくKiBを1,024で割った値である。
時間とメモリには計時下の実行だけを使い、次のトレース下の実行は混ぜない。

次に同じテストを `strace -f -e trace=clone,clone3,fork,vfork,openat` の下で別に起動する。
プロセス数はテスト本体と子孫の、成功した `fork`、`vfork`、および `CLONE_THREAD` のない `clone` または `clone3` の回数である。
`clone3` は同じ生成操作の新しいシステムコールであるため `clone` と同じ分類にし、失敗した `clone3` と、その後に成功した `clone` は合計1回とする。
テストの最初のプロセス、`execve`、計測器のプロセスは数えない。
スレッド数は `CLONE_THREAD` のある `clone` または `clone3` の成功回数であり、テストハーネス自身が作るスレッドも含む。

ファイルを作る操作の数には、`O_CREAT` の付いた `openat` が非負のファイル記述子を返した回数だけを含める。
一時ディレクトリでの成功と、既存ファイルを `O_CREAT` 付きで開き直した成功も数える。
失敗、フラグを伴わない `openat`、`open`、`mkdir` および `mkdirat` は数えない。
したがって、操作数は新規にできたファイルの個数とは一致しない。
トレースの呼び出し開始と再開が別行に出たときは、スレッドIDで結び直して戻り値を1回だけ読む。

同じテストが複数の候補を担当していても、1回の測定で起動するのは計時とトレースの各1回だけである。
`baseline.tsv` では候補ごとに同じ結果を記録し、範囲の合計では同じ範囲内の同じテストを1回と数える。
範囲をまたぐ同じテストは各範囲に1回ずつ含める。
RSSの合計は個別のピークの和であり、同時使用量ではない。
テスト一覧に完全名がない行は「テストなし」と記録し、次の行へ進む。
実行した場合は、計時とトレースの両方で指定の1件が成功したことを確認する。
失敗時はTSVの理由と出力先の `.logs/` を参照する。
各実行の最初と最後の負荷平均は、出力先と同名の `.uptime` に記録する。

## ビルドと再測定

基点の測定には `e473d33598004e6c7a6b712c8da182543a5bf01c` の隔離したコピーを使った。
SPSAなどにはコンパイル時のマニフェストのパスからGitを参照し、リポジトリ内の `target/` に一時ファイルを書くテストがあるため、ビルドとテストを `resources/source/` 以下に閉じ込めた。
通常の `test` プロファイルのまま、`CARGO_BUILD_JOBS=3` と `nice -n 10` を使った。
このディレクトリを `r`、対象ソースの絶対パスを `source` として、ソースの根で次を実行する。`TMPDIR` は測定成果物のディレクトリ内に置く。

```bash
export CARGO_BUILD_JOBS=3 CARGO_TARGET_DIR="$source/target" TMPDIR="$r/tmp"
mkdir -p "$TMPDIR"
nice -n 10 cargo test --locked -p minase -p minase-core -p minase-trainer --lib --tests --no-run --message-format=json > "$r/build-default.jsonl" 2> "$r/build-default.log"
nice -n 10 cargo test --locked -p minase --lib --features search-stats,tuning --no-run --message-format=json > "$r/build-features.jsonl" 2> "$r/build-features.log"
```

CargoのJSONの `reason=compiler-artifact`、`profile.test=true`、`executable` のある項目が使用するバイナリである。
パッケージ、ターゲット、フィーチャに対応するパスを `--binary CRATE/TARGET/FEATURES=PATH` として渡す。
GC24の場合は同じオプションに `python/test_select_validation_games/default=<対象ソース>/scripts/lishogi/test_select_validation_games.py` を渡す。
`--source-root` は各Cargoパッケージの作業ディレクトリを決めるので、バイナリを作ったソースの根を指定する。

```bash
python3 -B "$r/measure.py" --source-root "$source" --strace "$(command -v strace)" \
  --targets "$r/targets.tsv" --output "$r/one-test.tsv" \
  --binary "minase/lib/default=/path/to/minase-test-executable"
```

この例では対応表を `minase/lib/default` の行だけに絞るか、必要なすべての `--binary` を指定する。
変更後は同じ引数の形で、そのビルドのパス、新しいテスト名を並べたTSV、および別の出力先を渡す。
実行時間には測定時の負荷が影響するので、前後の経過秒は参考値とする。
