# 旧系列の評価関数で探索量が増える局面と読み直しの内訳

## 目的

現行の第3世代の評価関数と、旧系列の2本の評価関数を比べた。
旧系列の2本のうち、v2.6.0に内蔵していた重みを使うものを旧版と呼ぶ。
もう一方はv2.6.0の後に[駒の価値を初期値にして学び直した評価関数](../nnue-material-linear-init/nnue-material-linear-init-noninferiority-ltc.md)を元に、序中盤の駒の位置の点数を対局結果に合わせて直したもので、以下では補正版と呼ぶ。
[深さ15での測定](direct-screlu-throughput.md)では、旧系列の評価関数を使うと1秒あたりに読める局面数が増えたが、深さ15までの総探索局面数も増えた。
深さを16に上げ、どの処理に時間を使うのか、評価値が予想の範囲を外れたために同じ深さの探索をやり直す負担がどの局面に集中するのかを調べた。
固定局面集の特定の局面に結果が左右される可能性があるので、過去の自己対局からも64局面を取り、重みを固定して[探索係数の影響](direct-screlu-search-activation.md)を切り分けた。

## コマンドライン

次の手順は対局記録と実行ファイルのキャッシュがあるリポジトリのルートからBashで実行する。
[計数用の出力を加えるスクリプト](./direct-screlu-search-profile/insert_trace.py)は一時ディレクトリに取り出したソースだけに適用する。
探索を始める局面を根と呼び、探索の深さを1手ずつ増やす過程で各深さを読み終えるまでを1反復と呼ぶ。
根で候補手を1つ読むたびに、その手に使った探索局面数を数えた。
全候補を読み終えるか上端以上の値を得て残りを打ち切ると、その時点での深さと評価値の範囲、返り値、最善手、探索局面数を出力した。

[処理別の集計](./direct-screlu-search-profile/profile_search.py)には[既存のスクリプト](../teacher-generation-speedup/teacher-generation-speedup-engine/inline_prof.py)を使った。
集計を速めるため、実行ファイルのメモリ上の配置を調べる段階に限り、呼び出し履歴とインライン展開の情報を出力しないようにした。
統計を取るビルド、処理別に負荷を測るビルド、根での記録を加えたビルドのいずれについても、`bench`コマンドが使う[固定15局面](../../../crates/minase/src/diagnostics/bench.rs)で通常ビルドと最善手、評価値、深さ、探索局面数が一致することを確かめた。

[自己対局からの抽出と探索](./direct-screlu-search-profile/trace_games.py)では、全条件で記録の有無によって各反復の探索結果と最善応手列が変わらないことを確認した。
さらに[根での探索の集計](./direct-screlu-search-profile/report_trace.py)では、候補手ごとの局面数が根での合計と合い、全反復の合計がエンジンの報告と合うことを確かめた。
最後に、[同じ局面での比較](./direct-screlu-search-profile/compare.py)で探索係数を変えたときの探索局面数と最善手の変化を調べた。

