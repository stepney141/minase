# 旧30本学習ネットの対局診断と第3世代教師によるHalfKP_vmの棋力・寄せ評価

## 先に読む要約

中将棋エンジンminaseの探索が標準で使う評価関数は、盤上の駒と升を王駒の位置で条件付けない入力A型を土台とし、第1層出力の要素積と位置点数表PSQT（piece-square table）を組み合わせたニューラルネットワークNNUEのLayerStack構成である。
ここで、王駒は中将棋で勝敗を決める王将、玉将、および太子を指し、入力A型は王位置を使わない全盤面特徴表現、NNUEは着手ごとの差分だけを計算して評価を更新できる小型のニューラルネットを意味する。
本設計書が対象にする第3世代の標準ネット（以下、第3世代ネット）は、手書き評価関数から自己対局で教師データを作り直す世代反復を3世代進めて、129本の棋譜ファイルから約4エポック学習したA型ネットである。
この第3世代ネットを使うエンジン版v3系は、旧公開版v2.6.0が埋め込んでいた旧ネットに比べて、探索の深さや1手のノード数を揃えた対局と短時間対局STCで41〜154 Elo弱い。さらに、外部の中将棋エンジンHaChuとの対局でも、駒得差1,500センチポーン（cp、歩兵1枚を100とする評価単位）以上の優勢から相手玉の詰みに至るまでの寄せの手数が30〜40手長い。
なお、STCは持ち時間10秒に1手0.1秒加算、長時間対局LTCは持ち時間60秒に1手0.2秒加算の時間制御である。

この2つの課題に対し、本書は追加のクラウド費用を使わずに作業機と既存の資産だけで解ける2つの調査柱を定める。
第1の柱では、v2.6.0と同じ日本中将棋連盟規則セットJCSAの旧教師30本を現行の学習条件で学んだ既存のA型ネット`phase0-jcsa30-v4`を使い、STCで第3世代ネットおよびv2.6.0と対局させる。
v2.6.0とv3系の差には探索部の違いと教師データの違いの両方が含まれるため、同じ現行エンジン上で旧30本教師ネットを動かすことで到達水準がどこまで戻るかを確かめる。
第2の柱では、第1の柱の結果にかかわらず、既存実装の特徴集合HalfKP_vmを第3世代と同一の129本教師から約4エポック学習して評価する。
HalfKP_vmは中将棋の12×12盤で視点側の基準王駒を左右鏡映により12×6＝72区分へ正規化した特徴集合であり、王将があれば王将、なければ太子を基準王駒として区分ごとに13,392行の入力を持つ。
ネットワーク構造には、第1層の幅256を両視点で連結して幅32の全結合2層および出力1層へ通すSimple構造を採り、学習時のみ王位置によらない仮想行を足す既存の特徴分解を使う。
A型がPSQT付きのLayerStackであるのに対しHalfKP_vmはSimple構造を使うため、この比較は同一教師と同一学習条件のもとで既存の王駒入力型と現行A型標準との実効差を測る位置づけになる。
HalfKP_vmの重みファイルは約494 MB（約471 MiB）と大きいため、ブラウザ版`minase-chushogi-wasm`へは直接配信せず、当面は作業機でのネイティブ探索と対局ボット向けの候補として評価する。
採用判定にはオンライン対局サイト準拠の規則セットlishogiを用い、200組の開始局面での駒配置の偏り検査（総変動距離差の上限+0.01以下）と、STCからLTCへ進む一般化逐次確率比検定GSPRTを行う。
GSPRTでは先後2局1組の得点に対し帰無仮説H0を0 Elo、対立仮説H1を+10 Elo、過誤率0.05として判定し、STCでH1と判定されるか上限到達時に対数尤度比が0以上であればLTCへ進み、LTCのH1および上記偏り検査の通過で採用とする。
GSPRTの合否にかかわらず、独立な120の開始手順を用いたHaChu戦での寄せの手数比較とv2.6.0とのSTC比較を実施し、王駒入力が寄せと旧版差に与える効果を記録する。
完了条件は、定めた全診断と該当する段階ゲートの記録を`docs/measurements/nnue-halfkp-vm-gen3-evaluation/`へ残し、HalfKP_vmネットの採否と有効な設計判断を設計判断の記録ADR（architecture decision record）へ移し、本書を凍結したことである。

## 状態

本設計書は起案の段階であり、起案日は2026年12月11日、状態は未着手である。
完了したフェーズはなく、作業を止める障害もない。
次の一手は、本計画へ着手して作業用ブランチとworktreeを作成するかどうかについて、利用者の指示を得ることである。

## 目的

本書の第1の目的は、第3世代ネットがv2.6.0に負けている原因のうち、旧教師データを使った場合の現行A型構成の到達水準を対局で測ることである。
[第3世代とv2.6.0の比較調査報告](../audits/gen3-network-against-v2-6-0-2026-12-06.md)は、第3世代ネット（SHA-256先頭`41502087`）を使うv3系が、v2.6.0に対して深さ3固定で−41 Elo、1手20,000ノード固定で−154.1 Elo、2種類の規則セットでのSTCでそれぞれ−70.4 Eloおよび−143.1 Elo負けていることを示した。
加えて、[HaChu戦の調査報告](../audits/mating-speed-against-hachu-2026-11-25.md)は、駒得差+1,500 cpからHaChuが投了するまでの手数の中央値が、v2.6.0の99手に対してv3.0.1fixが140手、v3.1.0が131手と長いことを示した。
これまでの検証では、[3処理を外した比較](../plans/archived/nnue-teacher-without-adjudication.md)で教師生成から王手局面の除外・開始局面の選別・4,250 cp打ち切りの3処理を外しても棋力と寄せは改善しなかった。
また、[損失・構造見直しの設計書](../plans/archived/nnue-loss-and-layerstack-revision.md)で43本から129本にかけて試したKullback-Leibler情報量への損失変更、1/4鏡映畳み込みQuarterPairwise、および補間なしの駒数4区分も、STCの選別またはゲートで帰無仮説H0（有意差なし）となって不採用になった。

