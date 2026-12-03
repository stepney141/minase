# αβ探索の速度比のばらつき（基点同士）

## 目的

変更後を基点と比べる前に、同じ実行ファイル同士を比べた速度比が共有負荷の下でどの程度ばらつくかを測った。

## コマンド

作業ツリーの根で実行した。
`nps.py`は速度比が0.99を下回ると1を返すため、検証では終了コード1でも出力を保存し、3系列をすべて読んだ。

```sh
d=data/handoff/phase0/behavior
b=../../test-plans-base/target/release/minase
mkdir "$d/nps-baseline"
for series in 1 2 3; do
  nice -n 19 python3 -B "$d/nps.py" "$b" "$b" \
    --net crates/minase/nets/test-layer-stack.bin --runs 5 > "$d/nps-baseline/series-$series.json"
done
```

## エンジンと条件

両方に `e473d33598004e6c7a6b712c8da182543a5bf01c` の既定フィーチャのreleaseビルドを使った。
規則はJCSA、深さ3、ワーカー1、置換表は既定の256 MiB、ネットは`crates/minase/nets/test-layer-stack.bin`（SHA-256 `1aae95c631a25800cd277b185be1f4a9547aea48511105ffd886c56ae74916b3`）。
1試行ごとに新しいプロセスを起動し、基点役と候補役を交互に各5回、同時に走らせずに測った。
各プロセスから`bench`の`summary`に出たnpsを読み、候補役の中央値を基点役の中央値で割った。

## 環境

2026年12月3日の作業機（Intel Core Ultra 7 265KF、物理20コア、論理20コア）で、教師データ生成が並列約18のまま測定した。
1分の負荷平均は最初の系列の開始時が22.47、最後の系列の終了時が24.62だった。

## 結果

| 系列 | 各実行ファイルの回数 | 基点役の中央値（nodes/s） | 候補役の中央値（nodes/s） | 候補役÷基点役 |
|---|---:|---:|---:|---:|
| [1](nps-baseline/series-1.json) | 5 | 157,219 | 131,355 | 0.8355 |
| [2](nps-baseline/series-2.json) | 5 | 262,207 | 164,273 | 0.6265 |
| [3](nps-baseline/series-3.json) | 5 | 238,060 | 106,118 | 0.4458 |

## 結論

同じ実行ファイルでも比は0.4458〜0.8355にばらつき、3系列とも0.99を下回った。
この共有負荷での値は参考値であり、変更による速度差の証拠にはならない。
変更後の採否には、比較以外の負荷が十分に低い条件で同じ手順を用いる。
