# lishogi Bot接続の設計書

## 先に読む要約

本マイルストーンは、minaseをオンライン対局サイトlishogiへBotアカウントとして接続し、人間および他のBotと中将棋を公開対局できるようにする。
接続には、lishogiのBot API（lichess由来の、Botアカウントが対局イベントを受け取り着手を送るためのHTTPインターフェース）とUSIエンジンを仲介するPython製ブリッジLishogi-Botをそのまま使い、minase側にはブリッジ専用のコードを書かない。
配備は、固定した版のLishogi-Botとminaseのmasterの最新コミットを1つのDockerイメージにまとめ、運用機ではそのイメージを認証トークンだけを与えて起動する形にし、その一式は別リポジトリ`minase-lishogi-bot`に置いてminase本体にlishogi接続の知識を持ち込まない。
minaseは[外部対局接続](engine-connectivity.md)でLishogi-Botの送信系列に対応済みなので、本マイルストーンの主な作業は、実接続で初めて問題になる3点の解消である。
第1に、lishogiの反復裁定（同一局面の繰り返しによる終局の判定、chu-shogi.md第24条と第31条）は「対局開始または直前の不可逆手の直後から、可逆手が12手以上続いている」ことを前提条件にする。不可逆手とは、元の局面へ戻れなくなる着手であり、中将棋では捕獲、成り、歩兵または香車の着手を指す。それ以外の着手を可逆手という。同じ局面が4回現れた時点で裁定する現行のminaseは、この前提条件を持たないためlishogiより先に対局を終局と判断し、次に届く`position`を拒否して着手不能になり得る。この差を規則R1の定義と実装の訂正で解消する。
第2に、Lishogi-Botは自分の残り時間から固定の余裕、受信からの経過時間、加算、および秒読みを引いた値を`btime`または`wtime`として送り、秒読みの回数は送らない。この換算の下でminaseの時間管理が安全側に働くことと、着手がサーバへ届くまでの遅延を含めて時間切れが起きないことを確かめる。
第3に、Botアカウントの作成、認証トークンの管理、公開の範囲（非レート対局から始めてレート対局へ広げる順序）を運用手順として定める。
完了条件は、非レートの公開対局10局とレート対局10局で、受諾した全対局を母数として着手拒否、時間切れ、エンジン異常、および裁定の不一致が0件であることである。

## 状態

本書は中断の時点で凍結した記録であり、以後の変更を反映しない。
現行の仕様はコードのコメントに、設計判断は[docs/adr/](../../adr/README.md)にある。
状態は中断である。
2026年9月4日に起案し、2026年9月12日に着手して、2026年12月21日に利用者の決定で中断した。
フェーズ1の反復規則R1の整合（可逆手12手連続の前提条件の取り込みと実対局棋譜のリプレイ照合）および公開Botアカウントの立ち上げは完了した。
しかし、上流`TheYoBots/Lishogi-Bot`のフォークと別リポジトリ`minase-lishogi-bot`に分かれた構成では中将棋の時計換算、再接続、および先読み制御の不具合が繰り返し生じたため、専用ブリッジを本リポジトリの`tools/lishogi-bot/`に新規実装する後継計画[lishogi Bot専用ブリッジの新規実装と単一リポジトリへの統合](lishogi-bot-bridge.md)へ置き換えて閉じた。
本書で確定した反復規則R1の仕様は[chu-shogi.md](../../rules/chu-shogi.md)第31条および`crates/minase-core/src/game/repetition/r1.rs`が引き継ぎ、審判層での整合と自己対局の逐次検定（GSPRT）の対象外とする判断は[R1反復前提条件のADR](../../adr/align-r1-repetition-with-scalashogi-twelve-reversible-ply-prerequisite.md)へ、後継ブリッジによる定常運用と事後照合の手順は[lishogi Botの運用手引き](../../guides/lishogi-bot.md)へ移した。

## 目的

minaseを、lishogiのBotアカウントとして人間および他のBotと対局できる状態に置く。
対象は、Lishogi-Botを介したUSI接続だけであり、CECPおよび自作GUIは扱わない。
接続の成立に加えて、公開対局で規則の不一致や時間切れによる不本意な負けを出さないことを、対局記録の事後照合で保証する。

## 適用範囲

本マイルストーンでは、次の作業を行う。

