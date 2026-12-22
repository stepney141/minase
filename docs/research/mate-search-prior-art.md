# 詰み探索（df-pn）の先行研究と既存実装の調査

本書のminaseに関する記述は2026年10月11日時点のものである。
その後、[詰み探索の設計書](../plans/archived/mate-search.md)に続く改修により、現行の探索核と専用置換表の設計判断は設計判断の記録（ADR）「[詰み探索の探索核は受け方の王駒が1枚または2枚の局面を対象とし、子へ渡す閾値に余裕を持たせたdf-pnで探索する](../adr/solve-check-only-mates-up-to-two-defending-royals-by-df-pn-with-threshold-margins.md)」およびADR「[詰み探索の16バイト専用置換表は、局面ごとに確定スロット1つと、残り手数によらず共有する作業スロット1つを置く](../adr/keep-mate-bounds-in-one-solved-slot-and-share-one-work-estimate-per-position-in-a-four-way-16-byte-table.md)」に移った。
本文が参照する規則書`RULES.md`は、その後[chu-shogi.md](../rules/chu-shogi.md)へ改名した。

本書は、[詰み探索の設計書](../plans/archived/mate-search.md)の根拠として、証明数探索（proof-number search）の系統、とくに深さ優先の証明数探索df-pn（depth-first proof-number search）の一次文献と、公開されている詰将棋ソルバの実装を調べた結果をまとめる。
調査日は2026年10月11日である。
文献ごとの書誌と式の写しは[付録「理論文献」](mate-search-prior-art/theory.md)に、実装ごとのソースの引用は[付録「既存実装」](mate-search-prior-art/implementations.md)に置き、本書は結論と設計への含意だけを記す。

## 結論

df-pnは、各節点に証明数pn（詰みを証明するために解決すべき葉の数の見積り）と反証数dn（不詰を証明するために解決すべき葉の数の見積り）を持たせ、閾値つきの深さ優先探索で最も見込みのある子を選び続けるアルゴリズムである。
原典はNagai & Imai（IEICE 2002）であり、閾値の更新式は次のとおりである。
OR節点（攻め方手番）では、pnが最小の子n1と2番目に小さい子n2に対して`thpn(n1) = min(thpn(n), pn(n2) + 1)`、`thdn(n1) = thdn(n) - dn(n) + dn(n1)`を与え、AND節点（受け方手番）では役割を入れ替える。
十分なメモリがあれば最良優先のpn-searchと同じ節点を展開することが証明されている。

将棋の詰将棋ソルバ（やねうら王、tanuki-詰将棋エンジン、KomoringHeights、shtsume、OSL系、cshogi）は、いずれもこの骨格の上に、持ち駒に依存する技法（証明駒と反証駒、優越関係、打ち歩詰め、持ち駒を打つ合駒）と、王が1枚であることに依存する技法（王手生成、回避手生成、1手詰め表）を重ねている。
中将棋には持ち駒がなく（RULES.md第4条）、王駒が片側に最大2枚あり得て（第20条）、王手放置が合法である（第8条）。
したがって中将棋へ持ち込めるのは、閾値更新の式、無限大と飽和の表現、置換表の配置、経路ハッシュによる反復の扱い、無限ループ対策（TCA）、根の反復深化と節点予算、証明木からの手順再構成に限られ、OR節点とAND節点の手の集合と終端条件は中将棋の規則から定義し直す必要がある。

中将棋固有の終端条件は3つある。
第1に、攻め方が相手の最後の王駒を取る着手（第21条第1項、獅子の2枚取りを含む第5項）と、受け方に合法手がない局面（第23条）は証明済みの終端である。
第2に、受け方が攻め方の最後の王駒を先に取る着手（第21条第3項bおよび第4項）は反証の終端であり、攻め方の王手が自分の王駒を相手の利きに残せる中将棋では、将棋のソルバにないこの判定をすべてのAND節点で行う必要がある。攻め方の王駒が2枚のときは、片方を取られても対局が続き、双方の王駒が1枚ずつになれば第22条第8項の駒枯れの引き分けが成立し得るので、受け方の応手で生じる終局は捕獲に限らない。
第3に、受け方が王手を放置する着手は合法だが攻め方が次に最後の王駒を取れるので、証明済みの子として扱える。

反復の扱いは規則コードで変わる。
R1（第31条）では攻め方の王手が続く反復は攻め方の負けか引き分けであり、Kishimoto & Müller（2004）の分類でfirst-player-lossに当たる。
R2とR3では既出局面を再現する着手自体が不合法（第26条第11項）なので、同じ分類のcurrent-player-loss（囲碁のスーパーコウと同型）に当たり、偽の証明と偽の反証の両方が生じ得る。
いずれの規則でも、現在の経路上（根より前の対局履歴を含む）の局面を再現する攻め方の着手は証明に寄与しない。受け方の再現手は、R2では不合法なので除外でき、R1では攻め方の非勝利とみなす近似が証明の方向に保守的である。R3では2回目と3回目の再現が合法であり、反復を続けたときにどちらが先に4回目の出現を作るかは根より前の出現回数に依存するので、出現回数を数えない限り受け方の再現を除外してはならず、保守的には逃れとみなす。
置換表を経路に依存する結果で汚染しないためには、反復に由来する結果を確定値として保存しない規律が要る。
KomoringHeightsは経路ハッシュの千日手テーブルで、OSLは`twin_list`とLoopDetectionを置換表に書かないことで、この規律を実装している。

