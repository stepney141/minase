# 提案と議論の索引

本ディレクトリは、minaseの方式についての提案と、それに関する議論を収める。
設計書との役割分担、各提案の「候補の扱い」節で用いる4つの状態、および決着時の [archived/](archived/) への移動と凍結については、`docs-driven-dev` スキルの `references/proposals.md` に従う。
このスキルを導入していない環境では、公開リポジトリ [`docs-driven-dev`](https://github.com/stepney141/docs-driven-dev) の `references/proposals.md` を参照する。

「候補の扱い」の節と凍結の規則は2026年11月13日に定めた。
そのため、それより前に決着した提案には「候補の扱い」の節がなく、その中には設計書の起案前に決めた事項を本文に記したものもある。

## 未決の候補が残る提案

### 通常対局の棋力向上

2026年12月18日に提案した棋力向上の候補を、調べる対象に応じて5分野に分けた。
各文書の冒頭にある表から、候補ごとの検討内容を参照できる。

| 分野 | 候補数 | 最初に確かめること |
|---|---:|---|
| [対局中の判断と戦略上の弱点](selfplay-blind-spots.md) | 13 | 比較するすべての版が見落とした好手があるか。 |
| [駒の働きと局面評価](position-evaluation-diagnostics.md) | 15 | 同じ局面を左右反転すると手の選択が変わるか。 |
| [探索の精度と効率](parallel-search-efficiency.md) | 14 | 有力な手が探索のどこで候補から外れるか。 |
| [評価関数の構造と学習](nnue-generation-strength-gap.md) | 28 | 第3世代が旧系列より得点を失うのはどんな局面か。 |
| [棋力測定と探索パラメータの最適化](search-tuning-evidence.md) | 4 | 同じ版同士の対局でどの程度の得点差が出るか。 |

同じ局面を複数の提案で使う場合は、弱点を見つけるための棋譜と、別の開始手順でも結果が再現するかを確かめる棋譜を分ける。
深い探索が推奨した手を選んだり、人間の上位者と同じ駒組みになったりしても、それだけで棋力が向上したとは判断できない。
改善案を選んだ後は、[棋力測定の手引き](../guides/sprt.md)に沿って同じ持ち時間で得点を比べる。

### 作成日順の一覧

| 作成日 | 文書 | 内容 |
|---|---|---|
| 2026年11月2日 | [AlphaZero型探索がαβ探索に大敗する原因とDL系将棋ソフトから移せる点の調査](alphazero-strength-gap.md) | サイクル32の2勝192敗を学習量、探索回数、およびネットの大きさに分けて先行例と比べ、王駒を取られる手を避けきれない盲点と自己対局の外の局面での価値の過大評価を示し、dlshogi、ふかうら王、AobaZero、KataGoなどの技法を費用と効果の報告とともに並べる。2026年11月8日に、リプレイバッファに古い局面が多いという仮説を書き足した。先行例の詳細は、調査メモの[規模](../research/alphazero-strength-gap/scale.md)、[探索](../research/alphazero-strength-gap/search.md)、および[価値](../research/alphazero-strength-gap/value-bias.md)の3本にある。 |
| 2026年11月8日 | [AlphaZero型探索の自己対局の局面の分布を広げる対策の候補](alphazero-selfplay-distribution.md) | ネットがαβとの対局の局面で価値を読み違える問題について、初期配置の組み替え、評価が割れる局面の採取、探索回数に差をつけた自己対局などの候補を既存の決定との関係とともに並べ、開始局面、系列の費用、着手の時期、および判定の物差しの4点を、設計書を起案する前に決める事項として示す。2026年11月9日に、初期配置の組み替えの論文の結果を加えたうえで4点を利用者の決定に書き換え、同じ日に、そのうちのサイクル32から3本の系列を回す決定をサイクル0からのやり直しに改めた。2026年11月13日に、開始局面の多様化と左右反転による水増しの先行実装の調査を追記し、初期配置の組み替えを2回目の学習に入れないという利用者の決定を受けて、組み替え、一定の割合での混合、および左右反転の3つを未決の候補とした。 |
| 2026年11月13日 | [AlphaZero型探索のネットの入力に足す情報の候補](zero-network-input-candidates.md) | 現在の局面だけから決まる159面の入力に対して、過去の局面、直前の着手、反復の回数、手数、足のある獅子、遮る駒を貫く利きなどの9候補を、先行実装の例、報告された効果、および費用とともに並べ、2回目の強化学習は159面のまま始めて、入力を作り直す前に獅子の捕獲の制限と反復の頻度を測るよう勧める。先行実装の詳細は調査メモの[入力の先行実装調査](../research/zero-network-input-prior-art.md)にある。 |
| 2026年11月13日 | [千日手を減らす手段の候補](repetition-draw-reduction.md) | 自己対局と実際の対局の千日手（反復による引き分け）について、1回目の強化学習の記録から千日手の割合と序盤に多いことを示し、引き分けの価値、学習データからの除外、千日手で終わった対局の除外（2026年11月13日に不採用）、反復を禁じる規則、連盟の千日手の規則、価値の3分類、残り手数の出力などの候補を、先行実装の例と費用とともに並べる。先行実装の詳細は調査メモの[千日手と引き分けの扱いの先行実装調査](../research/repetition-draw-handling-prior-art.md)にある。 |
| 2026年11月14日 | [NNUE教師生成の高速化候補](nnue-teacher-generation-speedup.md) | 実際の教師生成の測定と機械語の確認を基に、攻撃駒の存在判定、線形評価差分の共通化と遅延計算、置換表の照会、および生成機の配置と並列数の5候補を示す。移動元の共通計算を先に勧め、既存の手生成の計画との重複と、教師ファイルの局数を変える案の見送りも記す。 |
| 2026年11月14日 | [NNUEの教師の局面と教師値を変える候補](nnue-teacher-content-candidates.md) | ロードマップと調査メモにだけ書かれていた、教師の局面の出所と教師値を変える候補を集める。AlphaZero型のネットの評価値での教師値の付け直し、同じネットの自己対局の局面を開始局面に加える案、序盤の手の抽選、対局結果と矛盾する局面の選別、評価が食い違う局面の採取、および探索の予算の重点配分の6候補を、先例の効果、既存の決定との関係、および前提とともに並べ、付け直しを最初に勧める。先行実装の詳細は調査メモの[強豪エンジンの教師生成](../research/teacher-generation-strong-engines.md)と[自己対局の偏りの先行事例](../research/self-play-bias-prior-art.md)にある。 |
| 2026年11月14日 | [NNUEの構成と学習方法の残りの候補](nnue-architecture-and-training-candidates.md) | 将棋のNNUE学習器tataraの調査が挙げた技法のうち、設計書がなく採否も決まっていない6候補を集める。非線形の経路の倍率の調整、局面の進行度による後段の切り替え、損失の変更、最適化器の変更、重複する局面の除去、および学習の途中の重みの平均を、先例の効果と費用とともに並べ、倍率の調整を最初に勧める。先行実装の詳細は調査メモの[tataraからminaseへ移せる技法](../research/tatara-nnue-transfer.md)にある。 |
| 2026年11月22日 | [Leela Chess ZeroからminaseのPV-MCTSへ移せる工夫の候補](lc0-transfer-candidates.md) | 1件ごとの効果が小さくても移せる調整を積み上げる方針で、Leela Chess Zeroの工夫のうちPV-MCTSへ移せる42候補を、対局用の探索、自己対局と教師データ、およびネットと学習器に分けて、報告された効果、minaseの現状、および費用とともに並べる。採否の多くがminaseの未測定の値で決まることを示し、GPUを借りずに行える6件の測定を先に勧め、係数を持つ候補はSPSAで束にして調整するよう勧める。3回目の強化学習の計画との対応と、既存のADRとの食い違いも記す。lc0の事実の詳細は調査メモの[探索](../research/lc0-transfer/search.md)、[自己対局と教師データ](../research/lc0-transfer/selfplay-data.md)、および[ネットと学習器](../research/lc0-transfer/network-training.md)にある。 |
| 2026年11月26日 | [規則実装の形式検証の実現可能性と検証を強める候補](rules-formal-verification.md) | minase-coreが規則書を正しく実装していることを形式検証できるかを検討し、crate全体の一括の証明は勧めず、規則書だけから書いた独立仕様と本番の合法手生成器を、局面の集合について双方向に照合する候補を最初に勧める。有限の部品の全数検査、遷移と終局の優先関係の検査、Kani、Lean 4、および演繹的な検証の6候補を、証明できる性質、信頼の基底、および費用とともに並べ、形式仕様を書く前に決める規則書の読み4件と、詰みの定義を改めるかどうかの1件を挙げる。Kaniの実測は[測定記録](../measurements/adhoc/kani-rules-feasibility-20261126.md)に、先行例の詳細は調査メモの[先行例とRustの検証器の調査](../research/formal-verification-prior-art.md)にある。2026年12月19日に、SMTソルバと状態遷移系のモデル検査による検査の候補を追記した。規則実装にはどちらの道具も足さず、条項の競合と適用漏れを全数で列挙する検査と、成り権の保留の到達できる状態を調べ尽くす検査をRustのテストとして足すことを勧める。規則実装の外では、USIの状態機械への有界な全数の入力、Miriの多数のシードでの比較試行、straceによる中断の注入、および設計の段階の小さいモデルの4候補を挙げ、既存の並行処理を手書きのモデル、loom、またはshuttleで検査する方式は勧めない。外部の事実は調査メモの[ソルバとモデル検査器の調査](../research/model-checking-prior-art.md)にある。 |
| 2026年11月26日 | [規則書の読みが分かれる箇所の読みの候補](rulebook-readings.md) | 規則書の第17版で読みが一意に決まらない4つの箇所と詰みの定義について、読みの候補を典拠と照らして比べる。同一局面は先獅子の効力で比べる定義に改め、`promotion:zone-with-entry-delay`の待機と最奥段の救済は救済を優先し、付け喰いは着手の全体を先獅子の禁止から除き、終局条件の順位は本番の現在の順を明記し、詰みには王手を要件として加えることを勧める。本番の挙動を変えるのは同一局面と詰みの2つである。典拠の事実は調査メモの[典拠と先行実装の調査](../research/rulebook-readings-sources.md)に、本番の挙動は[測定記録](../measurements/adhoc/rulebook-readings-behavior-20261126.md)にある。 |
| 2026年11月30日 | [ブラウザ版の対局アプリでAIの難易度を選べるようにする候補](ai-difficulty-levels.md) | wasmアプリのAIが強すぎる問題について、探索量を深さとノード数で固定するレベル、下位のレベルで最善手との評価値の差に上限を置いて手を抽選する本体のUSIオプション、連盟の公認手合による駒落ち、および現在の時間設定を自由設定として残す4候補の組み合わせを勧め、7つのレベルの開始点、出荷前に要る確認、勧めない手法、および自然さを保った最も弱いレベルが人間に届くかという未決の論点を示す。外部の事実は調査メモの[棋力を下げる手法の調査](../research/strength-limiting-prior-art.md)にある。 |
| 2026年12月1日 | [minaseを中将棋以外の古将棋へ広げる抽象化の候補](multi-variant-old-shogi.md) | 合法手生成と探索部を古将棋の複数の変種へ広げる抽象化について、実行時の汎用の構造体、排他的なCargoのフィーチャ、最大の寸法への統一、および入口の閉じたenumと族ごとの単相化の4候補を比べ、最後のものを勧める。探索は全変種の狭いtraitと、持ち駒のない15筋以下の族だけの広いtraitの2層にし、新しい変種は簡素なαβ探索から始め、既存のαβ探索を共有するかは大将棋の段階で速度と棋力を測って決めるよう勧める。haitaka-variantsの2026年11月28日の変更を受けて、探索の部品を関数として共有する候補と、規則型の関連定数で探索の手法を切り替える形、および外部の実装が読むようになった中将棋のネットの形式を変えないことを加えた。最初の変種を小将棋、2番目を大将棋とする順序、minaseの中将棋への結合点の一覧、中将棋の速度を損なわないことの測り方、および設計書の前に利用者が決める事項を示す。外部の事実は調査メモの[先行実装と古将棋の規則の調査](../research/multi-variant-engines-and-old-shogi-rules.md)にある。 |
| 2026年12月5日 | [日本中将棋連盟の千日手（`repetition:initiator-obligation`）を裁定するための補充規定の候補](r0-repetition-adjudication.md) | 規則書第17版の`repetition:initiator-obligation`全文では、c号が仕掛け側を定める往復で第3項の敗北が一度も成立しないことを示し、`repetition:initiator-obligation`を裁定できる規則にするための補充規定の候補を比べる。違反の効果を4回目の出現時の仕掛け側の負けとし、b号の当てる手を着手の前後で当たっている敵駒の集合を比べて決め、c号を残りのすべての場合に広げる読みを利用者が選び、着手の禁止の形、`repetition:fourfold-draw`の攻撃的着手の流用、および手順まで同じ出現だけを数える読みを退けた理由を記す。`repetition:initiator-obligation`を実装するかどうか、判定区間、および利きの範囲は未決である。 |
| 2026年12月15日 | [棋力を無人で伸ばし続けるループの枠組みの候補](autonomous-strength-loop.md) | エージェントが棋力の改良案を自分で考え、試し、測り、採否まで進めるループについて、ISUCON2026で優勝した無人の構成、Stockfishの試験基盤、およびエンジンをエージェントに改良させた事例と比べる。そのうえで、範囲と予算を決めてループを走らせる1回の単位（キャンペーン）の設計書、実行器、台帳、測定側の保護、観点一覧、Stopフック、および終了時の確認を最初から入れ、監査役は失敗を観測してから足すよう勧める。最初のキャンペーンからαβ探索とAlphaZero型探索の両方を対象にすることと、利用者の判断が要る7つの事項も示す。外部の事実は調査メモの[無人の改良ループの先行例の調査](../research/autonomous-improvement-loops-prior-art.md)にある。 |
| 2026年12月16日 | [千手を超える詰め中将棋で最短手数を確定する方式の候補](mate-search-thousand-ply-shortest.md) | 3,257手詰の「摩天楼」で最短手数を確定できない原因の監査と先行実装の調査を基に、上界の手順に沿って別の王手ごとに受け方の逃れの集合を作り審判で検査する方式、探索核の置換表で結論の出ていない値を局面ごとに1件にまとめる変更、および千手を超える作品を対象から外して限界を明記する案の3候補を示す。最初の候補を製品コードの外で試作し、追試の未解決の94通りで受け方の逃れを示せるかを確かめてから設計書を起案する順序を勧める。 |
| 2026年12月18日 | [対局中の判断と戦略上の弱点](selfplay-blind-spots.md) | 13候補を示す。自己対局で見逃した好手や苦手な戦型を探し、応手の予想、駒の交換、計画の変更が得点に及ぼす影響を調べる。 |
| 2026年12月18日 | [駒の働きと局面評価](position-evaluation-diagnostics.md) | 15候補を示す。左右反転や手番の違いを使って評価の誤りを探し、駒の移動経路、成り、王駒（王将、玉将および太子）の数、双方の戦力構成と照合する。 |
| 2026年12月18日 | [探索の精度と効率](parallel-search-efficiency.md) | 14候補を示す。1スレッドで有力な手が候補から外れる過程を追い、並列探索では読みの重なり、置換表の競合、最終着手の選び方を調べる。 |
| 2026年12月18日 | [評価関数の構造と学習](nnue-generation-strength-gap.md) | 28候補を示す。第3世代と旧系列の棋力差を出発点に、駒位置表の補正、隠れ層、学習中の変化、教師の質と量の影響を切り分ける。 |
| 2026年12月18日 | [棋力測定と探索パラメータの最適化](search-tuning-evidence.md) | 4候補を示す。同じ版同士の対局で測定のばらつきを推定し、探索量を増やす効果と、調整する係数や初期値を変える効果を比べる。 |
| 2026年12月25日 | [反復に依存する不詰を別の経路で再利用する方式の候補](mate-search-conditional-disproof-reuse.md) | 詰み探索の探索核が、経路上の局面へ戻る手に依存する不詰の大半を保存せずに捨てていることについて、不詰が依存する戻り先の局面を記録してそれらが経路上にあるときに不詰を返す別表と、戻り先から直前までの経路の区間を鍵にする別表の2候補を示す。訪問数を桁で減らす見込みは低いとし、設計書を起案する前に、最短手数が未確定の第12図、第20図、および「摩天楼」の残り2,401手の縮小版で、探索を変えない計数と容量の制限を外した診断を行う順序を勧める。外部の事実は調査メモの[base/twin方式の調査](../research/mate-ghi-base-twin-prior-art.md)にある。 |

## 決着した提案

| 作成日 | 文書 | 内容 | 決着 |
|---|---|---|---|
| 2026年9月7日 | [駒升表（PST）の序中盤と終盤の2端点化に関する導入候補](archived/tapered-pst-candidates.md) | 盤上総駒数が単調に減る中将棋の性質から総駒数による線形補間係数を提案し、累算器、学習器、重み形式MNPT、探索用駒価値、および検証手順の5候補を整理する。 | 2026年9月8日に[plans/archived/tapered-pst.md](../plans/archived/tapered-pst.md)で総駒数による2端点補間とMNPTバージョン2を採用した。 |
| 2026年9月15日 | [合法手生成の高速化計画への追加候補](archived/movegen-speedup-ideas.md) | 2026年9月13日時点の高速化計画に対して、静止探索で不要な捕獲を生成前に除く案と段階的に生成する案を、処理件数の診断から提案する。 | 2026年9月15日に[plans/archived/movegen-speedup.md](../plans/archived/movegen-speedup.md)で、生成前の除外、段階生成、およびSEEの早期終了を採用した。 |
| 2026年9月21日 | [12×12盤へのmagic bitboardの適用](archived/magic-bitboard-feasibility.md) | 斜線のmagicと横線の小表の試作がいずれも算術方式を上回らなかった結果を記録する。付属の計算スクリプトは[magic-bitboard-feasibility/](archived/magic-bitboard-feasibility/)にある。 | 2026年9月21日の[試作の測定](../measurements/adhoc/magic-bitboard-prototype.md)で不採用とした。 |
| 2026年9月22日 | [評価項目の追加候補の調査](archived/evaluation-terms-survey.md) | [lishogi対局yO464dzlの敗因](../audits/lishogi-game-yO464dzl-loss-analysis-2026-09-22.md)を受けて、王の遮蔽と開いた筋から王基準の関係表までの評価項目を導入の優先順に10段階へ分ける。 | 2026年9月23日に[plans/archived/strength-stage9.md](../plans/archived/strength-stage9.md)で上位7項目をいずれも採用しなかった。 |
| 2026年9月23日 | [評価項目の自己対局による係数学習](archived/evaluation-terms-selfplay-feasibility.md) | 評価項目の係数を自己対局結果から学習する定式化と、既存データからの識別可能性を検討する。 | 2026年9月23日に[plans/archived/strength-stage9.md](../plans/archived/strength-stage9.md)で項目1を見送り、最初の比較が成り立たなくなった。 |
| 2026年9月25日 | [探索で使う局面に合わせた評価関数の学習](archived/search-aware-evaluation.md) | 過去のNNUEの不採用を踏まえ、候補自身が選ぶ局面の再評価を先に検証し、利きの補助学習とモデル構造を条件付きで比較する案を示す。 | 2026年9月26日に[plans/archived/search-aware-evaluation.md](../plans/archived/search-aware-evaluation.md)で不採用とした。 |
| 2026年9月27日 | [評価関数を改善する3つの観点](archived/evaluation-improvement-strategy.md) | 評価モデルの表現、教師局面と教師値、学習目標と更新方法ごとに、確認された問題、有望な方法、次の検証を整理する。 | 2026年10月2日に、次の検証として起案した3本の設計書がいずれも不採用で完了した。 |
| 2026年9月27日 | [評価関数の表現と更新費用の候補](archived/evaluation-architecture-candidates.md) | 局所2駒表、低ランク分解、王駒の射線表、小型NNUEの入力、数式、容量、差分更新を具体化する。 | 2026年10月2日に[plans/archived/relational-correction.md](../plans/archived/relational-correction.md)で不採用とした。 |
| 2026年10月1日 | [線形の駒升表（PST）を前提としたAthénan適用上の論点](archived/athenan-pst-applicability.md) | CPU上の線形PSTを前提として、閉路の扱い、対局の長さ、線形評価での実証の不在、比較相手のαβ探索の強さ、GPU一括評価の不在、およびメモリ増加の6論点を整理する。 | 2026年10月12日に[ADR use-nnue-as-the-only-search-evaluation](../adr/archive/use-nnue-as-the-only-search-evaluation.md)で既定の評価関数がNNUEへ置き換わり、PST前提の検討を終了した。 |
| 2026年10月8日 | [fearless_simdによる安全なSIMDの適用可能性](archived/fearless-simd-feasibility.md) | `unsafe`なしで実行時に命令集合を選ぶRustのSIMDライブラリfearless_simd 1.1.0が当時のminaseを速くできるかを、FMの4つの核の機械語の読解と移植可能ビルドとの速度比較で見積もり、標準ビルドでは自動ベクトル化が既に同じ命令を出しているため試作を見送る。 | 2026年10月8日に試作を見送り、隠れ層の推論も自動ベクトル化で足りた。 |
| 2026年10月8日 | [NNUEの再挑戦に向けたアーキテクチャの考察](archived/nnue-architecture-discussion.md) | A型NNUEの2回の不採用を記録から読み直し、敗因は入力特徴ではなく教師と学習手順にあると判定したうえで、PST＋FMを完全に置き換える単一ネットの構成と、NNUE自身を生成器にした世代反復で強くする計画の全体像、先例の一次資料、および自己対局測定の偏りへの疑いを記す。 | 2026年10月12日に[plans/archived/nnue-replacement.md](../plans/archived/nnue-replacement.md)で初代のネットとして採用し、その後の構成の見直しで置き換えた。 |
| 2026年10月9日 | [手の順序付けの改善余地に関する調査と議論](archived/move-ordering-discussion.md) | 当時の順序付けでβカットの遅れが件数では置換表の記録手がない残り深さ1のノードに集中する一方、初手βカット率ではノード数の損失を測れないことを示し、Claudeとcodexの議論を経た8候補の順位とStockfishの方式を記す。 | 2026年10月10日に[plans/archived/move-ordering.md](../plans/archived/move-ordering.md)で7候補を採用した。 |
| 2026年10月12日 | [NNUEの13,680入力を採る根拠と限界](archived/nnue-input-features.md) | 入力が保持する情報と有限幅での学習を区別し、チェスや将棋の入力との特徴数の差が主に王の位置の掛け合わせによることを示し、既存の教師データで太子の頻度、自玉の升の分布、および自玉が動く着手の割合を数えて、王の位置を掛けたHalfKP型が太子とデータ量の面では成り立つことを確かめたうえで、既存の測定とStockfish、やねうら王、Fairy-Stockfishの一次資料から、採用理由と未検証事項を整理する。 | 2026年10月12日に[ADR use-p-type-input-features-for-the-nnue](../adr/archive/use-p-type-input-features-for-the-nnue.md)でA型を採った。 |
| 2026年10月25日 | [教師データの自己参照による偏りに対する初期対策候補](archived/teacher-generation-initial-candidates.md) | 麒麟の右端配置の偏りを受け、人間の棋譜の開始局面、序盤の制限つき抽選、別系統相手との混合、評価値と勝敗結果の矛盾による選別（WDL選別）と食い違い採取、および局面加工と世代混合の5候補と補足論点を整理する。 | 人間の棋譜は同日の[ADR do-not-use-human-games-to-strengthen-the-engine](../adr/do-not-use-human-games-to-strengthen-the-engine.md)で不採用とし、残る未決候補は2026年11月14日に[nnue-teacher-content-candidates.md](nnue-teacher-content-candidates.md)へ引き継いだ。 |
| 2026年10月28日 | [やねうら王の王手判定と合法手生成の使い分けを審判層の裁定へ応用する調査](archived/yaneuraou-check-detection-for-referee.md) | やねうら王が探索の中で合法手の全件生成を避け、1手の合法性を1手の検査で、王手の有無を利きの逆引きで、連続王手の千日手を整数のカウンタで判定する方法をソースで確かめ、審判層の着手の合法性検査と`repetition:fourfold-draw`の攻撃的着手の判定を動かした駒1枚の生成と利きの逆引きへ置き換える根拠と、駒枯れの猶予の判定を王駒1枚の生成へ置き換える根拠、および合法手なしと詰みの判定を駒ごとの生成で打ち切る案を示す。 | 2026年10月28日に[plans/archived/referee-adjudication-movegen.md](../plans/archived/referee-adjudication-movegen.md)で5件とも採用した。 |
| 2026年10月28日 | [やねうら王の合法手生成の構造をMCTSの葉の全件生成へ応用する調査](archived/yaneuraou-movegen-for-leaf-legal-moves.md) | 審判層の削減後にMCTSの探索の命令数の37.9%を占める`Game::legal_moves`の全件生成について、費用の6割が利きの計算ではなく着手ごとの成りと獅子の捕獲制限の判定にあることをプロファイルで示し、やねうら王が成りの可否を駒ごとの集合演算で決めて着手ごとに盤面を読まない構造から、成りの判定の集合化、獅子の捕獲制限の検査の限定、および出力バッファの再利用の3候補と、過去に棄却した候補`exhaustion:none`との関係を整理する。 | 2026年11月13日に、実際の自己対局の生成の[プロファイル](../measurements/adhoc/zero-selfplay-legal-moves-share.md)で全件生成が生成スレッドの時間の0.42%にとどまったので、利用者が3候補とも不採用と決めた。 |
| 2026年11月3日 | [NNUEの駒配置の偏りを解消する計画草稿への先例からの検討](archived/nnue-placement-bias-notes.md) | 取り下げた草稿`nnue-placement-bias.md`に対し、別系統の開始局面の混合比率、後悔による優先抽出、対局結果への回帰の信号、周辺分布距離の限界、および開始局面依存性など10点を検討する。 | 対局結果への回帰は[plans/archived/nnue-outcome-regression.md](../plans/archived/nnue-outcome-regression.md)で検証し、別系統の開始局面は2026年11月14日に[nnue-teacher-content-candidates.md](nnue-teacher-content-candidates.md)へ引き継いだ。 |
| 2026年11月3日 | [将棋のNNUE学習器tataraからminaseへ移す技法の初期優先順位と費用試算](archived/tatara-nnue-initial-order.md) | 幅128の直接内積A型NNUEを基準として、Pairwise活性化、対局結果の教師への混合、非線形経路の倍率、初期値、隠れ層と幅256、進行度bucket、およびRangerと二乗誤差損失の優先順位と推論費用を試算する。 | Pairwise、初期値、幅256、および隠れ層は2026年11月4日に[plans/archived/nnue-architecture-revision.md](../plans/archived/nnue-architecture-revision.md)で確定し、残る未決候補は2026年11月14日に[nnue-architecture-and-training-candidates.md](nnue-architecture-and-training-candidates.md)へ引き継いだ。 |
| 2026年11月6日 | [NNUEの標準学習レシピの初期比較候補](archived/nnue-standard-recipe-candidates.md) | 第2世代までの学習条件を強豪学習器の一次資料と対照し、学習率の予定の総長と下限、書き出すネット、重み減衰、基準学習率、および損失の形など対局で測る候補を費用順に並べる。 | 2026年11月14日に[plans/archived/nnue-standard-recipe.md](../plans/archived/nnue-standard-recipe.md)で標準学習レシピ全体を確定した。 |
| 2027年1月2日 | [AlphaZero型探索で探索値の混合比を上げたときのリプレイバッファの局面数上限と自己対局の投了および手数上限の候補](archived/alphazero-replay-window-and-resign-calibration.md) | 無人の改善ループ`run-02`で観測されたリプレイバッファの実質拡大と3,000手上限引き分け局の増加を受け、採用局面数上限、複数手連続の投了条件、および3,000手上限引き分け局の除外または結果混合なしの3候補を示す。 | 2027年1月2日の[事前診断](../measurements/adhoc/run-02-resign-and-maxply-diagnostics.md)を受けて候補2を不採用とし、候補1と候補3を[plans/zero-replay-positions-and-max-ply-draw.md](../plans/zero-replay-positions-and-max-ply-draw.md)へ引き継いだ。 |
