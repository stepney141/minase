# nnue-teacher-without-adjudication-control-hachu

## 目的

[3処理を外した教師の設計書](../../plans/archived/nnue-teacher-without-adjudication.md)のフェーズ5の寄せの比較のうち、対照のネット（世代反復の第3世代のネット）を外部の中将棋エンジンHaChuと120の開始手順で対局させた実行の条件と結果を記録する。
候補のネットとの比較と判定は[nnue-teacher-without-adjudication-candidate-hachu](nnue-teacher-without-adjudication-candidate-hachu.md)にある。

## コマンドライン

```console
data/worktrees/nnue-teacher-without-adjudication/target/release/minase match run \
  --run-dir data/matches/nnue-teacher-without-adjudication-control-hachu --seed 20262126 \
  --baseline "cecp:../hachu-debian/hachu" --rules L1,L3,P0,P5,P6,R2,E1,E2 --max-ply 1900 \
  --each time=10000+1000 --concurrency 5 \
  --candidate commit:cd3e2b5c1b55cf34db33cb52ff025d1e3f86afe6 \
  --candidate-option EvalFile=/mnt/synology_nas/minase/nnue/nets/cbbccf6f5ee7097fd890086d2cf4bca72ed969da28353cb0c4a2f4d781acc244.bin \
  elo --pairs 120
```

対局ハーネスの実行ファイル（SHA-256は`808834b73d3138d34af0170cc53cbedbd821809404c9ab218bcc9decb521dfaa`）、作業ディレクトリ、および起動の時刻は、候補のネットの実行と同じである。

## エンジン

候補は判定のエンジン（コミット`cd3e2b5c1b55cf34db33cb52ff025d1e3f86afe6`、実行ファイルのSHA-256は`3b89c7c3cb79433ab19d7f0f3fc3b06aa3f9e74112aed5b76eaf25438d91aaf4`）であり、`manifest.json`の`network_sha256`は`cbbccf6f5ee7097fd890086d2cf4bca72ed969da28353cb0c4a2f4d781acc244`である。
基準はHaChu（SHA-256は`10db1299f95626fe58875b1c24a1cee6acce0eee5fb42ed8b17ce1373a9dcbdf`、ソースのコミット`822d5121`）であり、CECPで接続した。
規則は規則コードL1、L3、P0、P5、P6、R2、E1、E2である。

## 環境

候補のネットの実行と同じ作業機（Intel Core Ultra 7 265KF、物理20コア、論理20コア）で、2026年12月5日に、候補のネットの実行と同時に同時対局数5で動かした。
minaseの探索のワーカー数は1、置換表の容量の指定は両側とも256 MB、持ち時間は10秒、1手ごとの加算は1秒である。

## 結果

120ペアがすべて有効で、破棄ペアはない。
ペンタノミアル度数は[0, 0, 0, 0, 120]であり、240局すべてがminaseの勝ちである。
239局はHaChuの投了で終わり、1局はHaChuの拒否着手による反則負けで終わった。
minaseの不正着手、クラッシュ、応答タイムアウト、時間切れ（`time_forfeits`）、およびminaseの拒否着手は0件、HaChuの不正着手は0件である。
駒得差+1,500には240局すべてが達した。
累計実行時間は7,557秒である。

### HaChuの拒否着手

拒否着手が出たのは、ペア116の第1局（minaseが先手）である。
minaseが開始手順の後149手目、初期局面から157手目に指した2b3cを、HaChuが受け付けなかった。
2b3cの後の局面は、4手前の局面（初期局面から153手目の6f7e6fの後）と駒の配置と手番が同じである。
ただし4手前の局面には、直前の着手で獅子が取られた升7eの状態が残っており、2b3cの後の局面にはその状態がない。
審判層は、競技規則第24条第1項cに従って獅子を取られた升の状態も同一局面の判定に含めるので、2つの局面を別の局面とみなし、2b3cを合法と判定した。
HaChuは、駒の配置のハッシュ値だけで同一局面を判定し、この状態を含めない（[競技規則](../../rules/chu-shogi.md)第24条の注記）。そのため2b3cを、規則R2が禁じる既出局面の再現とみなして受け付けなかったとみられる。
この差は競技規則に既に記された既知の差であり、minaseの不具合ではない。

設計書は、異常が1件でも出たら対局を止めて原因を調べ、原因を除いてから測り直すと定めている。
この件の原因はHaChuの側にあり、除けない。
2026年12月5日に利用者が、この件を既知の規則の差によるHaChuの拒否として別に数え、測り直さずに結果を採ると決めた。
この件で、ペア116は対照の側が適格にならなかった。
ペア116を適格に含めたとしても、1つの開始手順の差では、比較の95%信頼区間の上端+15.7手が0未満になることはなく、比較の結論は変わらない。

## 結論

対照のネットは240局すべてに勝ち、240局すべてが駒得差+1,500に達した。1局は、獅子を取られた升の状態を同一局面の判定に含めないHaChuの既知の差による拒否着手で終わった。
