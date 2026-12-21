# lishogi Bot専用ブリッジの新規実装と単一リポジトリへの統合

## 先に読む要約

本計画は、オンライン対局サイトlishogi上で中将棋の思考プログラム（エンジン）であるminaseを公開Botアカウント`minase-bot`として運用するための中継プログラム（以下、**ブリッジ**）とDockerコンテナの配備設定一式を、本リポジトリ内の`tools/lishogi-bot/`に新規実装して統合する。
これまでの運用では、lishogiのBot向けHTTP通信規約である**Bot API**と、将棋エンジンが標準入出力でやり取りする通信規約である**USI**（Universal Shogi Interface）を仲介する汎用プログラムLishogi-Botのフォークリポジトリ`lishogi-bot`、およびDocker設定を置く配備用リポジトリ`minase-lishogi-bot`の2つを、エンジン本体のリポジトリとは別に管理していた。
この3リポジトリに分散した構成では、9×9盤の標準将棋を前提とした上流コードの構造から時計換算や手番判定の不具合が繰り返し生じたほか、変更のたびに検査を自動実行する継続的インテグレーション（以下、**CI**）がなく、配備側も隣のディレクトリにあるフォークの作業ツリーをコミットを固定せずにビルドへ取り込んでいたため、未検証の変更がエンジン更新時に混入した。
そこで本計画では、上流フォークと別リポジトリ配備を廃止し、中将棋Botに必要な機能だけを持つ専用ブリッジを外部パッケージに頼らずPython 3.11の標準ライブラリだけで一から書き起こして、エンジン本体と同じリポジトリに収める。
Bot APIの対局通知は秒読み突入済みかを示す欄を持たない一方で、minaseのUSIは残りの持ち時間と1手ごとの**秒読み**（持ち時間が尽きた後に毎手与えられる一定時間）を分けて受け取る。
このため新しいブリッジは、相手の手番中にサーバ上で減算が止まっている自分の残り時間の通知から時計の段階を追跡し、1手指すごとに残り時間へ一定時間が足される**フィッシャー加算**とあわせて残り時間と秒読みを正確に換算する。
あわせて、相手が次に指すと見込む手（予想手）を相手の手番中に読む**先読み**（ponder）と、1手あたり数日の期限で指す**通信対局**における待機後の切断および予定時刻での定期再接続の両方に対応する。
Rustのパッケージ（クレート）である規則ライブラリ`crates/minase-core`と探索エンジン`crates/minase`はUSIで呼ばれる側のままとし、lishogi固有の知識を持ち込まない。
テストは仕様から期待値を先に定めて実装前に失敗を確かめる手順で設計し、状態機械と通信判断の単体テスト、採取した実対局のイベント記録の再生テスト、ローカルのHTTPサーバと軽量な擬似エンジン子プロセスを用いた駆動部のテスト、およびリポジトリ同梱の検査用評価データを用いる実minaseバイナリとの結合テストをCIへ組み込む。
完了条件は、すべての自動テスト、旧ブリッジのソースコードおよび旧本番配備設定との全項目の突合、ならびにネットワーク遮断下での本番Dockerイメージの自己検査が通り、公開Botを常時稼働させているLinux運用機`ryzen0`を新イメージへ切り替えた後の進行中の通信対局の全件引き継ぎと公開通信対局の稼働確認で局面同期の拒否、時間切れ、無照合の再送や重複着手、およびエンジン異常が0件であることを確認し、旧設計書[lishogi Bot接続](lishogi-bot.md)を中断として整理し凍結することである。

## 状態

本書は完了時点で凍結した記録であり、以後の変更を反映しない。
現行の仕様はコードのコメントに、設計判断は[docs/adr/](../../adr/README.md)にある。
状態は完了（採用）である。
2026年12月21日に起案して着手し、同日に完了した。
Python 3.11の標準ライブラリのみで動作する中将棋専用ブリッジ、自動テスト、オフライン自己検査（`--self-check`）、およびDocker配備一式を`tools/lishogi-bot/`へ実装してCIへ組み込み、本番運用機`ryzen0`の`minase-bot`を新コンテナへ切り替えた。
切り替え後の8時間の連続稼働では、進行中の通信対局18局すべての起動時取り込みと10分周期で局面を確認する定期チェックインの継続、ならびに公開レート通信対局2局（`FMYwJ9xO`、`EyrCS5yg`）での着手、150秒待機後の切断とエンジン回収、次回チェックイン、および`RuleSet=lishogi`での初手からの棋譜再生の一致を異常0件で確認した。
起案時に検証条件として設けていたリアルタイム公開対局10局以上の自然流入待ちは、旧ブリッジのソースコードおよび旧本番配備設定との全項目の突合で意図した不具合修正以外の差異がないことを確認したうえで、2026年12月21日の利用者の決定によりこの突合確認へ置き換えた。
仕様は`tools/lishogi-bot/lishogi_bot/`の各モジュールのdocコメントへ、設計判断は[専用ブリッジ統合のADR](../../adr/implement-an-in-tree-python-bridge-for-lishogi-bot.md)、[秒読み段階追跡のADR](../../adr/track-lishogi-byoyomi-phase-from-stopped-clocks-for-usi-time-conversion.md)、および[切断時失効とPOST照合のADR](../../adr/revoke-bot-searches-on-stream-disconnect-and-reconcile-uncertain-posts-via-gamefull.md)へ、定常運用と切り戻しの手順は[lishogi Botの運用手引き](../../guides/lishogi-bot.md)へ移し、先行計画[lishogi Bot接続](lishogi-bot.md)を中断として凍結した。

## 目的

本計画の目的は、公開運用中のアカウント`minase-bot`から、上流の汎用ブリッジに由来する不具合の原因とリポジトリの分散による運用上の死角を取り除き、時計管理、USIプロセス制御、およびCI検査を本リポジトリの規約の下で一元管理することである。
現行の体制には、解消すべき3つの問題がある。

第1に、上流のLishogi-Botから引き継いだ構造が継続的な不具合の発生源になっている。
上流実装は標準将棋専用の`python-shogi`盤面にパス相当の空着手を積んで手数だけを数えるため、後手（第2手番）から始まる初期局面が与えられた対局で手番判定が逆転し、中将棋の先読みでも予想手との照合が機能しなかった。
また、上流のUSI送信部は、持ち時間が残っている間も残り時間から秒読みと加算を無条件に差し引いて換算していた。
さらに2026年12月20日の公開対局（lishogi上の対局識別子`50YypZq3`）では、接続を維持した通常の手番と秒読みの途中で再接続した際のスナップショットを区別しない変更を入れた結果、残り持ち時間が3,000 ms以下になった後の連続する48手番で探索時間の上限が1 msに潰れ、探索深さ0のまま合法手の生成順で先頭の手を即指しする障害が発生した。
これまでにフォークへ加えた改修は10件にのぼり、汎用ブリッジへの局所的な継ぎ接ぎでは契約の整合を保ちにくくなっている。

第2に、1つの対局運用を支える契約とテストが3つのリポジトリに分断されている。
エンジンの秒読みの余裕設定ならびに通信対局とストリーム切断のテストは配備リポジトリ`minase-lishogi-bot`に、秒読み、先読み、および投了のテストはブリッジのフォーク`lishogi-bot`に、エンジンの時間予算式は本リポジトリ`minase`にそれぞれ置かれている。
Bot側の2つのリポジトリには変更時に検査を自動実行するCIがなく、配備側の`compose.yml`が隣の作業ツリー`../lishogi-bot`をコミットを固定せずに参照していたため、エンジンの版数を更新するビルドの際にブリッジ側の変更が暗黙に同梱された。

第3に、ライセンスの境界が複雑になっている。
上流のLishogi-BotはGNU Affero General Public License v3.0（以下、**AGPL-3.0**）で配布されており、MITライセンスの`minase-core`およびGPL-3.0-or-laterの`minase`とは条件が異なる。
中将棋Botに必要なHTTPストリーム中継とUSIプロセス管理だけを一次仕様から自前で新規実装すれば、AGPL-3.0の第三者コードへの依存を解消できる。

## 適用範囲

本計画では、次の作業を行う。

- `tools/lishogi-bot/`を新設し、中将棋専用のブリッジ本体、設定記述形式であるTOML（Tom's Obvious, Minimal Language）形式の設定ファイル`config.toml`、ネットワークと認証トークンを使わない自己検査機能（`--self-check`）、Dockerの配備定義（`Dockerfile`、`compose.yml`、`.env.example`）、およびディレクトリの案内文書`README.md`を配置する。
- Bot APIの全体イベントストリームの監視、挑戦の受諾と拒否、同時対局枠と受諾予約枠の管理、ならびに通信対局における応答待機後の切断と予定時刻を優先する定期再接続（以下、**チェックイン**）および再登録を実装する。あわせて、対局ストリームの監視と切断時に待機時間を倍々に延ばす指数バックオフによる再接続、序盤の無着手自動中断期限への対応、秒読みとフィッシャー加算の時計換算、自分の着手が反映された通知に基づく先読みと的中時の経過時間検査、評価値による投了の中継、相手無活動時の対局中断API（`abort`）の呼び出し、固定挨拶の送信、ならびに全体ログと対局別ログの出力を実装する。
- 純粋層とHTTP待機判断の単体テスト、状態遷移テスト、採取した実対局のイベント記録の再生テスト、ローカルのHTTPサーバを用いたストリーム受信テスト、擬似エンジン子プロセスを用いた駆動部の異常回収テスト、およびリポジトリが同梱する結合テスト用の軽量な局面評価関数の重みファイル（以下、**評価ネット**）`crates/minase/nets/test-layer-stack.bin`を使う実`minase`プロセスとの結合テストを作成し、`.github/workflows/ci.yml`、`scripts/ci/check_workflow_tests.py`、および[テスト運用の手引き](../../guides/testing-operations.md)へ組み込む。
- 運用機`ryzen0`上で旧コンテナを稼働させたまま新イメージの事前ビルドと自己検査を通した後に本番コンテナを切り替え、進行中の通信対局の引き継ぎと公開対局でのリアルタイム対局および通信対局の事後照合を確認する。
- 切り替え完了後に、旧設計書[lishogi Bot接続](lishogi-bot.md)の有効な設計判断を設計判断記録（Architecture Decision Record、以下**ADR**）へ、繰り返し使う運用手順を`docs/guides/lishogi-bot.md`へ移し替えたうえで、同設計書を中断として整理し`docs/plans/archived/`へ移して凍結する。
- あわせて、別リポジトリ配備やシェルスクリプトの起動ラッパーを前提とする既存の記述を新構成へ合わせるため、ルートの`AGENTS.md`、`.gitignore`、`docs/ROADMAP.md`、[リリースの手引き](../../guides/release.md)、[テストの手引き](../../guides/testing-minase-rules.md)、[テスト運用の手引き](../../guides/testing-operations.md)、[教訓の索引と出典](../../lessons/README.md)、および[プロトコル調査メモ](../../research/protocols/usi-lishogi.md)を更新し、旧配備リポジトリを指していたルートのシンボリックリンク`minase-lishogi-bot`を削除する。

次の項目は対象外とする。

