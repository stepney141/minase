# 測定記録と監査に同梱したテストのファイルのハッシュ（フェーズ0）

## 目的

[テストの方針を既定値と機械的な検査で強制する設計書](../../plans/archived/test-policy-enforcement.md)のフェーズ0の項目6として、`docs/`の下の測定記録と監査に同梱して凍結した7つのテストのファイルのSHA-256を記録する。
設計書のフェーズ6は、この7つのファイルを書き換えないことを、ここに記録した値との一致で確かめる。

## コマンドライン

測定は2026年12月9日に行った。
対象のファイルは`fd -t f '^test_.*\.py$' docs`で列挙し、`docs/`の中で次のコマンドを実行した。テストの件数は、各ファイルで`def test_`から始まる行を数えて求めた。

```console
sha256sum <7つのファイル>
```

## エンジン

測定の対象は、ブランチ`test-policy-enforcement`のコミット`9980d295`であり、この時点のmasterと同じである。
対局はしていないので、対局に使う規則の組（規則セット）は関係しない。

## 環境

作業用の計算機で実行した。結果は計算機に依存しない。

## 結果

`docs/`の下の`test_*.py`は7ファイルであり、[2026年12月4日の点検](../../audits/test-policy-enforcement-2026-12-04.md)の一覧と同じだった。テストの件数の合計は258件で、これも点検と同じである。

| ファイル（`docs/`の下） | 件数 | SHA-256 |
|---|---:|---|
| `audits/third-party-code-provenance-2026-09-28/mechanical/test_checks.py` | 10 | `014257b9463be306d96df8fca67e05a15db778a243b41c13ba83e05a950b8747` |
| `measurements/nnue-material-linear-init/nnue-material-linear-init-kirin/test_kirin_diag.py` | 25 | `2ce186993fa96802fac57d2a31d4e65c63dc6e9533adbbc8d8c515e15cff2c4d` |
| `measurements/alphazero-inference-transfer/test_measure_generation.py` | 35 | `9d12d5fa33cea455c6b3fbc26c05a2ad721b235cda8d2ed06e810b37987941bb` |
| `measurements/alphazero-rl-2/alphazero-rl-2-routine-scripts/test_scripts.py` | 12 | `26f16e5e2153c323167ec4f52dbeb3ed7ce8e68a78700a978a59bfa875b194cc` |
| `measurements/mcts-fixed-opponents/mcts-fixed-opponents-scripts/test_scripts.py` | 40 | `1f59fab1b69e8a8390ac5d9d02a30adf81f237cf41f95e900a1f1db5a5fb6b6e` |
| `measurements/alphazero-multi-gpu/test_launch_vast.py` | 51 | `81d34802896a321329019c9d7da0980d91a70074dcd1f2ce3e5028b92d4a85ad` |
| `measurements/alphazero-rl-2/alphazero-rl-2-sessions/test_launch_vast.py` | 85 | `837d6cdd4bba69f43e1b404fa50633ff251720bd32f656e7264e0218232c30da` |

## 結論

7つのファイルの内容を、上のハッシュで固定した。フェーズ6の完了の条件は、この値との一致で判定する。