- 規則R1の反復裁定へ、lishogiの規則ライブラリscalashogiが実装する前提条件を取り込み、chu-shogi.md、`crates/minase-core/src/game/repetition/r1.rs`、`crates/minase-core/src/game/adjudication/`、および`crates/minase-core/src/game/referee.rs`を更新する。
- lishogiの実対局のうち、この前提条件で裁定が分かれる対局をリプレイ照合のフィクスチャへ追加し、取得スクリプト`scripts/lishogi/fetch_lishogi_replays.py`の初期局面の扱いを直す。
- 固定した版のLishogi-Botとminaseのmasterを1つのDockerイメージにまとめるDockerfile、ビルドと起動を行うcompose定義、minase用の設定ファイル、および運用手順を、別リポジトリ`minase-lishogi-bot`に置く。
- Botアカウントの作成と昇格、認証トークンの管理、およびエンジンバイナリの固定手順を定める。
- 非レート対局とレート対局の2段階で公開運用し、対局記録の事後照合で異常0件を確認する。

次の項目は対象外とする。

- ponder。導入と有効化は[USI先読み](ponder.md)が扱い、2026年9月21日に有効にした。
- 通信対局（correspondence）。Lishogi-Botの設定で受け付けない。
- 自前のブリッジの実装、Lishogi-Botの改変、およびminaseへのBot API対応の組み込み。
- 探索、評価、時間管理の予算式の変更。時間管理に欠陥が見つかった場合は、本マイルストーンを待機中にして段階計画側で修正する。
- 定跡と引き分け提案。
- チャットへの応答機能の拡張。Lishogi-Botの既定の挨拶文を設定するにとどめる。

評価値による任意投了のUSI層の契約と、`bestmove resign`を対局APIの投了へ写すブリッジの改修は、[USI投了](usi-resignation.md)が定める。

## 依存関係

- [外部対局接続](engine-connectivity.md)は完了済みであり、Lishogi-Botの送信系列への対応、`--rules lishogi`の前提、および`position`失敗後の探索禁止をそのまま使う。
- [プロトコル層](protocol-layer.md)の拡張SFEN、指し手表記、規則セット名`lishogi`、およびリプレイ照合`crates/minase-core/tests/lishogi_replay.rs`をそのまま使う。
- [棋力向上段階2](strength-stage2.md)の時間管理（秒読みを含む予算式）を前提とする。本マイルストーンはこれを変更しない。
- [ローカルルール13コードの実装](local-rules.md)が所有するR1の実装を、本マイルストーンのフェーズ1で改める。改めた後のR1の正は本設計書ではなくchu-shogi.md第31条である。
- 棋力向上の段階計画とは独立に進められる。運用に使うエンジンはビルド時点のmasterのバイナリであり、段階計画の進行による差し替えは運用上の更新であって本設計書の変更を要しない。

## 設計判断