- `crates/minase`および`crates/minase-core`の探索、評価、時間管理の予算式、およびUSIコマンド仕様の変更は行わない。
- 中将棋（`chushogi`）以外の将棋変種、USI以外のエンジン通信規約、および外部の汎用エンジンの接続は扱わない。
- 上流Lishogi-Botが持っていた`!eval`や`!queue`などのチャットコマンド、クラウド評価値の取得、人工的な思考遅延（`fake_think_time`）、およびシェルスクリプトによる起動ラッパーは実装しない。
- エンジン外での定跡参照と引き分け提案の送受信は、現行運用でも使っておらず対局成立に不要なため実装しない。

## 依存関係

本計画は、`crates/minase`がすでに実装しているUSI契約を前提とする。
具体的には、必須オプションであるローカルルール一式の指定`RuleSet`（lishogi互換プリセット名`lishogi`）と評価ネットのパス`EvalFile`、変種通知`USI_Variant`、探索スレッド数`Threads`、探索結果のキャッシュである置換表の容量（$2^{20}$バイトを表すMiB単位）を指定する`USI_Hash`、および[秒読みの締切余裕`ByoyomiMargin`](../../adr/give-the-byoyomi-margin-as-a-millisecond-usi-option.md)（[Bot設定値は3,000 ms](../../adr/set-bot-byoyomi-margin-to-3000-ms.md)）をそのまま使う。
評価値に関わる[同一局面の繰り返し（千日手）の評価値`DrawValueBlack`と`DrawValueWhite`](../../adr/set-the-draw-value-by-usi-option-signed-from-the-root-side.md)および[投了閾値`ResignValue`](../../adr/decide-resignation-in-the-usi-layer.md)も変更せず利用する（評価値の単位はいずれも歩兵1枚の100分の1にあたるセンチポーン、以下**cp**）。
思考開始と停止についても、[秒読み期の締切探索](../../adr/search-to-the-byoyomi-deadline-and-play-partial-results.md)、[固定時間`movetime`の締切探索](../../adr/search-movetime-only-limits-to-the-deadline-and-play-partial-results.md)、および[USI先読み](ponder.md)で定めた`go ponder`（先読み開始）、`ponderhit`（予想手の的中通知）、および`stop`（探索停止要求）の往復契約を変更せずに利用する。

リポジトリ内のリリースと検査の基盤とも干渉しない構成をとる。
リリース設定`release.toml`は`--include-path 'crates/minase/**'`および`'crates/minase-core/**'`で変更履歴`CHANGELOG.md`の対象パスを限定しているため、`tools/lishogi-bot/`配下のコミットがRustパッケージ公開サイトcrates.io向けの変更履歴に混入することはない。
[ライセンスのADR](../../adr/license-library-under-mit-and-engine-under-gpl.md)は各クレートのディレクトリ外にあるファイルについて著作権者がすべての権利を留保すると定めており、AGPL-3.0の上流コードやテストを複製せず一次仕様から新規実装することで、既存のライセンス区分を維持する。

他の未完了計画との関係では、進行中の[lishogi Bot接続](lishogi-bot.md)がフェーズ1で完了した反復規則R1の整合（同一局面4回出現の裁定に先立ち、駒の捕獲、成り、および歩兵または香車の前進を伴わない可逆手が12手以上連続していることを要するlishogi固有の前提条件）を引き継ぐ。
同設計書は上流`TheYoBots/Lishogi-Bot`の無改変利用と別リポジトリ配備を前提としていたため、本計画への切り替え完了時に達成状況を整理して中断として閉じる。
また、起案中の[規則コードの英語オプション表記への移行](../english-rule-options.md)がプリセット名`lishogi`を維持するため、両計画の実装順序にかかわらず`RuleSet`の指定値は`lishogi`で変わらない。

## 設計判断

利用者は、別リポジトリの汎用ブリッジフォークを廃止し、中将棋Botに必要な最小限の専用ブリッジを仕様先行のテスト手順（`spec-first-testing`規約）で新規実装して配備一式ごと本リポジトリの`tools/`配下へ収める方針を決定した（2026年12月21日の利用者の決定）。
起案の調査では、lishogiサーバの時計と速度区分の実装である`WandererXII/scalashogi`の`Clock.scala`と`Speed.scala`、Botストリーム実装である`WandererXII/lishogi`の`GameStateStream.scala`と`BotJsonView.scala`、現行運用の比較対象である`TheYoBots/Lishogi-Bot`と`nhamil/lishogi-bot`、運用機から採取済みの実対局ストリームログ、ならびに本リポジトリの自己対局ハーネス[`clock.rs`](../../../crates/minase/src/harness/clock.rs)、時間予算[`budget.rs`](../../../crates/minase/src/search/budget.rs)、およびUSI実装[`usi.rs`](../../../crates/minase/src/protocol/usi.rs)を確認した（参照コミットは「参考資料」節に記す）。

| 論点 | 採る方式 | 棄却した代案と理由 |
|---|---|---|
| 配置とリポジトリ構成 | 本リポジトリの`tools/lishogi-bot/`にブリッジ本体、テスト、`Dockerfile`、`compose.yml`、設定ファイル、および案内をまとめて置く（利用者の決定）。 | 別リポジトリに残してコミットSHAだけ固定する案は、時計契約とCIがリポジトリをまたいで分断されたままになるため採らない。上流のAGPL-3.0フォークをサブディレクトリへ取り込む案は、ライセンスの混在と不要な汎用コードの保守が残るため採らない。 |
| 実装言語と外部依存 | 本番基底イメージ`python:3.11-slim-bookworm`および本リポジトリCIの`python`ジョブと同じPython 3.11系を基準とし、実行時もテスト時もPython標準ライブラリ（`tomllib`、`json`、`http.client`、`urllib`、`subprocess`、`threading`、`queue`、`logging`、`unittest`）だけで実装する。 | `aiohttp`、`requests`、`PyYAML`などの外部パッケージを導入する案は、Dockerビルド時の外部取得や仮想環境準備を増やす割に、同時4局程度の行単位HTTPストリーム処理で得られる利点がないため採らない。Rustの独立クレートにする案は、探索負荷を持たない中継処理に対してHTTPストリーム処理や独立した依存ロックファイルの保守コストが見合わないため採らない。 |
| 並行処理と非ブロッキング状態所有 | 1プロセス内で全体管理ループと対局ごとの専用ワーカースレッドを動かす。全体管理と1対局の状態機械はどちらも純粋な遷移関数として切り出し、状態を所有するスレッド自体はソケット待機も`sleep`も行わない。ストリーム読取スレッド、単発HTTP送信スレッド、およびUSI標準出力の読取スレッドは、接続世代ID、POST試行ID、または探索世代IDを添えた完了イベントを`queue.Queue`へ投入するだけとし、タイマーと監視期限はキュー取得のタイムアウトで駆動する。 | 標準ライブラリの`asyncio`を使う案は、標準ライブラリに非同期HTTPクライアントがなく暗号化通信（TLS）上のチャンク転送と行分割を自前実装する必要があるのに対し、ブロッキングの`http.client`を専用I/Oスレッドへ閉じ込める構成なら標準実装をそのまま使えて監視期限も阻害しないため採らない。ワーカースレッド自身が同期POSTやバックオフ待機を実行する案は、30〜60秒の通信待ちの間5秒のエンジン停止監視が効かなくなるため採らない。 |
| 先後対応、手番判定、および局面直列化 | 対局ストリーム接続直後に届く全体情報`gameFull`の先手（第1手番）と後手（第2手番）は`sente.id`と`gote.id`だけから判定し、チェス由来の互換欄`white`と`black`（lishogiでは先後と白黒の名称が逆転して`white`が先手、`black`が後手を指す）は参照しない。手番は盤面ライブラリを使わず、初期局面の文字列（`"startpos"`なら先手であり、盤面、手番、獅子捕獲状態、および手数の4欄からなる将棋の局面表記SFENなら第2欄の`"b"`が先手、`"w"`が後手）と空白区切りの着手列`moves`の要素数（適用済み半手数 $p$ ）の偶奇だけで判定する。USIへの初期局面指定は`"startpos"`なら`position startpos`、4欄SFENなら`position sfen <SFEN>`として直列化する。 | ブリッジ側に中将棋の盤面や合法手生成を持たせる案は、`minase-core`との二重実装になるため採らない。標準将棋ライブラリに空着手を積む方式は、後手番開始や予想手照合の不具合を起こした原因そのものなので採らない。 |
| エンジン起動方式 | `subprocess.Popen`に`shell=False`で引数配列`[engine_path, "--protocol", "usi"]`を直接渡して起動し、シェルスクリプトの起動ラッパーを廃止する。 | `shell=True`や外部ラッパースクリプトを介する方式は、引数展開の事故や余分なプロセス階層を生むだけで利点がないため採らない。 |
| 秒読み時計の状態追跡と換算 | 自分の着手直後に届く相手手番のライブ`gameState`では自分側の時計がサーバ上で停止しており経過減算を受けない事実を利用し、停止時計の観測を基準に各側の段階（持ち時間が残っている`MainTime`か、秒読み中または判別不能を表す`ByoyomiOrUncertain`か）を更新する。`MainTime`では残り持ち時間と秒読みを分離したまま実経過時間だけを引き、エンジンの安全上限から`ByoyomiMargin`を1回だけ差し引く契約に揃える。`ByoyomiOrUncertain`では自分の残り持ち時間を0、実効秒読みを「通知された残り時間と秒読みの小さい方から受信後の経過時間を引いた値（下限1 ms）」とし、自分手番の進行中時計で残り時間が秒読み未満になっても`MainTime`へ逆戻りさせない。 | 上流`usi.py`のように持ち時間中も常に残り時間から秒読み値`byo`を引く方式は、持ち時間の末尾`byo`ミリ秒を隠して早期に秒読み期扱いにするため採らない。自分の手番の進行中時計だけで残り時間が`byo`と異なることを根拠に`MainTime`と判定する方式は、サーバ側の通知生成の遅延で秒読みのリロード値から数ミリ秒減った通知を受けた際に持ち時間中へ誤遷移して時間切れを招くため採らない。 |
| 先読み開始の時計取得と的中時の予算照合 | 着手POSTの直後にローカルで残り時間を推定して`go ponder`を送るのではなく、自分の着手が反映された相手手番のライブ`gameState`を受信し、自分の停止時計が正であることを確認した時点でサーバ確定の時計を使って`go ponder`を開始する。予想手が的中した際も、最新通知での換算時計が先読み開始時の時計から許容幅を超えて目減りしていたり時計段階が変わっていたりする場合は`ponderhit`を送らず、`stop`で回収して最新時計での通常探索へ切り替える。 | ローカルの経過時間から先読み用の時計を見積もる方式は、最初の2半手で持ち時間が減らない仕様、3手目以降のフィッシャー加算、および秒読みリロードの有無をローカルで確定できないため採らない。通知遅延で自分の時計が大きく減った後も無条件に`ponderhit`を送る方式は、`minase`が先読み開始時の時計予算を的中時点から使い切って時間切れを起こし得るため採らない。 |
| フィッシャー加算と切れ負けの換算 | 秒読みが0の時計では、`minase`が`ByoyomiMargin`を参照せず内部の30 ms安全余裕しか引かないため、ブリッジ側が設定値`move_overhead_ms`と実経過時間を手番側の残り時間から差し引いて先後の色に応じた`btime`/`wtime`へ入れ、加算時間は残り時間から引かずに先後の色に応じた`binc`/`winc`として渡す。 | 上流`usi.py`のように残り時間から加算時間まで差し引く方式は、加算が着手後に付与される仕様に反し、残り時間が加算時間以下の手番をすべて残り0 msに潰すため採らない。 |
| 通信対局の切断と定期チェックイン | 数日にわたる通信対局ごとに2,048 MiBの置換表を持つ`minase`プロセスと同時対局枠を常時占有しないよう、自分の着手後（または初回接続時の相手手番）は`disconnect_seconds`（150秒）だけ相手の即応を待ってワーカーを一時切断し、同時に全体管理のチェックイン待機キューへ`checkin_seconds`（600秒）後の予定時刻で再登録する（Bot APIの全体イベントストリームは相手着手ごとに`gameStart`を再送しないため定期チェックインを要する）。 | 通信対局の接続を張りっぱなしにする案は、進行中の通信対局が4局に達した時点でリアルタイム挑戦を一切受けられなくなりメモリも占有し続けるため採らない。通信対局で先読みを行う案は、1手数時間〜数日の相手待ちの間に6スレッドのCPUを消費し続けるため採らない。 |
| 評価値投了と固定挨拶 | 投了の判定は`minase`のUSI層（`ResignValue`既定値20,000 cp、詰まされる読みに相当する評価帯）に一元化し、`config.toml`や`setoption`では上書きしない。通常探索または的中した先読みの採用結果が`bestmove resign`だったときだけ投了APIを呼び、停止させた探索の`bestmove resign`は破棄する。対局開始時と終了時の固定挨拶は公開Botの運用案内として送信し、チャットAPIの失敗では対局を中断しない。 | ブリッジ側でも評価値を読んで投了を判定する案は、[USI層で単発判定するADR](../../adr/decide-resignation-in-the-usi-layer.md)と責務が重複するため採らない。 |
| 設定形式とUSI境界を含む入力検証 | 標準ライブラリ`tomllib`で読める`config.toml`を採用し、真偽値の整数混入拒否や`minase`のUSIオプション受理上限を含めて全項目の型、範囲、上下限の順序、必須キー、および未知キーを起動時に1回で検査し、不変の設定型へ変換する。通常起動では認証トークンを必須環境変数`LISHOGI_BOT_TOKEN`だけから読み、未設定や空文字列なら直ちに異常終了する。 | YAML形式は外部パッケージを必要とするため採らない。設定項目や環境変数の欠落時に暗黙の既定値へフォールバックする実装は、設定ミスを隠したまま公開対局を開始したり対局握手で初めて失敗したりする危険があるため採らない。 |
| 本番イメージのエンジン固定、事前ビルド、および自己検査 | `Dockerfile`はcrates.ioの指定版`minase`とモデル配布サイトHugging Face HubのSHA-256（256ビット暗号学的ハッシュ値）照合済み評価ネットを取得してビルドし、テストコードを含めない本番イメージにはトークン不要の`--self-check`を用意して`--network none`で設定解析、非rootユーザーでのログ書き込み、期待する評価ネットSHA-256との完全一致を含む本番エンジンの握手、および探索停止と子プロセス回収を検証する。運用機では旧コンテナを止める前に新イメージのビルドと自己検査を完了させ、旧配備ディレクトリを温存して即時切り戻しを可能にする。 | Dockerビルドでその時点の`master`を直接コンパイルして本番配備する案は、ブリッジ修正だけの配備時に未リリースのエンジン変更が混入するため採らない。旧コンテナを停止してから新イメージをビルドする案は、外部取得やビルドの失敗がそのままBotの停止時間になるため採らない。 |

