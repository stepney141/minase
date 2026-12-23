# 開始局面からの着手履歴を持たない反復規則R1の不詰の検証では、上限の有無によらず現在の経路上の局面へ戻る着手を閉じ、上限つきの検証では確かめた下界を置換表の8分の1の2面下界表に記録して再利用する

## ステータス

置き換え済み。[反復規則R1の上限つき不詰の検証は、元の開始局面に履歴がなく照会の根までの局面がすべて相異なるとき、検証中の経路へ戻る着手を閉じ、確かめた下界を最短手数の確定から余詰の検査まで共有する](../close-back-edges-in-distinct-history-r1-bounded-disproof-verification-and-share-verified-lower-bounds-across-shortest-restoration-and-cook-stages.md)によって置き換えられた。決定日は2026年12月23日。

## コンテキスト

[従来の不詰の戻り枝と下界表のADR](close-back-edges-in-r1-root-only-disproof-verification-and-reuse-verified-lower-bounds-in-bounded-verification.md)は、2026年12月16日に、反復規則`R1`のもとで開始局面からの固定履歴が根だけ（長さ1）の不詰検証について、上限の有無によらず現在の経路上の局面へ戻る着手を閉じる短絡と、上限つきの不詰検証で確かめた保証残り手数を置換表のバイト数 $H$ の4分の1（$H/4$）の2面下界表（`LowerBoundTable`）に記録して再利用する方式を定めた。

その後、長編の第60図で詰み検証が使う記録表`ReuseTable`（従来 $H/16$）が満杯になって検証が終わらない課題が残った。
一方、[基準の測定と発動の診断](../../measurements/mate-search-untried-techniques/mate-search-untried-techniques-phase0.md)で現行版の下界表の実際の最大占有を計測したところ、置換表1,024 MiB（従来の下界表256 MiB、1面あたり上限1,118,481件・駒列44,739,248バイト）に対し、古典作品集121問の最大は378,579件・11,551,455バイト、長編7作品の最大は457,874件・15,599,026バイト、「摩天楼」の縮小版2問の最大は1,087,151件・33,173,830バイトであり、面の入れ替えは全条件で0回だった。
下界表を半分の $H/8$（置換表1,024 MiBで128 MiB、1面あたり上限559,240件、2面合計1,118,480件）に縮小しても、作品集121問と長編7作品は1面の中に収まり、縮小版も2面の入れ替え1回で保持できる。

そこでエンジンの開発者は、[未試作の定番手法10件を単独で測る設計書](../../plans/archived/mate-search-untried-techniques.md)において、表全体の合計上限 $21H/16$ を変えずに下界表を $H/4$ から $H/8$ へ減らし、空いた $H/8$ を記録表の拡大（$H/16 \to 3H/16$）へ振り向ける案を測定した（[候補を単独で比べた測定](../../measurements/mate-search-untried-techniques/mate-search-untried-techniques-candidates.md)）。

## 決定

エンジンの開発者は、[従来の不詰の戻り枝と下界表のADR](close-back-edges-in-r1-root-only-disproof-verification-and-reuse-verified-lower-bounds-in-bounded-verification.md)を置き換える。
戻る手の短絡、上限のない不詰検証での記録表登録、および上限つきの不詰検証における各仕様（保証残り手数の計算、3つの登録条件、再利用条件、および2面入れ替え構造）はそのまま引き継いだうえで、下界表`LowerBoundTable`の容量を置換表の確保バイト数 $H$ の4分の1から8分の1（$H/8$）へ変更する。

1面の予算を $B = \lfloor (H/8)/2 \rfloor$ バイトとすると、1面の最大件数は $\min(\lfloor B / 120 \rfloor,\ \lfloor (B - 144) / 80 \rfloor)$ であり、残りを駒列に充てる。
領域は`MateSolver::new`で予約し、各面の索引はその面へ最初に登録する時点で初期化する。
記録は最短手数を確かめる工程の間だけ保持し、その工程の開始時と終了時に両面を消す。
オプション`USI_Hash`の容量に対する詰み探索の確保量の合計は、置換表（$H$）、記録表（$3H/16$、[検証器のADR](verify-mate-trees-in-height-order-with-three-sixteenths-r1-subtree-reuse-and-escaping-preferred-upper-bound-lines.md)）、および下界表（$H/8$）を合わせて最大で $21H/16$ のまま変わらない。

## 検討した代案

旧ADRが退けた代案（短絡の省略、浅い祖先に依存する枠の登録、適用範囲の拡大、64ビット探索キーのみでの短絡、下界と記録表の同居、満杯時の登録停止、および固定長144升表現）は引き続き採らない。

下界表を $H/4$ のまま保って記録表を広げない案は、下界表の後半の面が全条件で未使用のまま残る一方で第60図の詰み検証が終わらないため採らなかった。

さらに下界表を $7H/32$ に調整して残り $H/32$ を探索核の補助表（SNDAの親局面の表やbase/twin方式の反証の表）へ割り当てる案も試したが、補助表を使う候補はいずれも単独測定で基準版の達成段階を失って不採用となった。
そのため、下界表を $H/8$ へ減らして空けた $H/8$ はすべて記録表へ割り当てる構成を採った（[王手専用生成と不採用手法のADR](../generate-checking-moves-by-royal-dependency-filter-and-reject-tree-altering-df-pn-variants.md)）。

## 結果

下界表を $H/8$ へ変更した構成では、「摩天楼」の縮小版（置換表1,024 MiBの条件TAILおよび置換表512 MiBの条件TAILH）を含む全15条件で基準版の達成段階を1つも失わず、記録表の拡大によって第60図と条件Nの第12図の詰み検証を新たに通過した（[候補を単独で比べた測定](../../measurements/mate-search-untried-techniques/mate-search-untried-techniques-candidates.md)）。
下界表の索引の遅延初期化も維持されるため、目標が`any`の場合や下界表へ登録しない検証では下界表は実メモリを使わない。