| 項目 | 決定 |
|---|---|
| ブリッジ | TheYoBots/Lishogi-Botを固定した版（コミット17c16bc、2024年10月26日）でそのまま使う。Rustで自前のブリッジを書く案は、Bot APIのイベントストリーム、対局の受諾、時計の換算、切断からの再接続を再実装する費用に対して、minase側に得られる利点がないため棄却した。Lishogi-Botの改変も、上流の更新へ追従する費用が増えるため行わない。 |
| 配備 | Lishogi-Botとminaseを1つのDockerイメージにまとめ、compose定義で起動する。配備一式はminaseとは別のリポジトリ`minase-lishogi-bot`に置く。minaseはUSIエンジンとして呼ばれる側であり、本リポジトリにlishogi接続の設定や手順を置く理由がないためである。Lishogi-Botが固定する依存パッケージはPython 3.11で検証されているので、イメージの基底をpython:3.11に固定し、運用機のPython版に依存しない。運用機にPythonの仮想環境とRustのツールチェーンを置いてリポジトリの外でLishogi-Botを動かす案は、運用機ごとに環境が変わり、エンジンと設定の組合せを再現できないため棄却した。 |
| エンジンの指定 | `--protocol usi --rules lishogi`を必須とする。他の規則セットでの公開対局は、lishogiの裁定との互換性を保証しないため行わない。Lishogi-Botの`engine_options`は使えない。`engine_options`を与えるとLishogi-Botは起動コマンドを引数つきのリストのまま`shell=True`で`Popen`に渡すので、引数はシェルの位置引数になってエンジンへ届かず、`--protocol`を欠いたminaseは直ちに終了する（engine_wrapper.py `create_engine`、engine_ctrl/usi.py `open_process`。イメージ内で再現を確認した。[ブリッジ経由のエンジン起動は設定どおりに起動されることを実際に確かめる](../../lessons/verify-bridge-launch-path.md)）。このため、引数を固定したシェルスクリプト`minase-lishogi`（`minase-lishogi-bot`リポジトリ）をイメージへ入れ、`engine.name`にそれを指定する。 |
| エンジンバイナリ | `minase-lishogi-bot`のcompose定義がminase-guiと同じ方式でGitHubの`minase.git`を名前付きビルド文脈として渡し、ビルド時にデフォルトブランチ（master）の最新コミットを取得してイメージ内でビルドする。masterは棋力向上の段階が完了した状態を表すので、これで公開運用のエンジンは段階の完了時点に固定される。ビルド時点のコミットは`git ls-remote`で確かめて運用記録に残す。作業ツリーをビルド文脈にすると開発中の変更が公開対局へ混入するため、ローカルのディレクトリをビルド文脈にしない。 |
| 反復裁定の差 | R1の定義と実装をscalashogiに合わせて訂正する仕様変更を行う。差をUSI層で吸収する案（終局後の`position`を許容する）は、規則の曖昧さをコード側で補わないchu-shogi.mdの方針と、暗黙のフォールバックを置かない方針に反するため棄却した。差を放置する案は、minaseが先に終局と判断した対局で`bestmove`を返せず時間切れ負けになるため棄却した。詳細は「反復裁定の整合」の節に記す。 |
| R1訂正の採否判定 | SPRTの対象外とし、利用者の裁定で採用する。理由は「反復裁定の整合」の節に記す。 |
| 公開の順序 | 非レート対局だけを受け付ける段階を先に置き、異常0件を確認してからレート対局を有効にする。Lishogi-Botには挑戦者を限定する設定がないため、非レート段階でも不特定の相手と対局する。 |
| 認証トークン | 環境変数`LISHOGI_BOT_TOKEN`で渡し、設定ファイルにもリポジトリにも書かない。 |
| 同時対局数 | 1とする。複数対局は探索スレッドと置換表を対局間で奪い合い、時間切れの原因になるためである。 |
| ponder | 有効にする。minaseはponder（相手の手番中に先読みする機能）を実装しており、`bestmove`に予想手を付け、`go ponder`と`ponderhit`に対応する。`USI_Ponder`は宣言せず、Lishogi-Botも送らない。ブリッジは、中将棋の先読みの局面と的中の判定、および秒読みの消化中の`go ponder`の時計引数を直したフォークstepney141/lishogi-botを固定して使う。先読みの間も`Threads`の数だけCPUを使うので、コンテナのCPU数は「`Threads`×同時対局数」を下回らないようにする。固定コミット、minase、または設定を変えたときは、`minase-lishogi-bot`の`ponder_check.py`をイメージの中で実行して通信を確かめる。設計と測定は[USI先読み](ponder.md)が所有する。 |
| 秒読みの回数 | 秒読みつきの対局を受け付け、minaseは秒読みを1回として扱う。Lishogi-Botは秒読みの回数を挑戦の受諾判定にもUSIにも使わないため、minaseは回数を知り得ない。回数が実際には複数あっても、1回と仮定した予算は実際の上限を超えないので、安全側に働く。 |
| 時間制御の受付範囲 | 超早指し（ultraBullet、bullet）と通信対局は受け付けない。持ち時間が短い対局では、Lishogi-Botが引く固定の余裕と通信遅延が1手あたりの思考時間を上回り、実力と無関係な時間切れが増えるためである。受け付ける下限と秒読みの上限は運用パラメータであり、設定ファイルで変える。 |

## 反復裁定の整合

### 差の内容