## ブリッジの仕様と構成

### モジュール構成と責務の境界

`tools/lishogi-bot/`配下は、外部入出力を持たない純粋な判断層と、HTTPおよび子プロセスを扱う入出力駆動層に分離し、単体テストと実エンジンとの結合テストをディレクトリで分ける。

```text
tools/lishogi-bot/
├── config.toml
├── .env.example
├── Dockerfile
├── compose.yml
├── README.md
├── lishogi_bot/
│   ├── __init__.py
│   ├── __main__.py
│   ├── config.py
│   ├── types.py
│   ├── challenge.py
│   ├── coordinator.py
│   ├── clock.py
│   ├── session.py
│   ├── usi_process.py
│   ├── http_client.py
│   └── runner.py
└── tests/
    ├── strict_run.py
    ├── fixtures/
    ├── unit/
    │   ├── test_config.py
    │   ├── test_challenge.py
    │   ├── test_coordinator.py
    │   ├── test_clock.py
    │   ├── test_session.py
    │   ├── test_replay_fixtures.py
    │   ├── test_http_client.py
    │   └── test_driver_faults.py
    └── integration/
        └── test_usi_integration.py
```

`config.py`と`types.py`は、TOML設定とBot APIのJSON辞書を境界で1回だけ検証し、不変（`frozen=True`）のデータ型へ変換する。
`challenge.py`は挑戦受諾の可否、拒否理由キー、および優先度を判定し、`coordinator.py`は同時対局枠、受諾予約枠、通信対局のチェックイン待機キュー、および異常終了した対局の回数制限つき再起動を純粋な状態機械として管理する。
`clock.py`は先後の色対応、時計段階の遷移、およびUSIの`go`引数の算出だけを担う。
`session.py`は1対局の状態機械を純粋な遷移関数として実装するモジュールであり、接続世代つきのストリームイベントと切断通知、探索世代つきのエンジン応答、試行番号つきのPOST完了通知、および世代つきのタイマー満了を入力として受け取り、「エンジンへ送るUSIコマンド」、「非同期で発行するHTTP API要求」、「ストリーム再接続要求」、「設定または解除するタイマー」、および「ワーカー終了区分」をアクション列として返す。
`http_client.py`はHTTP応答分類、レート制限（HTTP 429）とサーバ障害（HTTP 5xx）の待機秒数計算、およびトークン秘匿を純粋関数として切り出したうえで、実際のHTTPS通信を担う。
`usi_process.py`と`runner.py`だけが実際のソケット、スレッド、および子プロセスを駆動し、状態を所有するループ自体はブロッキングI/Oや`sleep`を直接呼ばない。
`tests/strict_run.py`は実行件数0件、失敗、スキップ、および予想失敗のいずれかがあれば終了コード1を返す厳格なテスト実行器とし、リポジトリルートから`unit`と`integration`を独立に実行できるようにする。

### 挑戦の受諾、同時対局枠、および通信対局の再登録と再起動管理

全体管理ループは起動時に`GET /api/account`から自身のアカウントID（`id`）と表示名（`username`）を取得し、`GET /api/stream/event`の改行区切りJSON（NDJSON）ストリームを監視して`challenge`、`challengeCanceled`、`challengeDeclined`、`gameStart`、および`gameFinish`イベントを`coordinator.py`へ渡す。
挑戦を受諾する条件は次のすべてを満たす場合とし、満たさない挑戦には`POST /api/challenge/{id}/decline`へ対応する拒否理由キー（`reason`）を送る。

1. 挑戦者が自分自身ではなく、変種キー`variant.key`が設定の`variants`（`["chushogi"]`）に含まれること（違反時の拒否理由は`"variant"`）。
2. レート対局を表す真偽値`rated`について、真なら`"rated"`が、偽なら`"casual"`が設定の許可モード`modes`に含まれること（違反時は順に`"casual"`、`"rated"`）。
3. `challenger.title == "BOT"`のBotからの挑戦である場合は`accept_bot`が真（違反時は`"noBot"`）であり、それ以外の人間からの挑戦である場合は`only_bot`が偽（違反時は`"onlyBot"`）であること。この2つの真偽値により「人間のみ」「Botのみ」「両方許可」の3運用を設定だけで切り替えられる。
4. 時間制御`timeControl.type`が`"correspondence"`または`"clock"`であること（無制限`"unlimited"`は思考時間上限と枠解放時刻が定まらないため`"timeControl"`で拒否する）。`"correspondence"`なら`"correspondence"`が`time_controls`に含まれること（違反時は`"timeControl"`）。`"clock"`の場合は、`scalashogi`の`Clock.scala`にある`estimateTotalSeconds`と同じ式（秒読み`byoyomi`が正なら秒読み期間数`periods`を用いて`limit + 60 * increment + 25 * max(periods, 1) * byoyomi`、秒読みが0なら`limit + 60 * increment`、各欄の単位は秒）で推定総秒数を算出する。その値を同じく`Speed.scala`の`Speed.byTime`の境界（60秒未満`"ultraBullet"`、300秒未満`"bullet"`、600秒未満`"blitz"`、1,500秒未満`"rapid"`、1,500秒以上`"classical"`）で分類した速度区分が`time_controls`に含まれ、かつ初期持ち時間`limit`、加算`increment`、および秒読み`byoyomi`がそれぞれの設定の上下限に収まること。下限未満または許可区分より速い区分には`"tooFast"`、上限超過または許可区分より遅い区分には`"tooSlow"`、それ以外の区分不一致には`"timeControl"`を返す（たとえば基本持ち時間180秒でも秒読み10秒なら推定総秒数430秒で`"blitz"`に入る一方、秒読み0かつ加算0なら180秒で`"bullet"`となって除外される）。

同時対局枠の占有数は、現在ワーカーが稼働中の対局ID集合と、受諾POST（`POST /api/challenge/{id}/accept`）を発行済みで`gameStart`が未着の予約対局ID集合との**和集合の要素数**で数える。
この占有数が上限`concurrency`以下にとどまる範囲でのみ新規受諾と通信対局チェックインを起動する（現行運用機`ryzen0`では、24論理コアと16 GiBメモリ上限に合わせて1局あたり`threads = 6`、置換表`usi_hash_mib = 2048` MiBの4局分として`concurrency = 4`とする）。
対局IDの和集合で数えることで、非同期の受諾POST完了より先にイベントストリームから同じ対局IDの`gameStart`が届いても二重計上にならず、既に稼働中の対局IDに対する重複`gameStart`も無視できる。
受諾POSTが失敗した場合、あるいは予約作成から30秒（通常のHTTP往復とストリーム配信遅延に対して十分な上限）以内に`gameStart`が届かなかった場合は、その予約対局IDを失効させて枠を解放する。
ただし、予約失効との競合や再起動時の再送により、サーバ上で既に成立済みのリアルタイム対局の`gameStart`が枠満杯時に届いた場合は、放置すると即座に30秒中断や時間切れ負けになるため例外として直ちにワーカーを起動し、稼働数が`concurrency`未満へ戻るまで新規受諾とチェックイン起動を止める。
待機中に`challengeCanceled`または`challengeDeclined`が届いた挑戦は待機一覧から除去し、枠満杯のまま受諾できない挑戦には`"later"`で拒否を返す。

対局ワーカーの終了理由は次の3区分に分けて`coordinator.py`へ通知する。