```bash
set -euo pipefail
rev=e057548780ba86738fd1c25bcd67ab24b49b7430
src=$PWD/data/worktrees/direct-screlu-evaluation/docs/measurements/adhoc/direct-screlu-search-profile
base=$PWD/target/match-cache/$rev/minase
gen3=/mnt/synology_nas/minase/nnue/nets/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin
v260=$PWD/data/direct-screlu-evaluation/2a5925b289d966f57d7e85e2cc779d8c2d03fbc702eaaff33c7ece538442b27b.bin
corrected=$PWD/data/direct-screlu-evaluation/d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451.bin
d=$(mktemp -d)
mkdir "$d/src" "$d/normal" "$d/tuning" "$d"/tuning/{current,window,other,all}
git archive "$rev" Cargo.lock Cargo.toml .cargo crates | tar -xf - -C "$d/src"
(
    cd "$d/src"
    build=(cargo build --release --offline --locked -p minase --bin minase)
    "${build[@]}" --features search-stats
    cp target/release/minase "$d/stats"
    flags='-C target-cpu=native -C llvm-args=-inline-threshold=1000 -C force-frame-pointers=yes'
    CARGO_PROFILE_RELEASE_DEBUG=1 CARGO_TARGET_DIR=target/prof RUSTFLAGS="$flags" "${build[@]}"
    cp target/prof/release/minase "$d/minase"
    "${build[@]}" --features tuning
    cp target/release/minase "$d/tune"
    python3 -I "$src/insert_trace.py"
    "${build[@]}"
    cp target/release/minase "$d/trace"
    "${build[@]}" --features tuning
    cp target/release/minase "$d/trace-tune"
)

prof=docs/measurements/teacher-generation-speedup/teacher-generation-speedup-engine/inline_prof.py
sed "s/'--show-mmap-events'/'--show-mmap-events','--hide-call-graph','--no-inline','-F','tid'/" \
    "$prof" > "$d/inline_prof.py"
for net in "$gen3" "$v260" "$corrected"; do
    sha=$(basename "$net" .bin)
    root="$d/${sha:0:8}"
    cat > "$root.input" <<EOF
setoption name RuleSet value lishogi
setoption name Threads value 1
setoption name USI_Hash value 256
setoption name EvalFile value $net
isready
bench depth 16 threads 1 repetitions 1
quit
EOF
    for period in 2000003 1999993; do
        a="$root-$period"
        taskset -c 3 "$d/stats" --protocol usi < "$root.input" > "$a.stats"
        taskset -c 3 "$base" --protocol usi < "$root.input" > "$a.bench"
        taskset -c 3 perf record -N -o "$a.data" --user-callchains --call-graph fp \
            -e "cpu_core/cycles,period=$period/u" -- "$d/minase" --protocol usi \
            < "$root.input" > "$a.prof"
        for ext in bench stats prof; do
            grep -qF "info string network_sha256 $sha" "$a.$ext"
        done
        python3 -I "$src/profile_search.py" "$d/inline_prof.py" "$d/minase" "$a"
    done
    taskset -c 19 "$d/trace" --protocol usi < "$root.input" > "$root.bench" 2> "$root.trace"
    for f in "$root.bench" "$root-2000003.bench" "$root-1999993.bench"; do
        grep -E '^info string (position=|summary:)' "$f" | sed 's/ elapsed=.*//' > "$f.check"
        cmp "$f.check" "$root.bench.check"
    done
    python3 -I "$src/report_trace.py" bench "$root"
done

taskset -c 19 python3 -I "$src/trace_games.py" normal "$base" "$d/trace" "$d/normal" \
    "$gen3" "$v260" "$corrected"
python3 -I "$src/report_trace.py" games "$d"/normal/{41502087,2a5925b2,d7a1edb6}
taskset -c 18 python3 -I "$src/trace_games.py" tuning "$d/tune" "$d/trace-tune" \
    "$d/tuning" "$v260"
taskset -c 19 python3 -I "$src/trace_games.py" tuning "$d/tune" "$d/trace-tune" \
    "$d/tuning" "$corrected"
for f in {2a5925b2,d7a1edb6}.{games,log}; do
    cmp "$d/normal/$f" "$d/tuning/current/$f"
done
for group in current window other all; do
    python3 -I "$src/report_trace.py" games "$d/tuning/$group"/{2a5925b2,d7a1edb6}
done
python3 -I "$src/compare.py" "$d/tuning"
```

## エンジン

コミット`e057548780ba86738fd1c25bcd67ab24b49b7430`に固定し、規則は`lishogi`、探索は1スレッド、過去の探索結果を保存する置換表は256 MBとした。
[旧実装と照合した重み](../direct-screlu-evaluation/direct-screlu-evaluation-compatibility.md)を使った。
コマンドで指定した重みファイルの名前から拡張子を除いた文字列が、重みのSHA-256である。

| ビルド | 実行ファイルのSHA-256 |
|---|---|
| 通常（`$base`） | `7c96519496e3dcb0e87c269a28eed76d7557aac361a9f237085c9eae6373f24d` |
| 探索統計を有効にしたもの（`stats`） | `c7918c262d7903f917006c656b5c39e531150bdab4c4b97944fd11a46cc8def5` |
| 呼び出し履歴を調べるためのもの（`$d/minase`） | `18a11f5f0f30a763215310df3568c6af336e6b29b084a53c2906ae80772be26a` |
| 根で記録するもの（`trace`） | `a905d98637bc9e6e62b1a33f99ea0be6df9bee508eb1d204f7a57a0dfef17b87` |
| 係数を指定できるもの（`tune`） | `6ab70613af14b19616b0e7e33afb71d9fc096f1b0a2898dc9e7bcf16cdd2c7e7` |
| 係数を指定でき、根で記録するもの（`trace-tune`） | `2ae32d49e03a9d2d25acb747ca9e7c0963d9757d8cdbdaee8b616894af72d0db` |