以上を踏まえると、現時点で未解決のまま残っている主な論点は、第3世代までの教師系列の未成熟さと、A型LayerStack・PSQT構造の表現上および量子化上の限界である。
[世代反復系列の記録](../training/nnue-generation-iteration/README.md)によると、v2.6.0は先代の評価関数PSTとFMの系列から引き継いだ日本中将棋連盟規則セットJCSAの教師30本で学んでいたのに対し、第3世代の系列は手書き評価v0から3世代だけ反復して停止した段階であり、世代1〜3で+358、+346、+308 Eloと伸びの途上にあった。
ここでPSTは駒と升ごとの点数表、FMは2駒関係の補正項を指す。
[回復実験の報告](../audits/tatara-p-repair-2026-11-19.md)でも、同じLayerStack構造で約2.05エポック時点を比べると、v2.6.0と同じ30本教師で学んだネットは第2世代教師で学んだネットに+126.0 Elo勝っている。
先の見直し計画の[フェーズ0の学習記録](../measurements/nnue-loss-and-layerstack-revision/nnue-loss-and-layerstack-revision-phase0-jcsa30.md)では、この30本教師から標準レシピv4でA型ネット`phase0-jcsa30-v4`が既に学習されている。
ここで標準レシピv4とは、端数バッチを捨てて約4エポック学び、余弦曲線で学習率を初期値の0.027倍まで下げきって最後の重みを採る条件である。
ただし`phase0-jcsa30-v4`は静的評価の回帰を測っただけで、第3世代ネットともv2.6.0とも対局していない。
そこで本書は追加学習を行わずに`phase0-jcsa30-v4`を対局させ、現行A型・現行探索のもとで旧30本教師を使うと第3世代ネットおよびv2.6.0に対してどの程度の水準へ届くかを測る。
なお、`phase0-jcsa30-v4`と第3世代ネットでは教師系列だけでなく規則セット・本数・勝率尺度・更新回数も異なり、v2.6.0との間では探索実装の版も異なるため、この対局は単一原因の分離ではなく旧教師へ戻した場合の到達度試験として扱う。

本書の第2の目的は、王駒の位置を入力に持つ既存実装HalfKP_vmを第3世代と同一の129本教師で学習し、現行コードのまま棋力と寄せの手数を改善できるかを検証することである。
A型のPSQTと第1層は王駒の升と他駒の升の相対関係を入力に持たない。
そのため、駒得差+3,000 cp以上の優勢局面で相手王駒のチェビシェフ距離3以内にある自軍の攻め駒1枚あたりの静的評価の寄与（以下、`near`）は、v2.6.0の155.9 cpに対して50.32 cpと低い。
さらにA型では、損失や尺度を変えて8ビット量子化の誤差が増えると互角近辺の中盤精度を落としやすかった。
対照的にHalfKP_vmは、視点側の基準王駒の升を左右鏡映で正規化した72区分ごとに第1層の重みを持つため、相手側の視点では相手の基準王駒の升とこちらの攻め駒の升の組が第1層の重みとして直接表される。
基準王駒は視点側に王将があれば王将、なければ太子が選ばれ、王将が2枚以上または王駒が1枚もない局面は評価対象から除外される。
なお、HalfKP_vmはA型と比べて入力特徴集合だけでなく後段もPSQTを持たないSimple（256x2-32-32）へ替わり、駒を取らない静かな手の並べ替えで履歴が並んだときに使うPSQTの差分値も0になる。
さらに過去に行われた[HalfKP_vmの動作確認](../measurements/nnue-tatara-framework-and-halfkp-vm/nnue-tatara-framework-and-halfkp-vm-halfkp-vm-check.md)では、旧37本教師・約66エポックの学習で平均絶対量子化誤差38.32 cp、符号付き平均誤差−32.42 cpという大きな丸め歪みが観測されている。
したがって本書では、第3世代と完全に同一の129本教師、同一の対局単位分割、同じ標準レシピv4（約4エポック）、および同じ教師勝率尺度`K_t = 733.1159421542734 cp`と出力除数`fv_scale = 11`のもとでHalfKP_vmのネットを1本学習する。
そのうえで、約4エポック条件での実数評価対整数評価の量子化誤差、実数モデルと8ビット整数モデルの両段階での`near`と終局接近10手あたりの評価寄与（以下、`10ply`）、段階ゲートによる総合棋力、およびHaChu戦の寄せの手数を総合的に評価する。

## 適用範囲

本書が実施する作業は、すべて既存のエンジン・学習器バイナリおよび既存の重み・教師ファイルを用いた診断、学習、対局測定、および文書化である。
具体的には次の4つの群を扱う。

- フェーズ0の既存A型ネット`phase0-jcsa30-v4`を使い、第3世代ネットおよびv2.6.0との固定ペア対局診断と結果の記録を実施する。
- HalfKP_vmを学習するサブコマンド`nnue train simple`について、教師1本試走、記憶領域と空き容量の確認、および129本第3世代教師での本学習を実施する。
- 学習したHalfKP_vmネットについて、評価値分布・駒除去差分・合法手評価差の既存3種の診断、HaChu対局局面集での静的評価回帰、実数モデルと8ビット整数モデルの評価値・着手順位の比較、および性能コア固定での探索速度診断`bench`の比較を実施する。
- 基準との配置距離差`ΔM`の測定、規則セット`lishogi`でのSTCおよびLTCのGSPRT採否測定、HaChuとの120開始手順による寄せの手数比較、v2.6.0とのSTC比較、ならびに結果に基づくADRと手引きの更新および本書の凍結を実施する。

次の項目は本書の対象外とし、別の設計書や後続の判断へ残す。

- `crates/`配下のエンジン・学習器コードや重みファイル形式の変更は行わない。
- クラウド計算機のvast.aiやColabを借りたHalfKP_vmの世代反復またはA型第4世代の新規教師生成は行わない。
- A型の重み形式を拡張してPSQTへ盤上総駒数の連続線形補間や共有基盤LayerStackを導入する改修は行わない。
- 約494 MB・約471 MiBに達するHalfKP_vmのSimpleネットをブラウザ版`minase-chushogi-wasm`へ直接配信することは対象外とする。
- 探索係数の同時摂動確率近似SPSAによる再調整やBotの本番配備イメージの自動更新は行わず、評価関数の候補は既存のADRどおり探索係数を固定したまま採否を測る。