scalashogiは、反復の裁定に2つの条件を課す（`History.scala`の`isRepetition`）。
第1に、同じ手番の局面が4回現れていること。
第2に、局面ハッシュの履歴が12個を超えていること。
履歴は対局開始時に空であり、最初の可逆手で、その着手の前の局面と後の局面の2つが入り、以後は可逆手のたびに着手後の局面が1つ増える。
不可逆手が指されると、履歴はその直後の局面1つだけを残して空になる（`Situation.scala`）。
したがって第2の条件は、対局開始または直前の不可逆手の直後から、可逆手が先後合計で12手以上続いていることと同じである。
中将棋の不可逆手は、捕獲、成り、および歩兵または香車の着手である（`variant/Chushogi.scala`の`isIrreversible`）。

取り込み前のchu-shogi.md第31条のR1と`crates/minase-core/src/game/repetition/r1.rs`は、第1の条件だけで裁定していた。
そのため、不可逆手の直後から双方がじっと（chu-shogi.md第3条、駒を動かさずに手番を渡す着手）を繰り返す2手周期の反復では、不可逆手の直後の局面を1回目として2手ごとに同じ局面が現れるので、minaseは6手後の4回目で裁定するのに対し、lishogiは12手後まで裁定しない。
lishogiの全棋譜との照合（2026年8月26日、GitHub issue #5）で現存した差異はこの1種類だけであり、その実例が対局uy7y6mP6、EHUTJJu4、およびA4EO2swaの3局である。

差が問題になるのは片方向だけであった。
不可逆手の後には、それ以前の局面が再現し得ないため、履歴を空にする処理は裁定の対象となる局面を変えない。
したがってlishogiの裁定条件を満たす局面は必ずminaseの裁定条件も満たし、lishogiが裁定する局面ではminaseも同じ手か、それ以前の手で必ず裁定している。
逆に、lishogiが裁定しないままminaseだけが先に裁定する場合があり、この場合だけが問題になる。
minaseが先に終局と判断すると、`Engine`は`Finished`になり、lishogiが対局を続けて次に送る`position`は終局後の着手を含むため拒否される。
拒否後の`go`は[外部対局接続](engine-connectivity.md)の契約どおり`bestmove`を返さず、Lishogi-Botは`bestmove`を待ち続けて時間切れになる。

### 取り込み方

chu-shogi.md第31条のR1の規則文は、裁定の前提条件として「対局開始または直前の不可逆手の直後から、可逆手が先後合計で12手以上続いていること」を持ち、不可逆手の定義を典拠のscalashogiの実装に合わせて定める。
取り込み前の条文は4回目の出現で無条件に裁定していたので、これは裁定される局面の集合を狭める仕様変更である。
R1はLishogiの規則として定義されたコードであり、変更の目的は典拠への適合である。
攻撃的着手の判定区間は、最初の出現から裁定の時点までであり、前提条件によって裁定が5回目以降の出現まで遅れても区間はそこまで延びる。
R2とR3は変えない。

実装の境界は次のとおりである。
着手が不可逆かどうかは、`crates/minase-core/src/game/repetition/r1.rs`の`move_is_irreversible`が着手の巻き戻し情報`Undo`（移動前の駒種と捕獲した駒）から判定する。
`Game::play`は`Undo`を`AdjudicationState::record_move`へ渡し、そこから同じファイルのR1の履歴へ不可逆かどうかを伝える。
R1の履歴は、直前の不可逆手からの可逆手の数を持ち、対局開始時は0、不可逆手のたびに0へ戻し、裁定の判定に前提条件を加える。
詰み判定が仮想着手を評価する経路（`candidate_is_immediate_win`）も同じ関数で判定し、仮想着手が不可逆手なら反復は成立しない。

探索部は、読み筋の中で対局履歴と同じ局面が再び現れると、その枝を引き分けの評価値で打ち切る。
これは手を選ぶための評価であって規則の裁定ではなく、4回目の出現や前提条件を待たずに2回目の出現で働くので、前提条件の追加によって変えない。
この評価は対局の同期には影響しない。
探索が引き分けと評価した手を指してもlishogiが裁定しなければ対局は続き、minaseは次の`position`を受理して探索を続けるだけである。

### 採否判定をSPRTの対象外とする理由

この変更は探索、評価、時間管理を変えず、対局が終局する時点だけを変える。
コミット対コミットの自己対局では、審判層と両エンジンが同じ規則コードを解釈するため、旧コミットのエンジンは新しい審判層が続行する対局を終局済みと判断して`go`に応答できず、反則負けになる。
この測定が捉えるのは規則の不一致であって棋力ではないので、SPRTは採否の根拠にならない。
したがって採否は利用者の裁定によるものとし、正しさの根拠は次の検証に置く。

