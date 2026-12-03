# ふるまいと速度の基点

基点はコミット `e473d33598004e6c7a6b712c8da182543a5bf01c` の既定フィーチャのreleaseビルドである。
以下のコマンドは作業ツリーの根で実行した。
スクリプトはPython 3.11以上の標準ライブラリを使う。

## 入力ネット

| 用途 | パス | SHA-256 |
|---|---|---|
| αβ探索の`bench`、教師生成 | `crates/minase/nets/test-layer-stack.bin` | `1aae95c631a25800cd277b185be1f4a9547aea48511105ffd886c56ae74916b3` |
| CECPの初手 | `/mnt/synology_nas/minase/nnue/nets/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin` | `415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9` |
| 初期PSTの元ファイル | `crates/minase/nets/pst-init.bin` | `8e82a245009b08ed81c149e26fa8fe42e2c7eb82a5d324047b57bc53972f444f` |
| ふるまい比較用の初期PST | `docs/measurements/test-granularity-fixes/test-granularity-fixes-phase0/behavior/pst-init-lishogi.bin` | `ccb9c9f03efa781b3164961a2799a09bd3cda610d40129e6b504e960db6c4543` |

`selfplay generate`の規則はLishogiに固定されている。
追跡されている初期PSTはJCSAであり、そのまま渡すと学習器が教師と規則の不一致を拒否する。
比較専用の初期値として、MNPT版3の規則欄（16〜47バイト）だけをLishogiにした写しを使う。
重み、駒価値、勝率尺度および本体の検査和は変えない。
この写しは棋力測定や配備には使わない。

```sh
d=docs/measurements/test-granularity-fixes/test-granularity-fixes-phase0/behavior
b=../../test-plans-base/target/release
net=crates/minase/nets/test-layer-stack.bin
python3 - "$d" <<'PY'
import hashlib
from pathlib import Path
import sys
source = Path('crates/minase/nets/pst-init.bin').read_bytes()
assert hashlib.sha256(source).hexdigest() == '8e82a245009b08ed81c149e26fa8fe42e2c7eb82a5d324047b57bc53972f444f'
Path(sys.argv[1], 'pst-init-lishogi.bin').write_bytes(source[:16] + b'L1,L2,P0,P3,R1,E1,E3'.ljust(32, b'\0') + source[48:])
PY
sha256sum "$net" "$d/pst-init-lishogi.bin"
```

## ふるまいの採取と比較

```sh
for out in base base-repeat; do
  PYTHONPATH="$d/../timing" nice -n 19 python3 -B "$d/capture.py" "$b/minase" "$b/minase-trainer" "$d/$out" \
    --net "$net" --pst-init "$d/pst-init-lishogi.bin" \
    --commit e473d33598004e6c7a6b712c8da182543a5bf01c
done
python3 -B "$d/compare.py" "$d/base" "$d/base-repeat"
```

`capture.py`には、エンジン、学習器、新規の出力ディレクトリ、2種のネット、ビルド時のコミットの完全なSHAを渡す。
変更後も同じ条件で、両バイナリのパス、出力先および`--commit`だけを変えて採取する。
`compare.py`には、基点と変更後の出力ディレクトリを渡す。
一致で0、不一致で1、ファイルの欠落や無効な入力で2を返す。

基点2回は全範囲で一致した。
[`base/behavior.json`](base/behavior.json)と[`base-repeat/behavior.json`](base-repeat/behavior.json)には、比較する欄だけが入る。
教師のヘッダに書かれたコミットは、各回で`--commit`と照合し、比較対象外の`teacher-generation.json`に保存する。
実行時刻、所要時間、最大常駐メモリ、チェックポイント全体のハッシュは比べない。

| 範囲 | 比較した内容 |
|---|---|
| プロトコル | `usi`への13行と`xboard`後の`protover 2`への16行。校正用`random`同士の2局（82手と222手）の着手列と、終局理由・勝敗。 |
| 探索 | `bench`の15局面それぞれのノード数と最善手。 |
| 棋譜と測定記録 | 教師ファイルの規則、8局634局面のSFENと先獅子の状態、着手、探索値と対局結果による教師値。 |
| 学習器 | 4種の整数ネットのファイルのSHA-256。 |