## 依存関係

本書の作業は、作業機およびネットワーク接続ストレージ（NAS）上に既に存在する成果物と、関連する設計判断および教訓の規則に依存する。
第1に、測定に使う主要な既存資産は次のとおりである。

- 対照の第3世代標準A型ネットはNAS上の`/mnt/synology_nas/minase/nnue/nets/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin`（約3.4 MiB、約3.6 MB）であり、旧30本学習済みA型ネット`phase0-jcsa30-v4`は`/mnt/synology_nas/minase/nnue/nets/3d456c9a5cf227c9d3fcb26472e96f2994c0656fa3e7e3f6c1f588ad6514e679.bin`に置かれている。
- 第3世代の129本の教師ファイル`data/nnue-generation-iteration/gen-3/teacher/book-0.mnsd`〜`book-128.mnsd`は、規則セット`lishogi`かつ1手20,000ノードで生成された。対局単位で分けた訓練集合313,327,139局面の通し番号SHA-256は`d801622b680f637f2e6177b26438c3457f0a28bbb6d9fb6965f0430034062b2c`、検証集合16,589,226局面の通し番号SHA-256は`6f415be28e2f0b0e622ee4730af1a60fd2b04d014dc69b718e27b8974e7734a6`である。
- 外部比較対象であるタグ`v2.6.0`（コミット`bac8e2c9367107d47d8cb3c71ae6757044d0ddc8`）はネット`faa5fbe2…`を埋め込んでいる。外部エンジンHaChuの実行ファイル`../hachu-debian/hachu`はソースコミット`822d5121`およびSHA-256先頭`10db1299`に基づく。
- 診断の基準にする固定重み`crates/minase/nets/pst.bin`（MNPT版3のPSTとFM）および静的回帰の固定局面集合`data/audits/gen3-network-against-v2-6-0-2026-12-06/`を使用する。

第2に、作業機（Intel Core Ultra 7 265KFの20物理コア・物理メモリ30.9 GiB・NVIDIA GeForce RTX 3060 Ti 8 GiB・内蔵NVMe SSD）の資源制約と常駐負荷に留意する必要がある。
作業機ではオンライン対局用ボット`minase-lishogi-bot`が探索スレッド4・置換表`USI_Hash = 2048 MB`・最大同時対局数2で稼働しており、置換表だけで約4 GiB、実行ファイル等を含めると約4.5 GiBのメモリと最大8スレッドを消費する（[`minase-lishogi-bot/config.yml`](../../minase-lishogi-bot/config.yml)）。
そのため、[重い計算の前の負荷確認教訓](../lessons/check-running-measurements-before-cpu-load.md)と[メモリ上限制約の教訓](../lessons/cap-memory-of-work-beside-a-running-match.md)に従い、学習には`systemd-run --user --scope`で`MemoryMax`と`MemorySwapMax=0`を課し、物理コア数20と実メモリ30.9 GiBからBot分を除いた余裕の範囲へスレッド数と同時対局数を収める。
具体的には、学習時は空き物理コア数12に合わせた`--threads 12`およびBot分と合わせて約22.5 GiBとなる`MemoryMax=18G`を基準にする。
対局時は、過去の[動作確認記録](../measurements/nnue-tatara-framework-and-halfkp-vm/nnue-tatara-framework-and-halfkp-vm-halfkp-vm-check.md)が示したとおり、HalfKP_vmのSimpleネットを読むプロセスは`USI_Hash = 256 MB`で最大常駐メモリ（以下、RSS）約1.42 GiBに達する見込みである。
このSimpleネットのファイル全体は493,701,123バイトであり、そのうち第1層重み493,682,688バイトが約470.8 MiBかつ約493.7 MBを占める。
第3世代のA型ネットを用いる対局プロセス（RSS約0.49 GiB）と組む1局2プロセスあたり約1.91 GiB、同時8局で約15.28 GiBを要し、Botの約4〜4.5 GiBと合わせると約19.3〜19.8 GiBとなって残り余裕が小さいため、必ず16ペアのスモーク対局で合計RSSの実測値を見てから同時対局数8の維持または6への引き下げを決める。