### 検証

上記3局をリプレイ照合のフィクスチャへ追加し、終局裁定がlishogiと一致することを確認する。
追加は`scripts/lishogi/fetch_lishogi_replays.py`の対象棋譜へ加えて再生成する。
このスクリプトはlishogi APIの現行の欄名`initialSfen`を読んで初期局面をフィクスチャへ格納し、`crates/minase-core/tests/lishogi_replay.rs`はその局面から再生を始める。
uy7y6mP6は標準初期局面から始まり、9手目に同一局面が4回目に現れるが可逆手が8手しかないため裁定されず、128手目の王駒捕獲で終わる。
EHUTJJu4とA4EO2swaは4欄のSFENで与えられる途中局面から始まり、双方のじっとの往復で可逆手12手目に裁定される。
この2局は2023年4月の対局であり、lishogiが反復による終局に`repetition`の状態名を割り当てる前（scalashogiのコミットfe9ccf8、2023年5月20日）なので、APIは`draw`を返す。
スクリプトは、この2局に限って対局日がその日付より前で状態が`draw`であることを検査したうえで`repetition`として保存する。

## 配備と接続

### 配備の分担

lishogiへの配備一式は、別リポジトリ`minase-lishogi-bot`（本リポジトリ直下に同名のシンボリックリンクを置き、gitでは無視する）が持つ。
そこには、固定した版のLishogi-Botとminaseのmasterを1つのDockerイメージにまとめるDockerfile、GitHubのminaseを名前付きビルド文脈として渡すcompose定義、Lishogi-Botの設定`config.yml`、起動引数を固定したラッパー`minase-lishogi`、および運用手順のREADMEがある。
minase本体はUSIエンジンとして呼ばれる側であり、lishogi接続の知識を持たない。
本設計書がminase側に求めるのは、`--protocol usi --rules lishogi`で起動されたときにLishogi-Botの送信系列で対局を進められることと、lishogiの裁定と一致することだけである。

`minase-lishogi-bot`のcompose定義は、GitHubのminaseのmasterをビルド文脈にするので、作業ツリーの未コミットの変更はイメージへ入らない（[長時間の生成は生成コミットを固定したworktreeで実行する](../../lessons/pin-generation-binary-to-worktree.md)と同じ趣旨）。
ラッパーが必要なのは、Lishogi-Botの`engine_options`が起動引数をエンジンへ届けないためである（「設計判断」の節、[ブリッジ経由のエンジン起動は設定どおりに起動されることを実際に確かめる](../../lessons/verify-bridge-launch-path.md)）。

### 対局進行

Lishogi-Botは対局を1局受諾するたびにエンジンプロセスを起動し、終局時に`quit`で終了させるので、置換表や`Engine`の状態は対局間に持ち越されない。
`usinewgame`と`gameover`は送られない。
変種は、対局ごとの最初の探索の前に`setoption name USI_Variant value chushogi`で1回だけ通知され、以後は`position`と`go`の反復になる。
これらはいずれも外部対局接続の台本テストが固定している系列である。
`go_commands`による深さやノード数の上書きは時間管理を無効にするため与えず、`move_overhead`は1,900ミリ秒を明示する（雛形の値と、項目を省略したときのコード上の既定値1,000ミリ秒が異なる）。

### 時計の換算

Lishogi-Botは、自分の手番で`go`を送る前に、lishogiから受け取った残り時間から`move_overhead`と受信からの経過時間を引いて0で切り上げ、さらに秒読みと加算を引いて0で切り上げた値を`btime`または`wtime`に入れる。
秒読みと加算は、それとは別に`byoyomi`、`binc`、`winc`として送る。
各対局の最初の1手だけは、時計の引数ではなく固定の`movetime`で探索する。
持ち時間が残っている間は、minaseが受け取る残り時間は実際より`move_overhead`以上少なく、秒読みと加算を予算式が足し戻しても実際の上限を超えない。
一方、持ち時間が秒読みに近いか秒読みに入っている間は、切り上げによって`btime`が0になり、`move_overhead`の減算は効かない。
このときminaseの予算式は秒読みの8割を上限にするので（`crates/minase/src/search/alphabeta/time.rs`）、サーバへの送信遅延に使える余裕は秒読みの2割だけである。
したがって秒読みの短い対局ほど余裕が小さく、安全性は換算式からは導けず、後述の端到端の実測で確かめる。
lishogiの秒読みは複数回（periods）を持ち得るが、Lishogi-Botは回数を送らないので、minaseは1回として扱う（「設計判断」の節）。