比較器の不一致も確認した。
`jq '.search.initial.nodes += 1'`で初期局面のノード数を734から735へ変えた`behavior.json`の写しを渡すと、比較器がその差を示し、終了コード1を返した。

### 採取するコマンドと学習設定

`capture.py`が起動する主要なコマンドを以下に示す。
`$work`は出力先の中に作る一時ディレクトリで、採取が済むと消す。
通信は各行を標準入力へ送り、最後に`quit`を送る。

- USI：`minase --protocol usi --search alphabeta`に`usi`。
- CECP：`minase --protocol cecp --search alphabeta`に`xboard`、`protover 2`。
- `bench`：同じUSI起動に`usi`、`setoption name RuleSet value JCSA`、`setoption name EvalFile value <固定ネットの絶対パス>`、`isready`、`bench depth 3 threads 1 repetitions 1`。

```sh
"$b/minase" match run --run-dir "$work/match" --seed 1701 --rules JCSA \
  --max-ply 512 --candidate random --baseline random --each depth=1 --concurrency 1 elo --pairs 1
"$b/minase" data selfplay generate --eval-file "$net" --output-dir "$work/teacher" \
  --seed 8 --games 8 --chunk-games 8 --nodes 64 --max-ply 512 \
  --random-moves 0 --concurrency 1 --hash-mb 1
teacher="$work/teacher/teacher.mnsd"
"$b/minase" data selfplay inspect --dump 8 "$teacher"
```

4種とも直前に生成した同じ`teacher.mnsd`を使う。
教師のシード8では、学習に使える局面が訓練と検証の両方に入る。
学習はCPUで、シード1、1スレッド、バッチ16、検証の量子化標本は最大16局面、探索値の混合比は1。
NNUEは1更新、残りは1エポックとし、時間制限で打ち切らない。

```bash
common=(--data "$teacher" --threads 1 --seed 1 --batch 16 --lambda 1 --validation-sample 16)
epoch=(--epochs 1 --patience 1 --teacher-cp-per-logit calibrate)
"$b/minase-trainer" nnue train layerstack "${common[@]}" --output-dir "$work/nnue" \
  --device cpu --rules lishogi --teacher-cp-per-logit 600 --superbatches 1 \
  --batches-per-superbatch 1 --validation-superbatches 1 --lr-schedule constant:1
"$b/minase-trainer" pst train "${common[@]}" "${epoch[@]}" --output-dir "$work/pst" \
  --init "$d/pst-init-lishogi.bin" --removal-reference init
"$b/minase-trainer" fm train "${common[@]}" "${epoch[@]}" --output-dir "$work/fm" \
  --init "$work/pst/pst.bin"
"$b/minase-trainer" joint train "${common[@]}" "${epoch[@]}" --output-dir "$work/joint" \
  --base "$work/fm/fm.bin" --pst-init "$work/pst/pst-float.npz" \
  --fm-init "$work/fm/fm-float.npz" --fm-reference "$work/fm/fm.bin"
```

同時学習は、PSTとFMの学習が書き出した量子化前の重みを初期化に使う。
`--base`と`--fm-reference`には、補正の縮小を行わない同じ`fm.bin`を渡す。

## 探索速度とCECPの初手

[`nps-baseline.md`](../timing/nps-baseline.md)に、`nps.py`で基点2本を交互に測ったコマンドと結果を記録した。
変更後との比較では第2引数を変更後のエンジンにする。
`--runs`は1本あたりの試行数で、出力に毎秒のノード数の生データ、各中央値、変更後÷基点の比が入る。
比が0.99未満なら終了コード1を返す。

[`cecp-first-move-baseline.md`](../timing/cecp-first-move-baseline.md)に、`cecp_first_move.py`でCECPの初手を測ったコマンドと結果を記録した。
変更後は、同じネットと基点のJSONを指定する。

```sh
nice -n 19 python3 -B "$d/cecp_first_move.py" "$changed_engine" "$actual_net" \
  --baseline "$d/cecp-first-move-baseline.json" > "$d/cecp-first-move-changed.json"
```

`$actual_net`には上表のNAS上のネットを指定する。
`--baseline`を付けると、変更後の（冷えた条件−準備済み）から基点の同じ差を引く。
増分が30 ms以上なら終了コード1を返す。
