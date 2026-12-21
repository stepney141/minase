# lishogi Bot専用ブリッジの新規実装と単一リポジトリへの統合

## 先に読む要約

本計画は、オンライン対局サイトlishogi上で中将棋エンジンminaseを公開Botアカウント`minase-bot`として運用するための中継プログラム（以下、**ブリッジ**）とDocker配備一式を、本リポジトリ内の`tools/lishogi-bot/`に新規実装して統合する。
これまでの公開Botの運用では、lishogiのBot向けHTTP通信規約である**Bot API**と、将棋エンジンが標準入出力でやり取りする通信規約である**USI**（Universal Shogi Interface）を仲介する汎用プログラムLishogi-Botのフォークリポジトリ、およびDocker設定を置く配備用リポジトリの2つを、エンジン本体とは別に管理していた。
この3つのリポジトリに分散した構成では、標準将棋を前提とした上流コードの構造から時計換算や手番判定の不具合が繰り返し生じたほか、変更のたびに検査を自動実行する継続的インテグレーション（以下、**CI**）がなく、配備側も隣の作業ツリーをコミットを固定せずに参照していたため、未検証の変更がエンジン更新時に混入した。
そこで本計画では、上流フォークと別リポジトリ配備を廃止し、中将棋Botに必要な機能だけを持つ専用ブリッジをPython 3.11の標準ライブラリだけで一から書き起こしてエンジン本体と同じリポジトリに収める。
新しいブリッジは、持ち時間が尽きた後に1手ごとに一定時間が与えられる**秒読み**について、相手の手番中にサーバ上で減算が止まっている残り時間の通知を基に時計の段階を追跡し、1手指すごとに残り時間へ一定時間が足される**フィッシャー加算**とあわせてエンジンへ正確に換算する。
あわせて、相手の手番中に予想手を読む**先読み**（ponder）と、1手あたり数日の期限で指す**通信対局**の両方に対応する。
エンジン本体（`crates/minase`および`crates/minase-core`）はUSIで呼ばれる側のままとし、lishogi固有の知識を持ち込まない。
テストは仕様から期待値を先に定める手順（`spec-first-testing`）で設計し、純粋な状態機械の単体テスト、採取した実対局のイベント記録の再生テスト、ローカルのHTTPサーバを用いた通信テスト、およびリポジトリに同梱した軽量な評価関数ファイルを用いる実minaseバイナリとの結合テストをCIへ組み込む。
完了条件は、全自動テストと本番Dockerイメージのオフライン自己検査が通り、公開Botを常時稼働させているLinux運用機`ryzen0`を新イメージへ切り替えた後の公開対局（リアルタイム対局10局以上と通信対局1局以上）で着手拒否、時間切れ、重複着手、およびエンジン異常が0件であることを確認し、旧設計書[lishogi Bot接続](lishogi-bot.md)を中断として整理し凍結することである。

## 状態

状態は起案であり、2026年12月21日に起案した。
本計画は、上流の汎用ブリッジのフォークと別リポジトリ配備を廃止し、lishogiのBot APIとminaseのUSIを結ぶ専用ブリッジを新規実装して配備一式ごと本リポジトリの`tools/lishogi-bot/`へ統合する方針（2026年12月21日の利用者の決定）に基づく。
次の一手は、設計書のレビューを終えた後に利用者の着手指示を受け、設計書用のブランチとGitの別作業ツリー（worktree）を作ってフェーズ1に着手することである。

## 目的

本計画の目的は、公開運用中のアカウント`minase-bot`から、上流の汎用ブリッジに由来する不具合の原因とリポジトリの分散による運用上の死角を取り除き、時計管理、USIプロセス制御、およびCI検査を本リポジトリの規約の下で一元管理することである。
現行の体制には、解消すべき3つの問題がある。

第1に、上流のLishogi-Botから引き継いだ構造が継続的な不具合の発生源になっている。
上流実装は標準将棋専用の`python-shogi`盤面にパス相当の空着手を積んで手数だけを数えるため、後手番から始まる初期局面で手番判定が逆転し、中将棋の先読みでも予想手との照合が機能しなかった。
また、上流のUSI送信部は、持ち時間が残っている間も残り時間から秒読みと加算を無条件に差し引いて換算していた。
さらに2026年12月20日の公開対局`50YypZq3`では、接続を維持した通常の手番と秒読みの途中で再接続した際のスナップショットを区別しない変更を入れた結果、残り持ち時間が3,000 ms以下になった後の連続する48手番で探索時間の上限が1 msに潰れ、探索深さ0のまま合法手の生成順で先頭の手を即指しする障害が発生した。
これまでにフォークへ加えた改修は10件にのぼり、汎用ブリッジへの局所的な継ぎ接ぎでは契約の整合を保ちにくくなっている。

第2に、1つの対局運用を支える契約とテストが3つのリポジトリに分断されている。
エンジンの秒読みの余裕設定ならびに通信対局とストリーム切断のテストは配備リポジトリ`minase-lishogi-bot`に、秒読み、先読み、および投了のテストはブリッジのフォーク`lishogi-bot`に、エンジンの時間予算式は本リポジトリ`minase`にそれぞれ置かれている。
Bot側の2つのリポジトリには変更時に検査を自動実行するCIがなく、配備側の`compose.yml`が隣の作業ツリー`../lishogi-bot`をコミットを固定せずに参照していたため、エンジンの版数を更新するビルドの際にブリッジ側の変更が暗黙に同梱された。

第3に、ライセンスの境界が複雑になっている。
上流のLishogi-BotはGNU Affero General Public License v3.0（以下、**AGPL-3.0**）で配布されており、MITライセンスの`minase-core`およびGPL-3.0-or-laterの`minase`とは条件が異なる。
中将棋Botに必要なHTTPストリーム中継とUSIプロセス管理だけを一次仕様から自前で新規実装すれば、AGPL-3.0の第三者コードへの依存を解消できる。

## 適用範囲

本計画では、次の作業を行う。

- `tools/lishogi-bot/`を新設し、中将棋専用のブリッジ本体、設定記述形式であるTOML形式の設定ファイル、オフラインの自己検査機能、Dockerの配備定義（`Dockerfile`、`compose.yml`、`.env.example`）、およびディレクトリの案内文書`README.md`を配置する。
- Bot APIの全体イベントストリームの監視、挑戦の受諾と拒否、同時対局枠と予約枠の管理、対局ストリームの監視と無受信時に待機時間を倍々に延ばす指数バックオフによる再接続、序盤の着手期限への対応、秒読みとフィッシャー加算の時計換算、自分の着手が反映された通知に基づく先読み、評価値による投了の中継、無活動対局の`abort`による中断、固定挨拶の送信、通信対局における一定時間の応答待ち後の切断と予定時刻を優先する定期再接続（以下、**チェックイン**）、ならびに全体ログと対局別ログの出力を実装する。
- 単体テスト、状態遷移テスト、採取した実対局のイベント記録の再生テスト、ローカルのHTTPサーバを用いた通信テスト、およびリポジトリが同梱する結合テスト用の軽量な評価関数の重みファイル（以下、**評価ネット**）`crates/minase/nets/test-layer-stack.bin`を使う実`minase`プロセスとの結合テストを作成し、`.github/workflows/ci.yml`と[テスト運用の手引き](../guides/testing-operations.md)へ組み込む。
- 運用機`ryzen0`の配備を新イメージへ切り替え、進行中の通信対局の引き継ぎと公開対局でのリアルタイム対局および通信対局の事後照合を確認する。
- 切り替え完了後に、旧設計書[lishogi Bot接続](lishogi-bot.md)の有効な設計判断を設計判断記録（Architecture Decision Record、以下**ADR**）へ、繰り返し使う運用手順を`docs/guides/lishogi-bot.md`へ移し替えたうえで、同設計書を中断として整理し`docs/plans/archived/`へ移して凍結する。
- あわせて、別リポジトリ配備やシェルスクリプトの起動ラッパーを前提とする既存の記述を新構成へ合わせるため、ルートの`AGENTS.md`、`.gitignore`、`docs/ROADMAP.md`、[リリースの手引き](../guides/release.md)、[テストの手引き](../guides/testing-minase-rules.md)、[テスト運用の手引き](../guides/testing-operations.md)、および[プロトコル調査メモ](../research/protocols/usi-lishogi.md)を更新し、旧配備リポジトリを指していたルートのシンボリックリンク`minase-lishogi-bot`を削除する。