- `GameFinished`は、サーバ上で終局が確認された場合、対局不在（HTTP 404）が確認された場合、または序盤無活動による`abort`が完了した場合の終了区分である。対局枠を解放し、再登録は行わない。
- `CorrespondenceYield`は、通信対局において相手手番の応答待機（`disconnect_seconds`）が満了して一時切断した場合、または定期チェックイン接続時にまだ相手手番であると確認して即時切断した場合の終了区分である。同一の遷移内で対局枠を解放し、`gameFinish`が未着であれば次回チェックイン予定時刻`now + checkin_seconds`でチェックイン待機キューへ再登録する。
- `WorkerFault`は、エンジン異常、プロセス異常終了、監視期限超過、POST照合での着手列不整合、または2回試行後の送信失敗によりワーカーを中断した場合の終了区分である（時計なしの非通信対局が万一混入した場合は再起動不可として隔離する）。対局枠を解放したうえで、サーバ上で継続中の対局が放置されないよう、`gameFinish`が未着である限り同一対局IDにつき連続3回を上限としてバックオフ（2秒、4秒、8秒）後にワーカーを再起動して最新`gameFull`から状態を再同期する。連続3回失敗した対局IDは隔離リストへ移してエラーログを出し、無限再起動を防ぐ（正常に着手が1手以上進行すれば連続失敗回数を0へ戻す）。

起動時やイベントストリーム再接続時にはlishogiが進行中の対局を`gameStart`として送るため（lishogiの中将棋では`gameStart.game`に`speed`欄がなく、`isMyTurn`、`hasMoved`、`secondsLeft`が含まれる）、予約のない進行中対局は`isMyTurn`が真の対局を先に処理し、空き枠を超える対局は対局IDで重複排除したチェックイン待機キューへ即時対象（`next_checkin_at = now`）として登録する。
各対局ワーカーの起動時には「初回の`gameStart`起動（相手手番でも`disconnect_seconds`待機する）」か「定期チェックイン起動（相手手番なら即時切断する）」かの起動種別を渡す。
空き枠が生じたときは、リアルタイム挑戦が連続しても通信対局が餓死しないよう、チェックイン予定時刻が到来している通信対局を新規挑戦の受諾より優先して予定時刻順（同着は登録順）に起動する。
期限到来済みの通信対局がない空き枠では、待機中の適格な挑戦を優先度スコア（挑戦者のレーティングに、レート対局なら200、`"BOT"`以外の`title`を持つ称号保持者なら200を加えた現行運用と同一の順序付けスコア）の降順に受諾する。

### 時計の状態機械とUSI `go`への換算

`scalashogi`の`Clock.scala`および採取済みの実対局ストリームログで確認されたlishogiサーバの時計と通知の仕様は次のとおりである。

- `gameFull`イベントでは、`sente.id`が先手（SFEN手番`"b"`、USIと`gameState`の`btime`/`binc`側）、`gote.id`が後手（SFEN手番`"w"`、USIと`gameState`の`wtime`/`winc`側）を表す（`gameFull`内の`white`と`black`はチェス由来の互換別名で先後と逆対応であるため使わない）。
- 対局の最初の2半手（適用済み半手数 $p \in \{0, 1\}$ 、すなわち先手の第1手と後手の第2手）では時計が開始しておらず、着手しても持ち時間の減算もフィッシャー加算も行われない。その代わり、lishogiにはリアルタイム対局の序盤無着手による自動中断制限がある。
- 各着手がサーバに受理されるたびに、対局ストリームへ新しい`moves`と両者の時計（ミリ秒単位の現在残り時間`btime`と`wtime`、加算時間`binc`と`winc`、秒読み時間`byo`）を含むライブの`gameState`が配信される。`Clock.scala`の着手進行処理（`step`）と現在値算出（`currentClockFor`）は、現在の手番側で稼働中の時計からのみ経過時間を引き、非手番側の停止時計には経過減算を行わない。
- 持ち時間が残っている間（消費した秒読み期間が0の間）、`btime`と`wtime`は秒読みを含まない残り持ち時間のみを通知し、フィッシャー加算は3手目（$p \ge 2$ の手番の着手）以降の各着手受理時に着手側の残り持ち時間へ加算される。
- 1手の消費時間が残り持ち時間を超えて秒読み期間へ入ると、手番終了時の`reloadByoyomi`によりその側の停止時計は必ず`byo`に等しい値へ戻され、以後の手番では加算ではなく秒読みリロードだけが適用される（lishogiは複数回の秒読み期間`periods`を持ち得るが、`gameState`は残存期間数を通知しないため、ブリッジと`minase`は常に残り1期間として安全側に予算を組む）。
- 対局ストリームの接続または再接続の最初に届く`gameFull`では、手番側の時計が進行中の現在値として通知されるため、秒読み期間の途中であれば`byo`未満の値が届く（実対局`cvhZnb5v`で確認された再接続事例）。また、`gameFull`と`gameState`のどちらにも秒読み突入済みかを示す真偽値欄はない。

このサーバ仕様と`minase`の時間予算仕様に合わせ、ブリッジの時計換算を次のとおり定める。
以下では、通知された自分の残り時間を $R$ 、相手の残り時間を $R_{\text{opp}}$ 、先手の加算を $I_b$ 、後手の加算を $I_w$ 、秒読みを $B$ とする。
また、単調増加クロック`time.monotonic_ns()`（OS時刻補正の影響を受けないナノ秒単位の経過時計）で測ったイベント受信から`go`送信直前までの経過時間（ミリ秒単位に切り上げ）を $E$ 、設定の通信余裕`move_overhead_ms`を $M$ とし、単位はすべてミリ秒とする。
なお、 $M$ は秒読みなし対局用の余裕（1,900 ms）であり、秒読み対局で`minase`側が残り時間と秒読みの和から引く`ByoyomiMargin`（3,000 ms）と二重引きにならないよう役割を分けている。
また、自分側の換算後の残り時間を $T_{\text{own}}$ 、相手側の残り時間を $T_{\text{opp}}$ と書いたとき、自分が先手（`sente`）なら`btime`に $T_{\text{own}}$ 、`wtime`に $T_{\text{opp}}$ を入れ、自分が後手（`gote`）なら`btime`に $T_{\text{opp}}$ 、`wtime`に $T_{\text{own}}$ を入れる（加算は自分の色にかかわらず $I_b > 0$ なら`binc`に $I_b$ 、 $I_w > 0$ なら`winc`に $I_w$ を添える）。

1. **通信対局**（`gameFull.clock`が`None`かつ`gameFull.speed == "correspondence"`の場合）では、先読みを行わない。`clock`が`None`で`speed != "correspondence"`の無制限対局が万一混入した場合は、探索せずワーカーを終了する。設定`correspondence.move_time_seconds`をミリ秒へ換算した上限を $C$ （現行600秒＝600,000 ms、1手あたり最大10分の思考上限）とし、自分の残り時間 $R$ が通知されている場合は $\min(C, \max(1, R - M - E))$ 、通知がない場合は $C$ を`go movetime <ms>`で送る。
2. **リアルタイム対局の最初の2半手**（適用済み半手数 $p \in \{0, 1\}$ ）では、その半手数 $p$ をセッション内で**最初に**観測した時刻を手番開始の基準時刻として保持する（同じ半手数 $p$ のまま再接続しても基準時刻をリセットして期限を延長しない）。設定`realtime.abort_time_seconds`（現行30秒＝30,000 ms）後の自動中断期限までの残り時間から $M$ を引いた上限と設定値`first_move_ms`（序盤の待機を短く抑える初手思考時間、現行1,000 ms）の小さい方を取り、下限を1 msとして`go movetime <ms>`で送る。
3. **秒読みなしのリアルタイム対局**（ $B = 0$ 、 $p \ge 2$ ）では、 $T_{\text{own}} = \max(0, R - E - M)$ 、 $T_{\text{opp}} = R_{\text{opp}}$ として色に応じた`btime`と`wtime`および正の`binc`、`winc`を送る。残り時間から加算時間は引かない。
4. **秒読みありのリアルタイム対局**（ $B > 0$ 、 $p \ge 2$ ）では、自分側の時計段階を`MainTime`または`ByoyomiOrUncertain`として保持する。あわせて「停止時計で`MainTime`を確認した直近の半手数」 $p_{\text{stop}}$ （未確認なら`None`）を記録する。
   - **`gameFull`受信時の初期状態**では、適用済み半手数 $p < 2$ のときは時計が未開始であるため、初期持ち時間が正であれば`MainTime`として $p_{\text{stop}} = p$ を記録し、初期持ち時間が0であれば`ByoyomiOrUncertain`（ $p_{\text{stop}} = \text{None}$ ）とする。 $p \ge 2$ で自分の時計が停止している相手手番なら、 $R > 0$ かつ $R \neq B$ のとき`MainTime`として $p_{\text{stop}} = p$ を記録し、 $R = B$ （秒読みリロード後と持ち時間が偶然 $B$ に一致した場合を区別できないため安全側に倒す）または $R \le 0$ のときは`ByoyomiOrUncertain`（ $p_{\text{stop}} = \text{None}$ ）とする。 $p \ge 2$ で自分の時計が進行している自分手番なら、 $R > B$ のとき`MainTime`とし、 $R \le B$ のときは秒読み途中の可能性があるため`ByoyomiOrUncertain`（ $p_{\text{stop}} = \text{None}$ ）とする。
   - **相手手番のライブ`gameState`受信時**は、自分の着手が受理されて自分の時計が停止した半手数 $p$ の通知であるため、 $R > 0$ かつ $R \neq B$ なら確実に秒読み未突入と判定して`MainTime`（ $p_{\text{stop}} = p$ ）とし、 $R = B$ または $R \le 0$ なら`ByoyomiOrUncertain`（ $p_{\text{stop}} = \text{None}$ ）とする。
   - **自分手番のライブ`gameState`受信時**は、相手の着手が受理されて自分の時計が動き始めた半手数 $p$ の通知であるため、 $R > B$ なら`MainTime`、 $R \le 0$ なら`ByoyomiOrUncertain`とする。 $0 < R \le B$ の場合は、現在の段階が`MainTime`かつ $p_{\text{stop}} = p - 1$ （1半手前の自分の停止時計で持ち時間残存を確認済み）であるときに限り`MainTime`を維持し、それ以外は`ByoyomiOrUncertain`とする。これにより、秒読み突入後にサーバの通知生成遅延で $R$ が $B$ より数ミリ秒小さく届いても`MainTime`へ誤遷移しない。
   - **換算式**として、`MainTime`の手番では $T_{\text{own}} = \max(0, R - E)$ 、実効秒読み $B_{\text{eff}} = \max(1, B - \max(0, E - R))$ とする（ $T_{\text{own}} + B_{\text{eff}} = \max(1, R + B - E)$ が成り立ち、`minase`側の安全上限である残り時間と秒読みの和から`ByoyomiMargin`が1回だけ引かれる）。`ByoyomiOrUncertain`の手番では $T_{\text{own}} = 0$ 、実効秒読み $B_{\text{eff}} = \max(1, \min(R, B) - E)$ とする。どちらの段階でも $T_{\text{opp}} = R_{\text{opp}}$ とし、正の`binc`、`winc`および`byoyomi` $B_{\text{eff}}$ を送る。