## 環境

2026年12月13日にIntel Core Ultra 7 265KFを搭載した作業機で、Linux 6.18.65-1-lts、Rust 1.100.0、Python 3.14.10、perf 7.3.6-1、GNU addr2line 2.47を使った。
物理コア、論理コアはともに20個である。
処理ごとの負荷を調べるときは性能コアの論理コア3に固定し、根での記録には論理コア18と19を使った。
各重みについて処理ごとの負荷を2回ずつ測った。
補正版の1回目には別の詰み探索と常駐の対局エンジンが動いていた。
2回目も同じ作業機で論理コア0を使う詰み探索の測定が進んでいた。
ここでは実行時間の差を比較せず、処理別の標本割合と探索局面数を調べる。

## 結果

### 固定15局面で時間を使う処理

深さ16でプロセッサの実行サイクルを一定の間隔で標本に取り、処理ごとに呼び出し履歴に現れた標本数を数えた。
1回目の間隔を2,000,003サイクル、2回目を1,999,993サイクルとした。
実行ファイルの起動や探索前の準備を除くため、`search_iteration`、`search_root`、`negamax`、`quiesce`のどれかが呼び出し履歴にある標本を分母にした。
割合には呼び出し先も含め、同じ関数が1標本に何回現れても1回と数えた。
複数の列に同じ標本を数えることがあるので、割合を足し合わせることはできない。

| 重み | 回 | 探索中の標本数 | 静止探索 | 通常探索で次の手を取り出す処理 | 置換表の照会 | 局面の評価 | 評価関数の出力部 |
|---|---:|---:|---:|---:|---:|---:|---:|
| 第3世代 | 1 | 7,803 | 38.43% | 30.90% | 9.98% | 13.21% | 9.64% |
| 第3世代 | 2 | 7,891 | 38.17% | 30.81% | 10.59% | 13.93% | 10.53% |
| 旧版 | 1 | 9,759 | 34.42% | 34.01% | 12.87% | 4.83% | 1.56% |
| 旧版 | 2 | 9,777 | 33.71% | 34.77% | 12.36% | 4.98% | 1.96% |
| 補正版 | 1 | 20,703 | 36.41% | 30.09% | 15.67% | 5.90% | 2.21% |
| 補正版 | 2 | 19,644 | 35.24% | 31.25% | 15.25% | 5.89% | 2.17% |

静止探索は探索の末端で駒の取り合いなどを読む処理である。
表の割合を示す5列は左から`quiesce`、`MovePicker::next`、`TranspositionTable::probe`、`evaluate_at`と、評価関数の出力を求める関数に対応する。
出力部は第3世代では`LayerStackNetwork::dense`、他の2本では`DirectNetwork::breakdown`である。
局面の評価中に出力部を呼ぶと、その標本は両方の列に入る。
旧系列の出力部が占める割合は1.56〜2.21%にとどまった。
一方で、置換表の照会には旧系列でも1割以上の標本が集中した。
2回目に探索中の全標本のうち、置換表から読み出した値を展開する`unpack_critical`自体で採取された割合は、第3世代で10.53%、旧版で12.24%、補正版で15.06%だった。
この計測だけではメモリの読み出しを待つ時間と演算の時間を分離できない。

探索統計では、3種類とも通常探索と静止探索のそれぞれで、関数の呼び出し回数と置換表の照会回数が一致した。
置換表の情報でその先を読まずに済んだ回数を、各照会回数で割った値も示す。
この呼び出し回数と、[着手を適用するたびに数える探索局面数](../../adr/count-nodes-per-move-on-shared-counter.md)は定義が異なる。

| 重み | 通常探索の照会回数 | 通常探索の打ち切り率 | 静止探索の照会回数 | 静止探索の打ち切り率 |
|---|---:|---:|---:|---:|
| 第3世代 | 1,284,027 | 4.45% | 2,012,272 | 7.74% |
| 旧版 | 1,735,993 | 4.59% | 2,902,576 | 7.98% |
| 補正版 | 4,086,372 | 3.35% | 7,119,573 | 7.36% |

置換表でその先の探索を打ち切れなくても、記録されている情報は手の順序付けや静的評価の再利用に使える。
打ち切り率だけでは照会を省いたときの損得は分からないので、[置換表の行を先読みしない判断](../../adr/do-not-prefetch-transposition-table-entries.md)は変えない。