次の項目は対象外とする。

- `crates/minase`および`crates/minase-core`の探索、評価、時間管理の予算式、およびUSIコマンド仕様の変更は行わない。
- 中将棋（`chushogi`）以外の将棋変種、USI以外のエンジン通信規約、および外部の汎用エンジンの接続は扱わない。
- 上流Lishogi-Botが持っていた`!eval`や`!queue`などのチャットコマンド、クラウド評価値の取得、人工的な思考遅延（`fake_think_time`）、およびシェルスクリプトによる起動ラッパーは実装しない。
- エンジン外での定跡参照と引き分け提案の送受信は、現行運用でも使っておらず対局成立に不要なため実装しない。

## 依存関係

本計画は、`crates/minase`がすでに実装しているUSI契約を前提とする。
具体的には、必須オプションである規則セット`RuleSet`と評価ネット`EvalFile`、変種通知`USI_Variant`、スレッド数`Threads`、置換表容量`USI_Hash`、[秒読みの締切余裕`ByoyomiMargin`](../adr/give-the-byoyomi-margin-as-a-millisecond-usi-option.md)（[Bot設定値は3,000 ms](../adr/set-bot-byoyomi-margin-to-3000-ms.md)）、[千日手評価値`DrawValueBlack`と`DrawValueWhite`](../adr/set-the-draw-value-by-usi-option-signed-from-the-root-side.md)、および[投了閾値`ResignValue`](../adr/decide-resignation-in-the-usi-layer.md)をそのまま使う。
思考開始と停止についても、[秒読み期の締切探索](../adr/search-to-the-byoyomi-deadline-and-play-partial-results.md)、[固定時間`movetime`の締切探索](../adr/search-movetime-only-limits-to-the-deadline-and-play-partial-results.md)、および[USI先読み](archived/ponder.md)で定めた`go ponder`、`ponderhit`、および`stop`の往復契約を変更せずに利用する。

リポジトリ内のリリースと検査の基盤とも干渉しない構成をとる。
`release.toml`は`--include-path 'crates/minase/**'`および`'crates/minase-core/**'`で変更履歴の対象パスを限定しているため、`tools/lishogi-bot/`配下のコミットが公開クレートの`CHANGELOG.md`に混入することはない。
[ライセンスのADR](../adr/license-library-under-mit-and-engine-under-gpl.md)は各クレートのディレクトリ外にあるファイルについて著作権者がすべての権利を留保すると定めており、AGPL-3.0の上流コードやテストを複製せず一次仕様から新規実装することで、既存のライセンス区分を維持する。

他の未完了計画との関係では、進行中の[lishogi Bot接続](lishogi-bot.md)がフェーズ1で完了した反復規則R1の整合（同一局面4回出現の裁定に先立ち、捕獲や成りなどを伴わない可逆手が12手以上連続していることを要するlishogi固有の前提条件）を引き継ぐ。
同設計書は上流`TheYoBots/Lishogi-Bot`の無改変利用と別リポジトリ配備を前提としていたため、本計画への切り替え完了時に達成状況を整理して中断として閉じる。
また、起案中の[規則コードの英語オプション表記への移行](english-rule-options.md)がプリセット名`lishogi`を維持するため、両計画の実装順序にかかわらず`RuleSet`の指定値は`lishogi`で変わらない。

## 設計判断

利用者は、別リポジトリの汎用ブリッジフォークを廃止し、中将棋Botに必要な最小限の専用ブリッジを`spec-first-testing`で新規実装して配備一式ごと本リポジトリの`tools/`配下へ収める方針を決定した（2026年12月21日の利用者の決定）。
起案の調査では、lishogiサーバの時計と速度区分の実装である`WandererXII/scalashogi`の`Clock.scala`と`Speed.scala`、Botストリーム実装である`WandererXII/lishogi`の`GameStateStream.scala`と`BotJsonView.scala`、現行運用の比較対象である`TheYoBots/Lishogi-Bot`と`nhamil/lishogi-bot`、採取済みの実対局ストリームログ、ならびに本リポジトリの自己対局ハーネス[`clock.rs`](../../crates/minase/src/harness/clock.rs)とUSI実装[`usi.rs`](../../crates/minase/src/protocol/usi.rs)を確認した（参照コミットは「参考資料」節に記す）。