`go ponder`による先読みは、自分の着手POSTに対する応答後すぐには開始せず、その着手が反映された半手数 $p$ （ $p \ge 1$ ）の相手手番のライブ`gameState`を現在の`connection_id`から受信し、直前の自分の採用`bestmove`に予想手（`bestmove <指し手> ponder <予想手>`の`<予想手>`）が付いており、設定`realtime.ponder`が真であり、かつ自分の停止時計が $R > 0$ である場合に開始する（停止時計が $R \le 0$ の異常値では先読みを開始しない）。
この時点では自分の時計 $R$ はサーバ上で確定した停止時計であるため、自分の残り時間に対する経過減算 $E$ は不要である。
$B = 0$ なら $T_{\text{ponder\_own}} = \max(0, R - M)$ （`byoyomi`なし）、 $B > 0$ で`MainTime`なら $T_{\text{ponder\_own}} = R$ かつ`byoyomi` $B_{\text{ponder}} = B$ 、 $B > 0$ で`ByoyomiOrUncertain`（停止時計で $R > 0$ のため $R = B$ の場合にあたる）なら $T_{\text{ponder\_own}} = 0$ かつ`byoyomi` $B_{\text{ponder}} = B$ とする。
相手側の残り時間は $T_{\text{opp}} = \max(0, R_{\text{opp}} - E)$ とし、通常探索と同じ先後色の配置および正の`binc`、`winc`を添えて、`position <初期局面（startposまたはsfen ...）> moves <全着手> <予想手>`に続けて`go ponder ...`を送る。
自分の着手反映通知より先に相手の応手まで進んだ`gameState`が届いた場合は、先読みを飛ばして直ちに通常の`go`へ進む。

### USIプロセス、先読み、投了、POST照合、および再接続の状態遷移

1対局ワーカーにつき高々1つの`minase`子プロセスを起動する（定期チェックイン時に`gameFull`でまだ相手手番または終局済みと判明した場合は、2,048 MiBの置換表を確保せずエンジン未起動のまま終了する）。
対局を継続するワーカーでは、開始合図`usi`の送信から応答終端`usiok`の受信、全オプション（`RuleSet`、`EvalFile`、`USI_Variant`、`Threads`、`USI_Hash`、`ByoyomiMargin`、`DrawValueBlack`、`DrawValueWhite`）の`setoption`、準備確認`isready`の送信から`info string network_sha256`と`readyok`の受信までの握手を完了した直後に新規対局通知`usinewgame`を1回送ってから対局ループへ入る。
`DrawValueBlack`と`DrawValueWhite`はいずれも根の手番側から見た引き分けの評価値（cp）であるため、先手でも後手でも受動的な千日手をわずかに避ける設定として同じ`-1`を渡す。
エンジンとの通信は、**探索の回収状態**と**結果の採用資格**を明確に分離し、未回収の最善手応答`bestmove`が高々1つしか存在しないよう次の5状態で厳格に直列化して、各探索に単調増加の`search_id`と対象局面を紐づける。

- `Idle`は、未回収の探索がない待機状態である。現在の`connection_id`で最新局面が同期済みであり、かつ現在の半手数 $p$ が自分の手番で未送信（`Unsent`）であるときに限り、新しい局面指定`position`と思考開始`go`を送れる。
- `Searching`は、通常の`go`または的中時の`ponderhit`を送り、採用資格を持つ`bestmove`を待っている状態である。
- `Pondering`は、`go ponder`を送り、相手の応手、ストリーム切断、または終局を待っている状態である。`minase`のUSI実装は先読みが深さ上限や詰みで内部完了しても`stop`または`ponderhit`まで`bestmove`を保留するため、この状態で`bestmove`が先に届いた場合はプロトコル異常として扱い、エンジンを強制回収して`WorkerFault`で終了する。
- `Stopping`は、進行中の通常探索または先読みの採用資格を失効させて`stop`を1回だけ送り、破棄対象の`bestmove`の回収を待っている状態である。この`bestmove`（`bestmove resign`を含む）を受け取って破棄するまで、次の`position`、`go`、および終了要求`quit`は送らない。`Stopping`中に再度のストリーム切断や新しい`gameFull`が届いても同じ`search_id`へ2回目の`stop`は送らず、最新局面や終了要求だけを内部状態に更新し、`bestmove`の回収完了時点で`Idle`へ戻ってから終局終了または次探索を再評価する。
- `Closed`は、子プロセスの終了確認と回収を終えた終端状態である。

ストリーム接続には単調増加の`connection_id`を振り、切断後に旧接続の読取スレッドから遅れて届いたイベントはすべて破棄する。
ストリーム切断の検知時、先読みの応手受信時、および再接続時の遷移は次のとおりとする。

1. **ストリーム切断の即時失効**では、読取終端またはエラーでストリーム切断を検知した時点で、次の`gameFull`の到着を待たずに直ちに`stream_connected = False`とし、`Searching`または`Pondering`であれば即座に採用資格を失効させて`stop`を送り`Stopping`へ遷移する。切断検知とほぼ同時に旧探索の`bestmove`がキューへ到着していた場合も、採用資格が失効しているため着手や投了は一切送信せず、`Idle`へ回収して新しい`connection_id`の`gameFull`を待つ。
2. **先読み中の同一接続ライブ応手**では、同一`connection_id`のライブ`gameState`で着手がちょうど1手進み、その着手が予想手と一致した場合に、まず最新通知から通常探索と同じ規則で現在の換算時計（$B = 0$ なら $T_{\text{own,now}}$ 、 $B > 0$ なら段階と $T_{\text{own,now}} + B_{\text{eff,now}}$ ）を求める。時計段階が先読み開始時と一致し、かつ先読み開始時の自分側時間（$B = 0$ なら $T_{\text{ponder\_own}}$ 、 $B > 0$ なら $T_{\text{ponder\_own}} + B_{\text{ponder}}$ ）からの目減りが250 ms（`ByoyomiMargin` 3,000 msの12分の1未満で通常の通知遅延を吸収しつつ過大な時計浸食を防ぐ閾値）以内である場合に限り`ponderhit`を送って`Searching`へ遷移する。通知遅延やキュー滞留で250 msを超えて時計が減っていた場合、または時計段階が変化していた場合は、`ponderhit`を送らず`stop`を送って`Stopping`へ移り、破棄完了後に最新時計で通常の`go`を送る。相手の応手が予想手と異なった場合や2手以上進んでいた場合も同様に`stop`で破棄してから最新局面を評価する。
3. **再接続後の`gameFull`評価**では、新しい`connection_id`で`gameFull`を受信した時点で、まだ旧探索が`Stopping`中であれば最新`gameFull`を保持して回収完了を待つ。`Idle`になった時点で最新`gameFull`を評価し、`status != "started"`なら正常終了処理へ進み、相手手番なら探索せず待機（定期チェックイン起動の通信対局なら即座に`CorrespondenceYield`で終了）し、自分の手番かつ当該局面が未送信である場合に限り最新`gameFull`の時計で通常の`go`を送る。

着手と投了のHTTP送信は、送信時点の適用済み着手タプル（長さ $p$ ）と送信内容（指し手文字列または`resign`）および試行番号（1または2）を対応づけて、`Unsent`、`InFlight`、`Uncertain`、`Confirmed`の4段階で管理する。
`http_client.py`は着手と投了のPOSTについて内部での自動再送を行わず、1回の試行結果をイベントとして`session.py`へ返し、再送判断を`session.py`に一元化する。
同じ局面で`InFlight`、`Uncertain`、または`Confirmed`の間は重複する`gameState`が届いても再探索も再送信も行わない。
また、POSTが`InFlight`の間にストリームから`status != "started"`または長さ $p' > p$ で先頭 $p$ 手の直後の手（0始まりで添字 $p$ の着手、すなわち第 $p + 1$ 手）が送信した指し手と一致する`gameState`が先に届いた場合は、その時点で`Confirmed`へ進め、後から遅れて届いた当該POSTのタイムアウトやエラー通知で`Uncertain`へ巻き戻さない。
採用された`bestmove`が`resign`なら`POST /api/bot/game/{id}/resign`を、通常の指し手なら`POST /api/bot/game/{id}/move/{move}`を呼ぶ。
まだ`Confirmed`でないPOSTがタイムアウト、接続断、HTTP 429、または5xxで失敗してサーバでの受理の成否が不明（`Uncertain`）になった場合は、無条件にその場で再送せず（HTTP 429の待機指定があればその待機後に）対局ストリームを再接続して最新の`gameFull`（着手列の長さ $p'$ 、状態`status'`）を取得し、次の表のとおり判定する。

| 最新`gameFull`の照合結果 | `session.py`の処理 |
|---|---|
| `status' != "started"`（終局済み） | 再送を禁止し、正常終了（`GameFinished`）へ進む。 |
| $p' > p$ かつ先頭 $p$ 手が送信前と一致し、添字 $p$ の手（第 $p + 1$ 手）が送信した指し手と一致（投了送信時は該当なし） | サーバ受理済みと判定して`Confirmed`へ進め、現在の半手数 $p'$ の局面を通常どおり評価する。 |
| $p' > p$ だが先頭 $p$ 手が送信前と不一致、または添字 $p$ の手（第 $p + 1$ 手）が送信した指し手と不一致 | 局面の不整合を記録して再送を禁止し、`WorkerFault`で終了する。 |
| $p' = p$ かつ先頭 $p$ 手が一致し、`status' == "started"`で自分手番が継続 | 試行番号1の失敗なら保持していた同一の指し手または投了を試行番号2として1回だけ再送する。試行番号2も成否不明となり再照合でも $p' = p$ のままだった場合は無限再送を避けて全体管理のバックオフ再起動へ委ねるため、`WorkerFault`で終了する。 |

すべてのタイマー（序盤無活動`abort`、通信対局の`disconnect_seconds`待機、429再接続待機、およびエンジン監視期限）には単調増加の`timer_id`を付け、状態遷移で解除された旧タイマーの満了イベントがキューに残っていても無視する。
通信対局の`disconnect_seconds`待機タイマーは「初回の`gameStart`起動で相手手番である間」または「自分の着手が反映された相手手番の`gameState`を受信してから相手が応手するまでの間」に限り設定し、自分の手番へ遷移した時点、終局した時点、または切断した時点で直ちに解除する（自分の600秒探索中に150秒タイマーが発火することはない）。
リアルタイム対局の序盤無活動`abort`タイマーは、$p \in \{0, 1\}$ で相手手番である間に限り当該半手数の初回観測時刻から`abort_time_seconds`後に設定し、満了時にまだ同じ半手数の相手手番であれば`POST /api/bot/game/{id}/abort`を送る。

エンジンプロセスのハング検知用の監視期限は、時間切れ防止ではなく子プロセス固着の検出上限として設け、握手を15秒、`Stopping`での`bestmove`回収を5秒とする（相手手番を待つ`Pondering`中は探索完了の監視期限を置かない）。
`go`送信時点から計測する通常探索の監視期限は、`movetime`探索では指定値＋15秒、秒読みなし時計探索では $T_{\text{own}} + 15\text{秒}$ 、秒読みあり時計探索では $T_{\text{own}} + B_{\text{eff}} + 15\text{秒}$ とする。
`ponderhit`送信時点から計測する先読み的中後の監視期限は、秒読みなしでは $T_{\text{ponder\_own}} + 15\text{秒}$ 、秒読みありでは $T_{\text{ponder\_own}} + B_{\text{ponder}} + 15\text{秒}$ とする。
エンジンが`info string error`を出力した場合、標準出力が予期せず終端（EOF）に達した場合、子プロセスが異常終了した場合、または上記の監視期限を超過した場合は、`bestmove`や`quit`応答を待たずに直ちに子プロセスを強制終了（生存していれば`SIGKILL`を送って`wait()`で回収）し、HTTP接続を閉じて`WorkerFault`を全体管理へ返す。
正常終了（`GameFinished`および`CorrespondenceYield`）では、進行中の探索があれば`stop`で5秒以内に回収した後に`quit`を送り、5秒以内に子プロセスが終了しなければ`SIGKILL`と`wait()`で強制回収し、HTTP接続と読取スレッドを閉じて全体管理へ終了区分を通知する。

### ストリーム通信、設定ファイル、およびログ

HTTP通信は接続タイムアウト10秒、無受信タイムアウト30秒を設定する。
lishogiのストリームは6秒おきに空行の生存確認（ハートビート）を送るため、5回分に相当する30秒間1バイトも届かなければソケットタイムアウトで切断を検知する。
イベントストリームおよび対局ストリームの切断時やHTTP 5xx応答時の再接続待機は、初回1秒から上限60秒までの指数バックオフ（1秒、2秒、4秒、…、最大60秒）とし、正常にイベントを受信した時点で1秒へ戻すことで障害時の再接続ループを防ぐ。
ストリーム接続や全体管理のAPIがHTTP 429を受けた場合は、`Retry-After`ヘッダに正の秒数が指定されていれば上限で切り詰めずにその秒数だけ待機し、ヘッダがないか正の数値でない場合は60秒待機する。
また、404と429以外の4xx応答は致命的なクライアントエラーとして記録して当該リクエストを失敗させる（着手または投了のPOSTでの4xx失敗は`WorkerFault`終了とし、挨拶チャットの失敗では対局を継続する）。

`tools/lishogi-bot/config.toml`の構成と現行運用機`ryzen0`向けの設定値は次のとおりとする。
各数値は現行運用の根拠を引き継いでいる。
`threads = 6`、`usi_hash_mib = 2048`、および`concurrency = 4`は、`ryzen0`の24論理コアとコンテナ上限16 GiBメモリ（置換表合計8 GiBおよびOSとプロセスの領域）に合わせた配分である。
`byoyomi_margin_ms = 3000`は[実測通信遅延の裾に基づくADR](../../adr/set-bot-byoyomi-margin-to-3000-ms.md)の値、`move_overhead_ms = 1900`は秒読みなし対局用の通信余裕、`draw_value_black = -1`と`draw_value_white = -1`は先後を問わず受動的な千日手をわずかに避ける評価値（-1 cp）である。
通信対局の`move_time_seconds = 600`、`checkin_seconds = 600`、および`disconnect_seconds = 150`は、順に1手10分の思考上限、10分周期のチェックイン、および着手後150秒の即応待機を表す。
`challenge`の秒数範囲（基本持ち時間3分〜3時間、加算0〜60秒、秒読み0〜180秒、ならびに`ultraBullet`と`bullet`を除外した速度区分）は通信遅延の比率が高すぎる超早指しと枠を長時間拘束する極端な長時間対局を除外する受付範囲であり、`greeting`の`{me}`は起動時に取得した自アカウント表示名へ置換するプレースホルダである。

```toml
url = "https://lishogi.org/"