## 文献の要点

| 文献 | 本書への含意 |
|---|---|
| Allis, van der Meulen, van den Herik, "Proof-Number Search," AI 66 (1994)；Allis学位論文（1994） | pnとdnの定義、OR節点で`min`と`sum`、AND節点で`sum`と`min`。先端節点の分岐数による初期化が有効と報告。DAGでは和が上界にしかならない。 |
| Nagai & Imai, "Proof for the Equivalence between Some Best-First Algorithms and Depth-First Algorithms for AND/OR Trees," IEICE E85-D (2002) | df-pnの原典。閾値更新式、negamax形式（φとδ）、置換表の参照規則（記録値が閾値以上なら探索しない）、pn-searchとの等価性の証明。 |
| 長井・今井「df-pnアルゴリズムの詰将棋を解くプログラムへの応用」情報処理学会論文誌 43(6) (2002) | SmallTreeGC（占有率80%で部分木サイズの小さい順に30%を捨てる）、GHIに対する∞−1方式、親ポインタによる二重カウント対策。証明駒と反証駒は持ち駒依存。 |
| Kishimoto & Müller, "A General Solution to the Graph History Interaction Problem," AAAI 2004；Information Sciences 175 (2005) | GHIの2分類（first-player-lossとcurrent-player-loss）。base/twinと経路符号による解法。定理1は確定エントリが置換表から消えないことを前提にする。 |
| Kishimoto学位論文（Alberta, 2005） | df-pnはGHI解法を入れても閉路で無限ループし得る（第4章）。df-pn(r)の定義。 |
| Kishimoto, "Dealing with Infinite Loops, Underestimation, and Overestimation of Depth-First Proof-Number Search," AAAI 2010 | TCA（未証明の古い子があるとき閾値を`max(thpn, pn(n)+1)`へ引き上げる）とSNDA（合流に関与する子だけ`max`で数える）。実験ではTCA+SNDAが最良。 |
| Pawlewicz & Lew, "Improving Depth-First PN-Search: 1+ε Trick," CG 2006 | `min(thpn, pn(n2)+1)`の加算1を`⌈pn(n2)(1+ε)⌉`に置き換え、置換表が小さいときの再展開を減らす。 |
| Ueda ら, "Weak Proof-Number Search," CG 2008 | 和の代わりに「最大 + 未証明の子の数 − 1」で二重カウントを抑える。 |
| Kishimoto, Winands, Müller, Saito, "Game-Tree Search Using Proof Numbers: The First Twenty Years," ICGA 35(3) (2012) | 系統の総覧。有限DAGで完全、有限DCGでは正しいGHI解法を入れても不完全。 |
| Kaneko, "Parallel Depth First Proof Number Search," AAAI 2010 | 共有置換表と仮想証明数による並列化。経路依存情報の分離と、中間結果で確定結果を上書きしない規律。 |

Seoらの"The PN*-search algorithm"（AI 129, 2001）、Nagaiの学位論文（2002）、Uedaら（2008）の本文は、本調査では直接読めず、書誌と二次資料で確認した。
「Df-pn and the problem of infinite loops」という題の論文は確認できず、無限ループの典拠はKishimoto & Müller（CG 2008）とKishimoto（AAAI 2010）である。
詰み手数の最短性をdf-pnの枠内で扱う学術論文は見つからず、確認できた方式はKomoringHeights v1.0.0の「M手以下で詰む、かつM−2手以下で詰まない」の反復と、詰中将棋ソルバfmcsの「手数上限で解を得てから上限を2手ずつ縮めて再探索する」手順（[fmcsの調査](archived/fm-fmcs-survey.md)）の2つである。

## 既存実装の要点

