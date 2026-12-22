# 複数駒の関係と探索結果を学ぶ評価関数の一次資料

本書は、複数駒の関係を表現する評価関数の構造、深い探索の結果を静的評価へ移す学習手法、および特権情報を用いた蒸留について、2026年9月25日に確認した一次資料を整理した調査メモである。
minaseでの候補案と検証結果は、[探索局面を用いた評価関数の学習の提案](../proposals/archived/search-aware-evaluation.md)、[探索局面を用いた評価関数の学習の設計書](../plans/archived/search-aware-evaluation.md)、および設計判断の記録（ADR）「[探索中に静的評価を呼んだ局面を学習の局面に混ぜない](../adr/do-not-train-on-search-tree-positions.md)」にある。

## 駒配置の入力から関係を表現する方法

駒配置を加算してから非線形変換する評価関数は、入力が1駒単位でも複数駒の関係を表現できる。
やねうら王の`HalfKP`を使う構成では、玉と各駒の位置を入力し、両側の256次元の表現に対して32、32、1の層を適用する。
隠れ層には値の範囲を制限する非線形関数が入り、入力特徴を足すだけの駒位置表とは異なる構成になっている。
これは公式リポジトリにある構成の1つであり、2026年の既定構成や最強構成だという意味ではない。[やねうら王の構成定義](https://github.com/yaneurao/YaneuraOu/blob/c1b80eaa09fe13d5f12b1599d1ae4d53c224de30/source/eval/nnue/architectures/halfkp_256x2-32-32.h)

この表現力は簡単な式でも確認できる。
駒の配置を示す2値の特徴を \(x_i\) とし、\(\rho(z)=\max(0,z)\) と置くと、\(\rho(x_i+x_j-1)\) は2特徴がともに成立するときだけ1になり、\(\rho(x_i+x_j+x_k-2)\) は3特徴の同時成立を表す。
したがって、ニューラルネットワークに全駒の組を明示的に入力しなくても、非線形層は2駒や3駒の配置条件を表現できる。
これは表現可能性の説明であり、有限の隠れ層と訓練データから中将棋で必要な条件を学べることの証明ではない。

差分更新できるニューラルネットワーク（NNUE）の費用削減は、隣接する局面で変わらない入力の加算結果を再利用することによる。
やねうら王の特徴変換部は、変化した特徴の重みを加減して加算結果を更新し、更新できない場合には再計算する。
幅を \(H\)、変わった配置特徴数を \(k\) とすると、この加算部分は概ね \(O(kH)\) になるが、後段の非線形計算と出力計算は残る。
この計算量はコードからの整理であり、実機での実測値ではない。[やねうら王の特徴変換部](https://github.com/yaneurao/YaneuraOu/blob/c1b80eaa09fe13d5f12b1599d1ae4d53c224de30/source/eval/nnue/nnue_feature_transformer.h)

## Stockfishで利きの費用を払う場所

確認したStockfishは、玉と駒配置の`HalfKAv2_hm`、駒間の利きの`FullThreats`、歩同士の関係の`PP_3Wide`を併用する。
構成定義の定数は`L1=1024`、`L2=32`、`L3=32`であり、評価関数の入口は単一のネットワークを呼ぶ。
過去の大きいネットワークと小さいネットワークを切り替える説明を、そのまま現行実装の説明には使えない。[構成定義](https://github.com/official-stockfish/Stockfish/blob/0a215d6c9e48856ef630013b8ab8312941a59057/src/nnue/nnue_architecture.h)、[評価関数の入口](https://github.com/official-stockfish/Stockfish/blob/0a215d6c9e48856ef630013b8ab8312941a59057/src/evaluate.cpp)

`FullThreats`は、駒の種類と位置に加えて、その駒が利かせている相手の種類と位置を符号化する。
相手は敵駒に限定されず、味方を支える関係も含む。
ただし、重複する組合せなどを除いた部分集合であり、現在の実装では王が関わる直接の利きも除外されている。
そのため、この特徴集合を「合法手全体」や「王の危険を完全に表す情報」と解釈することはできない。[利き特徴の定義](https://github.com/official-stockfish/Stockfish/blob/0a215d6c9e48856ef630013b8ab8312941a59057/src/nnue/features/full_threats.h)、[特徴の列挙](https://github.com/official-stockfish/Stockfish/blob/0a215d6c9e48856ef630013b8ab8312941a59057/src/nnue/features/full_threats.cpp)

利きの変更は、駒を置く、除く、動かす処理に結び付けて記録される。
`update_piece_threats`は動いた駒自身の関係だけでなく、遮蔽物の変化によって開閉する長い利きも調べ、その記録からNNUEの入力差分を作る。
特徴の重みを加減する処理には、直前まで計算済みの加算結果を利用する経路と再計算する経路がある。
したがって、評価関数の呼び出しだけを測って費用を比較すると、局面更新へ移った計算を見落とす。[局面更新](https://github.com/official-stockfish/Stockfish/blob/0a215d6c9e48856ef630013b8ab8312941a59057/src/position.h)、[利き変更の計算](https://github.com/official-stockfish/Stockfish/blob/0a215d6c9e48856ef630013b8ab8312941a59057/src/position.cpp)、[加算結果の更新](https://github.com/official-stockfish/Stockfish/blob/0a215d6c9e48856ef630013b8ab8312941a59057/src/nnue/nnue_accumulator.cpp)

公式解説は、中盤では変化する利き特徴数が配置特徴数の3〜4倍になり、メモリ帯域が計算速度を制約すると説明する。
その対策として利きの重みを8ビット整数で保存し、加算時に16ビット整数へ変換する。
これは利きを安く使う実装上の根拠であり、利きの費用が0になる根拠ではない。[Stockfish公式解説のFull_Threats節](https://official-stockfish.github.io/docs/nnue-pytorch-wiki/docs/nnue.html#full_threats-feature-set)

`PP_3Wide`は、同じ筋と隣接する筋にいる歩の組を扱う。
変更前後の歩の配置が同じなら処理を終え、変わった歩と関係する組だけを更新する。
この例は、評価へ加える関係を限定し、その関係が変わる条件も限定する設計の先例になる。[対象となる筋の定義](https://github.com/official-stockfish/Stockfish/blob/0a215d6c9e48856ef630013b8ab8312941a59057/src/bitboard.h)、[歩の組の差分更新](https://github.com/official-stockfish/Stockfish/blob/0a215d6c9e48856ef630013b8ab8312941a59057/src/nnue/features/pp_3wide.cpp)

将棋にも利き数をNNUEへ入れる実装がある。
やねうら王の`HalfKPE9`は、玉の位置と駒の位置に、先後それぞれ0、1、2以上の3段階へまとめた利き数を組み合わせる。
ただし、この実装は利きの盤面情報を維持するライブラリへ依存し、動かなかった駒についても前後の利き数を比較するために走査する。
先行例から借りる場合は、特徴の式と、それを支えるデータ構造の両方が費用になる。[HalfKPE9の定義](https://github.com/yaneurao/YaneuraOu/blob/c1b80eaa09fe13d5f12b1599d1ae4d53c224de30/source/eval/nnue/features/half_kpe9.h)、[HalfKPE9の更新処理](https://github.com/yaneurao/YaneuraOu/blob/c1b80eaa09fe13d5f12b1599d1ae4d53c224de30/source/eval/nnue/features/half_kpe9.cpp)

## 深い探索を教師にする先行研究

深い探索の結果を静的評価へ移す発想自体は、既存研究で明示的に扱われている。
VenessらのRootStrapは、ある局面の静的評価を、その同じ局面で行った深い探索の値へ近づける。
TreeStrapは対象を探索木の内部へ広げ、棋譜に現れる局面と探索中に評価する局面の分布が異なる問題にも対処する。
論文は、探索中の異常な評価が根へ伝播して着手を変えることを、この拡張の動機として挙げている。[Venessほか、Bootstrapping from Game Tree Search、2009年、§1、§3](https://papers.nips.cc/paper_files/paper/2009/file/389bc7bb1e1c2a5e7e147703232a88f6-Paper.pdf)

同論文では、αβ探索の途中で得た値の種類を保持する。
打ち切られた節点の値は上界か下界なので、その範囲を静的評価が逸脱した側にだけ損失を与える。
現代的な枝刈りを含む探索では、その上下界も探索手続きに依存するため、ゲーム理論的な値の厳密な上下界と同一視しない。[同論文、§4](https://papers.nips.cc/paper_files/paper/2009/file/389bc7bb1e1c2a5e7e147703232a88f6-Paper.pdf)

TDLeafは別の教師の作り方を採る。
探索で選ばれた主要変化の末端の評価を、後続局面で得た探索値へ近づけることで、時間差学習とゲーム木探索を結び付ける。
この方法は、棋譜の数手後の評価値を無条件に平均して現在局面へ貼る処理とは異なる。
後続の着手に誤りが含まれる可能性もあるため、現在局面で両者が最善に応じる値を学ぶ目的には、同一局面からの深い探索による再評価の方が直接対応する。[Baxterほか、TDLeaf、1999年](https://arxiv.org/abs/cs/9901001)

候補の評価関数に局面を選ばせてから教師へ問い合わせる反復にも先行研究がある。
DAggerは、学習中の方策自身が訪れる状態を専門家にラベル付けしてもらい、それまでのデータと合わせて再学習する。
これは、固定した教師の棋譜だけで学ぶ場合に生じる状態分布の違いへ対処する仕組みである。
ただし、原論文の保証は方策模倣の設定に関するものであり、評価関数の回帰学習へそのまま移せる定理ではない。[Rossほか、A Reduction of Imitation Learning and Structured Prediction to No-Regret Online Learning、2011年、Algorithm 3.1](https://proceedings.mlr.press/v15/ross11a/ross11a.pdf)

Expert Iterationは、探索による改善と、その結果の学習を反復する。
Hexでの実験では、最善手1個だけを正解にする方式に加えて、探索中の各手の訪問割合を教師にする方式を比較し、後者の方が強くなった。
論文は、今後の探索が採用されなかった手の相対的な評価にも依存するため、その情報を学ぶ必要があると説明する。[Anthonyほか、Thinking Fast and Slow with Deep Learning and Tree Search、2017年、§4.2](https://arxiv.org/pdf/1705.08439)

## 利きを学習時だけ使う蒸留

学習時にだけ高価な特徴を使い、実行時には軽い入力だけを使う方法は、特権情報を用いた学習と知識蒸留の枠組みに含まれる。
Lopez-Pazらは、通常入力とは異なる表現を使う教師から、その表現を実行時には使わない生徒へ出力を学習させる方法を定式化している。
この枠組みは、正確な利きや駒同士の関係を計算する大きな教師と、配置特徴だけを差分更新する小さな生徒を分離する根拠になる。[Lopez-Pazほか、Unifying distillation and privileged information、2016年、§2、§3](https://arxiv.org/pdf/1511.03643)

ただし、利きが生徒の入力から一意に決まる場合、特権特徴を持つ教師は新しい局面情報を追加しない。
小さな生徒が長い射線や複雑な捕獲条件を表現できない場合、蒸留でその容量制約を消すこともできない。
一般の特権特徴の蒸留でも、教師の予測力を強めれば生徒が単調に改善するという関係は成立しないことが報告されている。[Yangほか、Toward Understanding Privileged Features Distillation in Learning-to-Rank、2022年](https://arxiv.org/pdf/2209.08754)

## 適用の限界

深い教師探索はゲーム理論的な値の証明ではない。
学習できるのは、使った探索手続きと予算の範囲で得られた近似であり、未知の局面での評価値の急落を完全に防ぐ保証はない。
評価値の急落を評価関数の失敗と判定するには、まず同じ局面を深さや予算だけ変えて再評価し、実際の悪手、探索による見落とし、評価の尺度、手番の符号の違いを分ける必要がある。

中将棋では、盤面に同じ駒があっても、適用規則や履歴によって合法手や決着条件が異なる場合を考慮する必要がある。
本プロジェクトの規則でも、先獅子による捕獲禁止は直前の1手に依存し、同一局面の判定では駒配置以外の状態も扱う。[競技規則の第15条と第24条](../rules/chu-shogi.md)

生徒となる評価関数の入力からその違いを捨てると、異なるゲーム状態が同じ入力へ写り、単一の評価値で両方を正確に表すことはできない。
獅子の捕獲条件や複数の王駒の扱いも含め、何を局面状態とするかを学習器と探索器で一致させることが先に必要になる。
Stockfishの特徴の除外規則や将棋の玉を基準とする構成を、そのまま採用する根拠は本調査からは得られない。

## 確認した版

Stockfishのコードは、`master`のコミット`0a215d6c9e48856ef630013b8ab8312941a59057`を確認した。
コミット日時は2026年9月22日であり、上のコードへのリンクはこの版へ固定してある。
公式NNUE解説は更新される文書なので、本書の閲覧日は2026年9月25日として扱う。

やねうら王のコードは、`master`のコミット`c1b80eaa09fe13d5f12b1599d1ae4d53c224de30`を確認した。
コミット日時は2026年9月14日であり、上のコードへのリンクもこの版へ固定してある。
本書のために学習、棋力測定、速度測定は実施していない。