[engine]
path = "/opt/minase/minase"
eval_file = "/opt/minase/eval.nnue"
rule_set = "lishogi"
threads = 6
usi_hash_mib = 2048
byoyomi_margin_ms = 3000
draw_value_black = -1
draw_value_white = -1

[realtime]
ponder = true
first_move_ms = 1000
move_overhead_ms = 1900
abort_time_seconds = 30

[correspondence]
move_time_seconds = 600
checkin_seconds = 600
disconnect_seconds = 150

[challenge]
concurrency = 4
accept_bot = true
only_bot = false
variants = ["chushogi"]
time_controls = ["blitz", "rapid", "classical", "correspondence"]
modes = ["casual", "rated"]
min_base_seconds = 180
max_base_seconds = 10800
min_increment_seconds = 0
max_increment_seconds = 60
min_byoyomi_seconds = 0
max_byoyomi_seconds = 180

[greeting]
hello = "Hi! I'm {me}, running minase, a chu shogi engine under development (https://github.com/stepney141/minase). Good luck!"
goodbye = "Good game!"
```

`config.py`の境界検証では、未知キーと欠落キーをすべてエラーとし、整数欄への真偽値`bool`の混入、空文字列の`url`、`engine.path`、`engine.eval_file`、および`engine.rule_set`、ならびに`http://`または`https://`以外で始まる`url`を拒否する。
`minase`のUSIオプション受理範囲との整合を起動時に保証するため、`1 <= threads <= 256`、`1 <= usi_hash_mib <= 65536`、`0 <= byoyomi_margin_ms <= 60000`、`-28999 <= draw_value_black <= 28999`、および`-28999 <= draw_value_white <= 28999`を検査する。
その他の数値範囲については、`first_move_ms`、`abort_time_seconds`、`move_time_seconds`、`checkin_seconds`、`disconnect_seconds`、`concurrency`、および`min_base_seconds`が1以上であること、`move_overhead_ms`、`min_increment_seconds`、および`min_byoyomi_seconds`が0以上であること、ならびに3組の`min_* <= max_*`が成り立つことを検査する。
あわせて、`variants`（`"chushogi"`のみ許可）、`time_controls`（`"ultraBullet"`、`"bullet"`、`"blitz"`、`"rapid"`、`"classical"`、`"correspondence"`の部分集合）、および`modes`（`"casual"`、`"rated"`の部分集合）が空でなく重複や未知の列挙値を含まないことと、`only_bot = true`かつ`accept_bot = false`の矛盾設定でないことを検査する。

ログは、全体管理を記録する`<log_dir>/lishogi-bot.log`と、対局ごとに分離した`<log_dir>/games/<game_id>.log`の2系統に出力する（同時進行する複数対局のUSI入出力と時計遷移が混線しないよう対局ごとにファイルを分け、通信対局の再接続時は1局の履歴を通覧できるよう同じファイルへ追記する）。
対局別ログには、UTC時刻と単調増加時刻、`connection_id`、`search_id`、`gameFull`か`gameState`かの通知種別、半手数、手番色、生の時計値、判定した時計段階と $p_{\text{stop}}$ 、経過時間 $E$ 、および送信したUSIコマンドを記録する。
あわせて、エンジンが出力した`info string network_sha256`、最後の完了深さと評価値、探索の打ち切り理由を示す`info string stop`または異常を示す`info string error`、および`bestmove`と、HTTP POSTの試行番号、送信時刻、応答時刻、ステータスコード、および成否不明時の`gameFull`照合結果を記録する。
認証トークンと`Authorization`ヘッダは、通常ログ、デバッグログ、および例外文字列のいずれにも出力しない。

## 実装フェーズ

各フェーズは`spec-first-testing`に従い、振る舞いの表からテストを先に書いて失敗（Red）を確認してから実装し、仕様上の振る舞いを変えるコード改変（以下、**意味変異**）を1箇所ずつ入れたときの検出確認と別エージェントによる差分レビューを通してコミットする。

### フェーズ1　設定、イベント解析、全体枠管理、手番、および時計の純粋層

`tests/strict_run.py`、`config.py`、`types.py`、`challenge.py`、`coordinator.py`、および`clock.py`と、単体テスト（`test_config.py`、`test_challenge.py`、`test_coordinator.py`、`test_clock.py`）を作成する。
設定の型とUSI上限を含む全境界（`bool`混入、未知キー、`threads`の256上限、`usi_hash_mib`の65,536上限、`byoyomi_margin_ms`の60,000上限、`draw_value_*`の$\pm 28,999$上限、上下限逆転、`only_bot`矛盾）、`gameFull`の`sente`/`gote`採用と`white`/`black`無視、4欄SFENと`startpos`からの手番判定と`position`直列化、ならびに推定総秒数と速度区分における60、300、600、および1,500秒の各境界の直前と一致時の挑戦判定と拒否理由キーを検査する。
あわせて、対局IDの和集合による予約枠管理、予約失効、成立済みリアルタイム`gameStart`の即時起動、`CorrespondenceYield`時のチェックイン待機キューへの再登録、期限到来済み通信対局の優先起動、および`WorkerFault`時の3回上限つきバックオフ再起動と隔離を検査する。
時計換算では、先手Botと後手Botの非対称な残り時間および加算の色配置と、秒読みの段階遷移（停止時計と進行中時計での`MainTime`と`ByoyomiOrUncertain`の全境界、実対局`50YypZq3`と`cvhZnb5v`の回帰事例、秒読み中に進行中時計が代表例として $B - 10\text{ ms}$ で届いても`MainTime`へ戻らない事例、探索前遅延 $E > R$ の事例）を検査する。
さらに、自分の着手が反映された通知からの`go ponder`の時計引数（停止時計 $R \le 0$ での先読み抑止と`binc`/`winc`付与を含む）と的中時の250 ms目減り検査、最初の2半手で加算が付かないことと3手目以降の加算および残り時間が加算未満の手番を含むフィッシャー加算、切れ負け、再接続でリセットされない序盤自動中断期限内の`movetime`、ならびに通信対局の`movetime`を網羅する。
完了条件は、`python3 tools/lishogi-bot/tests/strict_run.py unit`が通り、次の6件の具体的な意味変異を1件ずつ独立に入れたときにいずれも対応テストが失敗することである。

1. `challenge.py`の速度区分境界`< 300`（`bullet`と`blitz`の境界）を`<= 300`へ変更する変異。
2. `clock.py`のUSI引数配置で先手（`sente`）と後手（`gote`）の`btime`/`wtime`割り当てを入れ替える変異。
3. `clock.py`の初手`movetime`適用条件`ply < 2`を`ply <= 2`へ変更する変異。
4. `clock.py`の秒読みなし換算で`move_overhead_ms`の減算を省く変異（および残り時間から加算時間を差し引く変異）。
5. `clock.py`の自分手番ライブ`gameState`で`0 < R < B`かつ`p_stop != p - 1`のときに`MainTime`へ遷移させる変異。
6. `coordinator.py`で`CorrespondenceYield`終了時に対局を再登録しない変異（および空き枠発生時に待機中の新規挑戦を期限到来済み通信対局より先に選ぶ変異）。

### フェーズ2　対局セッションの状態機械と実対局ストリーム記録の再生

