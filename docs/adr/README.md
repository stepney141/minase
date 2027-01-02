# 設計判断の記録（ADR）

本ディレクトリには、minaseの設計判断を1つの決定につき1ファイルで記録するADR（Architecture Decision Record）を置く。
対象とする決定、ファイル名、テンプレート（5つの見出しの構成）、ステータス、および別のADRに置き換えられたときの [archive/](archive/) への移動規則は、`docs-driven-dev` スキルの `references/adr.md` に従う。
このスキルを導入していない環境では、公開リポジトリ [`docs-driven-dev`](https://github.com/stepney141/docs-driven-dev) の `references/adr.md` を参照する。

中将棋の規則とその解釈は [chu-shogi.md](../rules/chu-shogi.md) へ書き、ADRには書かない。

決定を下した主体を記す場合は「エンジンの開発者」と表記し、エンジンを使う側の「利用者」と区別する。

## 不変性

承認済みのADRは、同スキルの `references/adr.md` の定めに従い、ステータスの行を除いて本文を書き換えない。
承認済みADRへの変更のうち、minaseでは誤字とリンク切れの修正を認めるほか、2026年11月25日にNNUEの入力特徴集合の呼び名をP型からA型へ改めたときの用語の置き換え（[改名のADR](rename-the-p-type-input-features-to-a.md)、各型は後述の「用語」節を参照）だけを1回限りの例外とした。

## 既存の設計書からの移行

ADRを導入する前に完了した設計書は、設計判断をその本文に持っている。
これらの設計判断は、サブシステムごとにADRへ移す。
移すのは、現在も有効な決定と、再提案を防ぐべき棄却の決定だけであり、すでに置き換えられた決定の連鎖は再現しない。
たとえば既定の評価関数は11回置き換わったが、ADRには現行の方式を採った決定だけを書き、それ以前の経緯は「コンテキスト」の節から凍結した設計書へリンクする。

## 用語

ADRに繰り返し現れる用語を、ここで定義する。各ADRは、これらの語を説明なしに使う。

採否の測定は、候補と基準の2つのコミットを自己対局で比べる逐次検定で行う。手順と判定の規則は[棋力測定の手引き](../guides/sprt.md)が定める。
GSPRTは、同じ開始局面で先後を入れ替えた2局を1ペアとし、ペアごとの得点で対数尤度比（LLR）を更新する逐次検定である。
`H1`は候補が基準より強いと判定された結果、`H0`は10 Eloの改善があるとは言えないと判定された結果を指す。
棋力の向上を目的としない変更を測る非劣性の段階ゲート（[非劣性の判定を定めるADR](set-gsprt-h1-to-10-elo-and-judge-non-improving-changes-by-noninferiority.md)）では、`H1`は候補が基準より10 Elo以上弱くはないと判定された結果、`H0`は候補が基準と同じ強さとは言えず、非劣性を満たさないと判定された結果を指す。
STCは持ち時間10秒と1手0.1秒の加算の短い時間制御、LTCは持ち時間60秒と1手0.2秒の加算の長い時間制御であり、採用はLTCの`H1`で決める。
有効ペアは、手数の上限に達して破棄されたペアを除いた、統計に算入されたペアである。
benchは、決まった局面の集合を探索し、ノード数と時間を測る診断である。USIの独自コマンド`bench`で実行し、2026年11月12日より前のADRは、当時のサブコマンドの名前で`minase dev bench`と書いている。
SPSAは、多数の係数を自己対局の結果から同時に調整する手法であり、手順は[SPSAの手引き](../guides/spsa.md)にある。

探索の用語は次のとおりである。
零窓とは、βがα＋1である探索窓をいい、零窓で探索するノードを非PVノードという。
PVノードは、窓の幅が1より大きく、最善の応手列である主変化の候補を探すノードである。
詰み帯とは、評価値の絶対値が`MATE_THRESHOLD`以上で、詰みまでの手数を表す値の範囲をいう。
疑似利きとは、獅子の捕獲制限などの獅子の特殊規則を考慮せず、駒の動きだけで求めた利きをいう。
歩兵価値とは、探索用駒価値における歩兵の値であり、探索の係数の多くはこれに対する百分率で表す。

詰み探索の用語は次のとおりである。
問題図は、詰み探索を始める局面である。
攻め方は問題図の手番側、受け方はその相手を指す。
既出局面は、問題図自体と、問題図から現在までに通った局面をいう。
詰み探索用の審判は、対局の審判を担う型`Game`を内部に保持し、問題図以降の同一局面の再出現を攻め方の失敗と裁定する型`MateReferee`である（[chu-shogi.md](../rules/chu-shogi.md)第34条）。
探索核は、一部の規則を省略または近似した深さ優先証明数探索（df-pn）で詰みまたは不詰の候補を求める部分である。
検証器は、その候補を詰み探索用の審判で1手ずつ再生し、結論として確定できるかを確かめる部分である。
記録表は、検証を通過した局面と詰みまでの手数を検証器が記録し、再生を省くための表である。
下界表は、指定した手数以内には詰まないと確かめた局面を検証器が記録し、再生を省くための表である。
本手順は、攻め方が最短で詰め、受け方が最長で逃れる手順である。
余詰は、本手順上の攻め方の手番で、本手順とは異なる手を指したときに成立する別の詰みである。

中将棋と評価関数の用語は次のとおりである。
じっとは、獅子などが隣接升へ進んで同じ着手の中で元の升へ戻る非捕獲の着手であり、盤面を変えないが単なる手番の放棄ではない合法な1手である（[chu-shogi.md](../rules/chu-shogi.md)第3条第13項と第6条第4項）。
規則オプションは、ローカルルールを選ぶ英語の識別子であり、意味は[chu-shogi.md](../rules/chu-shogi.md)第29条から第33条が定める。たとえば`royal-capture-only`は、詰みでは終局せず、最後の王駒が実際に取られるまで対局を続ける規則を表す。
規則コードは、2026年12月12日まで規則オプションの代わりに使っていた、L、P、R、またはEで始まる記号である。それより前に承認したADRは規則コードで書かれたまま本文を残しているので、読むときはchu-shogi.mdの付則にある対応表で読み替える。たとえばE1は`royal-capture-only`、R1は`repetition:fourfold-draw`に当たる。
PSTは駒の種類と升ごとの値の表による評価、FMはFactorization Machineによる2駒の関係の補正であり、2026年10月12日にNNUE（差分更新できる小型のニューラルネットワーク）へ置き換わるまで、この2つが既定の評価関数を構成した。
A型は、王の位置で条件付けず、盤上の全部の駒の駒状態と升の組と先獅子の対象升を入力にするNNUEの入力特徴集合である。2026年11月25日まではP型と呼んでいたが、文書の呼び名はすべてA型に書き換えた。それより前のコミットメッセージ、ブランチ名、文書のファイル名（`…-p-…`）、変換前のネットのヘッダ（`Features=P(Friend)`）、およびminase 3.0.0までのコード（`FeatureSet::P`）では、`P`がA型を指す（[改名のADR](rename-the-p-type-input-features-to-a.md)）。

## 索引

ADRを分野ごとの節（`###`）に分け、各節の中を決定日の古い順に並べる。
置き換え済みのADRは、判断の変遷を追えるよう、置き換え先と同じ節に残す。
各節の見出しと行番号は`grep -n '^### ' docs/adr/README.md`で調べられるため、索引が長くても目的の節をすぐに見つけられる。

### 規則、盤面、および合法手生成

規則セット、盤面と着手の表現、合法手生成、および対局の終局を判定する審判層に関する判断を置く。

- 2026年7月30日 [先獅子は着手の適用で捕獲升を記録し、足の判定は合法手生成で行う](archive/record-lion-trigger-on-move-and-judge-foot-in-movegen.md)（置き換え済み）
- 2026年7月30日 [経由升で取った歩兵と仲人の足は、取られる前の利きで判定する](judge-pawn-foot-by-control-before-capture.md)
- 2026年7月31日 [perftの数値を合法手生成の正しさの基準にしない](verify-movegen-without-perft-counts.md)
- 2026年7月31日 [着手を経由升の捕獲だけを区別する正準形で表す](represent-moves-in-canonical-form.md)
- 2026年8月9日 [局面と合法手生成器を対局の履歴から独立させる](keep-game-history-out-of-position-and-movegen.md)
- 2026年8月9日 [日本中将棋連盟式の千日手（R0）を実装せず、既定の反復規則をR1にする](do-not-implement-r0-repetition.md)
- 2026年8月22日 [Zobristハッシュを64ビットに保つ](keep-zobrist-keys-at-64-bits.md)
- 2026年8月22日 [`try_make_move`は全合法手との照合で検査する](check-try-make-move-against-all-legal-moves.md)
- 2026年8月25日 [規則セットを排他群ごとの列挙型で表し、着手規則と対局規則の2層に分ける](archive/represent-rule-sets-as-algebraic-data-types.md)（置き換え済み）
- 2026年9月12日 [規則コードR1の反復の前提条件を審判層でscalashogiに合わせ、USI層での吸収とGSPRTを行わない](align-r1-repetition-with-scalashogi-twelve-reversible-ply-prerequisite.md)
- 2026年9月17日 [効果が測定の幅に収まった、または数%以下と見込まれた生成とSEEの高速化を実装しない](archive/skip-low-yield-movegen-and-see-speedups.md)（置き換え済み）
- 2026年9月18日 [直前局面は逆向きに構成した候補を順方向の合法手生成器で検証して求める](verify-predecessor-candidates-with-forward-movegen.md)
- 2026年10月28日 [審判層は獅子でない駒の捕獲可能性を利きの逆引きで判定し、合法手なしと詰みを駒ごとの生成で最初の逃れる手で打ち切る](judge-non-lion-captures-by-attacks-and-stop-mate-at-the-first-escape-in-the-referee.md)
- 2026年11月5日 [歩兵と仲人の移動元は到達升の集合のシフトで選び、効果が小さいと見込まれたほかの生成とSEEの高速化は実装しない](shift-pawn-origins-and-skip-other-low-yield-movegen-and-see-speedups.md)
- 2026年11月12日 [標準規則の千日手をR1に置き換えた規則セットをJCSAと名づける](name-the-standard-rule-set-jcsa.md)
- 2026年11月27日 [駒コードからの駒種、走りの方向、駒状態、および駒価値を、256要素の表で引く](decode-piece-codes-through-256-entry-tables.md)
- 2026年12月1日 [先獅子は着手の適用で捕獲升だけを記録し、足の判定は合法手生成で行う](record-only-the-lion-capture-square-on-move-and-judge-foot-in-movegen.md)
- 2026年12月3日 [獅子と成りの規則コードの差は、規則の組どうしの合法手の関係で検査する](check-rule-code-differences-as-relations-between-rule-sets.md)
- 2026年12月12日 [規則セットを排他3択の列挙型と修飾の真偽値で表し、英語の規則オプションを`+`で連結した文字列から1段で解析する](archive/express-rule-sets-as-english-options-over-three-way-exclusive-groups.md)（置き換え済み）
- 2026年12月29日 [規則セットを、規則オプションの列、プリセットからの差分、または規則ファイルで受け取り、1つの解析器で検証する](accept-rule-sets-as-option-lists-preset-diffs-or-rule-files-through-one-parser.md)

### αβ探索

枝刈り、減深、探索順序と履歴、静止探索、置換表、並列探索、および探索木内での規則裁定の近似に関する判断を置く。

- 2026年8月22日 [探索木の中では規則の裁定を近似し、厳密な裁定をルートと審判層に委ねる](archive/approximate-adjudication-inside-search-tree.md)（置き換え済み）
- 2026年8月22日 [王手延長を実装しない](omit-check-extension.md)
- 2026年8月23日 [探索ワーカー数の既定値を1にする](keep-default-threads-at-one.md)
- 2026年8月23日 [置換表のエントリを2語の原子値にする](archive/use-atomic-two-word-transposition-entries.md)（置き換え済み）
- 2026年8月23日 [補助ワーカーは深さを飛ばし、最も深い反復を完了したワーカーの結果を採る](diversify-lazy-smp-workers-by-skipping-depths.md)
- 2026年8月23日 [静止探索の結果を深さ0で置換表へ保存する](archive/store-quiescence-results-at-depth-zero.md)（置き換え済み）
- 2026年9月5日 [SEEは獅子規則に依存する交換段階だけを判定不能とする](mark-only-lion-rule-dependent-exchanges-unknown-in-see.md)
- 2026年9月5日 [静止探索に専用の深さ上限を置かない](omit-quiescence-depth-limit.md)
- 2026年9月6日 [null moveのverification searchを実装しない](archive/omit-null-move-verification-search.md)（置き換え済み）
- 2026年9月6日 [浅いノードの前向き枝刈りは王駒に利きが届くノードでは行わない](archive/skip-static-eval-pruning-when-a-royal-is-attacked.md)（置き換え済み）
- 2026年9月7日 [LMRの減深量は対数表に3段階のhistory補正を加えて求める](archive/reduce-lmr-by-log-table-with-stepped-history-adjustment.md)（置き換え済み）
- 2026年9月7日 [静かな手のhistoryはbutterfly表だけで引く](archive/keep-only-the-butterfly-history-table.md)（置き換え済み）
- 2026年9月12日 [aspiration windowsは外れた側だけを広げ、fail-high時に浅く読み直さない](archive/widen-only-the-failed-side-of-aspiration-windows.md)（置き換え済み）
- 2026年9月12日 [置換表の記録手がないノードを1だけ浅く読む](archive/reduce-depth-by-one-without-tt-move.md)（置き換え済み）
- 2026年9月12日 [置換表を1スロット1エントリの直接マップのまま保つ](keep-transposition-table-direct-mapped.md)
- 2026年9月12日 [静的評価を置換表に保存しない](archive/do-not-store-static-eval-in-tt.md)（置き換え済み）
- 2026年9月15日 [静止探索の捕獲は、取る駒の価値の群ごとに駒別の利きから生成する](generate-qsearch-captures-by-value-group-per-piece.md)
- 2026年9月17日 [探索内の反復検出は対局履歴と探索経路の線形走査で行う](archive/check-repetition-by-linear-scan.md)（置き換え済み）
- 2026年9月17日 [置換表の行を先読みしない](do-not-prefetch-transposition-table-entries.md)
- 2026年9月17日 [静止探索は置換表の照会より先にstand-patと候補の有無を判定し、獅子の経由升捕獲から空升へ進む手を読まない](archive/check-tt-after-stand-pat-and-trim-lion-captures-in-qsearch.md)（置き換え済み）
- 2026年9月19日 [ノード数は着手を適用する直前に1つずつ共有カウンタへ数える](count-nodes-per-move-on-shared-counter.md)
- 2026年9月21日 [correction historyは駒種別の枚数を鍵にし、futilityの判定にだけ使う](archive/key-correction-history-by-material.md)（置き換え済み）
- 2026年9月21日 [浅い非PVノードでSEEの損が余裕値を超える捕獲手を展開しない](archive/prune-losing-captures-by-see-at-shallow-nodes.md)（置き換え済み）
- 2026年9月21日 [獅子の2段階の非捕獲移動だけを浅く読む減深を実装しない](omit-lion-two-step-quiet-move-reduction.md)
- 2026年9月21日 [発動率の低い探索手法を実装しない](skip-low-activation-search-techniques.md)
- 2026年9月28日 [null moveと置換表の打ち切りをPVノードでも行う](archive/allow-null-move-and-tt-cutoff-at-pv-nodes.md)（置き換え済み）
- 2026年9月28日 [反復の先読み（upcoming repetition detection）を採らない](reject-upcoming-repetition-detection.md)
- 2026年9月29日 [null moveより後の局面だけで反復を検出する](detect-repetition-only-after-latest-null-move.md)
- 2026年9月29日 [王駒がすべて狙われた局面でも静止探索でstand-patを使う](use-stand-pat-when-royals-are-attacked.md)
- 2026年9月29日 [静止探索のdelta pruningに成り益を加えない](archive/keep-delta-pruning-without-promotion-gain.md)（置き換え済み）
- 2026年10月4日 [improvingはfutilityの余裕値を縮めることにだけ使う](archive/use-improving-only-for-futility-margins.md)（置き換え済み）
- 2026年10月4日 [late move pruningは静かな手だけを数え、履歴の条件を付けない](archive/count-only-quiet-moves-for-late-move-pruning.md)（置き換え済み）
- 2026年10月4日 [静止探索は実際に読んだ捕獲手の数で打ち切る](archive/limit-searched-captures-in-qsearch.md)（置き換え済み）
- 2026年10月10日 [butterfly historyと捕獲履歴を対局内で減衰させて持ち越す](archive/carry-history-tables-within-a-game.md)（置き換え済み）
- 2026年10月10日 [先頭の捕獲手だけをSEEで判定し、損ならkiller手を先に返す](try-killers-before-a-losing-first-capture.md)
- 2026年10月10日 [捕獲履歴の寄与を歩兵価値の定数倍に抑え、静止探索の順序にも使う](archive/bound-capture-history-and-use-it-in-qsearch.md)（置き換え済み）
- 2026年10月10日 [根の2手目以降を前回反復の部分木ノード数で並べる](order-root-moves-by-previous-subtree-nodes.md)
- 2026年10月10日 [静かな手の順序を減点つきの重力式と線形経路の差分の同点破りで決める](archive/order-quiets-with-malus-and-pst-tiebreak.md)（置き換え済み）
- 2026年10月15日 [反復による勝敗を、詰み帯の内側の専用の帯で表し、置換表の打ち切りに使わない](reserve-a-path-dependent-band-for-repetition-outcomes.md)
- 2026年10月15日 [R2とR3が禁じる着手を探索木の中で読まず、禁止手しかない局面を負けとする](skip-forbidden-repetition-moves-inside-the-tree.md)
- 2026年10月15日 [R1の反復負けは根の候補手の選別で避け、探索木の中の周回は攻撃側の負けとして読む](avoid-r1-repetition-losses-at-the-root-and-score-cycles-by-attacker.md)
- 2026年10月15日 [探索木の中では駒枯れ、裸玉、および詰みの裁定を近似し、厳密な裁定を審判層に委ねる](approximate-exhaustion-and-mate-inside-search-tree.md)
- 2026年10月15日 [千日手の引き分けの値は利用者がUSIオプションで固定値を与え、根の手番側に＋、相手側に−の符号で返す](set-the-draw-value-by-usi-option-signed-from-the-root-side.md)
- 2026年10月18日 [correction historyは駒種別の枚数を鍵にし、各ノードで1回求めた補正後の静的評価を枝刈りと減深のすべての判定に使う](archive/key-correction-history-by-material-and-apply-it-to-all-static-eval-checks.md)（置き換え済み）
- 2026年10月18日 [improvingは補正後の静的評価で判定し、futilityとreverse futilityの余裕値、late move pruningの上限、およびLMRの減深量に使う](archive/judge-improving-on-the-corrected-static-eval-and-use-it-in-pruning-and-lmr.md)（置き換え済み）
- 2026年10月18日 [浅いノードの前向き枝刈りは王駒に利きが届くノードでは行わず、reverse futility pruningはStockfishの条件で残り深さ18まで行う](archive/skip-static-eval-pruning-when-a-royal-is-attacked-and-extend-reverse-futility-to-depth-18.md)（置き換え済み）
- 2026年10月18日 [LMRの減深量は対数表と3段階のhistory補正にStockfishの項を1/100手単位で加えて求め、上限を係数として残す](archive/reduce-lmr-by-log-table-history-steps-and-stockfish-terms.md)（置き換え済み）
- 2026年10月18日 [late move pruningは静かな手だけを数え、improvingでないときに上限を縮め、履歴の条件を付けない](archive/count-only-quiet-moves-for-late-move-pruning-and-shrink-the-limit-when-not-improving.md)（置き換え済み）
- 2026年10月18日 [null moveと置換表の打ち切りをPVノードでも行い、零窓のノードの打ち切りにはcutNodeとallNodeの区別を使う](archive/allow-null-move-and-tt-cutoff-at-pv-nodes-and-use-node-types-at-zero-window-nodes.md)（置き換え済み）
- 2026年10月18日 [置換表の記録手がないノードを1だけ浅く読み、allNodeと前の反復の主変化を辿るノードでは浅くしない](reduce-depth-by-one-without-tt-move-except-at-all-nodes-and-on-the-previous-pv.md)
- 2026年10月19日 [浅い前向き枝刈りは深さと窓の条件をStockfishに合わせて王駒に利きが届くノードでは行わず、reverse futility pruningはβと判定用の評価値の加重平均を返す](extend-shallow-pruning-to-stockfish-ranges-and-skip-it-when-a-royal-is-attacked.md)
- 2026年10月19日 [捕獲手と静かな手をSEEと駒得の見積りで枝刈りし、余裕値を残り深さまたはlmrDepthに比例させてcapture historyで補正する](archive/prune-captures-and-quiet-moves-by-see-and-capture-futility-with-depth-scaled-margins.md)（置き換え済み）
- 2026年10月19日 [late move pruningは全深さとPVノードで行い、静かな手だけを数え、improvingでないときに上限を縮め、履歴の条件を付けない](apply-late-move-pruning-at-all-depths-and-pv-nodes-counting-only-quiet-moves.md)
- 2026年10月19日 [null moveはcutNodeでStockfishの静的評価の条件を満たすときだけ試し、置換表の打ち切りはPVノードでも行って零窓のノードではcutNodeとallNodeの区別を使う](try-null-move-only-at-cut-nodes-under-stockfish-conditions-and-allow-tt-cutoffs-at-pv-nodes.md)
- 2026年10月19日 [null moveの打ち切りは残り深さ16以上で検証探索により確かめる](verify-null-move-cutoffs-at-remaining-depth-16-and-above.md)
- 2026年10月19日 [improvingは補正後の静的評価で判定し、reverse futility pruningの余裕値、null move pruningの条件、late move pruningの上限、およびLMRの減深量に使い、静かな手のfutility pruningの余裕値には使わない](judge-improving-on-the-corrected-static-eval-and-use-it-in-null-move-pruning-but-not-futility-margins.md)
- 2026年10月19日 [着手が王手になるかを前計算なしに着手後の占有で判定し、枝刈りと詰みを探す局面のLMRに使う](judge-gives-check-on-the-post-move-occupancy-without-precomputation.md)
- 2026年10月19日 [LMRは先頭の手を除くすべての手と根に適用し、減深量に対数表、3段階のhistory補正、Stockfishの項、およびstatScoreの連続量を1/100手単位で加える](archive/reduce-all-later-moves-and-root-moves-by-lmr-with-stat-score.md)（置き換え済み）
- 2026年10月19日 [静かな手はStockfishと同じhistoryの和と直接の王手と脅威の項で並べ、historyはStockfishの上限つき1次式で、Stockfishと同じ場面に更新する](order-quiets-by-the-stockfish-history-sum-and-update-histories-in-stockfish-form.md)
- 2026年10月19日 [静かな手のhistoryは、butterfly表、continuation history、pawn history、およびlow ply historyで引く](look-up-quiet-histories-in-butterfly-continuation-pawn-and-low-ply-tables.md)
- 2026年10月19日 [butterfly historyと捕獲履歴は対局内で減衰させて持ち越し、continuation historyとpawn historyは探索チームで共有して減衰させずに持ち越し、low ply historyは探索ごとに初期化する](archive/carry-histories-within-a-game-and-share-continuation-and-pawn-histories.md)（置き換え済み）
- 2026年10月19日 [捕獲履歴はStockfishの上限、初期値、および更新量で更新し、寄与を歩兵価値の定数倍に抑えて並べ替えと静止探索に使い、LMRのstatScoreにも使う](update-capture-history-in-stockfish-form-and-use-it-in-ordering-qsearch-and-lmr.md)
- 2026年10月19日 [continuation historyとpawn historyの値が低い静かな手を読まず、枝刈り用のlmrDepthをhistoryで増減する](prune-quiet-moves-by-continuation-history-and-shift-lmr-depth-by-history.md)
- 2026年10月20日 [correction historyは材料表、駒配置の4表、およびcontinuation correction historyの重み付きの和で求めてStockfishの形で更新し、各ノードで1回求めた補正後の静的評価を枝刈りと減深のすべての判定に使う](archive/sum-material-placement-and-continuation-correction-histories-in-stockfish-form.md)（置き換え済み）
- 2026年10月20日 [butterfly historyと捕獲履歴は対局内で減衰させて持ち越し、continuation history、pawn history、および局面を鍵にした補正表は探索チームで共有して減衰させずに持ち越し、continuation correction historyはワーカーごとに持ち越し、low ply historyは探索ごとに初期化する](archive/carry-histories-and-correction-histories-within-a-game.md)（置き換え済み）
- 2026年10月20日 [LMRは先頭の手を除くすべての手と根に適用し、減深量に対数表、3段階のhistory補正、Stockfishの項、statScoreの連続量、および補正量の大きさの項を1/100手単位で加える](reduce-all-later-moves-and-root-moves-by-lmr-with-stat-score-and-correction.md)
- 2026年10月21日 [捕獲手と静かな手をSEEの符号付きの閾値と駒得の見積りで枝刈りし、閾値を残り深さまたはlmrDepthに比例させてcapture historyで補正する](prune-captures-and-quiet-moves-by-signed-see-thresholds-and-capture-futility-with-depth-scaled-margins.md)
- 2026年10月21日 [correction historyは材料表、駒配置の4表、およびcontinuation correction historyの重み付きの和で求めてStockfishの形で更新し、補正後の静的評価を枝刈りと減深のすべての判定と静止探索のstand-patに使う](sum-material-placement-and-continuation-correction-histories-and-apply-them-to-the-qsearch-stand-pat.md)
- 2026年10月21日 [静止探索の捕獲手は候補の列の順番で手数を制限し、取り返し、成る手、および王手になる手を手数制限、delta pruning、およびSEEの閾値から外す](prune-qsearch-captures-by-candidate-order-with-recapture-promotion-and-check-exemptions.md)
- 2026年10月21日 [静止探索は静的評価を求める前に置換表を照会して零窓のノードでだけ打ち切り、置換表の値でstand-patを置き換え、βを超えた返り値をβの側へ寄せる](probe-the-tt-before-the-qsearch-stand-pat-and-blend-fail-highs-toward-beta.md)
- 2026年10月21日 [置換表のエントリを16バイトの2語の原子値に保ち、補正前の静的評価と探索値なしの記録を持たせる](store-static-evals-and-eval-only-records-in-two-word-tt-entries.md)
- 2026年10月22日 [aspiration windowsは深さ2以上で直前の最善手の平均を中心に置き、初期の半幅を根の値の大きさとともに広げ、窓外れでは外れた側の端を返った値から移して反対側の端も寄せる](center-aspiration-windows-on-the-best-move-average-and-move-both-edges-on-failure.md)
- 2026年10月22日 [aspiration windowsはfail highの回数と反復をまたぐ持ち越しで読み直しの窓の深さを減らし、完了した反復は反復の深さの結果として扱う](archive/reduce-aspiration-re-search-depth-after-fail-highs-and-keep-the-iteration-depth.md)（置き換え済み）
- 2026年10月23日 [aspiration windowsは、fail highの回数、反復をまたぐ持ち越し、および目安の時間の半分を過ぎた後に始めた反復の回数で窓の深さを減らし、完了した反復は反復の深さの結果として扱う](reduce-aspiration-depth-after-fail-highs-and-late-iterations.md)
- 2026年11月5日 [探索内の反復検出は、対局履歴のビットフィルタを通してから線形走査で行う](filter-the-game-history-before-the-repetition-scan.md)
- 2026年11月17日 [αβ探索のMultiPVは、各深さで根の探索をN回繰り返して選んだ手を除いていき、全N本を読み終えた反復だけを結果にする](search-alphabeta-multipv-by-repeating-the-root-search-and-keep-only-complete-iterations.md)
- 2026年11月27日 [静止探索に入れない獅子の手は、捕獲の生成の後で除く](keep-filtering-excluded-lion-captures-after-qsearch-generation.md)
- 2026年12月3日 [履歴の表と補正表は対局内で持ち越し、ファイルからネットを読む探索器は、それらを構築の時点ではなく準備の時点で確保する](archive/carry-histories-within-a-game-and-allocate-them-when-the-native-searcher-is-prepared.md)（置き換え済み）
- 2026年12月15日 [補正版の評価関数に合わせて探索係数83項目をv2.6.0の値に戻す](use-the-v260-search-coefficients-with-the-corrected-direct-network.md)
- 2026年12月16日 [履歴の表と補正表は対局内で持ち越し、ファイルからネットを読む探索器は準備の時点でそれらを確保し、USIの詰み探索の要求を受理した時点で通常の置換表だけを解放する](carry-histories-within-a-game-allocate-them-when-the-native-searcher-is-prepared-and-release-the-transposition-table-for-usi-mate-requests.md)
- 2026年12月24日 [反復深化は、反復の境界でも停止の要求を確かめる](observe-stop-requests-at-iteration-boundaries-of-iterative-deepening.md)

### 時間管理と先読み

持ち時間の配分、秒読み、固定時間の探索、および先読み（ponder）に関する判断を置く。

- 2026年9月4日 [次の反復の完了時刻を、累積経過時間の固定倍で予測する](predict-next-iteration-by-fixed-ratio.md)
- 2026年9月4日 [残り手数の見積りを手数の関数にし、softをhardで抑える](estimate-moves-to-go-from-ply.md)
- 2026年9月12日 [反復の延長信号を使わず、最善手が安定したときだけ早く止める](archive/stop-early-on-stable-best-move-without-extensions.md)（置き換え済み）
- 2026年9月18日 [序盤の係数は予算式の秒読みの項にだけ掛ける](scale-only-the-byoyomi-term-in-the-opening.md)
- 2026年9月18日 [持ち時間を後半の手のために温存せず、序盤から分担して使う](spend-main-time-from-the-opening.md)
- 2026年9月18日 [秒読みのない時計では、予算を分担そのものにして途中結果で指す時間管理を採らない](archive/reject-fair-share-budget-with-partial-results.md)（置き換え済み）
- 2026年9月21日 [予想手は採用結果の読み筋の2手目だけから取り、相手番の局面は先読みしない](take-ponder-move-from-the-pv.md)
- 2026年9月21日 [先読みが的中したら同じ探索を続け、時間予算を的中の時点から測る](archive/continue-search-and-measure-budget-from-ponderhit.md)（置き換え済み）
- 2026年10月6日 [秒読み期は締切まで反復を始め、締切で打ち切った反復の途中結果で指す](search-to-the-byoyomi-deadline-and-play-partial-results.md)
- 2026年10月6日 [秒読みの締切の余裕をミリ秒のUSIオプション`ByoyomiMargin`で与え、既定値を30 msにする](give-the-byoyomi-margin-as-a-millisecond-usi-option.md)
- 2026年10月7日 [秒読みつきの時計で、持ち時間を局面の難しさで重み付けして配分しない](do-not-weight-main-time-by-difficulty-on-byoyomi-clocks.md)
- 2026年10月10日 [lishogiのBotの`ByoyomiMargin`を3,000 msにする](set-bot-byoyomi-margin-to-3000-ms.md)
- 2026年10月22日 [秒読みのない時計では、予算を分担そのものにして途中結果で指す時間管理を採らず、hardで中断した反復を捨てる現行の機構を保つ](keep-discarding-hard-interrupted-iterations-and-reject-fair-share-budgets.md)
- 2026年10月22日 [秒読みのない時計では、相手より残り時間が少ないときに目安時間を縮め、そのために相手の残り時間を探索の必須の入力にする](shrink-the-soft-limit-when-behind-on-clocks-without-byoyomi.md)
- 2026年10月23日 [秒読みのない時計では、探索の開始時に求めた基礎予算の目安時間softに、探索の不安定さの4因子の積を完了反復ごとに掛けて伸縮させ、最善手が安定したときの早期終了と短い詰みでの停止を併用する](scale-the-soft-limit-by-search-instability-and-keep-the-stable-best-move-rule.md)
- 2026年10月23日 [先読みが的中したら同じ探索を続けて時間予算を的中の時点から測り、秒読みのない時計では、先読みの探索を始めた後の、先読みでない探索の目安時間を25%増やす](measure-budget-from-ponderhit-and-add-a-quarter-after-pondering.md)
- 2026年10月25日 [時計と併用しない固定時間の探索も締切まで反復を始め、締切で打ち切った反復の途中結果で指す](search-movetime-only-limits-to-the-deadline-and-play-partial-results.md)
- 2026年12月19日 [未成の龍馬の補正量を全升でそろえた重みに合わせて時間配分の係数17項目をv2.6.0の値に戻す](use-the-v260-clock-settings-with-the-uniform-horse-adjustment.md)
- 2026年12月21日 [lishogiの停止中の時計から秒読み段階を追跡してUSIの`go`の時間引数を組み立てる](track-lishogi-byoyomi-phase-from-stopped-clocks-for-usi-time-conversion.md)

### 詰み探索

深さ優先証明数探索（df-pn）、詰み探索専用の置換表と経路表、審判層による検証器、最短手数の特定、および余詰の検査に関する判断を置く。

- 2026年12月10日 [詰み探索は、探索核で近似した標準の深さ優先証明数探索（df-pn）を行い、証明木と反証木を審判層`Game`で検証してから結果を確定する](archive/solve-check-only-mates-by-df-pn-and-verify-proof-and-disproof-trees-with-game.md)（置き換え済み）
- 2026年12月10日 [詰み探索には16バイト直接マップの世代管理つき専用置換表を持たせ、経路依存の確定値を表へ保存しない](archive/use-a-dedicated-16-byte-generational-mate-transposition-table-and-omit-path-dependent-entries.md)（置き換え済み）
- 2026年12月10日 [詰み探索は`native`に依存しない反復深さ優先の公開APIとして提供し、USIの`go mate`をスレッド駆動と単一スレッドの双方で`isready`必須として公開する](archive/expose-iterative-mate-search-across-native-and-wasm-usi-behind-isready.md)（置き換え済み）
- 2026年12月11日 [詰み探索の探索核は受け方の王駒が1枚または2枚の局面を対象とし、子へ渡す閾値に余裕を持たせたdf-pnで探索する](archive/solve-check-only-mates-up-to-two-defending-royals-by-df-pn-with-threshold-margins.md)（置き換え済み）
- 2026年12月11日 [詰み探索の16バイト世代管理つき専用置換表では、経路依存の確定値を保存せず、確定値の未使用欄に部分木の手数を記録する](archive/store-subtree-heights-in-the-16-byte-generational-mate-transposition-table-and-omit-path-dependent-entries.md)（置き換え済み）
- 2026年12月11日 [詰み探索の検証器は確定値の手数の短い順に候補を試し、節点単位の1回の再探索と反復規則R1下での部分木の再利用を行う](archive/verify-mate-trees-in-height-order-with-single-node-research-and-r1-subtree-reuse.md)（置き換え済み）
- 2026年12月11日 [開始局面からの着手履歴を持たない反復規則R1の不詰の検証では、現在の経路上の局面へ戻る着手を閉じ、戻り先の深さで登録を制限する](archive/close-back-edges-in-r1-root-only-disproof-verification-with-return-depth-bounds.md)（置き換え済み）
- 2026年12月12日 [最短の詰み手数・本手順の特定と余詰の検査は、2種類の鍵を併用する上限つきdf-pnと検証器による1手ずつの手順復元で行う](archive/determine-shortest-mate-and-cooks-with-bounded-dual-key-df-pn-and-verified-stepwise-restoration.md)（置き換え済み）
- 2026年12月13日 [詰み探索の本手順と余詰手順の復元では、上限つき不詰の検証で記録した受け方の応手列を受け取り、攻め方の手だけを検証し直す](archive/reuse-defending-replies-recorded-during-bounded-disproof-verification-when-restoring-principal-mate-lines.md)（置き換え済み）
- 2026年12月14日 [詰み探索の探索核における同一局面の反復は、反復キーをそのままハッシュ値に使う経路表の照会で判定する](archive/look-up-mate-core-path-repetitions-in-an-identity-hashed-table.md)（置き換え済み）
- 2026年12月14日 [詰み探索は`native`に依存しない上限8,192手の反復深さ優先の公開APIとして提供し、USIの`go mate`をスレッド駆動と単一スレッドの双方で`isready`を必須として公開する](archive/expose-iterative-mate-search-up-to-8192-plies-across-native-and-wasm-usi-behind-isready.md)（置き換え済み）
- 2026年12月14日 [開始局面からの着手履歴を持たない反復規則R1の上限なし詰み検証では、現在の経路上の局面へ戻る攻め方の既知候補を展開しない](archive/skip-returning-known-proof-candidates-in-r1-root-only-unbounded-proof-verification.md)（置き換え済み）
- 2026年12月14日 [詰み探索の16バイト専用置換表を4連想・50ビット照合キー・14ビット世代管理とし、確定値の手数と14ビットの打ち切り残り手数を記録する](archive/use-a-four-way-16-byte-generational-mate-transposition-table-with-subtree-heights-and-14-bit-remaining-plies.md)（置き換え済み）
- 2026年12月15日 [詰み探索の検証器は確定値を持つ候補を手数の短い順に試し、反復規則R1の部分木再利用と、王手回避を優先した上界手順の集計を行う](archive/verify-mate-trees-in-height-order-and-collect-escaping-preferred-upper-bound-lines-with-r1-subtree-reuse.md)（置き換え済み）
- 2026年12月16日 [開始局面からの着手履歴を持たない反復規則R1の不詰の検証では、上限の有無によらず現在の経路上の局面へ戻る着手を閉じ、上限つきの検証では確かめた下界を2世代の下界表に記録して再利用する](archive/close-back-edges-in-r1-root-only-disproof-verification-and-reuse-verified-lower-bounds-in-bounded-verification.md)（置き換え済み）
- 2026年12月16日 [詰み探索の16バイト専用置換表は、局面キーで決まる4連想の組に、詰みの上界と不詰の下界をまとめた確定スロットと、残り手数ごとの作業スロットを置く](archive/keep-mate-upper-and-lower-bounds-in-one-solved-slot-per-position-and-work-estimates-by-remaining-plies-in-a-four-way-16-byte-table.md)（置き換え済み）
- 2026年12月16日 [詰み探索の探索核は、反復キーをそのままハッシュ値に使う経路表に各局面の初回出現の深さを持たせ、節点の不詰が依存する閉路がその節点以下で閉じる場合に、反復への依存を解消して置換表へ保存する](archive/track-first-occurrence-depths-in-the-mate-core-path-table-and-store-disproofs-whose-cycles-close-at-or-below-the-node.md)（置き換え済み）
- 2026年12月16日 [最短の詰み手数・本手順の特定と余詰の検査は、局面ごとに上界と下界を持つ置換表を引く上限つきdf-pn、検証済みの上界の受け渡し、および検証器による1手ずつの手順復元で行う](archive/determine-shortest-mate-and-cooks-with-bounded-df-pn-over-per-position-bounds-verified-upper-bound-handoff-and-stepwise-restoration.md)（置き換え済み）
- 2026年12月20日 [詰み探索の16バイト専用置換表は、局面ごとに確定スロット1つと、残り手数によらず共有する作業スロット1つを置く](keep-mate-bounds-in-one-solved-slot-and-share-one-work-estimate-per-position-in-a-four-way-16-byte-table.md)
- 2026年12月20日 [最短の詰み手数の下界を、別の王手ごとの逃れの集合では証明しない](do-not-prove-shortest-mates-by-defence-sets-for-each-alternative-check.md)
- 2026年12月20日 [詰み探索は、王駒を取れる駒の根拠を応手のあいだで使い回し、局面と審判を進めて戻し、記録表は圧縮しない](archive/reuse-the-royal-capture-witness-and-undo-moves-in-the-mate-solver-and-keep-reuse-records-uncompressed.md)（置き換え済み）
- 2026年12月22日 [長編の最短手数の分岐ごとの証明は、証明書を残す製品の外の道具で行い、製品の詰み探索には入れない](keep-per-branch-shortest-mate-certificates-in-a-tool-outside-the-product.md)
- 2026年12月23日 [詰み探索の検証器は確定値を持つ候補を手数の短い順に試し、置換表の16分の3の記録表による反復規則R1の部分木再利用と、王手回避を優先した上界手順の集計を行う](archive/verify-mate-trees-in-height-order-with-three-sixteenths-r1-subtree-reuse-and-escaping-preferred-upper-bound-lines.md)（置き換え済み）
- 2026年12月23日 [開始局面からの着手履歴を持たない反復規則R1の不詰の検証では、上限の有無によらず現在の経路上の局面へ戻る着手を閉じ、上限つきの検証では確かめた下界を置換表の8分の1の2面下界表に記録して再利用する](archive/close-back-edges-in-r1-root-only-disproof-verification-and-reuse-verified-lower-bounds-in-a-one-eighth-two-face-table.md)（置き換え済み）
- 2026年12月23日 [詰み探索では探索木を変えるdf-pnの派生手法、確定スロットの高さ置換、および王手専用生成を採らない](archive/do-not-adopt-tree-altering-df-pn-variants-solved-slot-height-replacement-or-check-only-attack-generation.md)（置き換え済み）
- 2026年12月23日 [詰み探索の攻め方の節点展開では王駒の依存範囲で絞った王手専用生成を使い、探索木を変えるdf-pnの派生手法と確定スロットの高さ置換は採らない](generate-checking-moves-by-royal-dependency-filter-and-reject-tree-altering-df-pn-variants.md)
- 2026年12月24日 [詰み検証の攻め方フレームは全王駒捕獲手があればその最初の1手だけを候補にし、その高さ1の局面を置換表の16分の3の記録表に登録しない](archive/verify-mate-trees-in-height-order-with-one-move-immediate-capture-frames-and-three-sixteenths-r1-subtree-reuse-that-skips-immediate-captures.md)（置き換え済み）
- 2026年12月24日 [反復規則R1の上限つき不詰の検証は、元の開始局面に履歴がなく照会の根までの局面がすべて相異なるとき、検証中の経路へ戻る着手を閉じ、確かめた下界を最短手数の確定から余詰の検査まで共有する](archive/close-back-edges-in-distinct-history-r1-bounded-disproof-verification-and-share-verified-lower-bounds-across-shortest-restoration-and-cook-stages.md)（置き換え済み）
- 2026年12月24日 [最短の詰み手数・本手順の特定と余詰の検査は、局面ごとに上界と下界を持つ置換表を引く上限つきdf-pn、検証済みの上界の受け渡し、工程をまたいで共有する検証済みの下界、および検証済みの記録からの手順復元で行う](archive/determine-shortest-mate-and-cooks-with-bounded-df-pn-verified-upper-bound-handoff-stepwise-restoration-and-lower-bounds-shared-across-stages.md)（置き換え済み）
- 2026年12月24日 [詰み探索の本手順と余詰手順の復元では、受け方の応手を上限つき不詰の検証が記録した列から、攻め方の手を直近の詰み検証の記録表と上界手順から受け取る](archive/restore-principal-mate-lines-from-recorded-defending-replies-and-attacking-moves-of-the-latest-proof-verification.md)（置き換え済み）
- 2026年12月24日 [詰み探索は、王駒を取れる駒の根拠を探索核の展開と検証器への候補の案内の両方で使い回し、局面と審判を進めて戻し、記録表は圧縮しない](reuse-the-royal-capture-witness-in-the-mate-core-and-in-verifier-advice-undo-moves-and-keep-reuse-records-uncompressed.md)
- 2026年12月25日 [詰み探索は、問題図以降の同一局面の再出現を、対局の審判を内側に持つ詰み探索用の審判で攻め方の失敗と裁定する](adjudicate-recurrence-since-the-diagram-as-the-attackers-failure-in-a-mate-search-referee-wrapping-the-game.md)
- 2026年12月25日 [詰み探索の公開APIは、対局の`Game`ではなく、問題図の局面と、反復規則を持たない詰み探索用の規則を受け取る](take-the-diagram-position-and-mate-rules-without-a-repetition-rule-in-the-mate-search-api.md)
- 2026年12月25日 [詰み探索の探索核は、受け方の王駒が1枚または2枚の局面を対象に、子へ渡す閾値に余裕を持たせたdf-pnを行い、経路上の局面を再現する攻め方の手を候補から除く](archive/solve-check-only-mates-up-to-two-defending-royals-by-df-pn-with-threshold-margins-excluding-attacking-moves-that-return-along-the-path.md)（置き換え済み）
- 2026年12月25日 [詰み探索の探索核は、問題図を深さ0とする経路表で戻り先の深さを求め、節点の不詰が依存する経路上の局面への復帰がその節点以下で閉じる場合に、その依存を解消して置換表へ保存する](track-diagram-relative-depths-in-the-mate-core-path-table-and-store-disproofs-whose-returns-close-at-or-below-the-node.md)
- 2026年12月25日 [不詰の検証では、既出局面へ戻る着手を戻り先の深さつきの通過とし、節点より浅い局面への復帰に依存しない下界だけを登録して、最短手数の確定から余詰の検査まで共有する](pass-returning-moves-in-mate-disproof-verification-and-share-verified-lower-bounds-that-do-not-depend-on-shallower-returns-across-stages.md)
- 2026年12月25日 [詰み検証は候補を手数の短い順に試し、全王駒捕獲手のある攻め方フレームはその最初の1手だけを候補にし、置換表の16分の3の容量の記録表からは、局面の完全な一致と残り手数だけを条件に部分木を再利用する](verify-mate-trees-in-height-order-with-one-move-immediate-capture-frames-and-three-sixteenths-subtree-reuse-by-exact-position-and-remaining-plies.md)
- 2026年12月25日 [詰み探索の本手順と余詰手順の復元では、受け方の応手を上限つき不詰の検証が記録した列から受け取り、攻め方の手を、反復規則と履歴の条件なしに、直近の詰み検証の記録表と上界手順から得る](restore-principal-mate-lines-from-recorded-defending-replies-and-the-records-of-the-latest-proof-verification.md)
- 2026年12月25日 [最短の詰み手数と本手順の特定、および余詰の検査は、上限つきdf-pn、検証済みの上界の受け渡し、工程をまたいで共有する下界、および記録からの手順復元で行い、既出局面への復帰を攻め方の失敗として扱う](archive/determine-shortest-mate-and-cooks-with-bounded-df-pn-verified-upper-bound-handoff-stepwise-restoration-and-shared-lower-bounds-under-recurrence-as-the-attackers-failure.md)（置き換え済み）
- 2026年12月27日 [詰み探索は`native`に依存しない上限8,192手の反復深さ優先の公開APIとして提供し、スレッド駆動と単一スレッドの双方で`isready`を必須としたうえで、検討を含む探索目標と王手の条件を選べるUSIの`go mate`を公開する](expose-iterative-mate-search-up-to-8192-plies-with-examination-across-native-and-wasm-usi-behind-isready.md)
- 2026年12月27日 [詰み探索の探索核は、受け方の王駒が1枚または2枚の局面を対象に、閾値に余裕を持たせたdf-pnを行い、攻め方の戻り手を除き、王手の範囲を詰み探索の規則で選ぶ](solve-check-only-mates-up-to-two-defending-royals-by-df-pn-with-threshold-margins-excluding-returning-attacks-under-a-selectable-check-condition.md)
- 2026年12月27日 [最短の詰みの検討は、最善手順のグラフを展開して、別の手を本手順への合流の有無で分類し、詰上がりの図で本手順を選ぶ](examine-a-shortest-mate-by-expanding-the-best-line-graph-classifying-alternatives-by-merging-and-selecting-the-main-line-by-the-finishing-position.md)

### 評価関数と教師データ

NNUE、PST、およびFMの構造と推論、学習器と損失関数、教師データの生成と保存形式、ならびに評価ネットの配布に関する判断を置く。

- 2026年8月26日 [教師値の探索は深さではなくノード数で打ち切る](use-fixed-node-searches-for-teacher-values.md)
- 2026年8月26日 [評価関数に王と2駒の組の表（KPP）を使わない](omit-kpp-tables-from-evaluation.md)
- 2026年8月26日 [詰み帯、捕獲または成りの最善手、および対局内の再出現の局面を教師データに記録しない](archive/exclude-mate-tactical-and-repeated-positions-from-teacher-data.md)（置き換え済み）
- 2026年8月29日 [教師データの自己対局にランダム着手を注入しない](skip-random-move-injection-in-teacher-games.md)
- 2026年9月8日 [探索用駒価値は学習PSTから導いた値に固定する](archive/derive-search-piece-values-from-the-learned-pst.md)（置き換え済み）
- 2026年9月8日 [線形の評価の2組の重みを盤上総駒数で補間する](interpolate-the-linear-path-by-total-piece-count.md)
- 2026年9月14日 [学習する評価関数の出力Kを初期値の重みファイルの値に固定し、データから推定し直さない](archive/fix-the-output-k-of-trained-weights.md)（置き換え済み）
- 2026年9月14日 [教師データの自己対局の手数上限を4,000手にする](cap-teacher-games-at-4000-plies.md)
- 2026年9月14日 [駒除去差分の符号を保たせる片側絶対値の補助損失を学習に加える](penalize-wrong-signed-piece-removal-differences.md)
- 2026年9月23日 [升ごとの利き数の表を差分更新で持たず、利きに基づく評価特徴を入れない](omit-the-incremental-attack-count-table.md)
- 2026年9月23日 [教師の探索値を同じ対局の将来の探索値の幾何加重平均に置き換える](use-lookahead-teacher-values.md)
- 2026年9月23日 [教師データを来歴ファイルで分類し、MNSDの形式は変えない](archive/classify-teacher-data-by-provenance-files.md)（置き換え済み）
- 2026年9月23日 [深い探索の付け直し、人間の棋譜の局面、および棋譜から始めた自己対局を教師に加えない](keep-deep-rescoring-and-human-games-out-of-the-teacher.md)
- 2026年9月26日 [PST全体を学び直すときは、教師の混合比を0.75に保つ](keep-the-mixing-ratio-at-0-75-for-pst-retraining.md)
- 2026年9月26日 [探索中に静的評価を呼んだ局面を学習の局面に混ぜない](do-not-train-on-search-tree-positions.md)
- 2026年9月26日 [近傍の2駒の相対位置の表による評価の補正を実装しない](skip-relative-piece-pair-correction.md)
- 2026年9月30日 [静止探索の出力を回帰する学習と、捕獲局面を加える学習を採らない](do-not-regress-quiescence-search-outputs.md)
- 2026年10月1日 [PSTの学習に浅い探索の手の順位の損失を加えない](reject-move-rank-loss-in-pst-training.md)
- 2026年10月2日 [PSTに手作りの局所2駒表の補正項を加えない](reject-local-two-piece-correction-for-pst.md)
- 2026年10月12日 [NNUEの入力特徴集合に王の位置で条件付けないA型を使う](archive/use-p-type-input-features-for-the-nnue.md)（置き換え済み）
- 2026年10月12日 [NNUEの出力を、PSTを移した線形の経路と隠れ層のない直接内積の和にする](archive/compose-the-nnue-of-a-pst-path-and-a-direct-screlu-head.md)（置き換え済み）
- 2026年10月12日 [NNUEの学習器は第1層の勾配をホストで作る逆索引から固定の順で足し、アトミック加算を使わない](backpropagate-the-first-layer-through-a-reverse-index.md)
- 2026年10月12日 [NNUEの学習器をRustのホストとNVRTCで実行時にコンパイルするCUDA C++のカーネルで書く](write-trainer-kernels-in-cuda-cpp-via-nvrtc.md)
- 2026年10月12日 [NNUEは探索値だけの先読み教師と二値交差エントロピーで学ぶ](archive/train-the-nnue-on-search-value-lookahead-teachers.md)（置き換え済み）
- 2026年10月12日 [NNUEを入力特徴集合と出力部の型引数で組み立てる](archive/parameterize-the-nnue-by-feature-set-and-head-types.md)（置き換え済み）
- 2026年10月12日 [A型のNNUEは左右鏡映の対で第1層の重みを半幅だけ回して共有する](archive/share-p-type-mirror-weights-by-half-width-rotation.md)（置き換え済み）
- 2026年10月12日 [学習器のAdamWはPyTorchと同じバイアス補正つきの式にする](use-pytorch-adamw-with-bias-correction.md)
- 2026年10月12日 [探索が使う評価関数をNNUEの1つにし、PSTとFMのコードは比較用に残す](archive/use-nnue-as-the-only-search-evaluation.md)（置き換え済み）
- 2026年10月13日 [PST、FM、および同時学習の学習器はCPUで動かし、測定なしにGPUのカーネルを書かない](train-pst-and-fm-on-the-cpu.md)
- 2026年10月13日 [Pythonの学習器は一度だけ照合した後に撤去し、Rustの学習器だけを正とする](retire-the-python-trainer-after-a-one-time-cross-check.md)
- 2026年10月13日 [学習器は評価関数ごとに独立したパイプラインを持ち、データの読み込みと汎用の部品だけを共有する](split-training-pipelines-by-evaluation-function.md)
- 2026年10月13日 [教師データの由来をMNSDのレコードに置き、来歴ファイルと全体の検査和をやめる](archive/record-the-origin-in-mnsd-records.md)（置き換え済み）
- 2026年10月13日 [学習器のチェックポイントをNPZに置き、設定そのものを収めて比べる](store-trainer-checkpoints-as-npz.md)
- 2026年10月14日 [教師データを対局単位の連鎖で記録するMNSDの1形式にまとめる](archive/record-teacher-data-as-chained-games.md)（置き換え済み）
- 2026年10月14日 [教師データの着手を整列した合法手の番号で表し、方策を量子化した確率で持つ](index-moves-into-sorted-legal-moves-and-store-policies-as-probabilities.md)
- 2026年10月14日 [詰み帯、捕獲または成りの最善手、および対局内の再出現の局面を、除外の理由を付けて教師データに記録する](record-excluded-positions-with-a-reason.md)
- 2026年10月16日 [NNUEの学習率をcosine annealingで減らす](archive/anneal-the-nnue-learning-rate-with-a-cosine-schedule.md)（置き換え済み）
- 2026年10月16日 [勝率尺度を重みファイルの1定数とし、教師の勝率尺度は較正コマンドで求めて学習の引数で与える](archive/hold-cp-per-logit-in-the-weight-header-and-pass-the-teacher-scale-explicitly.md)（置き換え済み）
- 2026年10月16日 [NNUEの学習器から駒除去差分の補助損失を外し、書き出し時に符号反転の割合を記録する](drop-the-piece-removal-auxiliary-loss-from-the-nnue-trainer.md)
- 2026年10月16日 [隠れ層と位相補間の出力部は検証損失で基準を下回らなかったので採用せず、出力部のコードは汎用の層積みの設計へ引き継ぐ](archive/keep-the-direct-screlu-head-after-the-hidden-layer-candidates-did-not-lower-validation-loss.md)（置き換え済み）
- 2026年10月16日 [NNUEの学習は毎エポック訓練集合全体を一様に並べ替え、メモリに収まらないデータは実行専用の一時ファイルのbucketへ振り分ける](shuffle-the-whole-training-set-per-epoch-with-rao-sandelius-buckets.md)
- 2026年10月17日 [NNUEは先読みを使わない探索値だけの教師と二値交差エントロピーで学ぶ](archive/train-the-nnue-on-search-value-teachers-without-lookahead.md)（置き換え済み）
- 2026年10月17日 [NNUEの訓練集合は学習時にハッシュの剰余で間引き、前処理は間引く前の全体で行う](thin-the-nnue-training-set-at-training-time-by-hash.md)
- 2026年10月25日 [強くする手段に人間の棋譜を使わない](do-not-use-human-games-to-strengthen-the-engine.md)
- 2026年10月26日 [NNUEの出力を、探索用駒価値で初期化した線形の経路と隠れ層のない直接内積の和にする](archive/compose-the-nnue-of-a-piece-value-initialized-linear-path-and-a-direct-screlu-head.md)（置き換え済み）
- 2026年11月3日 [NNUEの線形の経路の序中盤の列を、学習後に対局結果へのロジスティック回帰で補正する](archive/correct-the-nnue-linear-path-by-regressing-on-game-outcomes.md)（置き換え済み）
- 2026年11月4日 [NNUEの教師局面を静止探索の末端へ置き換えない](do-not-replace-nnue-teacher-positions-with-qsearch-leaves.md)
- 2026年11月4日 [NNUEを、探索用駒価値で初期化した線形の経路と、要素積と2段の隠れ層を持つ非線形の経路で組み立てる](archive/compose-the-nnue-of-a-piece-value-initialized-linear-path-and-pairwise-products-with-two-hidden-layers.md)（置き換え済み）
- 2026年11月7日 [NNUEの線形の経路を、学習の後に対局結果で補正しない](archive/do-not-correct-the-nnue-linear-path-after-training.md)（置き換え済み）
- 2026年11月7日 [NNUEの線形の経路の学習率を0.03に保ち、第1層と同じ学習率にそろえない](archive/keep-the-nnue-linear-path-learning-rate-at-0-03.md)（置き換え済み）
- 2026年11月7日 [NNUEの世代反復では、各世代のネットをその世代の教師だけで学ぶ](train-each-nnue-generation-only-on-its-own-teachers.md)
- 2026年11月13日 [評価関数を学ぶための自己対局と、学んだネットの判定の対局を、規則セットlishogiで行う](play-self-play-and-judge-trained-networks-under-the-lishogi-rule-set.md)
- 2026年11月14日 [NNUEの教師ファイルは、対局数で決めた塊ごとに確定させ、全塊がそろったら1つのファイルへ組み直す](archive/commit-nnue-teacher-files-in-fixed-game-chunks-and-reassemble-them-into-one-file.md)（置き換え済み）
- 2026年11月14日 [NNUEの教師ファイルは、作業機の制御スクリプトが借りた1台に生成させ、止まったら回収済みの塊から別の機械で続ける](generate-teacher-files-on-one-rented-machine-and-continue-from-collected-chunks-on-another.md)
- 2026年11月14日 [NNUEの教師生成に使う機械は、vast.aiの中断可能インスタンスを、その時点の最低入札額で借りる](rent-interruptible-instances-at-the-minimum-bid-for-teacher-generation.md)
- 2026年11月14日 [NNUEの世代反復の1世代の教師を、局面数ではなく教師ファイルの本数で定め、70本とする](archive/size-each-nnue-generation-at-70-teacher-files.md)（置き換え済み）
- 2026年11月14日 [NNUEは64 superbatchを余弦の学習率の予定で学び、学び終えた最後のネットを書き出す](archive/train-the-nnue-for-64-superbatches-and-export-the-last-network.md)（置き換え済み）
- 2026年11月14日 [NNUEは先読みを使わない探索値だけの教師で、勝率の差の2乗を損失として学ぶ](train-the-nnue-on-search-value-teachers-with-the-squared-win-rate-difference.md)
- 2026年11月14日 [勝率尺度を重みファイルの1定数とし、NNUEの教師の探索値も既定ではその尺度で勝率へ換算する](archive/convert-nnue-teacher-values-with-the-network-win-rate-scale-by-default.md)（置き換え済み）
- 2026年11月14日 [NNUEの学習では、どのパラメータ群にも重み減衰を掛けない](apply-no-weight-decay-to-the-nnue.md)
- 2026年11月14日 [NNUEの教師の生成では、王手の局面を除き、評価値が傾いた開始局面を捨て、大差が続いた対局を評価値で裁定する](exclude-checks-screen-openings-and-adjudicate-decided-games-in-teacher-generation.md)
- 2026年11月15日 [NNUEの世代反復の第n世代の教師を、1億局面に相当する本数のn倍とし、世代を追って増やす](grow-each-nnue-generation-by-the-teacher-files-for-100-million-positions.md)
- 2026年11月15日 [NNUEは、1世代の教師の量に応じて64または80 superbatchを余弦の学習率の予定で学び、学び終えた最後のネットを書き出す](archive/train-the-nnue-for-64-or-80-superbatches-by-the-generation-volume-and-export-the-last-network.md)（置き換え済み）
- 2026年11月15日 [教師データと探索を行わない対局の記録を、対局単位の連鎖で記録するMNSDの1形式にまとめる](archive/record-teacher-data-and-unsearched-games-as-chained-games.md)（置き換え済み）
- 2026年11月17日 [探索が使う評価関数を、USIのオプションEvalFileで指定した外部のファイルのNNUEの1つにし、PSTとFMのコードは比較用に残す](archive/use-an-nnue-read-from-evalfile-as-the-only-search-evaluation.md)（置き換え済み）
- 2026年11月17日 [NNUEのネットを、読み込んだファイル全体のSHA-256で識別する](identify-nnue-networks-by-the-sha256-of-the-whole-file.md)
- 2026年11月17日 [NNUEの教師ファイルは、対局数で決めた塊ごとに確定させ、全塊がそろったら1つのファイルへ組み直し、再開ではネットのファイル全体のSHA-256も照合する](commit-nnue-teacher-files-in-fixed-game-chunks-and-check-the-network-file-on-resume.md)
- 2026年11月17日 [NNUEを入力特徴集合と出力部の型引数で組み立て、型の合わないネットのファイルは読み込みで拒否する](archive/parameterize-the-nnue-by-types-and-reject-mismatched-network-files-on-load.md)（置き換え済み）
- 2026年11月17日 [NNUEの世代反復では、線形の経路を学習の後に対局結果で補正せず、学習したネットをgitの外に置いてそのまま次の世代に使う](archive/use-each-trained-nnue-uncorrected-and-outside-git-for-the-next-generation.md)（置き換え済み）
- 2026年11月19日 [NNUEの入力特徴集合と構造を列挙型で表し、tataraの形式の重みのファイルの構造記述から構造を選ぶ](archive/represent-nnue-feature-sets-and-structures-as-enums-and-select-the-structure-from-the-tatara-file.md)（置き換え済み）
- 2026年11月19日 [NNUEの入力特徴集合にA型とHalfKP_vmを置き、HalfKP-hm-b8を削除する](provide-p-and-halfkp-vm-input-features-and-drop-halfkp-hm-b8.md)
- 2026年11月19日 [A型をtataraのLayerStackにPSQTを足した構造で、HalfKP_vmを256x2-32-32のSimpleで組み、量子化をtataraにそろえる](compose-p-as-a-tatara-layerstack-with-a-psqt-and-halfkp-vm-as-a-simple-network.md)
- 2026年11月19日 [A型のNNUEは左右鏡映の対で、第1層の重みを半幅だけ回して共有し、PSQTを同じ値にする](share-p-type-mirror-weights-in-the-first-layer-and-the-psqt.md)
- 2026年11月19日 [探索は、EvalFileで読んだNNUEだけを使い、その構造を読み込みのときに選んで、評価器の列挙型で着手ごとに分岐する](archive/search-with-an-evalfile-nnue-whose-structure-is-chosen-on-load.md)（置き換え済み）
- 2026年11月19日 [探索用駒価値はv0の駒割から作る固定の表とし、エンジンと学習器で共有する](take-search-piece-values-from-the-v0-material-table.md)
- 2026年11月19日 [NNUEの教師の勝率尺度K_tを学習器の必須の引数で渡し、ネットの出力の換算の尺度K_o＝8,128÷mと分ける](separate-the-nnue-teacher-win-rate-scale-from-the-output-scale.md)
- 2026年11月19日 [NNUEの学習器を、構造によらない学習ループと構造ごとの実装に分け、構造ごとのサブコマンドで呼ぶ](split-the-nnue-trainer-into-a-shared-loop-and-structure-backends.md)
- 2026年11月19日 [NNUEの世代反復では、学習したネットをgitの外に置いてそのまま次の世代の教師の生成に使い、学習の後に補正しない](use-each-trained-nnue-outside-git-for-the-next-generation.md)
- 2026年11月19日 [NNUEの学習期間は未学習対局での検証損失から選ぶ](archive/select-the-nnue-checkpoint-on-held-out-games.md)（置き換え済み）
- 2026年11月21日 [評価ネットをエンジンの版数から分離し、Hugging Face Hubのモデルリポジトリへ置く](archive/host-evaluation-networks-on-hugging-face-hub.md)（置き換え済み）
- 2026年11月23日 [NNUEの学習は、エポックの最後に残る1バッチ未満の局面を、そのエポックでは学ばない](drop-the-tail-batch-of-each-nnue-training-epoch.md)
- 2026年11月23日 [NNUEは約4エポックの学習の終わりまでに学習率を余弦減衰で下げきり、最後のネットを書き出して、検証損失は見張りに使う](train-the-nnue-for-four-epochs-decaying-the-learning-rate-to-the-end-and-export-the-last-network.md)
- 2026年11月25日 [評価ネットをHugging Face Hubのモデルリポジトリへ置き、NNUEの公開名にやねうら王に倣った構造名を入れる](host-evaluation-networks-on-hugging-face-hub-and-name-them-by-structure.md)
- 2026年11月25日 [王の位置で条件付けない入力特徴集合の名前をP型からA型へ改め、重みファイルの構造記述の名前も`A`にする](rename-the-p-type-input-features-to-a.md)
- 2026年11月25日 [評価ネットの重みをCC BY 4.0で配布する](license-evaluation-networks-under-cc-by-4-0.md)
- 2026年11月27日 [HalfKP_vmの第1層の全再計算を、探索ごとに作るFinny tablesで置き換えない](do-not-replace-half-kp-vm-refreshes-with-per-search-finny-tables.md)
- 2026年11月27日 [A型のNNUEの後段を16ビットのレーンで計算し、SIMD命令は自動ベクトル化だけで得る](compute-the-layerstack-dense-stage-in-16-bit-lanes-through-autovectorization.md)
- 2026年11月29日 [NNUEの学習器は、学習と検証のバッチを常駐のワーカーで番号の剰余により分担して組み、番号順に受け取る](build-nnue-training-batches-with-resident-ordered-workers.md)
- 2026年11月29日 [Simpleの学習では、更新しても値の変わらない第1層の行のAdamWと、書かなかった行の勾配の消去を省く](skip-unchanged-simple-first-layer-rows-in-adamw-and-gradient-clearing.md)
- 2026年11月29日 [LayerStackのAdamWは、ホストで丸めた単精度の定数を使い、要素ごとに単精度で計算する](compute-the-layerstack-adamw-in-single-precision.md)
- 2026年11月29日 [Simpleの第1層の勾配の集約は、出現を4等分した範囲の中を単精度で足し、範囲どうしを倍精度でまとめる](sum-simple-sparse-gradient-ranges-in-single-precision.md)
- 2026年11月29日 [探索はEvalFileで読んだNNUEを使い、ブラウザ向けのローカルセッションに限って埋め込みのPST＋FMを選べるようにする](search-with-an-evalfile-nnue-and-allow-the-embedded-pst-and-fm-only-in-the-browser-session.md)
- 2026年12月4日 [NNUEの教師の生成では、記録しない手を少ないノード数で指して対局を増やす方式を標準にしない](do-not-play-unrecorded-teacher-moves-with-cheap-searches.md)
- 2026年12月5日 [NNUEの教師の生成では、3つの処理を外した教師との比較の後も、王手の局面の除外、開始局面の選別、および評価値による打ち切りを続ける](keep-the-three-teacher-generation-filters-after-the-comparison-without-them.md)
- 2026年12月10日 [A型のNNUEの学習では、Kullback-Leibler情報量と広い教師勝率尺度の比較の後も、勝率差の2乗損失と出力除数m＝round(8,128÷K_t)を続ける](keep-squared-win-rate-loss-and-coupled-fv-scale-for-layerstack.md)
- 2026年12月10日 [A型のLayerStackにQuarterPairwiseと補間なしの駒数4区分を導入しない](reject-quarter-pairwise-and-uninterpolated-piece-count-buckets-in-layerstack.md)
- 2026年12月12日 [教師データと探索を行わない対局の記録を対局単位の連鎖のMNSDにまとめ、MNSDとMNPTのヘッダには規則セットを5バイトの二進表現で記録する](record-rule-sets-as-five-binary-bytes-in-chained-game-mnsd-and-mnpt.md)
- 2026年12月13日 [NNUEの構造を読み込み時に選び、推論用にA型の直接出力を認める](select-the-nnue-head-on-load-and-allow-direct-screlu-for-inference.md)
- 2026年12月13日 [通常対局と探索の性能比較に使う標準の重みをA型の補正版に替える](archive/use-the-selected-direct-network-for-play-and-search-comparisons.md)（置き換え済み）
- 2026年12月18日 [通常対局と探索の性能比較に、未成の龍馬の補正量を全升でそろえた重みを使う](use-the-uniform-dragon-horse-adjustment-for-play-and-search-comparisons.md)
- 2026年12月18日 [A型NNUEの駒位置表の補正量は、重みごとに自己対局の結果から求める](fit-piece-square-corrections-separately-for-each-network.md)

### AlphaZero型探索と深層強化学習

方策と価値を用いる対局用のモンテカルロ木探索（PV-MCTS）、ONNX RuntimeとTensorRTによる推論、ニューラルネットワークの入出力と構造、および自己対局とネットワークの学習に関する判断を置く。

- 2026年10月14日 [AlphaZero型探索の自己対局は1,000手で打ち切り、打ち切った対局を学習データから除く](archive/discard-zero-self-play-games-that-reach-1000-plies.md)（置き換え済み）
- 2026年10月26日 [AlphaZero型探索のネットはPyTorchで学習し、ONNXへ出力してminaseで推論する](train-the-zero-network-in-pytorch-and-export-it-as-onnx.md)
- 2026年10月27日 [AlphaZero型探索のGPUはColab機を公式CLIで借り、状態は作業機のNASにだけ置く](rent-colab-gpus-through-the-cli-and-keep-state-on-the-nas.md)
- 2026年10月27日 [AlphaZero型探索の実行環境は、独自のコンテナイメージを作らず、同じロックファイルと固定した版を用いてすべての機械へ導入する](archive/install-the-zero-toolchain-from-one-lock-on-every-machine.md)（置き換え済み）
- 2026年10月27日 [AlphaZero型探索のサブタスクは統合ブランチに集めず、1本ずつmasterへマージする](merge-alphazero-subtasks-into-master-one-by-one.md)
- 2026年10月27日 [AlphaZero型探索のネットの入力は、手番側から見た盤の95面とし、履歴、利き、および左右反転による水増しを入れない](archive/encode-zero-network-inputs-as-95-planes-from-the-side-to-move.md)（置き換え済み）
- 2026年10月27日 [AlphaZero型探索のネットの方策は、移動元の升ごとに249種類の移動を割り当てた35,856要素で表す](encode-the-zero-policy-as-249-planes-per-from-square.md)
- 2026年10月27日 [AlphaZero型探索のネットの価値は手番側の勝率1つとし、引き分けを0.5として学習する](predict-a-single-win-probability-in-the-zero-network.md)
- 2026年10月27日 [AlphaZero型探索のネットは、大域プーリングを入れたResNetとし、10ブロック128チャネルから始める](archive/start-the-zero-network-as-a-10-block-128-channel-resnet-with-global-pooling.md)（置き換え済み）
- 2026年10月27日 [AlphaZero型探索のネットの推論は、ortクレートのload-dynamicでONNX Runtimeを実行時に読み込み、既定ではTensorRTのFP16で行う](run-zero-network-inference-through-ort-load-dynamic.md)
- 2026年10月27日 [TensorRTのエンジンのキャッシュは、ネットの検査和、GPUの機種名とメモリ容量、および最大バッチで分けたディレクトリに置く](key-tensorrt-engine-caches-by-network-checksum-gpu-and-max-batch.md)
- 2026年10月27日 [AlphaZero型探索のネットは起動引数`--nn-model`のファイルで指定し、到達の判定に使うネットだけを埋め込む](archive/select-zero-networks-by-startup-argument-and-embed-only-the-judged-one.md)（置き換え済み）
- 2026年10月27日 [AlphaZero型探索の強化学習の自己対局は、Gumbel AlphaZeroの探索をmctxの既定値で行う](archive/use-gumbel-alphazero-for-zero-self-play-search.md)（置き換え済み）
- 2026年10月27日 [MCTSの対局の探索は、dlshogiの式のPUCTと仮想損失によるバッチ評価で行い、時間配分はαβ探索と同じ式を使う](archive/search-mcts-games-by-puct-with-virtual-loss-batches.md)（置き換え済み）
- 2026年10月27日 [MCTSは反復をαβ探索と同じ規則で扱い、引き分けの値は対局でだけcpから勝率へ換算する](archive/score-repetition-in-mcts-by-the-alpha-beta-rules.md)（置き換え済み）
- 2026年10月27日 [AlphaZero型探索の自己対局生成器は、多数の局の探索木から葉を1つずつ集めて推論をまとめ、各局はSequential Halvingが最後に残した手を指す](archive/batch-zero-self-play-leaves-across-many-games.md)（置き換え済み）
- 2026年10月27日 [AlphaZero型探索の自己対局は、選んだ手の勝率が1%を下回った側を投了させ、誤った投了の割合を較正してから有効にする](archive/resign-zero-self-play-games-below-one-percent-after-calibration.md)（置き換え済み）
- 2026年10月27日 [AlphaZero型探索の自己対局は、対局数で決めた塊ごとに確定させ、同じ出力先で起動し直すと欠けた塊だけを生成する](archive/commit-zero-self-play-cycles-in-fixed-game-chunks.md)（置き換え済み）
- 2026年10月27日 [AlphaZero型探索の学習器は、MNSDをRustの拡張モジュールで読み、入力の95面と方策の目標はPythonでバッチごとに作る](archive/read-mnsd-into-the-zero-trainer-through-a-rust-extension.md)（置き換え済み）
- 2026年10月27日 [AlphaZero型探索の学習器は、価値を対局結果と根の価値の混合で、方策を全出力の交差エントロピーで学習し、対局結果だけに対する検証損失を監視する](archive/train-the-zero-value-on-mixed-results-and-root-values.md)（置き換え済み）
- 2026年10月27日 [AlphaZero型探索の学習は、シードで固定した順列と完了した更新の回数で再開し、チェックポイント、ONNX、および集計を原子的に確定させる](archive/resume-zero-training-from-the-update-count-over-a-seeded-permutation.md)（置き換え済み）
- 2026年10月28日 [AlphaZero型探索のネットのTensorRTのFP16の出力は、logitではなく合法手の確率と価値で照合する](archive/compare-fp16-zero-network-outputs-on-legal-move-probabilities.md)（置き換え済み）
- 2026年10月28日 [MCTSは新しい節点を審判層の裁定で終局させてから反復の近似を適用し、引き分けの勝率を由来を問わず同じ値にする](archive/adjudicate-mcts-leaves-by-the-referee-before-the-repetition-approximation.md)（置き換え済み）
- 2026年10月28日 [AlphaZero型探索の学習器は、常に不可能な方策のラベルを損失の正規化から除き、価値を対局結果と根の価値の混合で学び、最終の重みで訓練集合の標本と検証集合を同じ条件で診断する](mask-impossible-policy-labels-and-diagnose-the-zero-trainer-on-final-weights.md)
- 2026年10月28日 [AlphaZero型探索の自己対局は、選んだ手の勝率が1%を下回った側を投了させ、誤った投了の割合の片側95%上限が5%以下と確かめてから有効にする](archive/resign-zero-self-play-games-below-one-percent-after-bounding-false-resignations.md)（置き換え済み）
- 2026年10月29日 [AlphaZero型探索のネットのTensorRTのFP16の出力は、合法手の確率を1×10⁻²、価値を5×10⁻²で照合する](archive/compare-fp16-zero-network-values-within-five-hundredths.md)（置き換え済み）
- 2026年10月29日 [AlphaZero型探索の学習は、パラメータ数の10倍の局面を持つ直近のサイクルをリプレイバッファとし、そのサイクルの生成量だけを一様に抽出して学ぶ](archive/sample-zero-training-positions-from-a-replay-buffer-of-ten-times-the-parameter-count.md)（置き換え済み）
- 2026年10月29日 [AlphaZero型探索の学習は、方策の損失を局面ごとの合法手だけで正規化せず、常に不可能なラベルの定数マスクにとどめる](keep-the-constant-policy-label-mask-without-per-position-legal-masks.md)
- 2026年10月30日 [AlphaZero型探索の自己対局には、重みの移動平均ではなく平均でない重みのネットを使う](archive/keep-generating-zero-self-play-with-the-raw-weights-instead-of-the-ema.md)（置き換え済み）
- 2026年10月31日 [AlphaZero型探索の強化学習の自己対局は、Gumbel AlphaZeroの探索をQの尺度1.0で行い、指す手のGumbel乱数にだけ手数で減る倍率を掛ける](archive/use-gumbel-alphazero-with-a-unit-q-scale-and-a-decaying-final-move-temperature.md)（置き換え済み）
- 2026年10月31日 [AlphaZero型探索の自己対局は、手番の25%だけを通常の回数で探索して方策を記録し、残りの手番は4分の1の回数で探索して指した手と価値だけを記録する](archive/randomize-zero-self-play-playout-caps-and-learn-the-policy-only-from-full-searches.md)（置き換え済み）
- 2026年10月31日 [AlphaZero型探索の自己対局は、着手の後に王手限定の3手以内の勝ちがあれば、その側の勝ちとして打ち切る](archive/stop-zero-self-play-at-check-only-wins-within-three-plies.md)（置き換え済み）
- 2026年10月31日 [AlphaZero型探索のネットの入力は、手番側から見た盤の95面に駒種ごとの利きと利き数の64面を足した159面とし、履歴と左右反転による水増しを入れない](encode-zero-network-inputs-as-159-planes-with-pseudo-control-from-the-side-to-move.md)
- 2026年10月31日 [AlphaZero型探索のネットは、大域プーリングを入れたResNetとし、10ブロック128チャネルと32チャネルの価値ヘッドから始め、学習用の補助ヘッドを持たせる](archive/start-the-zero-network-as-a-10-block-128-channel-resnet-with-global-pooling-and-a-32-channel-value-head.md)（置き換え済み）
- 2026年10月31日 [AlphaZero型探索の学習器は、主の方策と価値に、KataGoの既定の重みで短期の価値、相手の次の手、およびソフト方策の補助目標を足して学ぶ](archive/train-the-zero-network-on-katago-auxiliary-targets.md)（置き換え済み）
- 2026年10月31日 [AlphaZero型探索の学習器は、MNSDをRustの拡張モジュールで読み、利きの面と対局全体から決まる教師を拡張モジュールで作り、駒の面と方策のラベルはPythonでバッチごとに作る](archive/read-mnsd-into-the-zero-trainer-and-build-control-planes-and-replay-targets-in-a-rust-extension.md)（置き換え済み）
- 2026年10月31日 [AlphaZero型探索の学習は、パラメータ数の10倍の局面を持つ直近のサイクルをリプレイバッファとし、そのサイクルの生成量の4倍の標本をリプレイバッファから一様に抽出して学ぶ](archive/sample-each-new-zero-training-position-four-times-from-a-replay-buffer-of-ten-times-the-parameter-count.md)（置き換え済み）
- 2026年10月31日 [AlphaZero型探索の学習率は、ランダム初期化から200万標本の間は線形に上げ、各サイクルの中ではcosine annealingで下げる](archive/warm-up-the-zero-learning-rate-over-two-million-samples-and-anneal-it-within-each-cycle.md)（置き換え済み）
- 2026年10月31日 [AlphaZero型探索の自己対局は、対局数で決めた塊ごとに確定させ、訓練局面数が目標に届いた最初の塊まででサイクルを締める](archive/commit-zero-self-play-in-fixed-game-chunks-up-to-the-first-prefix-reaching-the-target-positions.md)（置き換え済み）
- 2026年11月1日 [AlphaZero型探索の自己対局は3,000手で打ち切り、打ち切った対局を学習データから除く](archive/discard-zero-self-play-games-that-reach-3000-plies.md)（置き換え済み）
- 2026年11月1日 [AlphaZero型探索の学習は、サイクル3以後でパラメータ数の10倍の局面を持つ直近のサイクルをリプレイバッファとし、そのサイクルの生成量の4倍の標本をリプレイバッファから一様に抽出して学ぶ](archive/sample-four-times-from-a-zero-replay-buffer-of-ten-times-the-parameter-count-from-cycle-3.md)（置き換え済み）
- 2026年11月2日 [AlphaZero型探索の学習率は、ランダム初期化から200万標本の間は線形に上げ、各サイクルの中ではcosine annealingで下げ、一定の学習率とは比べない](archive/warm-up-the-zero-learning-rate-and-anneal-it-within-each-cycle-without-comparing-a-constant-rate.md)（置き換え済み）
- 2026年11月2日 [AlphaZero型探索の学習器は重みの移動平均を持たず、自己対局と進捗測定には学習の最後の重みのネットを使う](do-not-keep-a-moving-average-of-the-zero-network-weights.md)
- 2026年11月2日 [AlphaZero型探索の自己対局は、着手の後に王手限定の3手以内の勝ちがあれば、その側の勝ちとして打ち切り、判定は探索のモジュールに置く](stop-zero-self-play-at-check-only-wins-within-three-plies-found-under-the-search-module.md)
- 2026年11月2日 [役目を終えたAlphaZero型探索の測定用の道具を削除し、1サイクルの見積もりは実際に1サイクル回して行う](delete-finished-zero-measurement-tools-and-estimate-cycles-by-running-one.md)
- 2026年11月8日 [MCTSは、新しい節点の手番側が相手の最後の王駒を取れるなら、反復の近似より前に1手の勝ちに確定させる](prove-mcts-nodes-whose-side-to-move-can-capture-the-last-royal.md)
- 2026年11月9日 [対局用MCTSは、ネットの方策のlogitを温度1.4で割ってからPUCTの事前確率を作る](divide-mcts-policy-logits-by-a-temperature-of-1-4.md)
- 2026年11月9日 [AlphaZero型探索のネットは、大域プーリングを入れたResNetとし、最初から20ブロック256チャネルと32チャネルの価値ヘッドで学習し、学習用の補助ヘッドを持たせる](archive/start-the-zero-network-as-a-20-block-256-channel-resnet-with-global-pooling-and-a-32-channel-value-head.md)（置き換え済み）
- 2026年11月10日 [AlphaZero型探索の学習は、訓練局面の合計がパラメータ数の10倍に届くまでの直近のサイクルをリプレイバッファとし、最古のサイクルをサイクル13までの学習では1、サイクル14からの学習では3として、生成量の4倍の標本を一様に抽出して学ぶ](archive/sample-four-times-from-a-zero-replay-buffer-of-ten-times-the-parameter-count-from-cycle-3-after-cycle-13.md)（置き換え済み）
- 2026年11月10日 [AlphaZero型探索の自己対局の開始局面として、歩兵と仲人を動かさず、1〜3段目の駒を段の中で並べ替え、2枚の角行を偶奇の異なるマスに置き、後手を点対称に置いた初期配置を選べるようにする](shuffle-the-first-three-ranks-within-each-rank-for-zero-self-play-start-positions.md)
- 2026年11月10日 [AlphaZero型探索の実行器は、系列の基本シードの加算値を必須の引数で受け取り、2回目の学習には3×10⁸を与える](archive/take-the-zero-series-seed-offset-as-a-required-runner-argument.md)（置き換え済み）
- 2026年11月10日 [AlphaZero型探索の自己対局は、1つのプロセスの中でスレッドtの推論器をGPU t mod Nに置き、同じ機種のGPUだけの機械で動かす](spread-zero-self-play-threads-over-identical-gpus-in-one-process.md)
- 2026年11月10日 [AlphaZero型探索の学習は、Lightning FabricのDDPで、GPUの枚数によらず全体のバッチ1,024をミクロバッチ256の勾配累積で学び、BatchNormの移動統計を最初のミクロバッチだけで更新する](archive/train-zero-cycles-with-fabric-ddp-over-a-fixed-global-batch-of-1024.md)（置き換え済み）
- 2026年11月10日 [AlphaZero型探索の学習は、シードで固定した抽出の列を全体のバッチで切った更新の回数で再開し、端数の局面を使わず、GPU 0のプロセスだけが原子的に確定させる](resume-zero-training-from-the-count-of-full-global-batches-over-a-seeded-sample-sequence.md)
- 2026年11月10日 [AlphaZero型探索の学習率は、全体のバッチ1,024に対して基準を0.04とし、ランダム初期化から200万標本の間は線形に上げ、各サイクルの中ではcosine annealingで下げる](archive/warm-up-the-zero-learning-rate-from-a-base-of-0-04-for-a-global-batch-of-1024.md)（置き換え済み）
- 2026年11月10日 [AlphaZero型探索の学習は、学習の順伝播をDDPの内側でtorch.compileし、Inductorのemulate_precision_castsとdeterministicを有効にする](compile-the-zero-training-forward-inside-ddp-with-eager-rounding-and-deterministic-inductor-kernels.md)
- 2026年11月10日 [AlphaZero型探索の実行器はvast.aiの機械にも対応して残高を照会せずに終了期限でサイクルを始め、起動スクリプトは最後の受け取りを照合してから機械を削除する](run-zero-cycles-on-vast-ai-until-the-deadline-and-delete-the-machine-after-a-verified-final-fetch.md)
- 2026年11月10日 [AlphaZero型探索の推論は、ortのrc.13のまま、ONNX Runtime 1.31.1の実行時ライブラリを読み込む](load-onnx-runtime-1-31-1-through-ort-rc13-for-zero-inference.md)
- 2026年11月11日 [AlphaZero型探索のネットの推論は、入力をuint8で送り、方策を取り得る16,108ラベルのFP16で受け取り、出力を呼び出しごとにピン留めメモリへ結び付ける](exchange-zero-inference-tensors-as-uint8-inputs-and-packed-fp16-policies-in-pinned-memory.md)
- 2026年11月11日 [AlphaZero型探索の推論は、ortのrc.15を使い、ONNX Runtimeの環境をプロセスの終了まで保持する](hold-the-onnx-runtime-environment-until-process-exit-through-ort-rc15.md)
- 2026年11月12日 [AlphaZero型探索のネットはUSIのオプション`NnModel`のファイルで指定し、`isready`で読み込む](select-zero-networks-by-the-usi-option-nnmodel.md)
- 2026年11月13日 [AlphaZero型探索の実行環境は、借りる機械では導入スクリプトで導入し、作業機の開発用のコンテナは同じスクリプトから作る](install-the-zero-toolchain-with-setup-sh-on-rented-machines-and-build-the-workstation-image-from-it.md)
- 2026年11月13日 [対局用MCTSは、成りの保留をネットの入力に入れないまま、全部の規則コードで探索する](search-all-rule-codes-in-mcts-without-encoding-deferred-promotion.md)
- 2026年11月14日 [AlphaZero型探索のネットの強さは、コミットを固定したαβ探索との対局を主に、深さ3のHaChuとの対局を副に測る](measure-zero-networks-against-a-pinned-alphabeta-search-first-and-depth-3-hachu-second.md)
- 2026年11月15日 [AlphaZero型探索のネットを、lishogiの人間同士の棋譜から選んだ固定の検証用データで診断し、採否には使わない](diagnose-zero-networks-on-fixed-lishogi-human-games.md)
- 2026年11月15日 [AlphaZero型探索のネットは、AlphaZeroの残差ブロックを20個並べた256チャネルのResNetとし、方策ヘッドは3×3畳み込み2層、価値ヘッドは1チャネルの1×1畳み込みと全結合256とする](shape-the-zero-network-as-the-alphazero-resnet-with-a-two-layer-policy-head-and-a-one-channel-value-head.md)
- 2026年11月15日 [AlphaZero型探索の学習器は、方策と価値の損失を重み1で足して学び、補助目標を持たない](train-the-zero-network-on-the-policy-and-value-losses-without-auxiliary-targets.md)
- 2026年11月15日 [AlphaZero型探索の学習器は、MNSDをRustの拡張モジュールで読み、利きの面を拡張モジュールで作り、駒の面と方策のラベルはPythonでバッチごとに作る](archive/read-mnsd-into-the-zero-trainer-and-build-control-planes-in-a-rust-extension.md)（置き換え済み）
- 2026年11月15日 [AlphaZero型探索の学習率は、ランダム初期化から250回の更新の間だけ線形に上げてサイクルの中では一定に保ち、伸びが止まったら0.04から1/10ずつ下げる](keep-the-zero-learning-rate-constant-after-a-250-update-warmup-and-cut-it-tenfold-on-stalls.md)
- 2026年11月15日 [AlphaZero型探索の学習は、Lightning FabricのDDPで、GPUの枚数によらず全体のバッチ1,024をミクロバッチ256の勾配累積で学び、BatchNormの移動統計はPyTorchとDDPの既定どおりに更新する](train-zero-cycles-with-fabric-ddp-over-a-fixed-global-batch-of-1024-and-default-batch-norm-statistics.md)
- 2026年11月15日 [AlphaZero型探索の学習は、終わった対局の合計が150万局を超えない直近のサイクルをリプレイバッファとし、各サイクルで新しく生成した訓練局面と同じ数を局面ごとに一様に抽出して学ぶ](sample-as-many-positions-as-generated-from-a-zero-replay-buffer-of-the-latest-1-5-million-games.md)
- 2026年11月15日 [AlphaZero型探索の強化学習の自己対局は、標準の初期局面から始め、最初の30手を根の訪問回数に比例して抽選し、以後はGumbel AlphaZeroの最後の選択で指す](start-zero-self-play-from-the-initial-position-and-sample-the-first-30-moves-by-root-visit-counts.md)
- 2026年11月15日 [AlphaZero型探索の自己対局生成器は、多数の局の探索木から葉を1つずつ集めて推論をまとめ、各局は1手ごとに新しい探索木で探索する](batch-zero-self-play-leaves-across-many-games-with-a-fresh-tree-per-move.md)
- 2026年11月15日 [AlphaZero型探索の自己対局は、全手番を同じ32回で探索し、探索した全局面を訓練局面にする](search-every-zero-self-play-move-with-32-simulations-and-train-on-every-searched-position.md)
- 2026年11月15日 [AlphaZero型探索の自己対局は、最後の選択の手の値を記録して投了の判定に使い、閾値はAobaZeroの方式で自動で較正し、10局に1局は投了させずに終局まで指させる](calibrate-the-zero-self-play-resignation-threshold-as-aobazero-does-and-record-the-gumbel-choice-value.md)
- 2026年11月15日 [AlphaZero型探索の自己対局は3,000手に達したら引き分けとし、探索した全局面を学習に残す](draw-zero-self-play-games-at-3000-plies-and-keep-them-for-training.md)
- 2026年11月15日 [AlphaZero型探索の自己対局は、対局数で決めた塊ごとに1つのファイルで確定させ、訓練局面数が目標に届いた最初の塊まででサイクルを締める](commit-zero-self-play-in-fixed-game-chunks-and-close-the-cycle-at-the-target-positions.md)
- 2026年11月15日 [AlphaZero型探索の実行器は、系列の基本シードの加算値を必須の引数で受け取り、生成の区間をサイクルごとの幅10⁹に収める](take-the-zero-series-seed-offset-as-a-required-runner-argument-within-one-cycle-interval.md)
- 2026年11月16日 [AlphaZero型探索の学習器は、規則セットlishogiのMNSDだけを訓練に受け付け、Rustの拡張モジュールで読み、利きの面を拡張モジュールで作り、駒の面と方策のラベルはPythonでバッチごとに作る](archive/read-lishogi-mnsd-into-the-zero-trainer-and-build-control-planes-in-a-rust-extension.md)（置き換え済み）
- 2026年11月16日 [AlphaZero型探索のネットのTensorRTのFP16の出力は、合法手の確率と価値をどちらも許容誤差5×10⁻²で照合する](compare-fp16-zero-network-probabilities-and-values-within-five-hundredths.md)
- 2026年11月17日 [PV-MCTSの根の候補手ごとの統計は、既定で無効のUSIオプション`VerboseMoveStats`で、探索の終わりに1回だけ出す](print-pv-mcts-root-move-statistics-once-at-the-end-of-search-through-verbosemovestats.md)
- 2026年11月17日 [PV-MCTSの探索木の全節点の不変条件を、フィーチャ`invariants`の下で、探索の終わり、自己対局の各手の決定の前、および木の付け替えの前後に検査する](validate-the-pv-mcts-tree-under-the-invariants-feature-at-the-end-of-each-search.md)
- 2026年11月17日 [PV-MCTSのMultiPVは、探索を変えずに、終了時の根の辺を最善手と同じ比較規則で並べて上位N本を出し、2本目以降の未訪問の辺には評価値を付けない](rank-pv-mcts-root-edges-by-the-best-move-rule-for-multipv-and-leave-unvisited-edges-unscored.md)
- 2026年11月28日 [AlphaZero型探索の学習器は、入力の組み立てを更新ごとに同期して行い、利きの面はRust拡張で計算し続ける](keep-building-zero-training-inputs-synchronously-with-control-planes-from-the-rust-extension.md)
- 2026年11月28日 [AlphaZero型探索の自己対局の生成器は、スレッドごとの推論器にネットの出力のキャッシュを置き、同じバッチの中の同じ入力を1回だけ推論する](reuse-network-outputs-per-thread-in-zero-self-play.md)
- 2026年11月28日 [AlphaZero型探索の実行器は、工程の成果物を一括で受け取り、プロセスの終了を借りた機械の側で待ち、送信して照合したファイルの検査和を使い回す](receive-zero-outputs-in-batches-and-wait-for-process-ends-on-the-rented-machine.md)
- 2026年11月30日 [MCTSの対局の探索は、dlshogiの式のPUCTと仮想損失によるバッチ評価で行い、葉を集める段階でNNキャッシュを引き、推論と次の葉の収集を重ねる](search-mcts-games-by-puct-with-a-collection-side-nn-cache-and-overlapped-inference.md)
- 2026年12月12日 [AlphaZero型探索の学習器は、復号した規則セットがlishogiに一致するMNSDだけを訓練に受け付け、Rustの拡張モジュールで読み、利きの面を拡張モジュールで作り、駒の面と方策のラベルはPythonでバッチごとに作る](accept-only-lishogi-mnsd-in-the-zero-trainer-by-comparing-decoded-rules.md)
- 2026年12月22日 [MCTSは新しい節点を審判層の裁定と王駒捕獲で確定させ、2回目の出現による反復の近似は証明として伝播させない](adjudicate-mcts-leaves-by-the-referee-and-keep-repetition-approximations-unproven.md)
- 2026年12月23日 [凍結したネットに後付けした価値誤差の推定器で対局用MCTSの葉に重みを付けない](do-not-weight-mcts-playouts-by-a-post-hoc-value-error-estimator.md)
- 2026年12月24日 [転送記録を読めないときは回収せず、ジョブを始めた借用機と予約を残す](keep-started-rentals-and-reservations-when-the-transfer-journal-is-unreadable.md)
- 2026年12月24日 [無人で改善するループの学習系列は、共通の親ネットからの設定変更だけの兄弟分岐を固定のαβ探索との対局で選別し順位づける](compare-unattended-zero-training-settings-as-sibling-branches-screened-and-ranked-against-pinned-alphabeta.md)
- 2026年12月28日 [強化学習のサイクルの記録には、生成器の起動に最初に成功した機械の構成を書く](record-the-first-successful-generator-launch-in-the-zero-cycle-record.md)
- 2026年12月28日 [無人で改善するループの学習機は、CLI内部クライアントで割当と停止を確かめるColabを優先し、性能と回線の下限を満たすvast.aiへ切り替える](prioritize-colab-over-filtered-vast-offers-in-unattended-loop-training-and-verify-colab-endpoints-through-the-cli-client.md)

### 棋力測定と係数調整

GSPRTと段階ゲートによる採否判定、対局ハーネス、SPSAによる係数調整、および借りた計算機での運用に関する判断を置く。

- 2026年8月11日 [エンジンの異常は起こした側の負けとし、手数上限に達したペアは破棄する](score-engine-faults-as-losses-and-discard-max-ply-pairs.md)
- 2026年8月11日 [棋力測定はコミットからビルドした別プロセスのエンジン同士で行う](archive/compare-commits-as-separate-engine-processes.md)（置き換え済み）
- 2026年8月22日 [採否はペア単位のペンタノミアルGSPRTで判定する](judge-adoption-by-pentanomial-gsprt.md)
- 2026年9月1日 [同時対局数の既定値を物理コア数から計算する](derive-default-concurrency-from-physical-cores.md)
- 2026年9月1日 [機能採否はSTCで選別し、LTCだけで採用を決める](screen-at-stc-and-decide-at-ltc.md)
- 2026年9月4日 [GSPRTの対立仮説H1を10 Eloにする](archive/set-gsprt-h1-to-10-elo.md)（置き換え済み）
- 2026年9月4日 [LTCの加算を0.2秒にする](set-ltc-increment-to-200-ms.md)
- 2026年9月4日 [精度を損なう測定の短縮案を採らない](reject-measurement-shortcuts-that-lose-accuracy.md)
- 2026年9月22日 [SPSAの結果は係数表の既定値のリテラルだけを書き換えて反映する](apply-spsa-results-by-rewriting-default-literals.md)
- 2026年9月25日 [SPSAの値は1組の候補として段階ゲートで採否を決め、調整はSTCで行う](adopt-spsa-values-only-through-the-staged-gate.md)
- 2026年9月25日 [SPSAの反復はθ+とθ−の8ペアの直接対局とし、確率的な丸めと非同期の更新を使う](play-theta-plus-against-theta-minus-in-eight-pair-iterations.md)
- 2026年9月25日 [SPSAは対局測定とは別のコマンドで回し、対局の実行部をライブラリで共有する](run-spsa-as-a-separate-command.md)
- 2026年9月25日 [棋力測定の対局ではエンジンの投了を無効にする](disable-resignation-in-strength-measurements.md)
- 2026年9月25日 [秒読みの項の係数と時計の安全余裕はSPSAで調整しない](exclude-byoyomi-terms-and-safety-margin-from-spsa.md)
- 2026年9月25日 [調整する係数は調整用ビルドでだけ外から変えられるようにする](expose-tunable-coefficients-only-in-tuning-builds.md)
- 2026年9月26日 [SPSAの利得は範囲の1/6の摂動幅まで減衰させ、標準の規模を3,000ペアにする](archive/decay-spsa-gains-from-one-sixth-of-the-range.md)（置き換え済み）
- 2026年10月4日 [単独で不採用だった探索の8項目を、SPSAで再調整して一括で採用する](adopt-revived-search-items-as-a-bundle.md)
- 2026年10月5日 [再開は実行条件を`manifest.json`だけから読み、runnerと測定機を照合しない](archive/resume-from-the-manifest-without-checking-the-runner.md)（置き換え済み）
- 2026年10月5日 [評価関数の候補は探索係数を調整し直さずに採否を測る](judge-evaluation-candidates-without-retuning-search-coefficients.md)
- 2026年10月17日 [SPSAの利得は範囲の1/6の摂動幅まで減衰させ、標準の規模を30,000ペアにする](decay-spsa-gains-over-30000-pair-sessions.md)
- 2026年10月17日 [調整機では物理コア1つにつき1局を既定の置換表で指させ、出品はアーキテクチャ、スレッド数、および貸出期限で絞る](run-one-game-per-physical-core-with-the-default-hash-and-filter-rented-offers-by-architecture-threads-and-duration.md)
- 2026年10月17日 [同時対局数の多い調整機でも、SPSAの更新則と規模を変えない](keep-the-spsa-update-rule-and-scale-on-rented-machines-with-many-concurrent-games.md)
- 2026年10月17日 [調整対象のコミットはgit bundleで調整機へ渡し、調整機でビルドする](ship-tuning-commits-to-rented-machines-as-git-bundles-and-build-them-there.md)
- 2026年10月18日 [SPSAは借りた計算機で、負荷時の速度の比で伸ばした持ち時間で実行する](run-spsa-on-rented-machines-with-nps-scaled-time-controls.md)
- 2026年10月18日 [再開は実行条件を`manifest.json`だけから読み、SPSAではコミット指定の調整対象のビルドし直しを受け入れる](resume-from-the-manifest-and-accept-rebuilt-tuning-commits.md)
- 2026年10月18日 [探索の関数形の各サブタスクはSTCの結果によらず採用し、7本を通した版だけを統括計画の前のmasterとLTCで比べる](archive/adopt-search-form-subtasks-regardless-of-stc-and-check-the-whole-chain-by-ltc.md)（置き換え済み）
- 2026年10月18日 [調整機のSPSAを操作するスクリプトは標準ライブラリのPythonで書き、教師生成のスクリプトとは共通の処理だけを共有する](write-rented-spsa-scripts-in-standard-library-python-apart-from-the-selfplay-scripts.md)
- 2026年10月18日 [調整機の費用は、入金額ではなく、期限での自己停止と、最後の対局の後の削除で抑える](limit-rented-spsa-costs-by-self-stop-deadlines-and-deletion-after-the-last-game.md)
- 2026年10月22日 [調整機の出品はvast.aiの検証済みを求めず、条件による自動の選択では実メモリの下限を必須にする](accept-unverified-rented-offers-and-require-a-memory-floor-in-automatic-selection.md)
- 2026年10月23日 [探索の関数形の各サブタスクはSTCの結果によらず採用し、7本を通した版だけを統括計画の前のmasterと測定機のLTCで比べる](adopt-search-form-subtasks-regardless-of-stc-and-check-the-whole-chain-by-ltc-on-the-measurement-machine.md)
- 2026年10月27日 [対局ハーネスの`commit:`のエンジンには`--candidate-args`と`--baseline-args`で起動引数を足し、実行条件に記録する](append-startup-arguments-to-commit-engine-specs.md)
- 2026年10月28日 [対局ハーネスは候補と基準のUSIオプションを`--candidate-option`と`--baseline-option`で受け取り、エンジンの宣言と照合して実行条件に記録する](pass-usi-options-to-match-engines-and-record-them-in-the-manifest.md)
- 2026年11月12日 [対局ハーネスは、エンジンが`isready`で返すネットのチェックサムを実行条件に記録し、対局の開始時と再開時に照合する](archive/record-and-verify-the-network-checksum-reported-by-match-engines.md)（置き換え済み）
- 2026年11月17日 [対局ハーネスと係数調整は、エンジンがisreadyで返すネットのチェックサムを実行条件に記録し、対局の開始時と再開時に照合する](record-and-verify-the-network-checksum-reported-by-match-and-spsa-engines.md)
- 2026年11月17日 [棋力測定はコミットからビルドした別プロセスのエンジン同士で行い、ネットは追加のオプションで渡してチェックサムで固定する](compare-commits-as-separate-engine-processes-and-pin-networks-by-checksum.md)
- 2026年12月3日 [対局ハーネスの相手のエンジンとの接続を型`Link`の裏に置き、テストでは台本のエンジンに差し替える](put-the-match-engine-connection-behind-a-link-type-that-tests-replace-with-a-scripted-engine.md)
- 2026年12月17日 [GSPRTの対立仮説H1を10 Eloにし、棋力の向上を目的としない変更は許容差10 Eloの非劣性で判定する](set-gsprt-h1-to-10-elo-and-judge-non-improving-changes-by-noninferiority.md)
- 2026年12月28日 [GSPRTの仮説は、絶対値600 Elo以下で期待得点の順序を満たす組だけを、検査つきの型で受け付ける](bound-gsprt-hypotheses-to-600-elo-in-a-checked-type.md)
- 2026年12月28日 [対局ハーネスの時間制御は、持ち時間、加算、および秒読みを`u32`のミリ秒で持つ](hold-harness-time-controls-in-u32-milliseconds.md)

### プロトコル、起動引数、および診断

USIプロトコルの処理、起動引数とサブコマンドの分担、およびUSIの独自コマンドによる診断に関する判断を置く。

- 2026年8月10日 [次局の規則を、対局開始前に受理した最初の局面設定で確定する](commit-pending-rules-on-first-position.md)
- 2026年8月14日 [USI経路では探索の手を対局へ適用せず、局面の同期に失敗した後は着手を返さない](keep-searched-moves-out-of-the-usi-game.md)
- 2026年8月14日 [探索の起動と停止を対局状態機械に入れず、プロトコルの各モジュールが直接呼ぶ](call-search-from-protocol-modules.md)
- 2026年9月21日 [`position`の着手列は、前回受理した列との差分だけを適用する](apply-position-by-token-difference.md)
- 2026年9月25日 [投了はUSI層が採用結果の評価値で単発に判定する](decide-resignation-in-the-usi-layer.md)
- 2026年9月27日 [プロトコルの入出力の記録を起動引数`--io-log`で有効にする](record-protocol-io-with-a-launch-argument.md)
- 2026年9月27日 [局面、評価、置換表の表示をUSIの独自コマンドにする](show-position-evaluation-and-tt-as-usi-commands.md)
- 2026年10月5日 [補助ツールを実行ファイル`minase`のサブコマンドにし、エンジンはサブコマンドなしで起動する](run-developer-tools-as-engine-subcommands.md)
- 2026年10月27日 [探索方式は起動引数`--search`で起動時に選び、探索の境界の閉じた列挙型`Searcher`で束ねる](select-the-search-method-at-startup-through-a-closed-enum.md)
- 2026年11月12日 [規則セットは起動後のプロトコルで必ず指定させ、エンジンは既定値を持たない](require-the-rule-set-through-the-protocol-and-keep-no-default.md)
- 2026年11月12日 [エンジンの実装を検証する診断はUSIの独自コマンドにし、実験の管理とデータの生産はサブコマンドに残す](archive/run-engine-diagnostics-as-usi-commands-and-keep-experiment-tools-as-subcommands.md)（置き換え済み）
- 2026年11月12日 [プロトコルの種類、探索方式、入出力の記録は起動引数に残し、ONNX Runtimeの場所は環境変数に残す](keep-protocol-search-method-and-io-log-as-startup-arguments.md)
- 2026年11月17日 [`bench`は起動した探索の方式で固定局面を探索し、PV-MCTSでは文字列のハッシュで方策と価値を決める評価器で固定回数だけ探索して、2つのコミットの出力の一致で回帰を検出する](run-bench-with-the-launched-search-and-detect-pv-mcts-regressions-with-a-hash-evaluator.md)
- 2026年11月17日 [上位N手の読み筋を出すUSIオプション`MultiPV`は、USIの層が宣言して保持し、値が2以上のときだけ`info`行に順位を付ける](declare-multipv-in-the-usi-layer-and-rank-info-lines-only-when-it-is-two-or-more.md)
- 2026年11月17日 [エンジンの実装を検証する診断はUSIの独自コマンドにして準備済みのセッションで実行し、実験の管理とデータの生産はサブコマンドに残す](run-engine-diagnostics-as-usi-commands-on-the-prepared-session.md)
- 2026年12月21日 [ストリーム切断時に進行中の探索を直ちに無効化し、成否不明のPOSTを`gameFull`で照合する](revoke-bot-searches-on-stream-disconnect-and-reconcile-uncertain-posts-via-gamefull.md)
- 2026年12月24日 [CECPの`new`は時計と深さの制限を初期化し、`st`と`level`の設定を保つ](reset-cecp-clocks-and-depth-on-new-and-keep-st-and-level.md)

### クレート構成、テスト、ビルド、および運用

ワークスペースとモジュールの構成、公開API、テストとlintの運用、ビルド設定、リリース、および文書管理に関する判断を置く。

- 2026年8月2日 [独立したリファクタリングをマイルストーンにしない](archive/fold-refactoring-into-milestones.md)（置き換え済み）
- 2026年8月15日 [テストの期待値を規範文書から導き、現在の実装から導かない](derive-test-expectations-from-normative-documents.md)
- 2026年8月22日 [実行ファイルでmimallocを使う](use-mimalloc-in-executables.md)
- 2026年9月15日 [プロファイル誘導最適化（PGO）でビルドしない](do-not-build-with-pgo.md)
- 2026年9月17日 [releaseビルドのコード生成単位を1つにし、パニックは巻き戻しのままにする](build-release-with-one-codegen-unit.md)
- 2026年9月26日 [モジュールを関心事ごとのファイルに分け、非公開の欄を使える範囲をディレクトリの親子で表す](split-modules-by-concern-and-scope-privacy-by-nesting.md)
- 2026年9月26日 [移動した項目を旧パスで再公開しない](do-not-re-export-moved-items-at-old-paths.md)
- 2026年9月27日 [サニタイザとMiriを検証の道具に採らない](do-not-adopt-sanitizers-or-miri.md)
- 2026年9月27日 [探索統計を既定で無効のフィーチャ`search-stats`で数え、固定の項目だけを常設する](count-search-statistics-behind-a-feature.md)
- 2026年9月27日 [重い整合検査をフィーチャ`invariants`に置き、`cargo test`では常に有効にする](enable-invariant-checks-in-tests-by-feature.md)
- 2026年10月4日 [crateごとに版数を付けてリリースし、crates.ioへの公開は手で行う](release-each-crate-separately-and-publish-by-hand.md)
- 2026年10月4日 [ライブラリをMIT、エンジンをGPL-3.0-or-laterで配布する](license-library-under-mit-and-engine-under-gpl.md)
- 2026年10月4日 [リポジトリのルートを仮想マニフェストにし、crateを`crates/`の下に並べる](arrange-crates-under-a-virtual-workspace.md)
- 2026年10月4日 [規則と表記をライブラリ`minase-core`に置き、探索と評価をエンジン`minase`に置く](split-rules-library-from-engine.md)
- 2026年10月12日 [`unsafe`は学習器のクレートだけに許し、エンジンとライブラリでは禁じ続ける](archive/allow-unsafe-only-in-the-trainer-crate.md)（置き換え済み）
- 2026年10月13日 [設計書を持つ作業はすべてROADMAPの状態表に載せる](list-every-planned-work-in-the-roadmap.md)
- 2026年10月13日 [各ファイル形式の版を1つにし、過去のファイルを読み続けない](archive/keep-one-version-per-file-format.md)（置き換え済み）
- 2026年10月14日 [`unsafe`は学習器のGPUの処理だけに許し、エンジンとライブラリでは禁じ続ける](archive/allow-unsafe-only-in-the-trainer-gpu-code.md)（置き換え済み）
- 2026年10月16日 [保存するファイル形式の版は1つにし、実行専用の一時ファイルだけは独自の配置を認める](keep-one-version-per-saved-format-and-allow-run-private-scratch-files.md)
- 2026年10月18日 [測定記録は測定を計画した設計書ごとのディレクトリに置き、凍結した文書の中でもリンクのパスだけは書き換える](group-measurement-records-by-commissioning-plan.md)
- 2026年11月2日 [本番の型と関数の中に`#[cfg(test)]`の項目を置かず、試験専用のコードは子モジュールと`test-util`へ分ける](keep-test-only-code-out-of-production-types-and-functions.md)
- 2026年11月5日 [ビルドのLLVMインライン閾値を1000へ上げる](raise-the-llvm-inline-threshold-to-1000.md)
- 2026年11月16日 [学習の系列が進むたびに書き換える記録はdocs/training/の系列ごとのディレクトリに置き、1回の測定で凍結する測定記録はdocs/measurements/に残す](keep-overwritten-training-series-records-under-docs-training.md)
- 2026年11月16日 [学習の系列の進捗図は、gitに置くCSVから描き、記録からCSVを作る収集と、CSVから図を描く作図を別の操作にする](draw-training-series-progress-from-csvs-in-git-and-collect-them-separately.md)
- 2026年11月21日 [masterへのトランクベース開発を維持し、必要時だけrelease/*ブランチを切り、出口条件でリリースする](release-from-master-with-on-demand-release-branches-and-milestone-criteria.md)
- 2026年11月21日 [GitHub Actionsで定型検査とタグ起点の下書きリリース作成を自動化し、crates.ioへの公開は手動に残す](verify-commits-and-draft-releases-in-github-actions.md)
- 2026年11月29日 [ホストに依存する依存クレートとモジュールを、既定のフィーチャnativeの下に置く](gate-host-dependent-code-behind-the-default-native-feature.md)
- 2026年11月30日 [公開クレートの rustdoc は利用者向けの英語で書き、内部共有モジュールは `#[doc(hidden)]` で隠す](write-public-rustdoc-in-english-and-hide-internal-modules.md)
- 2026年12月9日 [lintの抑制には理由を必須にし、`#[allow]`ではなく`#[expect]`で書く](require-reasons-on-lint-suppressions-and-write-them-as-expect.md)
- 2026年12月9日 [`unsafe`は学習器の3つの`gpu`モジュールのうち許可を明示したモジュールにだけ書き、lintで強制する](allow-unsafe-only-in-explicitly-permitted-trainer-gpu-modules.md)
- 2026年12月9日 [zeroのテストは飛ばしたテストがあれば失敗させ、環境に依存するテストは名指しで実行する](fail-zero-test-runs-on-skipped-tests-and-run-environment-dependent-tests-by-name.md)
- 2026年12月9日 [コミットの種別を探索結果を変えるかどうかの申告として読み、変えないと申告した範囲の`bench`の出力をCIで変更前と照合する](compare-bench-output-across-commits-declared-not-to-change-search-results.md)
- 2026年12月9日 [終わらないテストは、CIのジョブの時間の上限と、cargo-nextestによるテスト1件ごとの時間の上限で止める](stop-hung-tests-with-job-limits-and-per-test-limits-under-cargo-nextest.md)
- 2026年12月9日 [棋力測定で選ぶ方策の式と係数は数値例のテストで固定せず、どの式でも成り立つ契約と、ADRが固定の値として定める境界だけをテストする](do-not-pin-policy-formulas-and-coefficients-with-numeric-example-tests.md)
- 2026年12月10日 [`test`を条件に含む`cfg`をテスト用の子モジュールの宣言だけに限る規則は、ソースを読む検査のスクリプトで強制する](enforce-the-test-only-code-rule-with-a-source-check.md)
- 2026年12月15日 [無人で改善するループは外部の実行器が進行し、改良案を作るセッションは測定を待たずに終了させる](drive-the-unattended-improvement-loop-from-an-external-runner-with-stateless-proposal-sessions.md)
- 2026年12月15日 [無人で改善するループの測定は、開始時のハーネス固定、差分の許可パス照合、および計算資源の検査で守る](protect-unattended-loop-measurements-by-pinned-harnesses-diff-allowlists-and-resource-checks.md)
- 2026年12月21日 [lishogiのBot用ブリッジをPython標準ライブラリで新規実装し、`tools/lishogi-bot/`へ統合する](implement-an-in-tree-python-bridge-for-lishogi-bot.md)
- 2026年12月28日 [無人ループの再標本化の信頼区間は、分位点の補間の方法と反復の数を契約とし、乱数の列を契約にしない](contract-the-interpolation-and-replicate-count-of-the-loop-bootstrap-interval-but-not-its-random-stream.md)
- 2026年12月28日 [詰みの検証器の再利用、推論の先行の上限、および入出力のログの時刻を確かめるために、テストのためだけの入口を本番コードへ足さない](do-not-add-test-only-entry-points-for-verifier-reuse-pipeline-prefetch-and-io-log-time.md)
- 2026年12月28日 [エンジンのビルド済みバイナリを9系統で配布し、基準命令セットを明示してビルドして、系統ごとに実行検証してから添付する](distribute-prebuilt-engine-binaries-for-nine-targets-built-with-explicit-cpu-baselines.md)
- 2026年12月28日 [配布アーカイブに、生成した第三者ライセンス文書と、対応するソースコードのタグの案内を同梱する](bundle-generated-third-party-license-texts-and-name-the-source-tag-in-binary-archives.md)

### デスクトップアプリ

デスクトップアプリのワークスペースの分離、エンジンの組み込みと配布パッケージ、正準棋譜の形式、および設定と索引のローカル保存に関する判断を置く。

- 2027年1月1日 [デスクトップアプリをapps/desktop配下の独立したCargoワークスペースに分離し、ビルド時のRUSTFLAGSの明示と専用のCIワークフローでエンジン本体と切り離す](isolate-the-desktop-app-in-a-separate-cargo-workspace-under-apps-desktop.md)
- 2027年1月1日 [デスクトップアプリをTauri v2で構築し、同梱するminaseはsidecar方式でCPUの命令セット別に自動選択して起動する](build-the-desktop-app-on-tauri-v2-and-bundle-minase-as-cpu-dispatched-sidecar-binaries.md)
- 2027年1月1日 [デスクトップアプリを独立タグdesktop-vX.Y.Zでリリースし、全OSともCPU別の.zipアーカイブ6系統に標準評価ネットと許諾文書を別ファイルで同梱して配布する](distribute-the-desktop-app-as-six-per-cpu-zip-packages-under-independent-desktop-tags.md)
- 2027年1月1日 [デスクトップアプリの正準棋譜を平坦なノード配列の.jsonファイルで保存し、OS全体の.json拡張子の関連付けは登録しない](store-canonical-game-records-as-flat-node-json-files-without-os-wide-json-file-associations.md)
- 2027年1月1日 [デスクトップアプリの設定、エンジンプロファイル、および対局一覧の索引をOS標準のアプリデータ領域へ版番号つきのJSONで永続化し、ポータブルモードは設けない](persist-desktop-settings-profiles-and-game-indices-as-versioned-json-in-os-app-data-directories.md)
- 2027年1月1日 [デスクトップアプリの現在の棋譜、時計、および規則の照会を単一ウィンドウの全モードでRustバックエンドに集約し、設定破損時は.bakへの退避を伴う明示的な選択でのみ初期化する](keep-desktop-session-state-in-the-rust-backend-across-one-multi-mode-window.md)
- 2027年1月1日 [デスクトップアプリの同梱エンジンは評価ネットのディレクトリを作業ディレクトリにしてEvalFileにファイル名だけを渡し、版数とSHA-256を起動前とisreadyで照合する](pass-evalfile-by-filename-from-the-resource-directory-and-verify-bundled-net-hashes.md)
- 2027年1月1日 [デスクトップアプリの効果音をWeb Audio APIによる合成音で生成し、外部の音声ファイルを同梱しない](synthesize-desktop-sound-effects-with-web-audio-without-bundled-audio-files.md)
- 2027年1月1日 [デスクトップアプリの配布物に収めるnpmのライセンスは、apps/desktopの実行時依存の閉包から集める](collect-npm-licenses-for-the-desktop-archive-from-the-runtime-dependency-closure.md)

### アプリの共通基盤とブラウザ版

デスクトップアプリとブラウザ版が共有する画面部品と設定の置き場、ブラウザ版のワークスペースの分離、規則設定の画面の責務、およびブラウザ版の公開に関する判断を置く。

- 2027年1月1日 [共通の画面部品とブラウザ版の対局アプリをminaseのリポジトリへ統合し、フロントエンドをルートのnpm workspacesと単一のロックファイルで管理する](manage-the-shared-ui-and-both-apps-as-npm-workspaces-in-the-minase-repository.md)
- 2027年1月1日 [ブラウザ版のRustコードをapps/wasm配下の独立したCargoワークスペースに分離し、空のRUSTFLAGSを明示してビルドする](isolate-the-browser-app-in-a-separate-cargo-workspace-under-apps-wasm-and-build-it-with-empty-rustflags.md)
- 2027年1月1日 [規則文字列の自由入力の解析はRustだけで行い、共通の規則設定UIは正準文字列の変換と編集部品だけを担う](parse-free-form-rule-strings-only-in-rust-and-keep-the-shared-rule-ui-to-canonical-strings.md)
- 2027年1月1日 [標準評価ネットの配布情報を、両アプリが読む1つのJSONファイルに集約する](keep-the-standard-network-metadata-in-one-json-file-shared-by-both-apps.md)
- 2027年1月1日 [ブラウザ版をminaseのリポジトリのGitHub Pagesから配信し、配備は手動の起動だけで行う](serve-the-browser-app-from-the-minase-repository-pages-and-deploy-it-only-by-manual-dispatch.md)