### 固定局面集の総探索局面数を左右した1局面

補正版では、[固定局面集](../../../crates/minase/src/diagnostics/bench.rs)の第4局246手目の局面だけで、深さ16までの探索局面数の70.49%を占めた。
この1局面を除くと、旧版と補正版の総探索局面数の差は27,809局面に縮む。
この除外は偏りの大きさを確かめるために測定後に行った。

| 重み | 15局面の合計 | 1局面あたりの中央値 | 第4局246手目 | 残る14局面の合計 |
|---|---:|---:|---:|---:|
| 第3世代 | 3,005,860 | 117,148 | 558,147 | 2,447,713 |
| 旧版 | 4,175,305 | 165,782 | 1,291,030 | 2,884,275 |
| 補正版 | 9,869,090 | 131,784 | 6,957,006 | 2,912,084 |

minaseは[前回までの結果から評価値の範囲を予想して探索する](../../adr/center-aspiration-windows-on-the-best-move-average-and-move-both-edges-on-failure.md)。
値が範囲の端に達するか、範囲を外れると、その範囲を動かして同じ反復を読み直す。
以下では同じ反復の2回目以降に使った探索局面数だけを読み直しの分とし、1回目に費やした分は含めない。
[上端に達した後に深さを減らす](../../adr/reduce-aspiration-depth-after-fail-highs-and-late-iterations.md)ため、根から実際に読む深さが反復の番号より小さい場合がある。

補正版で第4局246手目を読んだときの最後の3反復を示す。
両端の値と返り値は探索内部の整数値で、下端での返り値は上界、上端での返り値は下界である。

| 反復 | 実際の深さ | 下端 | 上端 | 返り値 | 結果 | 探索局面数 |
|---|---:|---:|---:|---:|---|---:|
| 14 | 14 | −3,710 | −3,318 | −3,710 | 下端に達した。 | 116,708 |
| 14 | 14 | −3,906 | −3,710 | −3,815 | 完了した。 | 454,669 |
| 15 | 15 | −3,956 | −3,526 | −3,956 | 下端に達した。 | 2,334,671 |
| 15 | 15 | −4,171 | −3,956 | −3,956 | 上端に達した。 | 20,027 |
| 15 | 14 | −4,171 | −3,559 | −3,958 | 完了した。 | 396,576 |
| 16 | 15 | −4,169 | −3,705 | −4,048 | 完了した。 | 3,515,511 |

反復14の2回目と反復15の2、3回目を合わせると、読み直しは871,272局面で、この局面に費やした全体の12.52%だった。
反復15と16の1回目だけで5,850,182局面を読んだ。
反復16では読み直しはなく、最善手が前回の`12e11e`から`10l9k`に変わった。
最善手は候補90手のうち31番目で、それより前の30手に2,635,406局面、最善手に601,678局面、その後の59手に278,427局面を使った。
[根で手を調べる順序](../../adr/order-root-moves-by-previous-subtree-nodes.md)が変わると残りの探索も変わるため、最善手より先に調べた分をそのまま節約できるとは限らない。

### 自己対局から取った64局面での追試

[旧教師30本で学んだ重みと第3世代の対局](../../plans/nnue-halfkp-vm-gen3-evaluation.md)で、同じ開始手順から先後を入れ替えた2局を1ペアとした。
先頭64ペアの各第1局から1局面ずつ取った。
手番が偏らないよう、最初の4ペアでは開始手順を含む60、120、180、240手目の直後を、次の4ペアでは61、121、181、241手目の直後を選び、この順序を8回繰り返した。
各手数帯16局面のうち先手番と後手番は各8局面である。
全局面で深さ14まで読み、時間や探索局面数には上限を設けなかった。

反復2〜14の計832回について、直前の反復と最善手が違う回数を数えた。
最善手が変わった反復について、新しい最善手より前に調べた手に費やした局面数を合計した。
同じ反復で読み直しがあったときは、最後の探索だけを使った。
この合計が反復2〜14の総探索局面数に占める割合は、補正版で3種類のうち最も低かった。
第4局246手目だけを根拠に、補正版で最善手を見つけるのが一様に遅いとはいえない。