`session.py`と状態遷移テスト`test_session.py`、および運用機から採取済みの実対局ログ（`atUyB0E8`、`Y1Eow088`、`cvhZnb5v`、`50YypZq3`、および通信対局`0Ohthg7U`）からトークンを含まないイベント列、仮想時刻、および切断境界を抽出したフィクスチャを再生する`test_replay_fixtures.py`を作成する。
握手と`usinewgame`送信、通常探索、自分の着手が反映された`gameState`での先読み開始、反映通知より前に相手の応手が届いた場合の先読み省略、先読みの的中（時計目減り250 ms以内の`ponderhit`と250 ms超過時の`stop`切り替え）と外れ、`resign`を含む`Stopping`中の`bestmove`の破棄待ち（`Stopping`中の再切断、終局、およびエラー到着を含む）、および先読み中に`bestmove`が先に届いたときのプロトコル異常の検出を検証する。
あわせて、ストリーム切断検知時点での即時探索失効と切断から再接続までの間に返った`bestmove`の不採用、旧`connection_id`イベントと旧`timer_id`満了の破棄、POST応答より先にストリームで着手反映が届いた場合の`Confirmed`確定と遅延エラー無視、およびPOSTの成否不明時における`gameFull`照合4分岐と試行番号2までの再送上限を検証する。
さらに、重複`gameState`での二重探索の抑止、`info string error`や各監視期限超過時の`WorkerFault`終了、相手手番限定の序盤無活動`abort`、ならびに通信対局の初回150秒待機（自分手番遷移時の解除を含む）と定期チェックイン時の相手手番即時`CorrespondenceYield`を検証する。
完了条件は、`python3 tools/lishogi-bot/tests/strict_run.py unit`が通り、次の6件の具体的な意味変異を1件ずつ独立に入れたときにいずれも対応テストが失敗することである。

1. `session.py`で`Stopping`中または切断失効後に届いた`bestmove`を着手または投了のPOSTとして採用する変異。
2. `session.py`でストリーム再接続後の`gameFull`に対して`stop`ではなく`ponderhit`を送る変異（および的中時に250 msを超える時計目減りを無視して`ponderhit`を送る変異）。
3. `session.py`で同一半手数が`InFlight`または`Confirmed`の間に届いた重複`gameState`で再探索を開始する変異。
4. `session.py`で現在の`connection_id`より古い接続世代のイベントを受理する変異。
5. `session.py`でPOST成否不明（`Uncertain`）時に`gameFull`照合を待たず即時再送する変異（および試行番号2の失敗後も3回目以降の再送を続ける変異）。
6. `session.py`で定期チェックイン起動の通信対局が`gameFull`で相手手番と判明したときに即時`CorrespondenceYield`せず接続を維持する変異（および自分手番の探索中に`disconnect_seconds`タイマーを解除しない変異）。

### フェーズ3　HTTPとUSIの駆動部、実エンジンとの結合テスト、およびCI統合

`usi_process.py`、`http_client.py`、`runner.py`、および`__main__.py`（`--config`、`--log-dir`、`--self-check`、`--expected-net-sha256`オプションを含む）を実装し、`test_http_client.py`、`test_driver_faults.py`、および`test_usi_integration.py`を作成する。
`test_http_client.py`では、HTTP 429の`Retry-After`待機秒数、5xxと切断時の1秒〜60秒指数バックオフと正常受信時のリセット、ステータス分類、ならびに例外とログからのトークン秘匿をソケットなしの純粋テストで網羅したうえで、ループバックの`ThreadingHTTPServer`を用いて分割チャンクNDJSONの行復元、空行ハートビート、無受信タイムアウト、および接続解放の代表例を実時間スリープなしで検証する。
`test_driver_faults.py`では評価ネットや実`minase`を使わずPython標準ライブラリの小さな擬似子プロセスと注入用HTTPスタブを用い、標準出力の途中EOF、`info string error:`出力、`stop`や`quit`に応答しない子プロセスの強制終了と`wait()`回収、旧読取スレッドの出力隔離、およびHTTP POSTがブロックしている最中でも状態機械の監視期限が遅延なく発火することを検証する。
`test_usi_integration.py`では環境変数`MINASE_BIN`と`MINASE_TEST_NET`で明示指定された実`minase`バイナリと固定ネット`crates/minase/nets/test-layer-stack.bin`（CIでの高速実行に合わせて最小構成である`Threads=1`、`USI_Hash=1` MiBを指定）を起動し、応答欠落時の安全上限つき行受信待機によって、`info string network_sha256`と`readyok`を伴うUSI握手、`usinewgame`、合法手を返す通常探索、既知の合法予想手を与えた`go ponder`からの`ponderhit`回収と`stop`破棄後の次探索、および`quit`による子プロセス終了回収を検証する。
あわせて`.github/workflows/ci.yml`を更新し、既存の`python`ジョブに`python3 tools/lishogi-bot/tests/strict_run.py unit`を、`rust`ジョブにPython 3.11環境（`actions/setup-python@v5`）と`cargo build --locked -p minase --bin minase`ならびに`MINASE_BIN`と`MINASE_TEST_NET`を指定した`python3 tools/lishogi-bot/tests/strict_run.py integration`を追加する。
そのうえで、`scripts/ci/check_workflow_tests.py`および`scripts/ci/test_check_workflow_tests.py`で両コマンドの存在を強制し、[テスト運用の手引き](../../guides/testing-operations.md)へ追記する。
完了条件は、ローカルの`unit`、`integration`、一時設定ファイルと`test-layer-stack.bin`（期待SHA-256指定つき）および一時ログディレクトリを用いたローカルの`--self-check`、駆動部の主要変異確認（トークン秘匿の省略、指数バックオフ上限クランプの省略、強制終了後の`wait()`省略の検出）、ならびに標準マージ前検査一式がすべて通ることである。

### フェーズ4　Docker配備一式と本番イメージのオフライン自己検査

`tools/lishogi-bot/`に`Dockerfile`、`compose.yml`、`config.toml`、`.env.example`、および`README.md`を整備する。
`Dockerfile`は第1段階の`rust:1.98-bookworm`（現行配備で検証済みのDebian Bookworm系Rustイメージ）でcrates.ioの固定版`minase`（`=3.7.0`）を運用機自身のCPU命令セットに合わせた`-C target-cpu=native`と[インライン閾値のADR](../../adr/raise-the-llvm-inline-threshold-to-1000.md)に基づく`-C llvm-args=-inline-threshold=1000`でビルドする。
第2段階の`python:3.11-slim-bookworm`には、ビルド引数`APP_UID`と`APP_GID`で作った非rootユーザー`app`、`/opt/minase/minase`へ置く第1段階のバイナリ、および`/opt/minase/eval.nnue`へ置く`ADD --checksum=sha256:546d2085eeadd7bf54f4e2d3dbe777cdbf6e77698ce3187377b17a2cf3f483c7`照合済みの本番評価ネット（`https://huggingface.co/stepney141/minase-nets/resolve/c26d6297bfec48871bbba835caf912d7fa35216d/nnue/a/minase-nnue-direct_a_128-lishogi-20261215-546d2085.nnue`）を配置する。
あわせて`/opt/lishogi-bot/config.toml`へ既定設定ファイル（本番起動時はホスト側`./config.toml`の読み取り専用マウントで上書き可能）を置き、`/opt/lishogi-bot/lishogi_bot/`には`tests/`を除いた本番パッケージだけを配置する。
`compose.yml`は現行本番と同じく`init: true`（PID 1としてのシグナル転送と孤児プロセス回収）、`restart: unless-stopped`、`mem_limit`と`memswap_limit`によるメモリとスワップの上限、`cpus`によるCPU割当上限、`./config.toml:/opt/lishogi-bot/config.toml:ro`の読み取り専用マウント、およびホスト側にディレクトリがなければroot所有で自動作成せず失敗させる`create_host_path: false`つきの`./logs:/var/log/lishogi-bot`バインドマウントを維持する。
完了条件は、ビルドした本番イメージに対して`docker run --rm --network none`かつ`LISHOGI_BOT_TOKEN`未設定で`python3 -m lishogi_bot --self-check --log-dir /tmp/self-check-logs --expected-net-sha256 546d2085eeadd7bf54f4e2d3dbe777cdbf6e77698ce3187377b17a2cf3f483c7`を実行し、設定検証、非rootユーザー`app`でのログ書き込み、本番`minase`と本番評価ネットの完全SHA-256一致確認、短手数の通常探索と先読み停止、および子プロセス回収がすべて終了コード0で通ることである。

### フェーズ5　`ryzen0`本番切り替え、公開対局確認、および旧設計書の凍結

運用機`ryzen0`では、現行の旧配備ディレクトリ`/home/sotaro-ici/minase-lishogi-bot`（旧イメージ、`compose.yml`、`config.yml`、`.env`）を即時切り戻し用に無改変のまま温存し、別の配備ディレクトリに新構成一式を配置する。
旧コンテナを稼働させたまま`ryzen0`上で新Dockerイメージを事前にビルドしてフェーズ4の単独`--self-check`を通し、さらに本番と同じ`config.toml`マウント、`logs/`バインドマウント、UID/GID、およびメモリ上限を使った`docker compose run --rm --no-deps --entrypoint python3 -e LISHOGI_BOT_TOKEN= bot -m lishogi_bot --self-check --expected-net-sha256 546d2085eeadd7bf54f4e2d3dbe777cdbf6e77698ce3187377b17a2cf3f483c7`が成功することを先に確認する。
この切り替えでは、ブリッジ以外の条件である`minase 3.7.0`、評価ネット`546d2085`、スレッド数6、置換表2,048 MiB、同時対局数4、メモリ上限16 GiB、CPU上限24、および`ByoyomiMargin 3000`は一切変えない。
続けて、進行中の全通信対局の対局ID、手番、および残り期限を記録し、進行中のリアルタイム対局がなく、通信対局の探索も未完了の受諾POSTや着手POSTも走っていないことを旧ログ末尾で確認した時点で旧コンテナを`docker compose stop`で停止し、直ちに新コンテナを`docker compose up -d --no-build`で起動する。
起動直後に`logs/lishogi-bot.log`を点検し、切り替え前に記録した進行中の全通信対局IDが`gameStart`で再取得されて稼働中、チェックイン待機キュー、または終局確認済みのいずれかに入ったことを確認する。
万一異常（無照合の再送、手番誤認、時計換算異常、先読み停止不能、再接続ループ、通信対局の脱落）を検知した場合は、直ちに新コンテナを`docker compose down`で停止し、温存した旧配備ディレクトリで`docker compose up -d --no-build`を実行して旧コンテナへ切り戻し、全通信対局IDの復帰を照合する（切り戻しが発生した場合、修正後の公開運用確認の局数は修正版の再切り替え時点から0局として数え直す）。
「検証」節に定める公開運用確認をすべて満たした後、旧設計書[lishogi Bot接続](lishogi-bot.md)の有効な設計判断をADRへ、定常運用と切り戻しの手順を`docs/guides/lishogi-bot.md`へ移し、`docs/research/protocols/usi-lishogi.md`を更新したうえで、同設計書を中断として`docs/plans/archived/lishogi-bot.md`へ移して凍結する。
あわせて、`AGENTS.md`、`.gitignore`、`docs/ROADMAP.md`、`docs/guides/release.md`、`docs/guides/testing-minase-rules.md`、`docs/guides/testing-operations.md`、および旧配備リポジトリを参照する`docs/lessons/`内のリンクを更新し、ルートのシンボリックリンク`minase-lishogi-bot`を削除して、本設計書自身も完了として内容を移し替えて凍結する。

## 検証

[テストの手引き](../../guides/testing-minase-rules.md)の「判断のある段で検査する」規則および「時刻と待機の禁止」規則に従い、各テストが検証する判断の段と準備する資源を次の表のとおり対応づける。
設定検査、枠管理、時計換算、HTTP待機秒数計算、および状態遷移の網羅にはスレッドもソケットも子プロセスも使わず、実エンジンと固定ネットはパイプ入出力とプロセス回収の結合確認だけに限定する。