サーバの時間切れ判定は、minaseが`bestmove`を出してからLishogi-Botが着手をHTTPで送り、サーバが受け取るまでの遅延を含む。
そのため、エンジン内部の予算が受信した残り時間の内側に収まることだけでは不十分であり、対局イベントの受信からサーバの着手受理までを端到端で測り、最小の余裕を記録する。
測定は、Lishogi-Botの詳細ログから`go`の引数、`bestmove`の時刻、および着手送信の時刻を取り出し、lishogi側の時計と突き合わせて行う（[時間管理を変える前に保存記録から時計を再構成する](../../lessons/reconstruct-clock-from-match-records.md)）。
余裕が不足して時間切れが起こる場合は、`move_overhead`を増やして対処せず、本マイルストーンを待機中にして時間管理側を修正する。

### 開始局面

Lishogi-Botは、途中局面から始まる対局では`initialSfen`をそのままminaseへ渡す一方、自分の手番判定には着手数だけを使う。
後手番から始まる局面では両者の手番判定が食い違うが、lishogiがBotへの挑戦で途中局面の開始を許すかどうかは未確認である。
フェーズ2の接続試験として、利用者が自分の通常アカウントからBotアカウントへ途中局面からの挑戦を送って可否を確かめ、許される場合は先手番開始と後手番開始の両方を試す。
後手番開始でLishogi-Botが正しく動かない場合は、上流を改変しない方針に従い、この開始形の対局を受け付けない設定または運用（挑戦の手動拒否）を定めて記録する。

## 実装フェーズ

### フェーズ1　反復裁定の整合

chu-shogi.md第31条のR1へ前提条件を追記し、`crates/minase-core/src/game/referee.rs`、`crates/minase-core/src/game/adjudication/`、および`crates/minase-core/src/game/repetition/r1.rs`を更新し、単体テストとリプレイ照合の対局を追加する。
単体テストは、対局開始直後、不可逆手の直後、および仮想着手の判定経路の3つの境界を含める。
完了条件は、`cargo test`が通り、追加した対局の終局裁定がlishogiと一致し、既存の全フィクスチャの結果が変わらないことである。
着手前に、R1の条文変更とSPRT対象外の扱いについて利用者の裁定を得る。

### フェーズ2　環境の構築

別リポジトリ`minase-lishogi-bot`にDockerfile、compose定義、設定ファイル、および運用手順を書き、masterからイメージを作る。
イメージ内でminaseがUSIの握手に応答し、Lishogi-Botが設定ファイルからminaseを起動できることを確かめる。
利用者がBotアカウントを作成し昇格する。
途中局面からの挑戦の可否を確かめる（「開始局面」の節）。
完了条件は、Lishogi-Botがサーバへ接続して挑戦の待受に入り、ログに認証エラーがないことである。

### フェーズ3　非レート対局の公開運用

非レート対局だけを受け付けて運用し、受諾した対局が10局に達した時点で事後照合を行う。
10局には、Bot相手の対局と秒読みつきの対局をそれぞれ1局以上含める。
完了条件は、「検証」節の事後照合で、この10局の異常が0件であることである。
異常があれば運用を止め、原因を特定して修正してから局数を数え直す。

### フェーズ4　レート対局の有効化

設定の`modes`へ`rated`を加えて運用し、受諾したレート対局が10局に達した時点で、端到端の時計の確認を含むフェーズ3と同じ事後照合を行う。
完了条件は、この10局の異常が0件であることであり、異常時の扱いもフェーズ3と同じである。

## 検証

