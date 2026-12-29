# 棋力向上の段階計画の設計書

## 先に読む要約

本計画は、中将棋エンジンminaseの棋力を12段階に分けて高めるための上位計画であり、各段階の内容、順序、採否の判定方法、および完了条件を定める。
本計画の起点は、外部エンジンHaChuとの対等な時間制御の対局で−111 Elo（勝率をレーティング差へ換算した値で、負の値はminaseが弱いことを表す）であり、同じ持ち時間でHaChuより多くの局面をより深く読みながら負けているので、差の主因は1ノードあたりの評価の質と探索木の質にある。
一方で自己対局の片側だけ持ち時間を2倍にすると約+216 Elo分の勝率が上がり、探索量の増加はそのまま棋力へ転化するので、探索の無駄を除く純粋な高速化にも大きな価値がある。
段階は、確実性の高い高速化と時間管理の修正から始め、静止探索（読みの末端で捕獲手だけを読み進める探索）の質、前向き枝刈り（劣ると見込んだ枝を読まずに済ませる手法）、指し手順序付け、置換表（探索済み局面の結果を保存して再利用する表）の順に探索を成熟させる。
評価関数では、世代反復と利きに基づく特徴の検証を経て、[評価関数の後続計画の順序](#評価関数の後続計画の順序)が定める教師と学習局面の比較へ進み、NNUE（差分更新できる小型ニューラルネット）の再検証は残存誤りと費用の根拠が得られた場合に限る。
各段階の各項目は、既存方針どおりコミット対コミットの自己対局をペンタノミアルGSPRT（同じ開始局面で先後を入れ替えた2局の得点合計を5分類に集計し、2つのエンジンの強さの差を逐次判定する統計検定、[docs/guides/sprt.md](../guides/sprt.md)）で判定し、探索挙動を変えない高速化だけはbench（固定局面集を固定深さで探索する速度計測コマンド）の総ノード数の不変とNPS（1秒あたり探索ノード数）の改善で仮採用する。
段階は原則として順に進めるが、評価関数の世代反復のように探索の実装を変えず評価値だけを変える段階は、探索の段階と並行して進めてよい。
完了条件は、12段階のそれぞれが採否または見送りの記録を伴って完了し、HaChuとの固定200ペアのElo（採否には使わない進捗指標）が段階ごとに記録されていることである。
未実装で見送り、採用構成に変更がない段階では、既存の進捗測定を参照する。

## 状態

進行中。2026年8月30日に起案して同日に着手した。
段階1から段階9までと段階12は完了しており、各段階の採否と進捗指標は各段階の設計書の「状態」節にある。
本書の[評価関数の後続計画の順序](#評価関数の後続計画の順序)が定めた3計画も、2026年9月26日にすべて完了した。
段階10が扱うNNUEは、本書の段階としてではなく別の計画[NNUEの共通土台と初代のネットによるPST＋FMの完全代替](archived/nnue-replacement.md)で、2026年10月12日に既定の評価関数として採用した。
段階11（並列度、終盤処理）は未着手である。
段階11の項目のうち`repetition:fourfold-draw`の攻撃側敗北の扱いは、[探索部の反復負け回避と反復禁止](archived/search-repetition.md)により2026年10月15日に採用が確定した。[引き分けの評価値の設定](archived/draw-value.md)は、千日手の引き分けに返す評価値をUSIオプションで設定できるようにし、2026年10月23日に採用で完了した。探索部の次の対象と、評価関数の系列との測定時間の配分は、ROADMAPに従って決める。

## 目的

本計画は、探索部、Lazy SMP、評価関数、評価関数の世代反復の各マイルストーンが完了した時点の棋力を起点に、次に何をどの順で改良すべきかを現状の実測に基づいて確定する。
個々の改良の設計は各段階の節、または着手時に起こす個別の設計書が持ち、本書は段階の順序、各段階の項目、採否の判定方法、および全体の完了条件だけを所有する。
順序の基準は、実測で確認済みの損失の大きさ、実装と測定の費用、および段階間の依存関係である。

## 適用範囲

本計画は次の領域を扱う。

- 探索部の高速化、静止探索、前向き枝刈り、指し手順序付け、置換表、およびaspiration windowsを扱う。
- 時間管理の予算式と打ち切り判断を扱う。
- 評価関数の世代反復、線形モデルの拡張、利きマップに基づく特徴、およびNNUEを扱う。
- 並列探索の既定値と終盤の終局処理を扱う。
- 上記の測定に必要な測定基盤の整備を扱う。

次の事項は対象外とする。

- 直前局面生成器は棋力向上と独立であり、着手時期は別途決める。
- ponder（相手の手番中の先読み）は、探索と評価のどの段階にも依存しないので、独立のマイルストーン[USI先読み](archived/ponder.md)が扱う。
- 実lishogiサーバへの接続と定跡は、探索と評価の成熟後に別マイルストーンとして計画する。
- 規則処理は変更しない。chu-shogi.mdと審判層は本計画の対象外である。

## 依存関係

本計画は、探索部（[search.md](archived/search.md)）、Lazy SMP（[lazy-smp.md](archived/lazy-smp.md)）、評価関数（[evaluation.md](archived/evaluation.md)）、評価関数の世代反復（[evaluation-gen1.md](archived/evaluation-gen1.md)）、および対局ハーネス（[match-harness.md](archived/match-harness.md)、[match-harness-efficiency.md](archived/match-harness-efficiency.md)）の完了を前提とする。
測定は [docs/guides/sprt.md](../guides/sprt.md) の標準手順に従い、機能採否はSTC（`time=10000+100`）の選別とLTC（`time=60000+200`）の最終測定による段階ゲート（[match-staged-gate.md](archived/match-staged-gate.md)）のGSPRT、進捗の記録は固定200ペアのEloで行う。
待機中の早期投了（[match-early-resignation.md](match-early-resignation.md)）が完了すれば、本計画の測定にその手順も適用する。

段階の間の依存は次のとおりである。
段階3のSEEは、段階3で導入する升への利き集合の関数を使い、段階9の評価特徴も同じ関数を使う。
段階6のaspiration windowsは、段階1と段階4で到達深さが増えるほど発動しやすくなる。
段階10のNNUEは、段階1の評価の差分更新に加え、[評価関数の後続計画の順序](#評価関数の後続計画の順序)で確認した教師の能力と残存誤りを着手判断の根拠とする。

[ネットの外部ファイル化](archived/nnue-external-network-file.md)の後は、αβ探索の`bench`の前に`RuleSet`、`EvalFile`、および`isready`を送り、対局の実行器にはネットのファイルを`--candidate-option EvalFile=<パス>`と`--baseline-option EvalFile=<パス>`で渡す。

## 設計判断

| 項目 | 決定 |
|---|---|
| 段階の順序 | 高速化と時間管理を先にし、評価関数の拡張を後にする。速度の効果は持ち時間感度（2倍で+216 Elo）から見積もれて確実性が高く、評価特徴の拡張は利きマップの実装を要して費用が大きいためである。HaChuとの差の主因は評価にあるので評価から着手する案もあるが、利きマップの実装中は採否の記録が止まるので採らない。 |
| 段階とマイルストーンの関係 | 各段階は着手時にROADMAPの状態表へ独立したマイルストーンとして行を追加する。本書は段階の項目と共通の採否基準を所有し、個別設計書は実装方式、検証範囲、および不採用時の処理を具体化する。`Position`のAPIや学習器へ大きな変更を伴う段階9と段階10も、着手時に個別の設計書を起こす。 |
| 高速化の採否 | 探索挙動を変えない高速化は、benchの総ノード数が不変であることと、NPSが3%以上改善することを事前ゲートとして仮採用し、段階の最後に段階開始コミットとの時間制御GSPRTで採否を確定する。3%はLazy SMPのノード数カウンタで用いた水準と同じであり、bench実測による採用はmimallocとVec巻き上げの先例（[search.md](archived/search.md)）に従う。GSPRTが`H0`なら、NPS改善の小さい項目から外して再測定する。1項目ごとに時間制御GSPRTを行わないのは、3%の高速化は持ち時間感度の目安で+9 Elo程度であり、1項目ごとの判定が数千ペアを要して段階全体の測定費用に見合わないためである。探索挙動が変わる項目は1項目ずつ時間制御GSPRTで判定する。 |
| 効果の見積り | 期待Eloは本書に書かず、持ち時間感度から導ける高速化の目安だけを記す。数Elo規模の改良は測定が数万ペアになるので、その予定を各段階に織り込む。 |
| 発動の事前確認 | 探索改良は実装前に、標準時間制御の到達深さ（5〜6）で発動することをbenchで確認する（[lessons/measure-feature-activation-before-sprt.md](../lessons/measure-feature-activation-before-sprt.md)）。発動しない改良は条件を変えるか先送りする。 |
| 評価特徴の追加方法 | 利きマップに基づく特徴は手書き係数ではなく学習で重みを決め、評価関数設計書のドメイン知識非依存の方針を保つ。 |
| 未採用コードの扱い | 不採用となった項目はコードに残さず、設計だけを本書に保持する。 |

## 現状の診断

段階の順序は次の実測に基づく。

HaChuとの対等な時間制御の固定局数Eloは−111である（[measurements/evaluation-gen1/hachu-pst-gen1.md](../measurements/evaluation-gen1/hachu-pst-gen1.md)）。
同一持ち時間での探索実測（[measurements/match-harness/hachu-vs-search-nps.md](../measurements/match-harness/hachu-vs-search-nps.md)）では、minaseが公称深さ（全幅で読み切る手数）8〜11、約140万〜270万NPS、HaChuが全幅相当の深さ10〜11、約80万〜95万NPSであり、探索量ではminaseが劣っていない。
このminaseのNPSは2026年9月19日より前の定義のノード数に基づき、現行の定義では約0.66倍（約90万〜180万NPS）に相当するが、換算後もHaChuを下回らない（[audits/node-count-definition-2026-09-19.md](../audits/node-count-definition-2026-09-19.md)）。
minaseの持ち時間だけを4倍にした固定局数Eloは統計的に互角に達した（[measurements/match-harness/hachu-vs-search-tc-handicap-4x.md](../measurements/match-harness/hachu-vs-search-tc-handicap-4x.md)）。
対局ハーネス設計書はこの差の主因を、HaChuが全ノードで計算する利きマップ由来の評価知識（モビリティすなわち駒が動ける升の数、王安全度すなわち王駒の周辺に届く利きの数、および獅子関連項）による1ノードあたりの質と位置づけている。

自己対局の持ち時間感度は、候補側だけ持ち時間を2倍にした固定200ペアで+216 Elo（95%信頼区間+181〜+257、[measurements/evaluation-gen1/sensitivity-time2x.md](../measurements/evaluation-gen1/sensitivity-time2x.md)）である。
線形性は仮定できないが、目安として1.3倍の高速化は+80 Elo程度に相当し、純粋な高速化の価値は大きい。

探索ノードの内訳は、深さ5の単一ワーカー探索で置換表を照会する残り深さ1以上のノードが全体の約2%（242K／12.76M）であり、残りは静止探索と深さ0ノードである（[measurements/lazy-smp/lazy-smp-v1-diversification-bench.md](../measurements/lazy-smp/lazy-smp-v1-diversification-bench.md)）。
静止探索は全手を生成してから捕獲手を濾し、通常探索と静止探索はノードごとにVecを確保し、反復検出は対局履歴と探索経路の線形走査、評価は毎ノードの全駒走査であり、いずれも探索挙動を変えずに除ける費用である。

時間管理は、soft limitを反復の完了時にしか照合せず、次の反復が予算内に収まるかも予測しないため、実消費が常にsoft limitを超えて主時間を序盤で使い切る。
段階1のSTCとLTCの保存記録から時計を再構成すると、100手目以降はSTCで86〜99%、LTCで67〜79%の手がhard limitで打ち切られ、その反復の計算は置換表に残る分を除いて捨てられている（[段階2](archived/strength-stage2.md)）。
残り時間が加算の70/23倍（STCで304ms、LTCで1,826ms）を下回るとhard limitがsoft limitより短くなる不整合もあるが、STC記録の3.2%の局にしか現れず、LTC記録では現れない。

評価関数は駒種と成り可否と升だけを特徴とする線形モデルであり、可動性、王駒の安全、獅子への足の有無は入力に含まれない。
学習PSTの勝率尺度（学習時に評価値を勝率へ換算する定数で、大きいほど同じ勝率差に対応する評価値の幅が広い）は807から1,073へ拡大した。静止探索で捕獲手を展開するかを決める余裕値`DELTA_MARGIN`と指し手順序付けの駒価値は段階3で学習PSTから導出した値へ更新したが、勝率尺度を固定した比較は未実施である。

## 段階1　静止探索と探索ループの高速化

段階1は、探索挙動を保つ高速化をbenchで選別し、手順序を変える段階的な手選択と最終構成を時間制御GSPRTで判定した。
詳細な実装方式、検証範囲、および不採用時の処理は[棋力向上段階1](archived/strength-stage1.md)が定める。
最終判断は次のとおりである。

- 捕獲専用生成を採用した。静止探索は全手の生成と濾過をやめ、全手から捕獲だけを選んだ列との一致をテストで固定する。
- ply別手配列は不採用とした。容量の再利用によるNPS改善が3%の基準に届かなかったため、ノードごとの局所的な手配列を保つ。
- 反復回数表は不採用とした。現行判定との一致は確認できたがNPSが低下したため、対局履歴と探索経路の線形走査を保つ。
- 評価値の差分更新を採用した。先手視点と後手視点の2つの累算値を持ち、通常手、特殊移動、取り消し、およびnull moveの後も全再計算との一致を保つ。
- 段階的な手選択を採用した。置換表の記録手、捕獲手、killer手、静かな手の順に必要な段階だけを生成し、各合法手を正確に1回だけ返す。

個別の採否は[捕獲専用生成](../measurements/strength-stage1/bench-capture-generation.md)、[ply別手配列](../measurements/strength-stage1/bench-ply-move-buffers.md)、[反復回数表](../measurements/strength-stage1/bench-repetition-occurrences.md)、[評価値の差分更新](../measurements/strength-stage1/bench-incremental-pst.md)、および[段階的な手選択](../measurements/strength-stage1/strength-stage1-staged-picker-ltc.md)の測定記録に基づく。
最終構成は段階開始版との[LTC](../measurements/strength-stage1/strength-stage1-final-ltc.md)が`H1`かつ異常0件となり、[固定自己対局](../measurements/strength-stage1/strength-stage1-elo200.md)と[HaChu戦](../measurements/strength-stage1/strength-stage1-hachu-elo200.md)を進捗指標として記録したため、段階1を完了した。

## 段階2　時間管理の構造修正

段階2は、探索部設計書が「係数は自己対局で調整する」と保留した時間管理のうち、構造的な欠陥を修正する。
詳細な実装方式、検証範囲、および不採用時の処理は[棋力向上段階2](archived/strength-stage2.md)が定める。
項目は次のとおりである。

- 予算式を再設計する。除数50の固定手数見積りを、実測の対局長に合わせた手数に基づく残り手数見積りに変え、softを`min(soft, hard)`で縮めて`soft ≤ hard`を常に保つ。不変条件の修正は発動率が低く単独では`H0`が確実なので、予算式全体を1項目として判定する。
- 反復完了時に、経過時間がsoft未満で、かつ固定比で予測した次の反復の完了時刻がhard以下の場合だけ次の深さへ入る。
- 停止理由と最後に完了した反復の経過時間を、エンジンの`info`出力と対局ハーネスの手ごとの記録に加え、発動を確認できるようにする。

fail-lowによる延長、最善手交替時の延長、最善手安定時の早期終了、加算と秒読みの係数の再調整、および駒数に基づく残り手数見積りは、段階3から段階5までの探索変更で最適値が動くため段階6へ移した。
秒読みを主時間の残る間は予算に含めない方式の比較は、標準のSTCとLTCに秒読みがなく発動を確認できないため項目から外し、秒読みの安全性はスモークテストで確認する。
採否は1項目ずつ標準のSTCとLTCで判定し、段階開始コミットは停止理由の記録だけを加えたコミットとする。
段階の完了条件は、各項目の採否が記録され、`time_forfeits`が0件のまま項目ごとのLTCの連鎖（予算式は段階開始コミット、反復継続の判断は採用済みの予算式が基準）が`H1`であるか、全項目が不採用となり段階開始コミットからコード変更が残っていないことである。
最終構成と段階開始コミットとの段階ゲートGSPRTは、測定費用を理由とする利用者の決定により省略する。

最終判断は次のとおりである。

- 予算式を採用した。段階開始コミットとの[STC](../measurements/strength-stage2/strength-stage2-budget-stc.md)と[LTC](../measurements/strength-stage2/strength-stage2-budget-ltc.md)がともに`H1`であった。
- 反復継続の判断を採用した。予算式を基準とする[STC](../measurements/strength-stage2/strength-stage2-iteration-stc.md)と[LTC](../measurements/strength-stage2/strength-stage2-iteration-ltc.md)がともに`H1`であった。
- `position`再生の差分適用を安全性の修正として採用した。STCで超長手数の対局に時間切れが1件生じ、原因が着手数に比例する全手再生の固定費だったためで、benchの総ノード数の一致と処理時間の計測で確認した。

[秒読みのスモークテスト](../measurements/strength-stage2/strength-stage2-byoyomi-smoke.md)は時間切れ0件であり、[固定自己対局](../measurements/strength-stage2/strength-stage2-elo200.md)は段階開始コミットに対してSTCで+113.9 Elo、[HaChu戦](../measurements/strength-stage2/strength-stage2-hachu-elo200.md)は+149.3 Eloを進捗指標として記録したため、段階2を完了した。

## 段階3　静止探索の質

段階3は、静止探索が読む捕獲手の質を高める。
詳細な実装方式、検証範囲、および不採用時の処理は[棋力向上段階3](archived/strength-stage3.md)が定める。
探索部設計書はSEE（静的交換評価。ある升での駒の取り合いを実際には読まず、取る駒の価値から取り返される自駒の価値を順に差し引いて見積もる手法）を、獅子の2段階移動、先獅子、付け喰い（chu-shogi.md第12条から第16条）が絡む交換列を静的に解く検証費用が利益に見合わないとして除外した。
本段階は、SEEの対象を規則依存の要素を含まない交換列に限定し、それ以外は保守的に「判定不能」として枝刈りしないことで検証範囲を絞る。
判定不能とするのは、初手が経由升で捕獲する2段階移動（付け喰いと居喰いを含む）である場合、および交換列のいずれかの段階で獅子が獅子を取る場合（第14条の隣接と足、第15条第7項の麒麟成獅子、第16条の付け喰いが働く）である。非獅子が獅子を取る手と獅子が非獅子を取る手は常に合法なので判定の対象に含める（条件の絞り込みの根拠は[棋力向上段階3](archived/strength-stage3.md)）。
項目は次のとおりである。

- 升への疑似利き集合（規則を考慮せず幾何だけで求めた、その升を取れる駒の集合）を返す関数`attackers_to`を`Position`へ追加し、SEEと同じコミットに含める。固定利きと走りは既存の利きテーブルの逆引きで求め、獅子、角鷹、飛鷲の2段階目の利きは距離2以内の近似で求める。この関数は疑似利きなので審判層の規則依存の王手判定は置き換えず、段階9の増分更新の利きマップの前段として、全升と全駒種について既存の利き生成との一致テストで受け入れる。
- 上記の契約に従うSEEを実装し、SEEが負の捕獲手を静止探索で展開しない。判定不能の場合に枝刈りしないことは、規則依存の交換列を網羅したテストで固定する。
- `DELTA_MARGIN`（200）と指し手順序付けの駒価値を、学習PSTの尺度に合わせて再調整する。余裕値と駒価値は、評価尺度が勝率尺度の変更で約33%拡大した後も据え置かれている。
- 静止探索専用の深さ上限を、benchで静止探索の深さ分布を測ったうえで検討する。

採否は1項目ずつ時間制御GSPRTで判定する。
段階の完了条件は、各項目の採否が記録され、`attackers_to`とSEEを採用した場合はその契約がテストで固定されていることである。

最終判断は次のとおりである。

- 駒価値の再調整を採用した。学習PSTの重みから復号時に導出した駒価値（自駒と相手駒の144升平均の対称化、王駒は非王駒の最大値に歩兵を加えた固定値、余裕値は歩兵の2倍。2端点PSTの採用後は同じ値を重みファイルに固定して格納する）で、段階開始版との[STC](../measurements/strength-stage3/strength-stage3-values-stc.md)と[LTC](../measurements/strength-stage3/strength-stage3-values-ltc.md)がともに`H1`であった。
- `attackers_to`とSEEを採用した。判定不能の条件を経由升のある2段階移動と獅子が獅子を取る段階に絞り、駒価値の採用コミットを基準とする[STC](../measurements/strength-stage3/strength-stage3-see-stc.md)と[LTC](../measurements/strength-stage3/strength-stage3-see-ltc.md)がともに`H1`であった。
- 静止探索の深さ上限は見送った。[深さ分布のbench](../measurements/strength-stage3/strength-stage3-qsearch-depth-bench.md)で深さ8以上のノードが0.82%と事前基準の1%を下回った。

[固定自己対局](../measurements/strength-stage3/strength-stage3-elo200.md)は段階開始版に対してSTCで+41.8 Elo、[HaChu戦](../measurements/strength-stage3/strength-stage3-hachu-elo200.md)は+125.0 Eloを進捗指標として記録したため、段階3を完了した。

## 段階4　前向き枝刈りの第2層

段階4は、標準的な前向き枝刈りのうち探索部マイルストーンが扱わなかったものを1項目ずつ導入する。
詳細な実装方式、検証範囲、および不採用時の処理は[棋力向上段階4](archived/strength-stage4.md)が定める。
項目は次のとおりである。

- reverse futility pruningを導入する。浅いノードで静的評価がβを深さに応じた余裕値以上に上回るとき、探索せずに静的評価を返す。
- futility pruningを導入する。浅いノードで静的評価に余裕値を加えてもαに届かないとき、静かな手を展開しない。
- late move pruningを導入する。浅いノードで、順序付けの後方にある静かな手を深さに応じた手数で打ち切る。中将棋は1局面の合法手が100手を超えるので、手数の上限は本将棋やチェスの値を流用せずbenchで決める。
- null move pruningの減深量Rを評価差にも依存させ、verification searchの要否を測る。
- razoring（浅いノードで静的評価がαを大きく下回るとき、通常探索の代わりに静止探索の値で済ませる手法）は上記の後に必要なら試す。

各項目の余裕値は学習PSTの尺度に依存するので、段階3の駒価値の再調整後に着手する。
発動の事前確認は設計判断に従う。
段階の完了条件は、各項目の採否が記録されていることである。

最終判断は次のとおりである。

- futility pruningを採用した。残り深さ3以下の非PVノードで、静的評価に余裕値（深さ1で歩兵の半分、深さ2と3で歩兵の1.5倍）を加えてもαに届かないとき、置換表の記録手、捕獲手、成る手を除く静かな手を展開しない。王駒に相手の利きが届くノードと、探索済みの最善値が負の詰み帯にある間は行わない。段階開始版との[STC](../measurements/strength-stage4/strength-stage4-futility-stc.md)と[LTC](../measurements/strength-stage4/strength-stage4-futility-ltc.md)がともに`H1`であった。
- reverse futility pruningは不採用とした。余裕値を歩兵の半分とした実装の[STC](../measurements/strength-stage4/strength-stage4-rfp-stc.md)が`H0`であった。
- late move pruningは不採用とした。手数上限を深さ順に12、23、13とした実装の[STC](../measurements/strength-stage4/strength-stage4-lmp-stc.md)が`H0`であった。
- null move pruningの減深量を静的評価とβの差に依存させる変更は不採用とした。[STC](../measurements/strength-stage4/strength-stage4-nmp-r-stc.md)が2,280有効ペアで`H0`となり、効果は検出できる大きさになかった。
- verification searchは見送った。[診断bench](../measurements/strength-stage4/strength-stage4-nmp-verify-bench.md)で、null moveの打ち切りが縮めた深さの通常探索で覆される割合が0%であった。
- razoringは不採用とした。余裕値を歩兵の4倍とした実装の[STC](../measurements/strength-stage4/strength-stage4-razoring-stc.md)が`H0`であった。

余裕値と手数上限は[診断bench](../measurements/strength-stage4/strength-stage4-pruning-bench.md)で「失う良い結果の割合が10%以下になる最小値」として決めた。起案時の条件付き不一致率の規則は基礎率の低さで縮退したため、最初のSTCより前に置き換えた（教訓は [lessons/select-thresholds-by-recall-loss.md](../lessons/select-thresholds-by-recall-loss.md)）。
[固定自己対局](../measurements/strength-stage4/strength-stage4-elo200.md)は段階開始版に対してSTCで+86.4 Elo、[HaChu戦](../measurements/strength-stage4/strength-stage4-hachu-elo200.md)は+200.2 Eloを進捗指標として記録したため、段階4を完了した。

## 段階5　指し手順序付けとLMRの近代化

段階5は、現行の順序付けとLMR（late move reductions。順序付けの後方にある手を浅く読む手法）を、分岐因子の大きい中将棋に合わせて改める。
詳細な実装方式、項目の順序、検証範囲、および不採用時の処理は[棋力向上段階5](archived/strength-stage5.md)が定める。
現行のLMRは、深さ3以上で置換表の記録手、捕獲手、killer手を除く4手目以降の手を固定で1だけ減深し、historyは手番と移動元と移動先だけで引く。
項目は次のとおりである。

- LMRの減深量を深さと手番号の対数に基づく式にし、history値で増減させる。
- historyに駒種を加える。
- counter move history（直前の相手の手に対する応手の統計）を追加する。
- continuation history（2手前の自分の手との組合せの統計）を追加する。
- β打ち切りを起こさなかった静かな手へ減点（malus）を与える。
- 順序付けキーの重複計算（同じ手について`move_order_key`による捕獲価値の計算を順序付け、LMR判定、β打ち切りの記録で繰り返している）を除く。

採否は1項目ずつ時間制御GSPRTで判定する。
順序付けキーの重複計算の除去だけは、探索挙動を変えない重複の除去であって高速化項目ではないので、benchの総ノード数の一致とNPSの非低下で判定し、時間制御GSPRTの対象としない。
段階の完了条件は、各項目の採否が記録されていることである。

最終判断は次のとおりである。

- 順序付けキーの重複計算の除去を採用した。手選択器が捕獲手かどうかを手とともに返す変更で、[bench](../measurements/strength-stage5/strength-stage5-order-key-bench.md)の総ノード数が段階開始版と一致し、NPSは低下しなかった。
- LMRの減深量を採用した。残り深さ`d`と手番号`m`から`floor(ln(d) · ln(m) / 2.0)`で減深量を求め、history値が128以上なら1減らし、`[0, min(3, d − 2)]`に切り詰める。係数と閾値は[診断bench](../measurements/strength-stage5/strength-stage5-lmr-bench.md)で「同じ標本で現行の規則より失う良い結果が増えず、減深量の平均が最大」の規則により決め、段階開始版に重複計算の除去を加えた構成との[STC](../measurements/strength-stage5/strength-stage5-lmr-stc.md)と[LTC](../measurements/strength-stage5/strength-stage5-lmr-ltc.md)がともに`H1`であった。
- 駒種と到達升で引くhistoryは不採用とした。butterfly表との合計で順序付けする実装の[STC](../measurements/strength-stage5/strength-stage5-piece-history-stc.md)が`H0`であった。
- counter move historyとcontinuation historyは見送った。根探索ごとに初期化する`[29][144][29][144]`の表は1回の探索では埋まらず、順序付けで値が0でない手の割合が[0.73%](../measurements/strength-stage5/strength-stage5-cmh-bench.md)と[0.62%](../measurements/strength-stage5/strength-stage5-continuation-bench.md)で、事前基準の5%を下回った。
- malusは不採用とした。benchの総ノード数は17.9%減ったが、[STC](../measurements/strength-stage5/strength-stage5-malus-stc.md)が上限3,000ペアでLLR −1.58の判定保留となり、振分け規則によりLTCへ進めなかった。

LMRの減深量の選択規則は、当初の「失う良い結果が10%以下」という段階4と同じ絶対基準では、良い結果の基礎率が0.6%と低く現行構成すら適格にならなかったため、[試行診断](../measurements/strength-stage5/strength-stage5-lmr-trial-bench.md)の後、本診断の前に相対基準へ置き換えた。
[固定自己対局](../measurements/strength-stage5/strength-stage5-elo200.md)は段階開始版に対してSTCで+35.6 Elo、[HaChu戦](../measurements/strength-stage5/strength-stage5-hachu-elo200.md)は+188.5 Elo（段階4完了時の+200.2 Eloと信頼区間が重なる）を進捗指標として記録したため、段階5を完了した。

## 段階6　aspiration windowsと置換表の改良

段階6は、探索部マイルストーンで見送ったaspiration windows（前回の評価値の近傍に探索窓を絞り、外れたら広げて読み直す手法）を再実装し、置換表を拡張する。
aspiration windowsの再開条件は「深さ5以上が常用域になった時点」であり、標準時間制御の到達深さは5〜6、HaChu戦の60秒では8〜11に達しているので、条件は満たされている。
項目は次のとおりである。

- aspiration windowsを、探索部設計書が保持する仕様（前回の評価値を中心に±50の窓、外れた側を倍々に拡大、詰み帯では全窓）で再実装する。標準時間制御での発動回数を、測定基盤の節に記す`info`行の保存で確認してから測る。
- 置換表をクラスタ化する。1スロット1エントリを2〜4エントリのクラスタにし、置換方針をクラスタ内の最も古いか浅いエントリへ変える。
- 静的評価を置換表へ保存し、段階4の枝刈りと静止探索のstand-patで再計算を省く。
- mate distance pruning（既に見つかった詰みより長い詰みしか得られない枝を打ち切る手法）を導入する。
- internal iterative reduction（置換表の記録手がないノードの探索深さを1減らし、順序付けの情報がない探索を浅く済ませる手法）を導入する。
- 段階2から移した時間管理の適応的な項目を導入する。fail-low（反復の評価値が前回を大きく下回り、最善手が崩れた兆候）による延長、反復の間で最善手が入れ替わった場合の延長、および最善手が複数の反復で安定した場合の早期終了を、それぞれ独立した項目とし、延長はhard limitの範囲内に限る。fail-lowの検出はaspiration windowsの窓外れで定義する。
- 上記の後に、加算の70%と秒読みの80%という係数、および反復継続の固定比を再調整し、必要なら残り手数見積りを盤上駒数に基づく方式と比較する。

採否は1項目ずつ時間制御GSPRTで判定する。
段階の完了条件は、各項目の採否が記録されていることである。

最終判断は次のとおりである。

- aspiration windowsを採用した。深さ5以上の反復で前回の評価値を中心に半幅50（歩兵の駒価値の半分）の窓を使い、外れた側を倍々に広げて読み直し、根にβ打ち切りと保存種別の分類を加えた。段階開始版との[STC](../measurements/strength-stage6/strength-stage6-aspiration-stc.md)と[LTC](../measurements/strength-stage6/strength-stage6-aspiration-ltc.md)がともに`H1`であった。
- internal iterative reductionを採用した。残り深さ3以上で置換表の記録手がないノードの残り深さを1減らす。[STC](../measurements/strength-stage6/strength-stage6-iir-stc.md)と[LTC](../measurements/strength-stage6/strength-stage6-iir-ltc.md)がともに`H1`であったが、LTCは外部のOOMによる約33秒の停止で時間切れ11件（候補側6件、基準側5件）を伴い、該当ペアを除いても`H1`であることから、利用者が規則からの逸脱を記録したうえで採用すると決定した。
- 最善手安定時の早期終了を採用した。直近4反復の最善手が同じなら、次の反復へ入る条件を「経過時間に固定比2.5を掛けた予測完了時刻がsoft以下」に置き換える。反復数4は時間条件を含めた模擬で失う良い結果の割合が10%以下になる最小値であり、[STC](../measurements/strength-stage6/strength-stage6-stable-stc.md)と[LTC](../measurements/strength-stage6/strength-stage6-stable-ltc.md)がともに`H1`であった。
- fail-lowによる延長は不採用とした。窓外れのfail-lowを保持する間softの条件を外す実装の[STC](../measurements/strength-stage6/strength-stage6-faillow-stc.md)が`H0`であった。
- 最善手交替時の延長は不採用とした。交替の直後の判断1回だけsoftの条件を外す実装の[STC](../measurements/strength-stage6/strength-stage6-bmchange-stc.md)が`H0`であった。
- 係数の再調整は、最終構成で[再導出](../measurements/strength-stage6/strength-stage6-coefficients-diag.md)した固定比（2.13）と`EXPECTED_PLIES`（520）が現行値との差20%以内、終局時の残り時間が基本時間の25%未満で変更の対象にならず、唯一基準を超えた`MIN_MOVES = 130`は[STC](../measurements/strength-stage6/strength-stage6-coefficients-stc.md)が`H0`で不採用とした。盤上駒数に基づく残り手数見積りは本段階で扱わなかった。
- 置換表のクラスタ化は、対局再生で浅い記録による過去の深い記録の上書きが全保存の7.1%あったため実装したが、[固定深さの対局再生](../measurements/strength-stage6/strength-stage6-tt-cluster-replay.md)で総ノード数の減少が0.14%と基準の3%に届かず、採否測定へ進めずに外した。
- 静的評価の置換表保存は、評価1回の費用が処理時間の0.24%（[bench](../measurements/strength-stage6/strength-stage6-eval-cost-bench.md)）で高速化の事前ゲートに届かないため見送った。
- mate distance pruningは、[対局再生](../measurements/strength-stage6/strength-stage6-tt-replay.md)で探索内部の打ち切りが通常探索のノードの1.08〜1.65%であり、発動率の基準を下回るため見送った。

[固定自己対局](../measurements/strength-stage6/strength-stage6-elo200.md)は段階開始版に対してSTCで+129.2 Elo、[HaChu戦](../measurements/strength-stage6/strength-stage6-hachu-elo200.md)は+334.1 Elo（段階5完了時の+188.5 Eloと信頼区間が重ならない）を進捗指標として記録したため、段階6を完了した。

## 段階7　評価関数の世代2と線形モデルの拡張

段階7は2026年9月14日に完了し、探索部を変更せずに評価関数の学習を改めた。
現行の方式、検証範囲、および見送りの判断は[棋力向上段階7](archived/strength-stage7.md)が定める。

- 左右鏡映を学習器の重み共有として課し、重み表の行数を13,680から6,840へ半減させるモデルを、[短時間](../measurements/strength-stage7/strength-stage7-mirror-stc.md)と[長時間](../measurements/strength-stage7/strength-stage7-mirror-ltc.md)の自己対局測定で採用した。
- [試行生成](../measurements/strength-stage7/strength-stage7-plycap-trial.md)で探索1局面あたりの記録局面数を比較し、生成器の手数上限を600手から4,000手へ変更した。
- 採用済みの評価関数で[世代2の14,057,872局面](../measurements/strength-stage7/strength-stage7-gen2-generation.md)を生成し、世代0から世代2を合わせて再学習した。勝率尺度は1,072.6529541015625に固定し、更新後の射影と片側絶対値型の追加損失を用いた候補を、[短時間](../measurements/strength-stage7/strength-stage7-gen2-stc.md)と[長時間](../measurements/strength-stage7/strength-stage7-gen2-ltc.md)の測定で採用した。
- 最終採用重みから[探索用駒価値を再導出](../measurements/strength-stage7/strength-stage7-gen2-values-diag.md)し、到達可能な37状態の差が最大8%で更新基準の20%を超えなかったため、47個の固定値と探索の余裕値を維持した。

勝率尺度を固定した比較は、本段階の再学習が勝率尺度を固定するので尺度の交絡が今後生じないことと、遡及的な切り分けがどの採否も変えないことから行わない。
線形モデルの出力バケットは、盤上総駒数で2組の重み表を補間する[PSTの序中盤と終盤の補間](archived/tapered-pst.md)が同じ情報源で既に採用した設計であり、端点の識別性の診断が3組以上を支持しないため見送る。

最終構成の[段階開始版との固定200ペア](../measurements/strength-stage7/strength-stage7-gen2-elo200.md)は+113.19 Elo、95%信頼区間[+77.64, +151.19]となった。
[HaChuとの固定200ペア](../measurements/strength-stage7/strength-stage7-hachu-elo200.md)は+391.57 Elo、95%信頼区間[+339.80, +460.03]であり、HaChu側の不正着手1件とクラッシュ1件を調査し、反則負けとして集計した。
これらは進捗指標であり、各項目の採否を決めた短時間と長時間の測定とは区別する。

## 段階8　前向き枝刈りの第3層

段階8は2026年9月21日に完了し、第2期高速化の完了時点で残る通常探索の展開のうち、静的交換評価、履歴、および静的評価の推移で選別できるものを1項目ずつ測った。
現行の方式、検証範囲、および不採用と見送りの判断は[棋力向上段階8](archived/strength-stage8.md)が定める。
採用したのはSEE pruningとcorrection historyであり、improvingフラグは不採用、history pruningは見送りである。
起案時の項目は次のとおりである。

- SEEによる捕獲手の枝刈り。浅い非PVノードで、静的交換評価が負（余裕値は診断で決める）の捕獲手を展開しない。起案時の診断では浅い非PVノードで検査する捕獲手の39.8%が該当する。
- improvingフラグ。2手前より静的評価が上がっていないノードで、futility pruningの余裕値を縮め、後方の非捕獲手のLMRの減深量を増やす。該当ノードは28.6%である。
- 履歴による非捕獲手の後方枝刈り。浅い非PVノードで、手番号が下限以上かつ履歴値が上限以下の非捕獲手を展開しない。段階4の手番号だけの方式との区別は個別設計書が定め、着手の可否は利用者が確定する。
- 静的評価の補正。探索値と静的評価の差を局面の鍵ごとに学習し、枝刈りと減深の判断に使う静的評価へ加える。鍵は診断で選び、説明力が乏しければ見送る。

王手延長とProbCutは起案時の発動率（1.9%と0.4%）が基準に届かず、獅子の2段階の非捕獲移動の減深は正準表現で区別できないので見送る。
発動の事前確認と閾値の決め方は段階4と同じ規則に従う。
段階の完了条件は、各項目の採否または見送りが記録されていることである。

## 段階9　利きの土台、教師データの改善、王の安全度と利きに基づく評価特徴

段階9は、HaChuとの差の主因とされる利き由来の評価知識を、学習で重みを決める特徴として追加する。
実装方式、検証範囲、および不採用時の処理は[棋力向上段階9](archived/strength-stage9.md)が定める。
着手後の測定で、利きの特徴を升ごとの逆引きで計算すると毎秒の探索ノード数が82%下がることと、現行の教師データでは王の危険の特徴が中盤の重みを学習できないことが分かったので、段階9は次の方針で進める。

- 特徴を足す前に利きの土台を作る。同じ局面の静的評価を1ノードで1回にまとめ、升ごとの利き数の表を着手のたびに差分更新し、王手の判定と静的交換評価も同じ表を使う。土台は単独では採否を測らず、それを読む特徴が採用された場合にだけmasterへ入れる。
- 教師データを改める。深い探索による付け直し、実戦棋譜の局面、および実戦棋譜の局面から始める自己対局の3つの追加を、事前に固定した基準の診断にかけ、基準を満たした追加だけで教師の構成を確定する。教師の構成は特徴の学習の前に確定し、教師だけを替えた評価関数の自己対局測定は行わない。
- 特徴は、王の遮蔽と開いた筋、王の周囲の攻撃域、王の守備駒、安全な可動性、成りの可能性と侵入、獅子の接近と退路、および駒への脅威の7項目とし、確定した教師で1項目ずつ重みを学習して、時間制御GSPRTで採否を判定する。全駒の利きを要する可動性と成りの項目は、速度の測定が条件を満たした場合にだけ実装する。
- 教師データの形式は変えず、Rustの特徴の実装が教師データの各局面について特徴値を書き出し、学習器がそれを読む。
- 項目を採用した後に、採用した評価で世代3の教師データを生成し、全重みを同時に学習した候補を測る。
- check extensionと静止探索での王手の展開は探索の変更であり、段階9は評価特徴に範囲を絞るので扱わない。

段階の完了条件は、土台の速度、教師の診断、および項目の採否と見送りが測定記録とともに残り、特徴を加えた評価関数のHaChu比較が記録されていることである。

着手後の結果は次のとおりである。利き数の表は更新の費用を下げた後も段階開始版の0.816倍で、条件の0.90倍を満たさず、代替の近傍の構成も0.293倍だったので、表と項目2から項目7を見送った。教師の3つの追加は、深い探索が露出局面を下げず、実戦棋譜の対局結果と実戦開始の自己対局も王の安全度の列で予測を改善しなかったので、教師の構成は基本の教師のままとした。項目1は、基本の教師でも先読み教師でも露出局面への寄与が事前の基準に届かず見送った。段階9が残したのは、評価の償却、付け直しと来歴ファイル、実戦棋譜の変換と実戦開始の生成、および学習器の教師の分類である。評価の改善は、段階9の後に起案した[先読み教師値](archived/lookahead-teacher.md)による学習PSTの再学習で得た。

## 段階10　NNUEの再挑戦

段階10は、分岐`nnue-gen1`に保持したA型NNUEを再検証する場合の候補を定める。
着手は[評価関数の後続計画の順序](#評価関数の後続計画の順序)に従い、教師と学習の診断を経て、過去の構成を再検証する根拠と費用を定めた場合に限る。
世代1のNNUEは第1層の初期化を修正した後も時間制御で学習PSTに得点率29.6%（約−150 Elo）であり、NPS低下18.5%を持ち時間感度で換算した約−64 Eloでは説明できない差が残っている。
着手時に個別の設計書を起こし、少なくとも次を定める。

- 前段の診断を踏まえて教師と学習局面を確定し、変更する場合はその根拠を示す。
- 6エポックで過学習へ転じる現状に対し、正則化とデータ増で対処する。
- 第1層の拡幅と出力バケットを、評価関数設計書の次期候補の順に試す。
- SIMDの方針を決める。`unsafe_code = "forbid"`のため、安全なSIMDクレートか自動ベクトル化の誘導かを先に選ぶ。
- 復元は世代反復設計書の復元契約に従う。

段階の完了条件は、NNUEの採否が時間制御GSPRTで記録されるか、着手の根拠が得られなかったことによる見送りが記録されることである。

## 段階11　並列度、終盤処理

段階11は、探索と評価の成熟後に効く項目をまとめる。
項目は次のとおりである。

- `Threads=4`対2の時間制御GSPRTをLazy SMP設計書の手順で実施し、並列度の有効範囲を測る。既定値1の維持はLazy SMP設計書の決定であり、変更するなら2対1の再測定とCPU使用量を含む判断基準を別に定めたうえで利用者が決める。2対1は固定局数Eloで+62（95%信頼区間+41.5〜+83.0）が確認済みである。
- 木の中で近似している終局処理のうち、駒枯れ（chu-shogi.md第22条）と`exhaustion:immediate-bare-king`裸玉（第32条）の終局値を、終盤の勝ち切りに影響する範囲で厳密化する。厳密化の前に、現行の近似が敗着になった局を自己対局の記録から数え、発生頻度で要否を判断する。`repetition:fourfold-draw`（同一局面の4回目の出現で攻撃的な着手だけを続けた側を負けとする反復規則、第31条）の攻撃側敗北は、[探索部の反復負け回避と反復禁止](archived/search-repetition.md)が根の候補手の選別と探索木の中の判定で確定した（2026年10月15日採用）。

段階の完了条件は、各項目の採否または見送りの判断が記録されていることである。

## 段階12　探索の小改良と表の寿命

段階12は、[未導入の棋力向上手法の調査](../research/unplanned-strength-techniques-survey.md)が優先候補に挙げた探索の改良のうち、深さに依存せず発動し、既存の機構への小さな変更で済むものを1項目ずつ測る。
実装方式、検証範囲、および不採用時の処理は[棋力向上段階12](archived/strength-stage12.md)が定める。
項目は次のとおりである。

- aspiration windowsのfail-high時の減深。根がfail-highしたとき、読み直しの深さを連続したfail-highの回数だけ浅くする。
- 負の捕獲手を後回しにする段（bad-capture stage）。SEEが負の捕獲手を静かな手の後で返す。
- 捕獲履歴（capture history）。捕獲手の成績を学習し、負の捕獲手を後回しにする段の採否に応じて、良い捕獲手または全捕獲手の段の中の順序に使う。
- 静止探索の手数制限（qsearch move-count pruning）。静止探索で探索した捕獲手が上限に達した後は、例外を除いて読まない。
- 手の成績の表と補正表の対局内の持ち越し（history aging）。表を`go`の間で保ち、新規対局、規則変更、およびワーカー数の変更で初期化する。
- 補正表の鍵の追加（multi-key correction history）。駒配置の部分集合を鍵にした補正表を診断で選んで加える。
- null move pruningの前提条件。非PVノードで、補正後の静的評価がβ以上の場合に限る。
- PVノードでの置換表の打ち切りの停止。

段階の完了条件は、各項目の採否または見送りが記録されていることである。

## 評価関数の後続計画の順序

段階9の完了後の評価関数は、[教師の混合比](archived/teacher-mixing-ratio.md)、[探索局面を用いた学習](archived/search-aware-evaluation.md)、および[相対2駒評価](archived/relative-pair-eval.md)の3計画を、混合比の採否、教師の診断、学習分布の比較、必要に応じた相対2駒評価の順に進める。
順序の表は[ROADMAP](../ROADMAP.md#評価関数の進め方)が保持し、本節は分岐と引き継ぎの規則を定める。
各実験の設定と判定条件は個別の計画書を正とする。

分岐は次のとおりである。
混合比の不採用は、教師や局面が異なる教師診断と学習分布の比較の不採用を意味しない。
学習分布の比較の成功は相対2駒評価の必須条件ではなく、PSTで改善しなかっただけで関係を表す評価方式全般を否定しない。
一方、教師が不安定な場合や学習の不具合が残る場合は、その原因を先に扱い、失敗した教師を相対2駒評価へ流用しない。
教師診断に失敗して教師を変更する場合は、別計画で再診断と学習分布の比較を行い、その結果から相対2駒評価の着手を判断する。
入力資料や計算資源の不足による待機は、実験上の見送りと区別する。
基盤に共通する実装不具合が残る場合は、その解消後に次段へ進む。

引き継ぎは次のとおりである。
各計画は着手時のmasterから専用ブランチを作り、基点、教師、データ、探索設定を固定する。
実験中に他計画の変更を取り込まず、次の計画を始めるときに確定した採否と、その時点までに採用された変更を反映する。
不採用の重みや、診断の一部で都合のよかった学習分布を、次段の基点や学習条件へ自動的に引き継がない。
探索局面の計画の対照Aは、事前登録した基点との比較でだけ採用候補になり、Bの結果を見た後に採用経路を追加しない。
棋譜の復元と教師の再評価など、共通する診断処理の契約は探索局面の計画を参照し、個別計画に複製しない。

教師の規模は用途で分ける。
探索局面の計画の教師は1局面1,000万ノードの探索であり、現行の探索速度では1局面約5秒を要する。
同時16でも100万局面に約80時間かかるため、今回の資源配分では10万局面規模の学習と診断に限って使う。
相対2駒表は要素あたり200局面以上の出現を学習条件とし、起案時の出現統計は約2,500万局面での換算値なので、同じ規模のラベルを深い教師で作ることは今回の資源配分では採らない。
深い教師は相対2駒評価では残存誤りの診断と検証標本に限って使い、関係項の訓練教師は規模に応じて別に選ぶ。
教師ラベルの生成と自己対局は測定機を混合比の測定、SPSAの較正、および段階12と共有するため、各計画は着手前に所要時間の桁を記録し、直列に予定する。

旧FMの補正1/4版は診断の参考資料とし、先行する統合を必須にしない。
FMの再利用は相対2駒表と比較する代替候補であり、NNUEの再導入や利きの補助学習も、残存誤りと費用の根拠に基づく後続判断とする。

## 並行して整える測定基盤

段階を進めるほど1改良の効果は数Elo規模になり、1測定が数万ペアになる。
そのため測定基盤の次の課題を各段階と並行して解消する。

- `match_runner`が`bestmove`前の`info`行を捨てるため、時間制御での到達深さと静止探索ノードの比率が取れない。段階1と段階2の効果検証と段階6の発動確認に要るので、先に対局記録へ保存する。
- `rng::derive_seed`の隣接シードの衝突を修正するかを利用者が判断する。修正までは基本シードをペア数以上離す。
- 測定条件の校正と段階ゲート、および早期投了は、それぞれの設計書の再開条件が整い次第進め、完了後は本計画の測定にその標準手順を適用する。

## 実装フェーズ

段階1から段階6は原則としてこの順に進める。
段階7は探索と独立なので、段階1の完了後いつでも並行して着手してよい。
段階8は探索部だけを変えるので、第2期高速化の完了後に着手する。
段階9は段階3の`attackers_to`と段階7の採用評価関数を前提とする。
その後の評価関数の順序は[評価関数の後続計画の順序](#評価関数の後続計画の順序)に従い、段階10は同節の着手判断を要する。
段階11は段階9または段階10の完了後に着手する。
段階12は探索部だけを変えるので、段階10と段階11を待たずに着手してよい。
各段階の着手時にROADMAPの状態表へ行を追加し、完了時に状態表と本書の状態を更新する。
段階内の項目は1項目1コミットで測定し、不採用の項目はコードに残さない。

各段階の完了条件は当該節が定める。
共通の条件は、項目ごとの採否または見送りが docs/measurements/ に記録されていることである。
実装を行った場合は、`cargo test`、`cargo clippy`、`cargo fmt --check`が通り、benchの総ノード数が意図した項目以外で変わっていないことも確認する。

## 検証

未実装で見送り、採用構成に変更がない段階は、既存の進捗測定を参照し、追加測定を要しない。
実装を行った段階では、次を確認する。

- 高速化の項目は、benchの総ノード数が段階開始時と一致することで探索挙動の不変を確認し、NPSは3回の中央値で比較する。
- 探索挙動を変える項目は、実装前にbenchで標準時間制御の到達深さでの発動を確認し、時間制御GSPRTで判定する。
- 段階の完了時に、段階開始コミットとの固定200ペアのEloと、HaChu比較の固定200ペアのEloを記録し、強さの積み上がりを系列として残す。HaChu比較は採否に使わない進捗指標であり、条件は [measurements/evaluation-gen1/hachu-pst-gen1.md](../measurements/evaluation-gen1/hachu-pst-gen1.md) と同じ規則`lion-counter:unconditional-non-lion+per-step-protection+promotion:standard+deferred-pawn-last-rank-only+forced-last-rank-promotion+repetition:forbid-any+exhaustion:none+royal-capture-only`、時間制御`time=60000+1000`、シード固定とする。docs/guides/sprt-reference.md の外部エンジン比較のGSPRTは、採否の判断が必要になった場合にだけ使う。
- `attackers_to`、評価値の差分更新、および捕獲専用生成は、全升と全駒種について既存の生成と一致するテストで固定する。

## 完了条件

- 12段階のそれぞれが、採否または見送りの判断と測定記録を伴って完了している。
- 段階ごとのHaChu比較の固定局数Elo、または未実装の見送りで参照した既存の進捗測定が記録され、強さの積み上がりが系列として残っている。
- 本書の各段階の節が、採用された設計と一致するよう保守されている。

## 参考資料

- 設計書：[search.md](archived/search.md)、[lazy-smp.md](archived/lazy-smp.md)、[evaluation.md](archived/evaluation.md)、[evaluation-gen1.md](archived/evaluation-gen1.md)、[match-harness.md](archived/match-harness.md)
- 測定手順：[docs/guides/sprt.md](../guides/sprt.md)
- 測定記録：[hachu-pst-gen1.md](../measurements/evaluation-gen1/hachu-pst-gen1.md)、[hachu-vs-search-nps.md](../measurements/match-harness/hachu-vs-search-nps.md)、[sensitivity-time2x.md](../measurements/evaluation-gen1/sensitivity-time2x.md)、[lazy-smp-v1-diversification-bench.md](../measurements/lazy-smp/lazy-smp-v1-diversification-bench.md)、[lazy-smp-v2-threads2-tc.md](../measurements/lazy-smp/lazy-smp-v2-threads2-tc.md)
- 教訓：[measure-feature-activation-before-sprt.md](../lessons/measure-feature-activation-before-sprt.md)、[qsearch-dag-without-tt.md](../lessons/qsearch-dag-without-tt.md)、[derive-seed-adjacent-collision.md](../lessons/derive-seed-adjacent-collision.md)
