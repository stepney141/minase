# 記録する局面の間引きの候補のネットと第3世代のネットのSTC

## 目的

[記録する局面の間引きの設計書](../../plans/archived/sparse-teacher-recording.md)のフェーズ5として、[候補のネット](sparse-teacher-recording-training.md)（記録しない手を少ないノード数で指す方式の教師で学んだネット）が、同じ計算量の基準の教師で学んだ第3世代のネットより、規則セット`lishogi`の短時間の対局（STC）で10 Elo以上強いかを、逐次検定（GSPRT）で判定する。

## コマンドライン

本体のリポジトリのルートで、付随ディレクトリの`run-gate.sh`により、nice値19、メモリ上限12 GiB、スワップなしの`systemd-run`のサービスとして実行した。

```console
run-gate.sh stc /mnt/synology_nas/minase/nnue/nets/1c2cf7b9ab6dd5cd66eb86d9ecb9b55fb3d561f1349eb2262c334aec47e563c0.bin 10
```

スクリプトが実行したコマンドは次のとおりである。

```console
minase match run \
  --run-dir data/matches/sparse-teacher-recording-stc --seed 20261340000000 \
  --candidate commit:f2eb705febe317229addc561ff8a0838c545e2eb \
  --baseline commit:f2eb705febe317229addc561ff8a0838c545e2eb \
  --candidate-option EvalFile=<候補のネット> --baseline-option EvalFile=<第3世代のネット> \
  --rules lishogi --each time=10000+100 --concurrency 10 gsprt --max-pairs 3000
```

基本シード20,261,340,000,000は、作業機の実行ディレクトリの`manifest.json`と測定記録にある既存の測定の基本シードから、上限の3,000ペア以上離れている。

## エンジン

候補と基準の両方に、反復のコミット`f2eb705febe317229addc561ff8a0838c545e2eb`のエンジンを使った（`manifest.json`のエンジンのSHA-256は両方とも`73e8ad005b91494494beba5c2b56dd032890f8934f1ca5f149c7c22e8ae53a1d`）。
ネットだけを`EvalFile`で替え、`manifest.json`の`network_sha256`は、候補が`1c2cf7b9ab6dd5cd66eb86d9ecb9b55fb3d561f1349eb2262c334aec47e563c0`（候補のネット）、基準が`cbbccf6f5ee7097fd890086d2cf4bca72ed969da28353cb0c4a2f4d781acc244`（第3世代のネット）である。
規則セットは`lishogi`（`L1,L2,P0,P3,R1,E1,E3`）である。

## 環境

作業機はIntel Core Ultra 7 265KF（20コア、SMTなし）である。両エンジンとも`Threads`は1、`USI_Hash`は256 MB、同時対局数は10である。
測定のあいだ、作業機ではlishogiのBotが動き続けた。
測定は2026年12月3日9時57分から15時43分まで（UTC）行った。

## 結果

| 項目 | 値 |
|---|---|
| ペア数（有効、破棄） | 1,825（1,817、8） |
| ペンタノミアル度数（候補のペアの得点が0、0.5、1、1.5、2点の順） | [284, 208, 846, 205, 274] |
| 得点率 | 0.4968 |
| Elo（95%信頼区間） | −2.2（−11.8〜+7.4） |
| 対数尤度比（LLR） | −2.974 |
| 判定 | `H0` |
| エンジン異常 | 不正着手0、クラッシュ0、応答タイムアウト0、時間切れ0、拒否着手0 |
| 経過時間 | 20,788.9秒 |

破棄した8ペアは、手数上限4,096手に達したペアである。
LLRの推移は、308ペアで+0.69、608ペアで−0.68、917ペアで−0.40、1,218ペアで−1.92、1,526ペアで−1.72であり、1,817ペアで`H0`の判定境界を下に越えた。
Eloと信頼区間は、ペンタノミアル度数から求めた得点率と、ペアごとの得点の標準誤差から換算した参考の値である。

## 結論

候補のネットは第3世代のネットに対してSTCで`H0`（10 Eloの改善があるとは言えない）であり、設計書の振分け規則により、記録しない手を少ないノード数で指す生成方式を不採用とする。