| 実装 | 変種 | 置換表 | 反復とGHI | 中将棋への含意 |
|---|---|---|---|---|
| やねうら王 `Mate::Dfpn` | 合流を扱わない明示的な木のpn探索 | 固定配列を線形に切り出す、GCなし | `is_repetition`で不詰、`repeated`フラグで結論の保存を抑制 | 通常探索が呼ぶのは`mate_1ply`だけ。df-pnを対局探索に使うのはふかうら王（葉で40節点、PV専用スレッドで500,000節点） |
| tanuki-詰将棋エンジン | TCAつき教科書型df-pn | 20B×3の64Bクラスタ、世代、`num_searched`最少を置換 | 千日手を`pn=∞`、`minimum_distance`で古い子を判定 | 閾値の式と置換方針をそのまま参考にできる |
| KomoringHeights | df-pn+、TCA、二重カウント除去 | 64Bエントリの開番地法、探索量の中央値によるGC、経路ハッシュの千日手テーブル | 経路上の局面を即不詰、千日手の結果に印を付けて別テーブルへ | 経路依存の結果を分離する設計の参考。GPL v3なのでコードは転記しない |
| shtsume | Weak PN型（最大 + 兄弟数） | 3段連結リスト、プール枯渇でGC、証明木を保護 | 経路上の再到達に祖先の閾値を返す | MIT。時間切れも`nomate`を返す点は採らない |
| tsumeshogi-solver（Rust） | 長井・今井の擬似コードを写した素のdf-pn | 局面・表・探索の3トレイト | 展開前に閾値を置換表へ書く論文方式 | Rustの層の分け方の参考。GPL v3 |
| OSL（oslmate、cshogi `osl_dfpn.cpp`） | df-pnに手コストとfrontier平均を加算 | `unordered_map`に盤面キーごとのレコード、`node_count`によるSmallTreeGC | `PathEncoding`と`twin_list`、LoopDetectionは置換表に書かない | 節点上限を256から段階的に広げるドライバと、GCが半分未満しか消せなければ中断する設計 |
| HaChu、Fairy-Stockfish | 専用のソルバなし | なし | なし | HaChuの`tsume`はαβの裁定フィルタであり、王駒2枚を「two kings is no king」として王手判定を省く |
| fmcs（神無次郎、ｆｍ／fmza系、[調査](archived/fm-fmcs-survey.md)） | 手数上限つきdf-pn。閾値は`pn2 + 1 + pn1/10`、和は1,000万で最大値へ切替 | 攻受2本の連結リスト表（各2^21バケット）。キーは攻受のZobristと深さ | 攻め方の手が経路上の局面を再現したら削除。受け方側の判定とGHI対策はない | 唯一の中将棋専用ソルバ。王手を最後の王駒への脅威と定義し、受け方の王駒2枚は獅子系の2枚取りだけを王手とする。じっと非生成、先獅子はL0＋L4、駒枯れなし |

どの実装も、攻め方の手を王手に、受け方の手を回避手に限る二分法で手を生成する。
中将棋では王手放置が合法なので、受け方の手は全合法手になり、ソルバが攻め方に許す「王手」の定義も「相手の最後の王駒を次に取れる状態にする着手」へ変わる。
着手の符号化（やねうら王の23ビット、shtsumeの2バイト）と経路ハッシュ（OSLの移動元と移動先の1区間）は、獅子の2段階移動の中間升を想定していないので、そのままでは使えない。
子の数の上限（100、110、150）は将棋の王手数を念頭に決められたとみられるが、由来は未確認であり、中将棋の王手数の上限は実測で決める必要がある。

## 設計への含意

中将棋を直接扱う既存のソルバは、調査の時点ではfmcsだけである。
fmcsは将棋のソルバと同じdf-pnの骨格を持ちながら、王手の定義、王駒2枚、獅子の2段階移動を中将棋の規則から定義しており、本書の含意の多くを独立に裏づける。
詳細と規則の差は[fmcsの調査](archived/fm-fmcs-survey.md)にある。

1. アルゴリズムは標準df-pn（Nagai & Imai 2002）から始める。1+ε、df-pn+、GC、並列化は、置換表の容量不足や無限ループが実測で問題になってから加える。
2. 置換表は盤面キーだけで引く。持ち駒がないので、(盤面キー, 持ち駒)の2層や優越関係の参照は不要である。先獅子状態（第24条第1項c）はminase-coreのzobristに含まれており、成り権の保留（同項d）は`rights_zobrist`にあるので、探索キーはαβ探索と同じ`zobrist ^ rights_zobrist`でよい。
3. 反復は現在の経路（根より前の対局履歴を含む）で検出し、反復に由来する結果は置換表の確定値にしない。最終的な証明は、対局管理層`Game`の履歴つき再生で全応手まで検証する。
4. 終端条件は中将棋の規則から定義し、受け方が攻め方の最後の王駒を先に取る反証の終端を明示する。
5. 無限ループ対策（TCA）は初版では持たず、節点予算で停止を保証したうえで、再入の回数を診断して必要なら加える。

## 参考資料

一次資料のURLと確認状況は[付録「理論文献」](mate-search-prior-art/theory.md)の各項目に、実装のコミットとファイルの行番号は[付録「既存実装」](mate-search-prior-art/implementations.md)の冒頭の表と各節に記す。
実装者向けの解説として、やねうら王「詰将棋アルゴリズムdf-pnのすべて」（2024年5月8日）と、komorinfo「詰将棋に対するdf-pnアルゴリズムの解説」（2021年6月30日）以下の連載を参照した。