| 重み | 最善手が変わった回数 | 新しい最善手の順位の中央値 | 新しい最善手より前の探索局面数 | 反復2〜14の探索局面数 | 割合 |
|---|---:|---:|---:|---:|---:|
| 第3世代 | 192 | 3.5 | 1,025,626 | 5,422,727 | 18.91% |
| 旧版 | 192 | 3 | 554,973 | 4,634,472 | 11.97% |
| 補正版 | 184 | 2.5 | 463,632 | 4,860,763 | 9.54% |

一方、反復1〜14の総探索局面数に占める読み直しの割合は旧系列で高かった。
補正版では44ペア目の第1局の240手目だけで1,061,211局面を読み、うち741,050局面が読み直しだった。
補正版の読み直しの割合は全局面を合わせると28.15%だが、局面ごとの割合の中央値は4.67%だった。
測定後に3種類の重みすべてでこの1局面を除いて計算すると、旧版と補正版の割合が近づいた。

| 重み | 全64局面の探索局面数 | 読み直しの探索局面数 | 読み直しの割合 | 局面ごとの割合の中央値 | 44ペア目を除く63局面での割合 |
|---|---:|---:|---:|---:|---:|
| 第3世代 | 5,436,827 | 295,753 | 5.44% | 0.00% | 5.41% |
| 旧版 | 4,646,501 | 867,905 | 18.68% | 12.24% | 16.79% |
| 補正版 | 4,872,964 | 1,371,559 | 28.15% | 4.67% | 16.54% |

### 評価値の範囲を決める係数と残る探索係数

[以前の比較と同じ83項目](direct-screlu-search-activation.md)を2群に分け、各群について現行の値を使うかv2.6.0の値を使うかを切り替えた。
1群目は[評価値の範囲を決める処理](../../../crates/minase/src/search/alphabeta/root.rs)で使う3項目である。
`AspirationDelta`と`AspirationScoreWidth`で最初の範囲の半幅を決め、`AspirationGrowth`で読み直すときの広げ方を決める。
それぞれ現行版では49、12、185で、v2.6.0では95、5、156である。
2群目は残る80項目で、時間管理の18項目と`FmScale`はどの条件でも変えていない。

探索係数をすべて現行のままにすると、`trace-tune`と`trace`で候補手ごとの記録まで一致した。

次表の増減率は、重みをそろえ、全係数を現行の値にした場合を基準とした。
局面ごとに探索局面数の増減率を出した中央値と、探索局面数を合計してから求めた増減率を区別した。

| 重み | v2.6.0の値を使う項目 | 総探索局面数 | 読み直しの割合 | 合計の増減率 | 増減率の中央値 | 探索局面数が減った局面数 | 最善手が変わった局面数 |
|---|---|---:|---:|---:|---:|---:|---:|
| 旧版 | 範囲の3項目 | 4,962,327 | 12.00% | +6.80% | +3.73% | 30 | 33 |
| 旧版 | 残る80項目 | 2,992,679 | 38.04% | −35.59% | −28.46% | 54 | 29 |
| 旧版 | 全83項目 | 3,092,642 | 18.66% | −33.44% | −24.96% | 55 | 33 |
| 補正版 | 範囲の3項目 | 4,517,547 | 9.83% | −7.29% | −1.41% | 33 | 32 |
| 補正版 | 残る80項目 | 2,599,447 | 28.02% | −46.66% | −35.82% | 53 | 28 |
| 補正版 | 全83項目 | 2,810,591 | 14.34% | −42.32% | −26.68% | 49 | 26 |

## 結論

補正版で深さ16まで読んだ固定15局面では、1局面が総探索局面数の約7割を占めた。
自己対局から取った64局面を深さ14まで読んだときは、旧系列の2本とも第3世代より読み直しの割合が高く、総探索局面数は少なかった。
標本と深さが異なるため、どちらか一方だけで対局中の負荷を代表させることはできない。

評価値の範囲を決める3項目だけをv2.6.0の値に戻すと、どちらの重みでも読み直しの割合は下がるが、旧版の重みでは総探索局面数が増えた。
残る80項目をv2.6.0の値に戻すと、どちらの重みでも範囲の設定にかかわらず、総探索局面数が減った。
全83項目を戻すと、旧版で64局面中33局面、補正版で26局面の最善手が変わった。
探索量を減らしたことで有力な手を見落としていないかは、この測定からは判断できない。
[重みの選別](../../plans/archived/direct-screlu-evaluation.md)とは切り分け、同じ重みで探索係数だけを変えた対局で確かめる必要がある。