| 論点 | 採る方式 | 棄却した代案と理由 |
|---|---|---|
| 配置とリポジトリ構成 | 本リポジトリの`tools/lishogi-bot/`にブリッジ本体、テスト、Dockerfile、`compose.yml`、設定ファイル、および案内をまとめて置く（利用者の決定）。 | 別リポジトリに残してコミットSHAだけ固定する案は、時計契約とCIがリポジトリをまたいで分断されたままになるため採らない。上流のAGPL-3.0フォークをサブディレクトリへ取り込む案は、ライセンスの混在と不要な汎用コードの保守が残るため採らない。 |
| 実装言語と外部依存 | 本番基底イメージ`python:3.11-slim-bookworm`および本リポジトリCIの`python`ジョブと同じPython 3.11系を基準とし、実行時もテスト時もPython標準ライブラリ（`tomllib`、`json`、`http.client`、`urllib`、`subprocess`、`threading`、`queue`、`logging`、`unittest`）だけで実装する。 | `aiohttp`、`requests`、`PyYAML`などの外部パッケージを導入する案は、Dockerビルド時の外部取得や仮想環境準備を増やす割に、同時4局程度の行単位HTTPストリーム処理で得られる利点がないため採らない。Rustの独立クレートにする案は、探索負荷を持たない中継処理に対してHTTPストリーム処理や独立`Cargo.lock`の保守コストが見合わないため採らない。 |
| 並行処理と状態所有 | 1プロセス内で全体管理ループと対局ごとの専用ワーカースレッドを動かす。全体管理と1対局の状態機械はどちらも純粋な遷移関数として切り出す。各対局の状態は単一の対局用ワーカースレッドだけが所有し、HTTPの読取スレッドとUSI出力の読取スレッドは、接続の世代IDや探索の世代IDを添えたイベントをキューへ投入するだけにする。 | 標準ライブラリの`asyncio`を使う案は、標準ライブラリに非同期HTTPクライアントがなくTLS上のHTTP/1.1チャンク転送と行分割を自前実装する必要があるのに対し、ブロッキングの`http.client`とスレッド構成なら標準実装をそのまま使えるため採らない。複数スレッドが共有状態やエンジン標準入力へ直接書き込む現行フォークの方式は競合を招くため採らない。 |
| 手番判定と盤面表現 | 盤面ライブラリを使わず、初期局面の文字列（`"startpos"`は先手、盤面、手番、持ち駒、および手数の4欄からなる将棋の局面表記SFENでは第2欄の`"b"`が先手、`"w"`が後手）と、空白区切りの着手列`moves`の要素数の偶奇だけで手番を判定する。 | ブリッジ側に中将棋の盤面や合法手生成を持たせる案は、`minase-core`との二重実装になるため採らない。標準将棋ライブラリに空着手を積む方式は、後手番開始や予想手照合の不具合を起こした原因そのものなので採らない。 |
| エンジン起動方式 | `subprocess.Popen`に`shell=False`で引数配列`[engine_path, "--protocol", "usi"]`を直接渡して起動し、シェルスクリプトの起動ラッパーを廃止する。 | `shell=True`や外部ラッパースクリプトを介する方式は、引数展開の事故や余分なプロセス階層を生むだけで利点がないため採らない。 |
| 秒読み時計の状態追跡と換算 | 自分の着手直後に届く相手手番の`gameState`では自分側の時計がサーバ上で停止しており経過減算を受けない事実を利用し、停止時計の観測を基準に各側の段階（持ち時間が残っている`MainTime`か、秒読み中または判別不能を表す`ByoyomiOrUncertain`か）を更新する。`MainTime`では残り持ち時間と秒読みを分離したまま実経過時間だけを引き、エンジンの安全上限から`ByoyomiMargin`を1回だけ差し引く契約に揃える。`ByoyomiOrUncertain`では自分の残り持ち時間を0、実効秒読みを「通知された残り時間と秒読みの小さい方から受信後の経過時間を引いた値（下限1 ms）」とし、自分手番の進行中時計で残り時間が秒読み未満になっても`MainTime`へ逆戻りさせない。 | 上流`usi.py`のように持ち時間中も常に残り時間から`byo`を引く方式は、持ち時間の末尾`byo`ミリ秒を隠して早期に秒読み期扱いにするため採らない。自分の手番の進行中時計だけで残り時間が秒読みと異なることを根拠に`MainTime`と判定する方式は、サーバ側の通知生成の遅延で秒読みのリロード値から数ミリ秒減った通知を受けた際に持ち時間中へ誤遷移して時間切れを招くため採らない。 |
| 先読み開始の時計取得 | 着手のHTTP POST送信の直後にローカルで残り時間を推定して`go ponder`を送るのではなく、自分の着手が反映された相手手番の`gameState`をストリームから受信した時点で、サーバが確定させた自分の停止時計と相手時計を使って`go ponder`を開始する。 | ローカルの経過時間から先読み用の時計を見積もる方式は、最初の2半手で持ち時間が減らないこと、3手目以降のフィッシャー加算、および秒読み移行時のリロード有無をローカルだけで確定できず、`ponderhit`時にサーバ時計とのずれを修正できないため採らない。 |
| フィッシャー加算と切れ負けの換算 | 秒読みが0の時計では、`minase`が`ByoyomiMargin`を参照せず内部の30 ms安全余裕しか引かないため、ブリッジ側が設定値`move_overhead_ms`と実経過時間を手番側の残り時間から差し引いて先後の色に応じた`btime`/`wtime`へ入れ、加算時間は残り時間から引かずに先後の色に応じた`binc`/`winc`として渡す。 | 上流`usi.py`のように残り時間から加算時間まで差し引く方式は、加算が着手後に付与される仕様に反し、残り時間が加算時間以下の手番をすべて残り0 msに潰すため採らない。 |
| 評価値投了と固定挨拶 | 投了の判定は`minase`のUSI層（`ResignValue`既定値20,000）に一元化し、通常探索または的中した先読みの採用結果が`bestmove resign`だったときだけ投了APIを呼び、停止させた先読みや旧探索の`bestmove resign`は破棄する。対局開始時と終了時の固定挨拶は公開Botの運用案内（開発中エンジンの明示）として維持する。 | ブリッジ側でも評価値を読んで投了を判定する案は、[USI層で単発判定するADR](../adr/decide-resignation-in-the-usi-layer.md)と責務が重複するため採らない。 |
| 設定形式と入力検証 | 標準ライブラリ`tomllib`で読める`config.toml`を採用し、真偽値の整数混入拒否を含めて全項目の型、範囲、上下限の順序、必須キー、および未知キーを起動時に1回で検査し、不変の設定型へ変換する（`parse, don't validate`）。通常起動では認証トークンを必須環境変数`LISHOGI_BOT_TOKEN`だけから読み、未設定や空文字列なら直ちに異常終了する。 | YAML形式は外部パッケージを必要とするため採らない。設定項目や環境変数の欠落時に暗黙の既定値へフォールバックする実装は、設定ミスを隠したまま公開対局を始める危険があるため採らない。 |
| 本番イメージのエンジン固定とオフライン自己検査 | `Dockerfile`はcrates.ioの指定版`minase`とHugging Face HubのSHA-256照合済み評価ネットを取得してビルドし、テストコードを含めない本番イメージにはトークン不要の`--self-check`サブコマンドを用意して、`--network none`で設定解析、非rootユーザーでのログ書き込み、本番エンジンの握手、および探索の停止と子プロセス回収を検証する。 | Dockerビルドでその時点の`master`を直接コンパイルして本番配備する案は、ブリッジ修正だけの配備時に未リリースのエンジン変更が混入するため採らない。本番イメージにテストスイート一式やテスト専用ネットを同梱する案は、配布イメージに不要物を混ぜるため採らない。 |

## ブリッジの仕様と構成

### モジュール構成と責務の境界

`tools/lishogi-bot/`配下は、外部入出力を持たない純粋な判断層と、HTTPおよび子プロセスを扱う入出力層に分離し、単体テストと実エンジンとの結合テストをディレクトリで分ける。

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
    │   └── test_http_client.py
    └── integration/
        └── test_usi_integration.py