- `cargo test`、`cargo clippy --all-targets`、`cargo fmt --all -- --check`、`git diff --check`をフェーズ1の完了条件とする。
- リプレイ照合`crates/minase-core/tests/lishogi_replay.rs`が、追加した対局を含む全局で各手の合法性と終局裁定の一致を報告する。
- 公開運用の事後照合は、受諾した全対局を母数とする。完走した対局は、lishogi APIから取得してminaseの`--rules lishogi`で再生し、各手の受理と終局裁定の一致を確かめる。取得と照合は、lishogi全棋譜照合で使った方式（`/api/games/user/<Bot名>?perfType=chushogi&moves=true`で取得し、USIの`state`で照合する）を踏襲する。
- 完走しなかった対局は、無活動による中断（abort）、相手の切断、Lishogi-Botの通信例外、および対局ストリームの終了に理由を分け、minase側に起因するものが0件であることを確かめる。相手の切断と相手による中断は異常に数えない。
- 同じ対局群について、Lishogi-Botのログから次の件数を数える。`position`の拒否、`bestmove`の欠落、エンジンプロセスの異常終了と残存、および時間切れ負け。いずれも0件であることを要する。
- 秒読みつきの対局を1局以上含め、ログの`go`引数から再構成した時計がlishogi側の時計と一致し、対局イベントの受信からサーバの着手受理までの端到端の時間が残り時間の内側に収まっていること、およびその最小の余裕を記録する。

## 完了条件

- chu-shogi.md第31条のR1にlishogiの前提条件が記され、実装とリプレイ照合がそれに一致している。
- 別リポジトリ`minase-lishogi-bot`にDockerfile、`compose.yml`、`.env.example`、`config.yml`、ラッパー`minase-lishogi`、および運用手順があり、いずれも認証トークンを含まず、compose定義で作ったイメージにマウントした`config.yml`からLishogi-Botがminaseを起動できる。
- 非レート対局10局とレート対局10局が受諾され、事後照合で`position`の拒否、`bestmove`の欠落、エンジン異常、時間切れ負け、minase側に起因する未完走、および裁定の不一致がいずれも0件である。
- 非レート対局にBot相手の対局と秒読みつきの対局が含まれ、端到端の時計の再構成と最小の余裕が記録されている。
- 途中局面からの挑戦の可否が確認され、許される場合は先手番開始と後手番開始の接続試験が記録されている。
- docs/research/protocols/usi-lishogi.mdの「lishogiへのエンジン接続経路」の章に、Lishogi-Botの時計の換算（余裕、経過時間、秒読み、加算の減算と別項目での送信、最初の1手の`movetime`）、対局ごとのプロセス起動と終了、`USI_Variant`の送信回数、および`engine_options`が引数を捨てる挙動が、参照した版つきで追記されている。
- 本節の検証手順がすべて成功する。

## 参考資料

- `minase-lishogi-bot`（本リポジトリの隣に置く配備一式のリポジトリ）。Dockerfile、`compose.yml`、`.env.example`、`config.yml`、`minase-lishogi`、およびアカウント昇格から事後照合までの運用手順を持つ。
- TheYoBots/Lishogi-Bot（lishogi Bot APIとUSIエンジンのブリッジ、コミット17c16bc、2024年10月26日）。設定の雛形`config.yml.default`、認証トークンの環境変数による上書き`config.py`、エンジンの起動引数の組み立て`engine_wrapper.py`、時計の換算`lishogi-bot.py`の`adjust_game_time`と`play_midgame_move`、`go`の組み立て`engine_ctrl/usi.py`、エンジンの起動と終了`play_game`、変種通知`set_variant_options`、途中局面の手番判定`model.py`を参照した。<https://github.com/TheYoBots/Lishogi-Bot>
- WandererXII/scalashogi（lishogiサーバの規則ライブラリ、コミット9a1c2c3、2026年3月18日）。反復裁定の前提条件`History.scala`の`isRepetition`、履歴の更新`Situation.scala`、および不可逆手の定義`variant/Chushogi.scala`の`isIrreversible`を参照した。<https://github.com/WandererXII/scalashogi>
- GitHub issue #5。lishogiの全棋譜をminaseで再生して差異を確認した記録。反復裁定の前提条件の差と実例3局はここで判明した。
- [docs/research/protocols/usi-lishogi.md](../../research/protocols/usi-lishogi.md)。USIの仕様、lishogi系の表記、およびLishogi-Botの接続経路の調査記録。
- [外部対局接続](engine-connectivity.md)。Lishogi-Bot経路の対局進行の契約。