第3に、内蔵NVMeの一時領域（scratch）について、2026年10月17日の利用者の決定である空き容量1/4制限への対処が要る。
[学習手順の手引き](../guides/nnue-training.md#メモリに収まらない教師データで学習する)は一時領域の使用量を空き容量の4分の1以下に制限しており、学習器[`crates/minase-trainer/src/data/spill.rs`](../../crates/minase-trainer/src/data/spill.rs)は訓練局面数`T = 313,327,139`と検証局面数`V = 16,589,226`に対して、`train-*.bin`へ138×`T`、`validation-*.bin`へ138×`V`、`epoch/bucket-*.bin`へ138×`T`、および勝率尺度ファイル`scale-*.bin`へ5×`T`を書き出す。
合計の一時領域容量は`138(2T + V) + 5T = 90,334,239,247`バイト（約90.33 GB、約84.13 GiB）である。
1/4制限を満たすにはその4倍である361,336,956,988バイト（約361.34 GB、約336.52 GiB）以上の空き容量が必要だが、2026年12月11日時点の内蔵NVMe空き容量は354,640,371,712バイトであり約6.7 GB不足している。
このためフェーズ1の本学習の前に空き容量を点検し、361.34 GB（または1本試走の実測値に基づく4倍基準）を下回っていれば、利用者の承認を得て`data/`または`target/match-cache/`の不要な過去データを整理して空きを確保してから本学習へ進む。
第4に、診断コマンド`minase-trainer diag`のメモリ消費にも制約がある。
このコマンドは指定された教師データを全件メモリへ読み込むため、129本（35.55 GiB）をそのまま与えるとメモリ不足で停止する。
したがって10,000局面の検証全体指標は学習器自身の`summary.json`から取得し、駒除去差分の診断コマンド`diag nnue-removal`と目標・対照分布比を確かめる`diag nnue-distribution`は、`book-0.mnsd`単体（メモリ上限12 GiB）へ絞って実行する。

このほか、実装・測定・記録の全般において、[入力特徴選択のADR](../adr/provide-p-and-halfkp-vm-input-features-and-drop-halfkp-hm-b8.md)、[構造定義のADR](../adr/compose-p-as-a-tatara-layerstack-with-a-psqt-and-halfkp-vm-as-a-simple-network.md)、[勝率尺度分離のADR](../adr/separate-the-nnue-teacher-win-rate-scale-from-the-output-scale.md)、[2乗損失維持のADR](../adr/keep-squared-win-rate-loss-and-coupled-fv-scale-for-layerstack.md)、[4エポック学習終了のADR](../adr/train-the-nnue-for-four-epochs-decaying-the-learning-rate-to-the-end-and-export-the-last-network.md)、[棋力測定の手引き](../guides/sprt.md)、[テストの手引き](../guides/testing-minase-rules.md)、および関連する各教訓（[大きな構造前の1本計測](../lessons/measure-memory-and-update-time-with-one-teacher-file-before-a-large-network-run.md)、[量子化尺度の点検](../lessons/check-quantization-scale-against-the-win-rate-scale.md)、[駒価値歪みの点検](../lessons/validation-loss-hides-material-distortion.md)、[性能コア固定bench](../lessons/pin-bench-to-performance-core.md)、[隣接シード回避](../lessons/derive-seed-adjacent-collision.md)、[外部エンジン事前検証](../lessons/verify-external-engine-before-cecp-match.md)）に従う。

## 設計判断

本計画の方向性については、2026年12月11日に利用者から次の2点の確定（利用者の決定）を得ている。
第1に、次の設計書では追加クラウド費用0米ドルの範囲で、既存の旧30本学習ネットによる対局診断と、既存の129本第3世代教師を使ったHalfKP_vm（256x2-32-32、現行tataraのSimple形式維持）の棋力および寄せの評価を優先する。
第2に、今回の評価の後に数MiB規模のA型ネット（盤上駒数による連続線形補間PSQTなど）をブラウザ版`minase-chushogi-wasm`向けに改修する場合は、厳密なtatara形式とのファイル互換を外して独自に拡張した形式を採ることを認める。

本設計書における具体的な検証方針と採らない代案は次の表のとおりである。

| 項目 | 採る方式 | 採らない代案と理由 |
|---|---|---|
| 計画の優先順位 | まず既存の`phase0-jcsa30-v4`で旧教師の到達度を対局診断し、次に追加費用0米ドル・コード変更なしで既存129本教師によるHalfKP_vmを評価する。 | 先にA型の形式を拡張して連続補間PSQT等を実装する案（2〜4日見込み）や約71米ドルのクラウド費用を見込む第4世代172本生成へ進む案は、既存の実装と資産だけで解ける疑問を確かめる前に不要な手戻りや支出を生むため、後続へ回す。 |
| HalfKP_vmの学習レシピ | 第3世代と同じ129本教師、`lishogi`規則、勝率尺度`K_t = 733.1159421542734 cp`、出力除数`fv_scale = 11`、2乗誤差損失、仮想行の特徴分解つきで8回のsuperbatch（計76,520更新、`cosine:8:0.027`）を学び、最後の重みを書き出す。 | 最初から8ビット量子化を16ビットへ拡張したり学習長を変えたりする案は、現行構造そのものの実力と、約4エポック条件での8ビット丸め誤差の実態を分離できなくするため採らない。 |
| 検証損失1.02倍超の扱い | [4エポック学習終了のADR](../adr/train-the-nnue-for-four-epochs-decaying-the-learning-rate-to-the-end-and-export-the-last-network.md)どおり、`last_val_loss > 1.02 * min_val_loss`ならそのネットを対局測定へ進めず、記録を残して不採用として閉じる。 | ADRの明文に反してそのままGSPRTへ出したり、最小検証損失時点の重みへ差し替えたりする案は、標準レシピv4の設計判断に反する。 |
| 量子化と`near`の切り分け | 学習後の検証標本で`latest.npz`の実数評価と`nnue.bin`の整数評価を比較して層別の丸め誤差と順位反転率を測るとともに、HaChu監査局面集でも実数と整数の双方で`near`および`10ply`を計算する。 | 学習時の平均絶対誤差の大小だけで量子化を犯人と断定する案は、実数段階での表現不足を見落とすため採らない。 |
| 寄せとv2.6.0到達度の位置づけ | HaChuとの120開始手順の寄せ比較およびv2.6.0との100ペアSTC比較を、対第3世代GSPRTの合否とは独立に必ず実行し、寄せや旧版比較だけの成果も次期方針に活かす。 | LTC通過後にだけHaChu戦を行う案は、仮にHalfKP_vmが探索速度や8ビット量子化で総合STCを通らなくても「現行HalfKP_vmは寄せを解決するか」という設計上の問いに答えられなくなるため採らない。 |
| 配置基準の測定条件 | 第3世代同士の200ペア基準対局も同じコミット・同じ同時対局数・シード`40,000,000`で測り直し、対局時の同時実行数と探索版の違いを揃えたうえで`ΔM`を求める。 | `e29e858e`・同時11局で実施された過去の基準記録をそのまま使い回す案は、同時対局数やエンジンの差が配置分布へ混入するため採らない。 |
| 採択時の配備境界 | LTCで`H1`を得て標準候補として採用する場合でも、約471 MiBのHalfKP_vmネットは`minase-chushogi-wasm`へは配らず、Bot配備の可否とSPSA調整はコンテナ2局分の実メモリ確認後に別件で利用者の判断を仰ぐ。 | 約471 MiBのネットをそのままブラウザ配信対象へ含める案や、測定前にBotや探索係数を自動更新する案は、ブラウザの転送量・メモリ制約および「探索係数固定で評価関数を測る」ADRに反するため採らない。 |

## 各論

### 旧30本学習ネットの対局診断

フェーズ0では追加学習を行わず、NASにある`phase0-jcsa30-v4`（SHA-256先頭`3d456c9a`）を既存の`master`エンジンで動かして3組の固定ペアSTC対局を実行する。
第1に、規則セット`lishogi`のもとで`phase0-jcsa30-v4`と第3世代ネット（同`41502087`）を200ペアで直接対局させ、同じ現行エンジンとA型LayerStackの上で旧30本教師学習済みネットが第3世代ネットを上回るかを測る。
第2に、`phase0-jcsa30-v4`と`v2.6.0`について、[第3世代との比較監査](../audits/gen3-network-against-v2-6-0-2026-12-06.md)と同じく`lishogi`、および`L1,P0,P3,R1,E1,E2`（`haitaka`相当）の2規則で各100ペアの対局を実施する。
ここで`v2.6.0`は設定引数で規則コードを受け取る旧インタフェースのため、`--baseline-args "--rules ..."`を明示して起動する。
各対局の基本シードは既存の測定と衝突しないよう1,000,000以上離した固定値である`50,000,000`、`51,000,000`、`52,000,000`を与え、同時対局数はBotの稼働に合わせて空きコアを残した10にする。

この診断は旧教師へ戻した場合の到達度試験であり、各比較のElo点推定値と95%信頼区間、ならびに平均探索深さと平均思考時間を記録して完了とする。
仮に`phase0-jcsa30-v4`が第3世代ネットに勝ち越してv2.6.0との差も縮めれば、現行A型・現行探索のままでも旧30本教師側の水準が第3世代より高いと確認できる。
ただし更新回数19,400回と76,520回の違い、および規則セット`JCSA`と`lishogi`の違いも併存するため、勝敗の向きに関わらず単一原因への断定は行わない。

### HalfKP_vmの事前計測と129本本学習

フェーズ1では、[大きな構造前の1本計測の教訓](../lessons/measure-memory-and-update-time-with-one-teacher-file-before-a-large-network-run.md)に従い、最初に129本のうち先頭1本である`book-0.mnsd`で更新時間と一時領域と常駐メモリの事前計測を行う。
まずGPUを他の処理と分け合わない状態で`minase-trainer nnue bench-step simple --batch 16384 --steps 10 --seed 2026121101 --teacher-cp-per-logit 733.1159421542734 --lambda 1.0 --threads 12 --data data/nnue-generation-iteration/gen-3/teacher/book-0.mnsd --profile`を実行し、`forward_ms`・`backward_ms`・`optimizer_ms`および`input_transfer_ms`の各区間時間とバッチ供給速度を確認する。
続いて`book-0.mnsd`を用いた100更新の1 superbatch学習と`--resume`による中断・再開および書き出しを、メモリ制限`MemoryMax=12G`かつ`MemorySwapMax=0`のcgroup内で実行する。
これにより、保存・再開時の`memory.stat`における無名ページ`anon`の最大値と、`--scratch-dir`が使う一時ファイルの規模を実測する。
そのうえで内蔵NVMeの空き容量が本学習の4倍下限である361,336,956,988バイト（約361.34 GB）以上であることを確認し、下回っていれば本学習に進まず作業を停止して、整理対象の承認を利用者から得る。

空き容量条件を満たしたら、全129本（`book-0.mnsd`〜`book-128.mnsd`）から次の条件でSimpleネットを1本学習する。
バッチサイズは`16384`、総superbatch数は`8`（累計76,520更新）とする。
端数バッチを捨てる仕様により1エポックは`floor(313,327,139 / 16,384) = 19,123`更新であり、1 superbatchあたりの更新回数を`9565`とすることで、第3世代と同じ約0.5エポック刻みの`76,520 / 19,123 = 4.00146...`エポックに揃える。
学習率予定は`cosine:8:0.027`、検証間隔は`1`、教師勝率尺度`--teacher-cp-per-logit`は`733.1159421542734`、`--lambda`は`1.0`、`--rules`は`lishogi`、乱数シードは第3世代と区別した固定値`2026121101`を与える。
実メモリ制約から`--buckets 16`、`--bucket-positions 25000000`、`--scratch-dir data/nnue-halfkp-vm-gen3-evaluation/scratch`を指定し、`--threads 12`、`nice -n 19`、および`systemd-run`による上限設定`MemoryMax=18G`と`MemorySwapMax=0`のもとで実行する。
学習完了後は次の3点を確認する。

- `summary.json`の`status`が`"candidate"`であり、`config.json`の`training_indices_sha256`と`validation_indices_sha256`が第3世代と完全に一致すること。もし不一致があれば学習条件の不備として設定と入力を確かめ直す。
- `training.jsonl`の最終行（superbatch 8）の`validation_loss`が、更新後であるsuperbatch 1以降の最小の`validation_loss`の1.02倍以下であること。もし1.02倍を超えていた場合は、ADRに従って対局測定へ進めず記録だけを残して不採用として計画を閉じる。
- 書き出した`nnue.bin`をファイル全体のSHA-256名のファイルとして`/mnt/synology_nas/minase/nnue/nets/`へ置き、汎用将棋エンジン通信プロトコルUSI（Universal Shogi Interface）で`setoption name RuleSet value lishogi`、`setoption name EvalFile value <NASのパス>`、`isready`の順に渡して診断コマンド`bench depth 5`が異常0件で完走すること。

あわせて、性能コア`taskset -c 3`に固定した`bench depth 5 threads 1 repetitions 3`による5回交互計測を行い、第3世代のA型ネットに対するHalfKP_vmの探索ノード数・経過時間・毎秒ノード数（以下、nps）の比率を記録する。
ここでは[フェーズ2の速度比較手順](../measurements/nnue-loss-and-layerstack-revision/nnue-loss-and-layerstack-revision-phase2-selection.md)と同様に`EvalFile`だけをネット別に切り替える比較スクリプトを本設計書の測定配下に置き、測定時のBot等常駐負荷の状態を明記する。

### 静的評価と量子化の診断

学習したHalfKP_vmネットは、対局へ出す前に次の静的評価診断と量子化診断へかける。
まず、メモリ上限12 GiBの中で`book-0.mnsd`に対して`diag nnue-removal`（検証集合から10,000局面を抽出）と`diag nnue-distribution`を実行し、使用した標本数とシードを記録する。ここで`diag nnue-distribution`は訓練と検証を含む全局面から抽出し、基準には`crates/minase/nets/pst.bin`を使う。
また、`diag nnue-moves`については[学習手順の手引き](../guides/nnue-training.md#学習した重みを診断する)のとおり既存の`lishogi`検査用MNSDファイル（例えば`data/nnue-generation-iteration/gen-3/teacher/book-0.mnsd`から抽出した先頭40〜100局面等、対象ファイルと局面数を測定記録に明記）に対して実行し、終局する着手数、合法手集合の一致、および`PST+FM`に対する着手順位の差を記録する。
なお、`diag nnue-removal`の結果については、過去のSimple動作確認における駒除去差分の符号反転率`removal_sign`（1.82〜1.92%）から4エポック学習で改善しているかも確認する。

次に、[第3世代との比較監査](../audits/gen3-network-against-v2-6-0-2026-12-06.md)と同じ12,127局面のHaChu戦データを使い、静的評価の重回帰を行う。
対象は開始手順終了時を基準として王駒を除く駒得差が`lead >= 3,000 cp`となる局面であり、教師相当値が詰み値でない通常評価値（cp帯）の4,366局面および詰み値255局面を含む全4,621局面とする。
`SimpleNetwork`のUSI診断コマンド`eval`はPSQTを持たないため`evaluation`、`structure Simple`、`feature-set HalfKPVm`、`dense`、`fv-scale`、`note`の6行を返し、`info string psqt ...`行を持たない（[`crates/minase/src/protocol/usi.rs`](../../crates/minase/src/protocol/usi.rs)）。
ここで`evaluation`は除算前出力`dense`を`fv_scale`で0方向へ切り捨て除算して±28,999へ丸めた値である。
そのため本計画の付随スクリプトでは、`structure Simple`を受け取った場合はPSQT寄与の分解を出力せず、整数の`evaluation`および除算前の`dense`を`fv_scale`で割った値に対して全体の`near`および`10ply`と決定係数`R^2`を計算する。
さらに同じ4,366局面と4,621局面に対して`latest.npz`の実数評価値も計算して同様の重回帰を行い、実数段階の`near`および`10ply`と整数化後の値の差を記録する。

加えて、実対局に先立ち、過去の37本Simple試走で見られた平均絶対値38.32 cpかつ符号付き平均−32.42 cpの大きな量子化誤差が4エポック学習でも生じるかを確かめるため、付随スクリプトで検証標本10,000局面（シード`2026121101`）上の実数評価対整数評価を比較する。
具体的には、第1層および隠れ層L1・L2の飽和率、ならびに駒数帯4区間ごとの量子化平均絶対誤差（以下、MAE）と符号付き平均誤差を集計する。ここで駒数帯4区間は、中将棋の初期配置92枚から王駒2枚までの密度区分である2〜25枚、26〜50枚、51〜75枚、76〜92枚とする。
あわせて検証局面から抽出した局面群について、着手後に終局する手や特に最後の王駒を捕獲する手を除いた非終局合法手を対象に、実数評価の差が`0.1 cp`を超える2手の組における整数化後の順序逆転率と最善手不一致率（同点時はUSI表記順または最大値集合を含む定義を明記）を計測する。

### 棋力の段階ゲートと寄せ・旧版到達度の測定

対局測定に入る前に、16ペアだけのSTC対局スモークテスト（規則セット`lishogi`、同時対局数`8`、`Threads = 1`、`USI_Hash = 256 MB`）を実行する。
この試走では、記録される全エンジンの最大RSSの推定和と約4.5 GiBのBot使用分の合計が`22.0 GiB`以下に収まること（作業機30.9 GiBに対しOSとページキャッシュ用の約8〜9 GiBを残す境界）、および時間切れ`time_forfeits`・不正着手・クラッシュ・拒否着手がすべて0件であることを確かめる。
もし合計メモリが`22.0 GiB`を超えるか、時間管理に不安定さが見られた場合は、同時対局数を`6`へ落として再度16ペアのスモークテストを通過させる。
外部エンジン`HaChu`との測定前には、[外部エンジン事前検証の教訓](../lessons/verify-external-engine-before-cecp-match.md)に従い、HaChuの自己対局棋譜をminase審判層で全手照合するとともに、実際の2プロセス間で数十手を`usermove`転送して両者の盤面が一致することを確かめる。

安全性を確かめたうえで、次の4種類の対局測定を実施する。

- 配置の偏り検査では、スモーク確認済みの同時対局数と`master`同一コミット・シード`40,000,000`・200ペア・`lishogi`規則・手数上限4,096で、第3世代ネット同士の基準対局と、HalfKP_vm対第3世代ネットの比較対局を順に実行する。その棋譜へ[駒配置の距離スクリプト](../measurements/nnue-outcome-regression/nnue-outcome-regression-fit/placement_distance.py)を適用し、平均総変動距離の差`ΔM = M(HalfKP_vm) − M(Gen3)`のペア単位ブートストラップ95%信頼区間上限が`+0.01`以下であるかを判定する。
- 採否の段階ゲートでは、第3世代ネットを基準に、規則セット`lishogi`かつ探索係数固定でSTCのペンタノミアルGSPRTを行う。ここでのSTC条件は`time=10000+100`、上限3,000ペア、帰無仮説H0を0 Elo、対立仮説H1を+10 Elo、第1種・第2種過誤率0.05とする。`H1`、または上限3,000ペア到達の`pending`で対数尤度比（以下、LLR）が`0`以上であればLTCへ進む。LTCは`time=60000+200`かつ同じ仮説設定・上限3,000ペアで行い、判定`pending`時は`--resume`と`--target-pairs`で決着まで延長する。STCで`H0`または`LLR < 0`の上限到達ならその時点で不採用とし、LTCに進んだ場合は、異常・時間切れ・拒否着手を監査して0件かつLTCで`H1`かつ上記配置検査の上限`+0.01`以下を満たしたときに限り「第3世代の代替候補として有意に強い」と採択する。上限超または`H0`の場合は不採用とする。
- HaChu戦による寄せの手数比較は段階ゲートの結果によらず実施し、同一の未使用基本シード（`60,000,000`等、既存の20261125・20263126・20262126等と非重複を1手1ノードで事前確認）で120開始手順・先後240局ずつの対局をHalfKP_vmと第3世代ネットについて行う。相手は外部エンジン`cecp:../hachu-debian/hachu`、規則コード`L1,L3,P0,P5,P6,R2,E1,E2`、持ち時間10秒に1手1秒加算、手数上限1,900手とする。手順の集計には先例記録である[3処理なし比較のHaChu記録](../measurements/nnue-teacher-without-adjudication/nnue-teacher-without-adjudication-candidate-hachu.md)と同じ定義を使い、開始手順終了時の駒得差を0として初めて+1,500 cpへ達してからHaChu投了までの手数を測る。両ネットの先後4局すべてで+1,500 cp到達かつHaChu投了勝利となった適格開始手順が30以上あり、候補ネットの平均手数から対照ネットの平均手数を引いた差の10,000回ブートストラップ95%信頼区間上限が0未満であれば「寄せの手数の短縮を確認」と判定し、適格開始手順が30未満の場合は判定保留とする。あわせて、両側適格・候補のみ・対照のみ・双方不適格の内訳と全局での勝率・+1,500 cp到達率も記録する。
- v2.6.0との到達度比較も段階ゲートの結果によらず実施し、`v2.6.0`を相手にした`lishogi`規則および`L1,P0,P3,R1,E1,E2`規則の各100ペア固定STC診断を行い、現行エンジン上のHalfKP_vmが`v2.6.0`に対して示すElo点推定値と95%信頼区間（およびv3.1.0の過去値−143.1 Eloと−70.4 Eloとの歴史的対比）を記録する。

## 実装フェーズ

作業は調査から凍結まで4つのフェーズへ分け、各フェーズの完了条件を満たしてから次へ進む。
所要時間は作業機のRTX 3060 Tiと20コア（Bot常駐下）を前提にした見込みであり、追加のクラウド費用は全フェーズを通じて0米ドルである。

| フェーズ | 内容 | 所要時間の見込み | 完了条件 |
|---|---|---:|---|
| フェーズ0 | 既存の旧30本学習ネット`phase0-jcsa30-v4`の対局診断（対第3世代200ペアSTC、対v2.6.0の2規則各100ペアSTC）と結果の記録 | 約1.5〜2.5時間（200ペア＋100ペア×2、1ペア約13〜17秒×同時10局＋初期設定） | 3本の測定記録が保存され、旧30本学習ネットの到達度（Eloと95%信頼区間）が確定していること |
| フェーズ1 | HalfKP_vmの1本事前計測、NVMe 1/4容量点検と整理承認、129本本学習、既存・静的回帰・実数対8ビット量子化診断、および性能コア固定`bench`比較 | 約2〜3時間（1本試走と空き確認約0.5時間、129本学習約1〜1.5時間、診断群約0.5〜1時間） | 129本から学習した`nnue.bin`をSHA-256名で保管し、`last_val_loss <= 1.02 * min_val_loss`の確認または超過時の不採用記録を終え、診断と`bench`の記録が揃っていること |
| フェーズ2 | 16ペアのRSS・時間スモーク確認、対第3世代200ペア配置基準再測と配置距離`ΔM`、対第3世代の段階ゲート、独立なHaChu 120開始手順の寄せ測定、ならびにv2.6.0との2規則100ペア対局 | STCと各種診断で約7〜14時間、LTCへ進んだ場合は追加で約4〜25時間。内訳はSTC最長約9時間、HaChu各240局約2〜3時間、配置基準・比較各約0.7時間である。 | 計画した全対局（損失超過停止時を除く）の記録と採否判定が確定し、異常件数・時間切れ・拒否着手の監査が終わっていること |
| フェーズ3 | 結論に基づくADRの作成・更新、手引きの反映、後続計画の優先順位整理、および本設計書の凍結 | 約1時間 | ADRと手引きの更新、リンク整合検査、および本書の`docs/plans/archived/`への移動が完了していること |

## 検証

本計画は`crates/`配下のエンジン・学習器の実装やファイル形式を変えないため、コンパイル時の仕様検証は既存の自動検査の維持で確かめる。
具体的には、新しい測定記録・付随スクリプト・ADR・設計書の移動を加える際に、作業ツリーで`python3 scripts/ci/check_doc_links.py`が終了コード0で通ること、および`crates/`と`scripts/ci/`等へ変更を入れていないことから`python3 scripts/bench/check_bench_unchanged.py`の範囲で探索結果の不変性が保たれることを確かめる。

フェーズ1およびフェーズ2で作成する測定配下の再現用スクリプト（SimpleのUSI `eval`出力を読む静的評価回帰、および`latest.npz`の実数評価と`nnue.bin`の整数評価を照合するスクリプト）については、[テストの手引き](../guides/testing-minase-rules.md#判断のある段で検査する)に沿って、判断の境界と計算の一致を適切な段で確かめる。
第1に、スクリプトが実装するSimpleの整数推論計算は、学習したネットの検証局面標本についてエンジン自身が返すUSI出力（整数評価`evaluation`および除算前`dense`）と全件で厳密一致することを確認し、独自の計算式の誤りを防ぐ。
実数評価の参照計算については、学習器から切り離して手計算で検証可能な第1層幅2の最小パラメータによる合成例で完全一致を確認する。そのうえで本番の`latest.npz`上では、学習器`minase-trainer`と同じ検証標本抽出条件と手番側視点で再計算した集計指標（平均絶対誤差、符号付き平均誤差、最大誤差、および各層飽和率）が`summary.json`の`quantization`欄と一致することを確かめる。
第2に、USI出力の解析やファイル先頭検査のような形式・境界の検証、ならびに非終局合法手の同点・順位逆転カウントの検証をスクリプト側に設ける場合は、約494 MBの実寸重みファイルを使わず、最小次元（第1層幅2など）の小さな代表例や少数の手・評価値の組で受理と拒否・順位判定の境界を確かめる。
第3に、HaChuとの接続では上記の事前検証（自己対局棋譜の全手照合と2プロセス間`usermove`転送の一致）を本測定前に完了し、対局完了後の結果集計では破棄ペア数、`rejected_moves`、`illegal_moves`、および`time_forfeits`の件数を必ず確認する。

## 完了条件

次の条件をすべて満たした時点で、本設計書を完了とする。
本計画で採否を判定する対象は129本教師から学んだHalfKP_vmネットであり、完了の種別は採否判定の結果に応じて「完了（採用）」と不採用のいずれかに一意に定まる。
具体的には、フェーズ1で`last_val_loss <= 1.02 * min_val_loss`を満たし、フェーズ2で配置検査の95%信頼区間上限が`+0.01`以下かつ異常・時間切れ・拒否着手が0件のLTCで`H1`を取った場合に限り「完了（採用）」とする。それ以外で損失閾値超過、配置基準超過、STC敗退、またはLTCでH0となった場合は「完了（不採用）」として閉じる。

- フェーズ0の対局3本（`phase0-jcsa30-v4`対第3世代、および対v2.6.0の2規則）が実行され、測定記録が`docs/measurements/nnue-halfkp-vm-gen3-evaluation/`に保存されている。
- フェーズ1の教師1本試走、129本教師でのHalfKP_vm本学習、NAS保管、性能コア固定`bench`比較、静的評価回帰、および実数対8ビット整数の層別量子化診断がすべて実行・記録されている。
- 配置距離の基準対局と対第3世代比較（`ΔM`の95%信頼区間算出）、規則セット`lishogi`かつ探索係数固定での対第3世代STCのGSPRT、およびSTCが通過基準を満たした場合のLTCのGSPRTが完了している。損失閾値超過で中止した場合を除き、異常・時間切れ・拒否着手が監査されたうえで採用または不採用の結論が確定している。
- 学習が正常完了して`nnue.bin`が得られている限り、段階ゲートの結果とは独立に、120開始手順のHaChu戦によるHalfKP_vm対第3世代の寄せの手数比較とv2.6.0を相手にした2規則各100ペアSTC診断が実行され、結果が測定記録に記されている。
- 得られた結論が新しいADRおよび必要な手引きへ移され、`docs/ROADMAP.md`の更新と本書内の相対リンク書き換えおよび`docs/plans/archived/`への凍結が完了し、`python3 scripts/ci/check_doc_links.py`が終了コード0で通っている。

## 参考資料

- 内部の監査および調査報告としては、[第3世代のネットとv2.6.0のネットの強さと評価の比較](../audits/gen3-network-against-v2-6-0-2026-12-06.md)、[HaChu戦で優勢から勝ち切るまでの速さに関するv2.6.0とv3系の比較](../audits/mating-speed-against-hachu-2026-11-25.md)、[tatara方式に変更したA型評価関数の棋力低下](../audits/tatara-p-regression-2026-11-19.md)、および[tatara方式のA型評価関数の棋力を回復する実験](../audits/tatara-p-repair-2026-11-19.md)を参照した。
- 内部の記録および設計書としては、[標準レシピv3でのA型のNNUEの世代反復の系列](../training/nnue-generation-iteration/README.md)、[HalfKP_vmの動作の確認](../measurements/nnue-tatara-framework-and-halfkp-vm/nnue-tatara-framework-and-halfkp-vm-halfkp-vm-check.md)、[フェーズ0の30巻JCSA教師による切り分け測定](../measurements/nnue-loss-and-layerstack-revision/nnue-loss-and-layerstack-revision-phase0-jcsa30.md)、[A型のNNUEの損失、勝率尺度、およびLayerStack構造の見直し](../plans/archived/nnue-loss-and-layerstack-revision.md)、および[3処理を外した教師の設計書](../plans/archived/nnue-teacher-without-adjudication.md)を参照した。
- 設計判断、手引き、および教訓としては、[NNUEの評価関数と学習の目的関数](../guides/evaluation-nnue.md)、[NNUEの学習と診断の手順](../guides/nnue-training.md)、[SPRTによる棋力測定の手引き](../guides/sprt.md)、[minaseのテストの手引き](../guides/testing-minase-rules.md)、[入力特徴集合にA型とHalfKP_vmを置くADR](../adr/provide-p-and-halfkp-vm-input-features-and-drop-halfkp-hm-b8.md)、[A型をLayerStack、HalfKP_vmをSimpleで組むADR](../adr/compose-p-as-a-tatara-layerstack-with-a-psqt-and-halfkp-vm-as-a-simple-network.md)、および[大きな構造前の1本計測の教訓](../lessons/measure-memory-and-update-time-with-one-teacher-file-before-a-large-network-run.md)を参照した。
- 現行実装のソースコードとしては、[`crates/minase/src/eval/nnue/network/simple.rs`](../../crates/minase/src/eval/nnue/network/simple.rs)、[`crates/minase/src/eval/nnue/input/half_kp_vm.rs`](../../crates/minase/src/eval/nnue/input/half_kp_vm.rs)、[`crates/minase/src/protocol/usi.rs`](../../crates/minase/src/protocol/usi.rs)、[`crates/minase-trainer/src/data/spill.rs`](../../crates/minase-trainer/src/data/spill.rs)、および[`crates/minase-trainer/src/nnue/simple/commands.rs`](../../crates/minase-trainer/src/nnue/simple/commands.rs)を参照した。
- 先行実装および外部エンジンの参照元としては、[tatara](https://github.com/SH11235/tatara/tree/875f39dccf3c09061af93337dce7fbd21178dc5b)のコミット`875f39d`をSimple構造と特徴分解`FtFactorizeMode::Base`の根拠に、[やねうら王](https://github.com/yaneurao/YaneuraOu/tree/c1b80eaa09fe13d5f12b1599d1ae4d53c224de30)のコミット`c1b80eaa`を`halfkpvm_256x2-32-32`の根拠に、さらに中将棋エンジンHaChuとしてローカル複製`../hachu-debian/hachu`のソースコミット`822d5121`を参照した。