| テストと検査 | 検査する判断の段 | 準備する資源 |
|---|---|---|
| `test_config.py`、`test_challenge.py`、`test_coordinator.py`、`test_clock.py` | TOML文字列と環境変数およびUSIオプション上限の検証、挑戦受諾と速度区分と拒否理由キー、予約枠、通信対局再登録、優先チェックイン、および3回上限再起動の状態遷移、`sente`/`gote`色対応、手番判定、`position`直列化、時計段階の遷移、ならびに`go`引数の算出 | メモリ上の値のみ（ファイルI/O、スレッド、ソケット、子プロセス、評価ネットなし） |
| `test_session.py`、`test_replay_fixtures.py` | 1対局の状態機械（着手反映後の先読みと的中時の目減り検査、切断即時失効、`Stopping`回収、世代IDによる旧通知と旧タイマーの排除、POST先行反映と成否不明時の4分岐照合および再送上限、通信対局の待機解除と即時切断）ならびに採取済み実対局イベント列に対する時計不変条件 | メモリ上の状態機械と`tests/fixtures/`の静的イベント列および仮想時刻列のみ |
| `test_http_client.py` | HTTP 429待機秒数、5xx指数バックオフ秒数、ステータス分類、およびトークン秘匿の純粋判定と、分割NDJSON行復元、空行ハートビート、タイムアウト、および接続解放の通信経路 | 純粋判定はメモリ上の値のみ、通信経路の代表例はループバックの`ThreadingHTTPServer`と注入スリープ関数（エンジン起動なし、実時間の長時間待機なし） |
| `test_driver_faults.py` | 標準出力EOF、`info string error:`、応答しない子プロセスの強制終了と`wait()`回収、旧読取スレッド出力の隔離、およびHTTPブロック中の監視期限発火 | Python標準ライブラリの軽量な擬似子プロセスとメモリ上のHTTPスタブのみ（実`minase`、評価ネット、置換表なし） |
| `test_usi_integration.py` | 実`minase`とのUSI握手、`usinewgame`、`go`、`go ponder`、`ponderhit`、`stop`、および`quit`の行単位の往復、ならびに子プロセス回収 | ビルド済み`minase`実行ファイル（開発時の高速ビルドである`target/debug/minase`で契約確認に十分）と固定ネット`crates/minase/nets/test-layer-stack.bin`（`Threads=1`、`USI_Hash=1` MiB、実時間の経過閾値判定なし） |
| 本番イメージ`--self-check` | 本番`Dockerfile`内の公開版`minase`、本番評価ネットの完全SHA-256、`config.toml`、および非rootユーザー`app`でのログディレクトリ書き込み権限の結合 | ビルド済み本番Dockerイメージ（単独`--network none`検査と、`ryzen0`本番マウントでの`docker compose run`オフライン検査） |

マージ前には、[テスト運用の手引き](../../guides/testing-operations.md)の標準検査コマンド一式に加えて、リポジトリルートから次を実行してすべて成功することを確かめる。

```console
cargo build --locked -p minase --bin minase
python3 tools/lishogi-bot/tests/strict_run.py unit
MINASE_BIN="$PWD/target/debug/minase" MINASE_TEST_NET="$PWD/crates/minase/nets/test-layer-stack.bin" python3 tools/lishogi-bot/tests/strict_run.py integration
python3 scripts/ci/test_check_workflow_tests.py
python3 scripts/ci/check_workflow_tests.py
python3 scripts/ci/check_doc_links.py
git diff --check
```

`ryzen0`への切り替え後の確認は、新コンテナ起動時点を観測開始とし、進行中のリアルタイム対局が0局の状態で次の4条件をすべて満たした時点を観測終了として判定する。
なお、数日を要するリアルタイム公開対局10局以上の自然流入待ちは、2026年12月21日の利用者の決定により、リアルタイム対局の初手`movetime`、先読みの的中と外れ、秒読み突入、およびフィッシャー加算を網羅する自動テストと、条件2の旧実装との全項目の突合による検証へ置き換えた。

1. 切り替え前に進行中だった全通信対局IDが起動時のイベントストリームから漏れなく取り込まれ、脱落が0件であること。
2. 旧ブリッジのソースコードおよび旧本番配備定義との突合を行い、本設計書が意図した不具合修正以外の差異が0件であること。突合の対象は、ソースコード側がHTTPエンドポイント、認証ヘッダ、チャット送信形式、挨拶文の`{me}`展開、挑戦受諾の時間制御境界と推定対局時間の式、およびUSIオプションの送信値であり、配備定義側がエンジン版数、評価ネットのSHA-256、スレッド数、置換表容量、メモリとCPUの上限、および非root実行のUID/GIDである。
3. 通信対局で、着手後の`disconnect_seconds`待機満了による一時切断とチェックイン待機キューへの再登録、定期チェックインによる再接続、相手手番時の即時切断、および相手応手後の着手が1サイクル以上正常に完了すること。
4. 観測期間中に新コンテナが受諾または引き継いだ全対局（観測終了時点で未終局の通信対局については観測終了時点までの全手番）を母数として、`position`の拒否、`bestmove`の欠落、無照合の再送およびサーバ上での重複着手エラー、エンジンプロセスの異常終了と残存、ならびに`minase-bot`側の時間切れ負けがいずれも0件であること。あわせて観測期間中に着手が成立した対局について、`minase`の規則セット`lishogi`で初手から最新手まで全着手が合法手として受理され、盤上の規則による終局では`minase`独自の照会コマンド`state`の出力がサーバの終局状態と一致し、投了による終局で`minase-bot`が敗者の対局では当該手番の採用結果が`bestmove resign`であることを確認する。

## 完了条件

- `tools/lishogi-bot/`にPython 3.11標準ライブラリのみで動作する専用ブリッジ、設定ファイル、`--self-check`によるオフライン自己検査、Docker配備一式、および案内文書が揃い、AGPL-3.0の上流コードへの依存がない。
- `strict_run.py`による単体テスト（フェーズ1の6件、フェーズ2の6件、およびフェーズ3の駆動部変異の個別検出を確認済み）、擬似子プロセスによる異常回収テスト、および固定ネットを用いた実`minase`結合テストが揃い、`.github/workflows/ci.yml`の`python`ジョブと`rust`ジョブで自動実行され、`scripts/ci/check_workflow_tests.py`で実行ステップの存在が検査されてスキップ0件ですべて成功する。
- 本番`Dockerfile`でビルドしたイメージが、`--network none`かつ認証トークン未設定での単独`--self-check`（本番評価ネットSHA-256の完全一致検証を含む）および`ryzen0`本番マウントでのオフライン`--self-check`を終了コード0で通過する。
- 運用機`ryzen0`の`minase-bot`が新イメージへ切り替わり、「検証」節に定めた切り替え後の確認の4条件（旧実装との全項目の突合を含む）をすべて満たす。
- 旧設計書[lishogi Bot接続](lishogi-bot.md)と本設計書の有効な仕様がコードのdocコメントへ、設計判断がADRへ、定常運用と切り戻し手順が`docs/guides/lishogi-bot.md`へ移し替えられたうえで、旧設計書が中断として`docs/plans/archived/lishogi-bot.md`へ、本設計書が完了（採用）として`docs/plans/archived/lishogi-bot-bridge.md`へ移され凍結されている。あわせて、`AGENTS.md`、`.gitignore`、`docs/ROADMAP.md`、`docs/guides/release.md`、`docs/guides/testing-minase-rules.md`、`docs/guides/testing-operations.md`、`docs/lessons/`の関連リンク、および`docs/research/protocols/usi-lishogi.md`が新構成に合わせて更新され、ルートのシンボリックリンク`minase-lishogi-bot`が削除されて、マージ前の標準検査一式と`python3 scripts/ci/check_doc_links.py`がすべて成功する。

## 参考資料

- **`WandererXII/scalashogi`**（lishogiサーバの規則と時計のライブラリ、コミット`9a1c2c3ae9167da60f47366e922b2f84c8bcda4e`および速度区分参照コミット`0cad44c`、MITライセンス）では、`src/main/scala/Clock.scala`の`currentClockFor`、`step`、`reloadByoyomi`、`estimateTotalSeconds`および`Speed.scala`の`Speed.byTime`により、停止時計と進行中時計の扱い、秒読みリロード、フィッシャー加算の適用時点、および速度区分の境界を確認した。<https://github.com/WandererXII/scalashogi/tree/9a1c2c3ae9167da60f47366e922b2f84c8bcda4e>
- **`WandererXII/lishogi`**（lishogiサーバ本体、挑戦JSONから`speed`を削除した2025年11月7日のコミット`ee46131`以降、GPL-3.0ライセンス）では、`modules/bot/src/main/GameStateStream.scala`、`modules/bot/src/main/BotJsonView.scala`、`modules/challenge/src/main/JsonView.scala`、`modules/game/src/main/GameRepo.scala`、および`app/controllers/Account.scala`と、運用ログから採取した実対局のストリーム記録（`atUyB0E8`、`Y1Eow088`、`cvhZnb5v`、`50YypZq3`、`0Ohthg7U`）により、`gameFull`の`sente`/`gote`欄と自分の着手が反映された`gameState`の送出、6秒間隔のハートビート、終局時のストリーム閉鎖、挑戦JSONと拒否理由キーの形式、およびイベントストリーム接続時における進行中の対局の再送仕様を確認した。<https://github.com/WandererXII/lishogi>
- **`TheYoBots/Lishogi-Bot`および`nhamil/lishogi-bot`**（順にコミット`17c16bc73b22fa6d56e0a412174c7c44993e619d`とコミット`db18bd2`、いずれもAGPL-3.0ライセンス）は、現行運用で発生した不具合の原因調査と優先度スコアや機能範囲の比較対象としてのみ参照した。本計画の実装ではコードもテストも複製しない。<https://github.com/TheYoBots/Lishogi-Bot>
- **[docs/research/protocols/usi-lishogi.md](../../research/protocols/usi-lishogi.md)**は、USI仕様、lishogi系拡張表記、およびBot API接続経路の調査メモとして参照した。
- **[lishogi Bot接続](lishogi-bot.md)および[USI先読み](ponder.md)**は、反復規則R1の整合、先読みの往復契約、および公開運用の事後照合基準を引き継ぐ先行設計書である。
- **秒読み、固定時間、投了、ビルド最適化、およびライセンスに関するADR群**として、[ByoyomiMarginの導入](../../adr/give-the-byoyomi-margin-as-a-millisecond-usi-option.md)、[BotのByoyomiMargin 3,000 ms](../../adr/set-bot-byoyomi-margin-to-3000-ms.md)、[秒読み期の締切と途中結果](../../adr/search-to-the-byoyomi-deadline-and-play-partial-results.md)、[movetimeの締切と途中結果](../../adr/search-movetime-only-limits-to-the-deadline-and-play-partial-results.md)、[先読み的中時点からの予算計測](../../adr/measure-budget-from-ponderhit-and-add-a-quarter-after-pondering.md)、[USI層の投了判定](../../adr/decide-resignation-in-the-usi-layer.md)、[LLVMインライン閾値1000](../../adr/raise-the-llvm-inline-threshold-to-1000.md)、および[クレートのライセンス区分](../../adr/license-library-under-mit-and-engine-under-gpl.md)を前提契約として参照した。