```

`config.py`と`types.py`は、TOML設定とBot APIのJSON辞書を境界で1回だけ検証し、不変（`frozen=True`）のデータ型へ変換する。
`challenge.py`は挑戦受諾の可否と優先度を判定し、`coordinator.py`は同時対局枠、受諾予約枠、および通信対局のチェックイン待機キューを純粋な状態機械として管理する。
`clock.py`は先後の色対応、時計段階の遷移、およびUSIの`go`引数の算出だけを担う。
`session.py`は1対局の状態機械を純粋な遷移関数として実装するモジュールであり、接続世代つきのストリームイベント、探索世代つきのエンジン応答、POST結果、およびタイマー満了を入力として受け取り、「エンジンへ送るUSIコマンド」、「呼び出すHTTP API」、および「設定するタイマー」をアクション列として返す。
`usi_process.py`、`http_client.py`、および`runner.py`だけが実際のソケット、スレッド、および子プロセスを扱う。
`tests/strict_run.py`は実行件数0件、失敗、スキップ、および予想失敗のいずれかがあれば終了コード1を返す厳格なテスト実行器とし、リポジトリルートから`unit`と`integration`を独立に実行できるようにする。

### 挑戦の受諾、同時対局枠、および通信対局キューの管理

全体管理ループは起動時に`/api/account`から自身のアカウントIDと表示名を取得し、`/api/stream/event`のNDJSON（改行区切りJSON）ストリームを監視して`challenge`、`gameStart`、および`gameFinish`イベントを`coordinator.py`へ渡す。
挑戦を受諾する条件は次のすべてを満たす場合とする。

1. 挑戦者が自分自身ではなく、変種キー`variant.key`が設定の`variants`（`["chushogi"]`）に含まれること。
2. `rated`が設定の許可モード`modes`（`"casual"`、`"rated"`）に含まれること。
3. `challenger.title == "BOT"`のBotからの挑戦である場合は`accept_bot`が真であり、それ以外の人間からの挑戦である場合は`only_bot`が偽であること。
4. 時間制御`timeControl.type`が`"correspondence"`または`"clock"`であること（無制限`"unlimited"`は拒否する）。`"correspondence"`なら`"correspondence"`が`time_controls`に含まれること。`"clock"`の場合は、`scalashogi`の`Clock.scala`にある`estimateTotalSeconds`と同じ式（秒読みが正なら`limit + 60 * increment + 25 * max(periods, 1) * byoyomi`、秒読みが0なら`limit + 60 * increment`、各欄の単位は秒）で推定総秒数を算出する。その値を同じく`Speed.scala`の`Speed.byTime`の境界（60秒未満`"ultraBullet"`、300秒未満`"bullet"`、600秒未満`"blitz"`、1,500秒未満`"rapid"`、1,500秒以上`"classical"`）で分類した速度区分が`time_controls`に含まれ、かつ初期持ち時間`limit`、加算`increment`、および秒読み`byoyomi`がそれぞれの設定の上下限に収まること。

同時対局数は、現在稼働中の対局ID集合と、受諾POSTを送信済みで`gameStart`が未着の予約対局ID集合との**和集合の要素数**で数え、上限`concurrency`（現行運用機`ryzen0`の24論理コアに合わせて`threads = 6`の4局分である4）以下に管理する。
対局IDの和集合で数えることで、受諾POSTのHTTP応答より先にイベントストリームから同じ対局IDの`gameStart`が届いても二重計上にならず、既に稼働中の対局IDに対する重複`gameStart`も無視できる。
受諾APIがHTTP 404その他の4xx（再試行対象の429を除く）で失敗した場合、あるいは予約作成から30秒以内に`gameStart`が届かなかった場合は、その予約対局IDを失効させて枠を解放する。

起動時やイベントストリーム再接続時にはlishogiが進行中の対局を`gameStart`として再送するため、空き枠を超える通信対局は対局IDで重複排除したチェックイン待機キューへ次回チェックイン予定時刻つきで登録する。
空き枠が生じたときは、リアルタイム挑戦が連続しても通信対局が餓死しないよう、チェックイン予定時刻が到来している通信対局を新規挑戦の受諾より優先して先着順に起動する。
期限到来済みの通信対局がない空き枠では、待機中の挑戦を現行フォークと同じ優先度スコア（挑戦者のレーティングに、レート対局なら200、`"BOT"`以外の`title`を持つ称号保持者なら200を加えた値）の降順に受諾し、受諾しない挑戦には拒否理由キーを添えて拒否APIを呼ぶ。

### 時計の状態機械とUSI `go`への換算

`scalashogi`の`Clock.scala`および採取済みの実対局ストリームログで確認されたlishogiサーバの時計仕様は次のとおりである。

- 対局の最初の2半手（先手の第1手と後手の第2手）では時計が開始しておらず、着手しても持ち時間の減算もフィッシャー加算も行われない。その代わり、lishogiにはリアルタイム対局の序盤30秒無着手による自動中断制限がある。
- 各着手がサーバに受理されるたびに、対局ストリームへ新しい`moves`と両者の時計（ミリ秒単位の`btime`、`wtime`、`binc`、`winc`、`byo`）を含むライブの`gameState`が配信される。`Clock.scala`の`currentClockFor`は現在の手番側で稼働中の時計からのみ経過時間を引き、非手番側の停止時計には経過減算を行わない。
- 持ち時間が残っている間（消費した秒読み期間が0の間）、`btime`と`wtime`は秒読みを含まない残り持ち時間のみを通知し、フィッシャー加算は3手目以降の各着手受理時に着手側の残り持ち時間へ加算される。
- 1手の消費時間が残り持ち時間を超えて秒読み期間へ入ると、手番終了時の`reloadByoyomi`によりその側の停止時計は必ず`byo`に等しい値へ戻され、以後の手番では加算ではなく秒読みリロードだけが適用される。
- 対局ストリームの接続または再接続の最初に届く`gameFull`では、手番側の時計が進行中の現在値として通知されるため、秒読み期間の途中であれば`byo`未満の値が届く（実対局`cvhZnb5v`で確認された再接続事例）。また、`gameFull`と`gameState`のどちらにも秒読み突入済みかを示す真偽値欄はない。

このサーバ仕様と`minase`の時間予算仕様に合わせ、ブリッジの時計換算を次のとおり定める。
以下では、通知された自分の残り時間を $R$ 、相手の残り時間を $R_{\text{opp}}$ 、先手の加算を $I_b$ 、後手の加算を $I_w$ 、秒読みを $B$ 、単調増加クロック`time.monotonic_ns()`で測ったイベント受信から`go`送信直前までの経過時間を $E$ 、設定の通信余裕`move_overhead_ms`（現行1,900 ms）を $M$ とし、単位はすべてミリ秒とする。
また、自分側の換算後の残り時間を $T_{\text{own}}$ 、相手側の残り時間を $T_{\text{opp}}$ と書いたとき、自分が先手なら`btime`に $T_{\text{own}}$ 、`wtime`に $T_{\text{opp}}$ を入れ、自分が後手なら`btime`に $T_{\text{opp}}$ 、`wtime`に $T_{\text{own}}$ を入れる（加算は自分の色にかかわらず $I_b > 0$ なら`binc`に $I_b$ 、 $I_w > 0$ なら`winc`に $I_w$ を添える）。

1. **通信対局**（`gameFull.clock`が`None`かつ`gameFull.speed == "correspondence"`の場合）：先読みは行わない。`clock`が`None`で`speed != "correspondence"`の無制限対局が万一混入した場合は、探索せず対局ワーカーを終了する。設定`correspondence.move_time_seconds`をミリ秒へ換算した上限を $C$ （現行600秒＝600,000 ms）とし、自分の残り時間 $R$ が通知されている場合は $\min(C, \max(1, R - M - E))$ 、通知がない場合は $C$ を`go movetime <ms>`で送る。
2. **リアルタイム対局の最初の2半手**（適用済み着手数 $p \in \{0, 1\}$ ）：初回接続時は`gameFull`の受信時刻、相手が第1手を指したときはその`gameState`の受信時刻を手番開始の観測時刻とする。序盤30秒の自動中断期限を超えないよう、観測時刻から30,000 ms後の期限までの残り時間から $M$ を引いた上限と設定値`first_move_ms`（現行1,000 ms）の小さい方を取り、下限を1 msとして`go movetime <ms>`で送る。
3. **秒読みなしのリアルタイム対局**（ $B = 0$ 、 $p \ge 2$ ）： $T_{\text{own}} = \max(0, R - E - M)$ 、 $T_{\text{opp}} = R_{\text{opp}}$ として色に応じた`btime`と`wtime`および正の`binc`、`winc`を送る。残り時間から加算時間は引かない。
4. **秒読みありのリアルタイム対局**（ $B > 0$ 、 $p \ge 2$ ）：自分側の時計段階を`MainTime`または`ByoyomiOrUncertain`として保持する。あわせて「停止時計で`MainTime`を確認した直近の半手数」 $p_{\text{stop}}$ （未確認なら`None`）を記録する。
   - **`gameFull`受信時の初期状態**：適用済み着手数 $p < 2$ のときは時計が未開始であるため、初期持ち時間が正であれば`MainTime`として $p_{\text{stop}} = p$ を記録し、初期持ち時間が0であれば`ByoyomiOrUncertain`（ $p_{\text{stop}} = \text{None}$ ）とする。 $p \ge 2$ で自分の時計が停止している相手手番なら、 $R > 0$ かつ $R \neq B$ のとき`MainTime`として $p_{\text{stop}} = p$ を記録し、それ以外は`ByoyomiOrUncertain`（ $p_{\text{stop}} = \text{None}$ ）とする。 $p \ge 2$ で自分の時計が進行している自分手番なら、 $R > B$ のとき`MainTime`とし、 $R \le B$ のときは秒読み途中の可能性があるため`ByoyomiOrUncertain`（ $p_{\text{stop}} = \text{None}$ ）とする。
   - **相手手番のライブ`gameState`受信時**：自分の着手が受理されて自分の時計が停止した半手数 $p$ の通知である。 $R > 0$ かつ $R \neq B$ なら確実に秒読み未突入であるため`MainTime`として $p_{\text{stop}} = p$ を記録し、 $R = B$ または $R \le 0$ なら`ByoyomiOrUncertain`（ $p_{\text{stop}} = \text{None}$ ）とする。
   - **自分手番のライブ`gameState`受信時**：相手の着手が受理されて自分の時計が動き始めた半手数 $p$ の通知であり、 $R > B$ なら`MainTime`、 $R \le 0$ なら`ByoyomiOrUncertain`とする。 $0 < R \le B$ の場合は、現在の段階が`MainTime`かつ $p_{\text{stop}} = p - 1$ （1半手前の自分の停止時計で持ち時間残存を確認済み）であるときに限り`MainTime`を維持し、それ以外は`ByoyomiOrUncertain`とする。これにより、秒読み突入後にサーバの通知生成遅延で $R$ が $B$ より数ミリ秒小さく届いても`MainTime`へ誤遷移しない。
   - **換算式**：`MainTime`の手番では $T_{\text{own}} = \max(0, R - E)$ 、実効秒読み $B_{\text{eff}} = \max(1, B - \max(0, E - R))$ とする（ $T_{\text{own}} + B_{\text{eff}} = \max(1, R + B - E)$ が成り立ち、`minase`側の安全上限から`ByoyomiMargin`が1回だけ引かれる）。`ByoyomiOrUncertain`の手番では $T_{\text{own}} = 0$ 、実効秒読み $B_{\text{eff}} = \max(1, \min(R, B) - E)$ とする。どちらの段階でも $T_{\text{opp}} = R_{\text{opp}}$ とし、正の`binc`、`winc`および`byoyomi` $B_{\text{eff}}$ を送る。

`go ponder`による先読みは、自分の着手POSTに対する応答後すぐには開始せず、その着手が反映された半手数 $p$ の相手手番のライブ`gameState`を受信した時点で、直前の自分の`bestmove`に予想手が付いており、かつ設定`realtime.ponder`が真である場合に開始する。
この時点では自分の時計 $R$ はサーバ上で確定した停止時計であるため、ローカルでの推定は行わない。
 $B = 0$ なら $T_{\text{own}} = \max(0, R - M)$ 、 $B > 0$ で`MainTime`なら $T_{\text{own}} = R$ と`byoyomi` $B$ 、 $B > 0$ で`ByoyomiOrUncertain`なら $T_{\text{own}} = 0$ と`byoyomi` $B$ とし、相手側の $\max(0, R_{\text{opp}} - E)$ とあわせて色に応じて配置したうえで、`position <初期局面> moves <全着手> <予想手>`に続けて`go ponder`を送る。
自分の着手反映通知より先に相手の応手まで進んだ`gameState`が届いた場合は、先読みを飛ばして直ちに通常の`go`へ進む。

### USIプロセス、先読み、投了、POST照合、および再接続の状態遷移

1対局につき1つの`minase`子プロセスを起動し、`usi`送信から`usiok`受信、全オプション（`RuleSet`、`EvalFile`、`USI_Variant`、`Threads`、`USI_Hash`、`ByoyomiMargin`、`DrawValueBlack`、`DrawValueWhite`）の`setoption`、`isready`送信から`readyok`受信までの握手を完了した直後に`usinewgame`を1回送ってから対局ループへ入る。
`ResignValue`は`setoption`で上書きせず`minase`の既定値20,000を使う。
エンジンとの通信は、未回収の`bestmove`が高々1つしか存在しないよう次の5状態で厳格に直列化し、各探索に単調増加の`search_id`と対象局面を紐づける。

- `Idle`：探索していない待機状態である。
- `Searching`：通常の`go`または的中時の`ponderhit`を送り、採用対象の`bestmove`を待っている状態である。
- `Pondering`：`go ponder`を送り、相手の応手、ストリーム切断、または終局を待っている状態である。`minase`のUSI実装は先読みが深さ上限や詰みで内部完了しても`stop`または`ponderhit`まで`bestmove`を保留するため、この状態で`bestmove`が先に届いた場合はプロトコル異常として扱い、エンジンを終了させて子プロセスを回収する。
- `Stopping`：進行中の通常探索または先読みに対して`stop`を送り、破棄対象の`bestmove`の回収を待っている状態である。この`bestmove`（`bestmove resign`を含む）を受け取って破棄するまで、次の`position`、`go`、および`quit`は送らない。保留中に届いた最新局面は状態機械内に保持し、`bestmove`の回収完了時の状態から次のアクションを再評価する。
- `Closed`：`quit`の送信と子プロセスの終了確認および回収を終えた終端状態である。

ストリーム接続には単調増加の`connection_id`を振り、切断後に旧接続の読取スレッドから遅れて届いたイベントはすべて破棄する。
先読み中および再接続時の遷移は次のとおりとする。
第1に、同一`connection_id`のライブ`gameState`で相手の着手がちょうど1手進み、その着手が予想手と一致した場合は`ponderhit`を送り、`Searching`へ遷移して返ってきた`bestmove`を採用する。
第2に、同一`connection_id`のライブ`gameState`で相手の着手が予想手と異なった場合は`stop`を送って`Stopping`へ移り、`bestmove`を破棄し終えてから新しい局面と時計で通常の`go`を送る。
第3に、ストリームが切断して新しい`connection_id`の`gameFull`で再接続した場合は、進行中の通常探索または先読みがあればまず`stop`を送って`Stopping`で`bestmove`を破棄し、回収完了後に最新`gameFull`を評価する（`ponderhit`では切断中に減少した時計を渡せないため、切断中に相手が予想手を指していても必ず`stop`で破棄する）。
再接続後の`gameFull`評価では、`status != "started"`なら終了処理へ進み、相手手番なら探索せず`Idle`で待機し、自分の手番かつ未送信であることが確認できた場合に限り`gameFull`スナップショットの時計で通常の`go`を送る。

着手と投了のHTTP送信は半手数 $p$ ごとに`Unsent`、`InFlight`、`Uncertain`、`Confirmed`の4段階で管理し、同じ半手数で`InFlight`または`Confirmed`の間は重複する`gameState`が届いても再探索も再送信も行わない。
採用された`bestmove`が`resign`なら`/api/bot/game/{id}/resign`を、通常の指し手なら`/api/bot/game/{id}/move/{move}`を呼ぶ。
POSTがタイムアウト、接続断、HTTP 429、または5xxで失敗してサーバでの受理の成否が不明（`Uncertain`）になった場合は、無条件にその場で再送せず、対局ストリームを再接続して最新の`gameFull`を取得する。
`gameFull`で`status != "started"`または着手数 $p' > p$ であればサーバ受理済みと判定して`Confirmed`へ進め、 $p' = p$ でまだ自分の手番が残っている場合に限り保持していた着手（または投了）を1回再試行する。

エンジンが`info string error`を出力した場合、標準出力が予期せず終端（EOF）に達した場合、子プロセスが異常終了した場合、または各待機の監視期限を超過した場合は、直ちにエンジン異常イベントとしてセッションを中断し、子プロセスを回収して対局枠を解放する。
各待機の監視期限は、握手を15秒、`Stopping`での`bestmove`回収を5秒、通常探索を`movetime`指定値または $T_{\text{own}} + B_{\text{eff}}$ に15秒を足した上限とする。
正常終了の条件は、`status != "started"`による終局、HTTP 404応答による対局不在の判明、および2半手未満のまま30秒（`abort_time_seconds`）が経過したリアルタイム対局の`abort`完了とする。
通信対局については、これらに加えて、初回`gameStart`または自分の着手後にオンラインの相手の即応を待つ150秒（`disconnect_seconds`）の待機が満了したとき、および定期チェックイン時の`gameFull`で相手手番のままと判明したときも即時切断して正常終了とする。
終了時は進行中の探索があれば`stop`で回収した後に`quit`を送り、5秒以内に子プロセスが終了しなければ`SIGKILL`で強制回収し、HTTP接続と読取スレッドを閉じて対局枠を解放する。

### ストリーム通信、設定ファイル、およびログ

HTTP通信は接続タイムアウト10秒、無受信タイムアウト30秒を設定する。
lishogiのストリームは6秒おきに空行のハートビートを送るため、5回分に相当する30秒間1バイトも届かなければソケットタイムアウトで切断を検知する。
ストリーム切断時やHTTP 5xx応答時の再接続待機は、初回1秒から上限60秒までの指数バックオフ（1秒、2秒、4秒、…、最大60秒）とし、正常にイベントを受信した時点で1秒へ戻すことで障害時の再接続ループを防ぐ。
レート制限を表すHTTP 429を受けた場合は`Retry-After`ヘッダがあればその秒数、なければ60秒待機して再試行し、404と429以外の4xx応答は致命的エラーとして記録して当該リクエストを失敗させる。

`tools/lishogi-bot/config.toml`の構成と現行運用機`ryzen0`向けの設定値は次のとおりとする。
各数値は現行運用の根拠を引き継いでいる。
`threads = 6`、`usi_hash_mib = 2048`、および`concurrency = 4`は`ryzen0`の24論理コアとメモリ上限に合わせた配分であり、`byoyomi_margin_ms = 3000`は[実測遅延に基づくADR](../adr/set-bot-byoyomi-margin-to-3000-ms.md)の値、`move_overhead_ms = 1900`は秒読みなし対局用の通信余裕、`draw_value_black = -1`と`draw_value_white = -1`は受動的な千日手をわずかに避ける評価値（歩兵1枚の100分の1相当の単位）である。
通信対局の`move_time_seconds = 600`、`checkin_seconds = 600`、および`disconnect_seconds = 150`は、順に1手10分の思考時間、10分周期のチェックイン、および着手後150秒の応答待機を表す。
`challenge`の秒数範囲は超早指しと極端な長時間対局を除外する受付範囲であり、`greeting`の`{me}`は起動時に取得した自アカウント表示名へ置換するプレースホルダである。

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

`config.py`の境界検証では、未知キーと欠落キーをすべてエラーとし、整数欄への真偽値`bool`の混入を拒否する。
数値範囲については、`threads`、`usi_hash_mib`、`first_move_ms`、`abort_time_seconds`、`move_time_seconds`、`checkin_seconds`、`disconnect_seconds`、`concurrency`、および`min_base_seconds`が1以上であること、`byoyomi_margin_ms`、`move_overhead_ms`、`min_increment_seconds`、および`min_byoyomi_seconds`が0以上であること、ならびに3組の`min_* <= max_*`が成り立つことを検査する。
あわせて、`variants`（`"chushogi"`のみ許可）、`time_controls`、および`modes`が空でなく既知の列挙値だけを含むことと、`only_bot = true`かつ`accept_bot = false`の矛盾設定でないことを検査する。

ログは、全体管理を記録する`logs/lishogi-bot.log`と、対局ごとに分離した`logs/games/<game_id>.log`の2系統に出力する（通信対局の再接続時は同じ対局ファイルへ追記する）。
対局別ログには、UTC時刻と単調増加時刻、`connection_id`、`search_id`、`gameFull`か`gameState`かの通知種別、半手数、手番色、生の時計値、判定した時計段階と $p_{\text{stop}}$ 、経過時間 $E$ 、および送信したUSIコマンドを記録する。
あわせて、エンジンが出力した`info string network_sha256`、最後の完了深さと評価値、探索の打ち切り理由を示す`info string stop`または異常を示す`info string error`、および`bestmove`と、HTTP POSTの送信時刻、応答時刻、ステータスコード、および成否不明時の`gameFull`照合結果を記録する。
認証トークンと`Authorization`ヘッダは、通常ログ、デバッグログ、および例外文字列のいずれにも出力しない。

## 実装フェーズ

各フェーズは`spec-first-testing`に従い、振る舞いの表からテストを先に書いて失敗を確認してから実装し、列挙した意味変異（コードの条件式や定数を意図的に1箇所ずつ壊す変更）の検出確認と別エージェントによる差分レビューを通してコミットする。

### フェーズ1　設定、イベント解析、全体枠管理、手番、および時計の純粋層

`tests/strict_run.py`、`config.py`、`types.py`、`challenge.py`、`coordinator.py`、および`clock.py`と、単体テスト（`test_config.py`、`test_challenge.py`、`test_coordinator.py`、`test_clock.py`）を作成する。
設定の型と境界（`bool`混入、未知キー、上下限逆転、`only_bot`矛盾）、4欄SFENと`startpos`からの手番判定、推定総秒数と速度区分における60、300、600、および1,500秒の各境界の直前と一致時の挑戦判定、ならびに対局IDの和集合による予約枠管理、予約失効、重複`gameStart`の排除、および期限が到来した通信対局の優先チェックインを検査する。
時計換算では、先手Botと後手Botの非対称な残り時間および加算の色配置、秒読み（停止時計と進行中時計での`MainTime`と`ByoyomiOrUncertain`の全境界、対局`50YypZq3`と`cvhZnb5v`の回帰事例、秒読み中に進行中時計が $B - 10\text{ ms}$ で届いても`MainTime`へ戻らない事例、探索前遅延 $E > R$ の事例）、自分の着手が反映された通知からの`go ponder`の時計引数、最初の2半手で加算が付かないことと3手目以降の加算および残り時間が加算未満の手番を含むフィッシャー加算、切れ負け、序盤30秒の自動中断期限内の`movetime`、ならびに通信対局の`movetime`を網羅する。
完了条件は、`python3 tools/lishogi-bot/tests/strict_run.py unit`が通り、比較演算子の`<`と`<=`の置換、先後色の入れ替え、初手境界`p < 2`の`p <= 2`への変更、加算や`move_overhead_ms`の減算有無の反転、進行中時計 $R < B$ での`MainTime`逆戻り許容、および期限到来済み通信対局の後回しという6系統の意味変異を1件ずつ入れたときにすべてテストが失敗することである。

### フェーズ2　対局セッションの状態機械と実対局ストリーム記録の再生

`session.py`と状態遷移テスト`test_session.py`、および採取済みの実対局ログからトークンを含まないイベント列と受信間隔と切断境界を抽出したフィクスチャを再生する`test_replay_fixtures.py`を作成する。
握手と`usinewgame`送信、通常探索、自分の着手が反映された`gameState`での先読み開始、反映通知より前に相手の応手が届いた場合の先読み省略、先読みの的中と外れ、`resign`を含む`Stopping`中の`bestmove`の破棄待ち、および先読み中に`bestmove`が先に届いたときのプロトコル異常の検出を検証する。
あわせて、通常探索中および先読み中の切断と再接続（旧`connection_id`のイベント破棄、相手手番や終局時に探索しないこと）、POSTの成否不明時における`gameFull`照合と1回再試行、重複`gameState`での二重探索の抑止、`info string error`や監視期限超過時の異常終了、序盤の無活動による`abort`、ならびに通信対局のチェックイン時に相手手番だった場合の即時切断を検証する。
完了条件は、`python3 tools/lishogi-bot/tests/strict_run.py unit`が通り、`Stopping`結果の誤採用、再接続後の`ponderhit`誤送信、重複`gameState`での再探索、旧`connection_id`通知の受理、POSTの成否不明時における照合なしの再送、および相手手番である通信対局の接続維持という6系統の意味変異がすべて検出されることである。

### フェーズ3　HTTPとUSIの駆動部、実エンジンとの結合テスト、およびCI統合

`usi_process.py`、`http_client.py`、`runner.py`、および`__main__.py`（`--self-check`を含む）を実装し、`test_http_client.py`と`test_usi_integration.py`を作成する。
`test_http_client.py`ではループバックの`ThreadingHTTPServer`と注入した待機関数を用いることで実際に60秒間スリープせず、NDJSONの行分割、接続タイムアウトと無受信タイムアウト、HTTP 429の待機秒数算出、5xxと切断時の1秒から上限60秒までの指数バックオフ秒数と正常受信時のリセット、404応答、および例外出力でトークンが漏洩しないことを検証する。
`test_usi_integration.py`では環境変数`MINASE_BIN`と`MINASE_TEST_NET`で明示指定された実`minase`バイナリと固定ネット`crates/minase/nets/test-layer-stack.bin`を起動し、実行時間に依存する閾値を置かずに行受信の条件待機によって、`info string network_sha256`と`readyok`を伴うUSI握手、`usinewgame`、通常探索、`ponderhit`による先読みの的中、`stop`回収後に次探索へ進む先読みの外れ、および`quit`による子プロセス終了回収を検証する。
あわせて`.github/workflows/ci.yml`を更新し、既存の`python`ジョブに`python3 tools/lishogi-bot/tests/strict_run.py unit`を、`rust`ジョブに`cargo build --locked -p minase --bin minase`と`MINASE_BIN`および`MINASE_TEST_NET`を指定した`python3 tools/lishogi-bot/tests/strict_run.py integration`を追加し、[テスト運用の手引き](../guides/testing-operations.md)のマージ前検査一覧へ追記する。
完了条件は、ローカルの`unit`、`integration`、`--self-check`、および標準マージ前検査一式がすべて通ることである。

### フェーズ4　Docker配備一式と本番イメージのオフライン自己検査

`tools/lishogi-bot/`に`Dockerfile`、`compose.yml`、`config.toml`、`.env.example`、および`README.md`を整備する。
`Dockerfile`は第1段階の`rust:1.98-bookworm`でcrates.ioの固定版`minase`（現行は`=3.7.0`）を運用機自身のCPU命令セットに合わせた`-C target-cpu=native`と[インライン閾値のADR](../adr/raise-the-llvm-inline-threshold-to-1000.md)に基づく`-C llvm-args=-inline-threshold=1000`でビルドする。
第2段階の`python:3.11-slim-bookworm`には、ビルド引数`APP_UID`と`APP_GID`で作った非rootユーザー`app`、`/opt/minase/minase`へ置く第1段階のバイナリ、`/opt/minase/eval.nnue`へ置くSHA-256照合済みの本番評価ネット（現行はSHA-256先頭8文字が`546d2085`の本番の重みファイル）、および`/opt/lishogi-bot/lishogi_bot/`へ置くパッケージだけを配置する。
`compose.yml`は現行本番と同じく`init: true`、`restart: unless-stopped`、`mem_limit`と`memswap_limit`によるメモリとスワップの上限、`cpus`によるCPU上限、`config.toml`の読み取り専用マウント、および`create_host_path: false`を指定した`./logs`バインドマウントを維持する。
完了条件は、ビルドした本番イメージに対して`docker run --rm --network none`かつ`LISHOGI_BOT_TOKEN`未設定で`python3 -m lishogi_bot --self-check`を実行し、設定検証、非rootユーザーでのログ書き込み、本番`minase`と本番評価ネットのSHA-256握手、短手数の通常探索と先読み停止、および子プロセス回収がすべて終了コード0で通ることである。

### フェーズ5　`ryzen0`本番切り替え、公開対局確認、および旧設計書の凍結

運用機`ryzen0`で現行コンテナのイメージIDと進行中の全通信対局の対局ID、手番、および残り期限を記録し、進行中のリアルタイム対局がなく通信対局の探索も走っていない時点で旧コンテナを停止する。
続けて`ryzen0`上で`tools/lishogi-bot/`から新イメージをビルドし、フェーズ4のオフライン`--self-check`を通したうえで新コンテナを起動する（ブリッジ以外の条件である`minase 3.7.0`、評価ネット`546d2085`、スレッド数6、同時対局数4、`ByoyomiMargin 3000`は一切変えない）。
起動直後に`logs/lishogi-bot.log`を点検し、切り替え前に記録した進行中の全通信対局IDが`gameStart`で再取得されて稼働中、チェックイン待機キュー、または終局確認済みのいずれかに入ったことを確認する。
異常（無照合の重複送信、手番誤認、時計換算異常、先読み停止不能、再接続ループ、通信対局の脱落）を検知した場合は直ちに新コンテナを止め、控えておいた旧イメージで切り戻す。
「検証」節に定める公開運用確認をすべて満たした後、旧設計書[lishogi Bot接続](lishogi-bot.md)の有効な設計判断をADRへ、定常運用手順を`docs/guides/lishogi-bot.md`へ移し、`docs/research/protocols/usi-lishogi.md`を更新したうえで、同設計書を中断として`docs/plans/archived/lishogi-bot.md`へ移して凍結する。
あわせて、`AGENTS.md`、`.gitignore`、`docs/ROADMAP.md`、`docs/guides/release.md`、`docs/guides/testing-minase-rules.md`、および`docs/guides/testing-operations.md`を更新し、ルートのシンボリックリンク`minase-lishogi-bot`を削除する。

## 検証

[テストの手引き](../guides/testing-minase-rules.md)の「判断のある段で検査する」規則および「時刻と待機の禁止」規則に従い、各テストが検証する判断の段と準備する資源を次の表のとおり対応づける。
設定検査、枠管理、時計換算、および状態遷移の網羅にはスレッドもソケットも子プロセスも使わず、実エンジンと固定ネットはパイプ入出力とプロセス回収の結合確認だけに限定する。

| テストと検査 | 検査する判断の段 | 準備する資源 |
|---|---|---|
| `test_config.py`、`test_challenge.py`、`test_coordinator.py`、`test_clock.py` | TOML文字列と環境変数の制約検証、挑戦受諾と速度区分、予約枠と通信対局優先キューの状態遷移、手番判定、先後の色配置、時計段階の遷移、および`go`引数の算出 | メモリ上の値のみ（ファイルI/O、スレッド、ソケット、子プロセス、評価ネットなし） |
| `test_session.py`、`test_replay_fixtures.py` | 1対局の状態機械（自分の着手が反映された後の先読み、停止回収、世代IDによる旧通知排除、POST成否不明時の照合と再試行、通信対局の切断）と採取した実対局のイベント列に対する時計不変条件 | メモリ上の状態機械と`tests/fixtures/`の静的イベント列および仮想時刻列のみ |
| `test_http_client.py` | NDJSONの行分割、接続タイムアウトと無受信タイムアウト、HTTP 429の待機秒数と5xxの指数バックオフ秒数の算出、404の扱い、例外出力でトークンが漏洩しないこと | ループバックの`ThreadingHTTPServer`と注入した仮想スリープ関数のみ（エンジン起動なし、実時間の長時間待機なし） |
| `test_usi_integration.py` | 実`minase`とのUSI握手、`usinewgame`、`go`、`go ponder`、`ponderhit`、`stop`、および`quit`の行単位の往復、ならびに子プロセス回収 | ビルド済み`minase`実行ファイルと固定ネット`crates/minase/nets/test-layer-stack.bin`（`Threads=1`、`USI_Hash=16` MiB、実時間の経過閾値判定なし） |
| 本番イメージ`--self-check` | 本番`Dockerfile`内の公開版`minase`、本番評価ネット、`config.toml`、および非rootユーザー`app`のログ書き込み権限の結合 | ビルド済み本番Dockerイメージ（`--network none`、トークン未設定） |

マージ前には、[テスト運用の手引き](../guides/testing-operations.md)の標準検査コマンド一式に加えて、リポジトリルートから次を実行してすべて成功することを確かめる。

```console
cargo build --locked -p minase --bin minase
python3 tools/lishogi-bot/tests/strict_run.py unit
MINASE_BIN="$PWD/target/debug/minase" MINASE_TEST_NET="$PWD/crates/minase/nets/test-layer-stack.bin" python3 tools/lishogi-bot/tests/strict_run.py integration
python3 scripts/ci/check_workflow_tests.py
python3 scripts/ci/check_doc_links.py
git diff --check
```

`ryzen0`への切り替え後の公開運用確認は、新コンテナ起動時点を観測開始とし、次の5条件をすべて満たした時点を観測終了として、実対局ログとlishogi APIから取得した棋譜（`minase`の規則セット`lishogi`での再生照合）で判定する。

1. 切り替え前に進行中だった全通信対局IDが起動時のイベントストリームから漏れなく取り込まれ、脱落が0件であること。
2. レート対局と非レート対局の双方を含むリアルタイムの公開対局（不足する条件は対局サイト上からの非レート試験対局で補ってよい）を先手番と後手番を含めて計10局以上完走し、対局別ログ上で初手`movetime`、`ponderhit`による先読みの的中1回以上、および`stop`破棄後に通常探索へ移る先読みの外れ1回以上が正常に記録されていること。
3. 上記10局以上のうちに、秒読みつきのリアルタイム対局で実際に秒読み段階（`ByoyomiOrUncertain`）へ移行して完走した対局を1局以上、およびフィッシャー加算つきのリアルタイム対局を1局以上含み、各手のストリーム受信からPOST応答までの観測時間とサーバ時計の差分を照合して時間切れがないこと。
4. 通信対局で、着手後の待機満了による切断、定期チェックインによる再接続、相手手番時の即時切断、および相手応手後の着手が1サイクル以上正常に完了すること。
5. 観測期間中に新コンテナが受諾または引き継いだ全対局（観測終了時点で未終局の通信対局については観測終了時点までの全手番）を母数として、`position`の拒否、`bestmove`の欠落、無照合の重複送信、エンジンプロセスの異常終了と残存、時間切れ負け、および完走対局の終局裁定不一致がいずれも0件であること。

## 完了条件

- `tools/lishogi-bot/`にPython 3.11標準ライブラリのみで動作する専用ブリッジ、設定ファイル、`--self-check`によるオフライン自己検査、Docker配備一式、および案内文書が揃い、AGPL-3.0の上流コードへの依存がない。
- `strict_run.py`による単体テスト（全6系統×2フェーズの意味変異検出を確認済み）と固定ネットを用いた実`minase`結合テストが揃い、`.github/workflows/ci.yml`の`python`ジョブと`rust`ジョブで自動実行されてスキップ0件ですべて成功する。
- 本番`Dockerfile`でビルドしたイメージが、`--network none`かつ認証トークン未設定での`python3 -m lishogi_bot --self-check`を終了コード0で通過する。
- 運用機`ryzen0`の`minase-bot`が新イメージへ切り替わり、「検証」節に定めた公開運用確認の5条件をすべて満たす。
- 旧設計書[lishogi Bot接続](lishogi-bot.md)の有効な設計判断がADRへ、運用手順が`docs/guides/lishogi-bot.md`へ移し替えられたうえで、同設計書が中断として`docs/plans/archived/lishogi-bot.md`へ凍結されている。あわせて、`AGENTS.md`、`.gitignore`、`docs/ROADMAP.md`、`docs/guides/release.md`、`docs/guides/testing-minase-rules.md`、`docs/guides/testing-operations.md`、および`docs/research/protocols/usi-lishogi.md`が新構成に合わせて更新され、ルートのシンボリックリンク`minase-lishogi-bot`が削除されて、`python3 scripts/ci/check_doc_links.py`が成功する。

## 参考資料

- **`WandererXII/scalashogi`**（lishogiサーバの規則と時計のライブラリ、コミット`9a1c2c3ae9167da60f47366e922b2f84c8bcda4e`および速度区分参照コミット`0cad44c`、MITライセンス）：`src/main/scala/Clock.scala`の`currentClockFor`、`step`、`reloadByoyomi`、`estimateTotalSeconds`および`Speed.scala`の`Speed.byTime`により、停止時計と進行中時計の扱い、秒読みリロード、フィッシャー加算の適用時点、および速度区分の境界を確認した。<https://github.com/WandererXII/scalashogi/tree/9a1c2c3ae9167da60f47366e922b2f84c8bcda4e>
- **`WandererXII/lishogi`**（lishogiサーバ本体、挑戦JSONから`speed`を削除した2025年11月7日のコミット`ee46131`以降、GPL-3.0ライセンス）：`modules/bot/src/main/GameStateStream.scala`、`modules/bot/src/main/BotJsonView.scala`、`modules/challenge/src/main/JsonView.scala`、`modules/game/src/main/GameRepo.scala`、および`app/controllers/Account.scala`と`atUyB0E8.log`や`Y1Eow088.log`などの採取した実対局のストリームログにより、`gameFull`と自分の着手が反映された`gameState`の送出、6秒間隔のハートビート、終局時のストリーム閉鎖、挑戦JSONの形式、およびイベントストリーム接続時における進行中の対局の再送仕様を確認した。<https://github.com/WandererXII/lishogi>
- **`TheYoBots/Lishogi-Bot`および`nhamil/lishogi-bot`**（順にコミット`17c16bc73b22fa6d56e0a412174c7c44993e619d`とコミット`db18bd2`、いずれもAGPL-3.0ライセンス）：現行運用で発生した不具合の原因調査と優先度スコアや機能範囲の比較対象としてのみ参照した。本計画の実装ではコードもテストも複製しない。<https://github.com/TheYoBots/Lishogi-Bot>
- **[docs/research/protocols/usi-lishogi.md](../research/protocols/usi-lishogi.md)**：USI仕様、lishogi系拡張表記、およびBot API接続経路の調査メモとして参照した。
- **[lishogi Bot接続](lishogi-bot.md)および[USI先読み](archived/ponder.md)**：反復規則R1の整合、先読みの往復契約、および公開運用の事後照合基準を引き継ぐ先行設計書である。
- **秒読み、固定時間、投了、ビルド最適化、およびライセンスに関するADR群**：[ByoyomiMarginの導入](../adr/give-the-byoyomi-margin-as-a-millisecond-usi-option.md)、[BotのByoyomiMargin 3,000 ms](../adr/set-bot-byoyomi-margin-to-3000-ms.md)、[秒読み期の締切と途中結果](../adr/search-to-the-byoyomi-deadline-and-play-partial-results.md)、[movetimeの締切と途中結果](../adr/search-movetime-only-limits-to-the-deadline-and-play-partial-results.md)、[USI層の投了判定](../adr/decide-resignation-in-the-usi-layer.md)、[LLVMインライン閾値1000](../adr/raise-the-llvm-inline-threshold-to-1000.md)、および[クレートのライセンス区分](../adr/license-library-under-mit-and-engine-under-gpl.md)を前提契約として参照した。
