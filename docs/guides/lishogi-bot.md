# lishogi Botの運用手引き

本書は、`tools/lishogi-bot/`に収める専用ブリッジとDockerの配備定義を用いて、オンライン対局サイトlishogiのBotアカウントを動かすイメージのビルドと自己検査、コンテナの起動、更新、切り戻し、および公開対局の事後照合の手順を定める。
設定ファイルの各欄の制約、時計換算の式、および状態遷移の仕様は、`tools/lishogi-bot/lishogi_bot/`の各モジュールのdocコメントが定める。
専用ブリッジを本リポジトリに統合した理由と、時計換算および再接続の設計判断は、[専用ブリッジ統合のADR](../adr/implement-an-in-tree-python-bridge-for-lishogi-bot.md)、[秒読み段階追跡のADR](../adr/track-lishogi-byoyomi-phase-from-stopped-clocks-for-usi-time-conversion.md)、および[切断時失効とPOST照合のADR](../adr/revoke-bot-searches-on-stream-disconnect-and-reconcile-uncertain-posts-via-gamefull.md)にある。

| したいこと | 読む場所 |
|---|---|
| 初回配備の環境変数と資源上限を設定する | [環境変数と資源上限の準備](#環境変数と資源上限の準備) |
| 運用機上でイメージをビルドしオフライン自己検査を通す | [ビルドとオフライン自己検査](#ビルドとオフライン自己検査) |
| 初回や定常の起動を行う、またはエンジンや評価ネットを更新して切り替える | [定常起動と更新時の切り替え手順](#定常起動と更新時の切り替え手順) |
| 異常検知時に直前の稼働イメージへ切り戻す | [異常時の即時切り戻し](#異常時の即時切り戻し) |
| 公開対局のログと棋譜を事後照合する | [公開対局の事後照合](#公開対局の事後照合) |

## 環境変数と資源上限の準備

運用機上に配備ディレクトリを用意し、`tools/lishogi-bot/`の本番ファイル一式（`Dockerfile`、`compose.yml`、`config.toml`、`.env.example`、`.dockerignore`、`README.md`、および`lishogi_bot/`）を配置する。
続いて`.env.example`を`.env`へ複製して権限を`600`に絞り、ログ出力先のディレクトリ`logs/games`をあらかじめ作成する。

```console
cp .env.example .env
chmod 600 .env
mkdir -p logs/games
```

`compose.yml`は`logs/`のバインドマウントに`create_host_path: false`を指定しているため、ホスト側に`logs`ディレクトリが存在しない状態で起動するとroot所有のディレクトリを作らず即座に失敗する。
`.env`には次の5変数をすべて設定する（未設定の変数があると`compose.yml`が起動を拒否する）。

- `LISHOGI_BOT_TOKEN`には、`bot:play`スコープを持つBotアカウントの認証トークンを設定する。トークンは設定ファイルやリポジトリに書き込まない。
- `MINASE_LISHOGI_BOT_UID`と`MINASE_LISHOGI_BOT_GID`には、`logs/`を所有するホスト側ユーザーの`id -u`と`id -g`を設定する。
- `MINASE_LISHOGI_BOT_CPU_LIMIT`には、`config.toml`の`engine.threads`に`challenge.concurrency`を掛けた論理コア数（既定の`6 × 4`では`24`）以上を設定する。先読み中も`threads`分のCPUを使うためである。
- `MINASE_LISHOGI_BOT_MEMORY_LIMIT`には、`engine.usi_hash_mib × challenge.concurrency`にプロセスとOSの余裕を加えた上限（既定の`2,048 MiB × 4`では`16g`）を設定する。`compose.yml`は`memswap_limit`にも同じ値を設定し、スワップへの退避による探索遅延を防ぐ。

## ビルドとオフライン自己検査

`Dockerfile`はcrates.io上の版数を固定した`minase`を`-C target-cpu=native -C llvm-args=-inline-threshold=1000`でコンパイルするため、Botを稼働させる運用機そのものでビルドする。
ビルドを始める前に、[測定中の負荷の教訓](../lessons/check-running-measurements-before-cpu-load.md)に従って同じ機械で棋力測定や係数調整（SPSA）が走っていないことを確かめる。

```console
pgrep -af '[m]inase (match run|spsa)|[m]atch_runner|[s]psa_runner'
docker compose build
```

ビルドが完了したら、常駐起動の前に必ず次の2段階のオフライン自己検査を実行し、どちらも終了コード`0`で通ることを確かめる。
`<期待SHA256>`には、`Dockerfile`の`ADD --checksum=sha256:...`に指定した評価ネットの64桁SHA-256を渡す。

```console
docker run --rm --network none minase-lishogi-bot-bridge:latest --self-check --log-dir /tmp/self-check-logs --expected-net-sha256 <期待SHA256>
docker compose run --rm --no-deps --entrypoint python3 -e LISHOGI_BOT_TOKEN= bot -m lishogi_bot --self-check --expected-net-sha256 <期待SHA256>
```

1つ目のコマンドはネットワークを完全に遮断したイメージ単体の検査であり、2つ目のコマンドは本番と同じ`./config.toml`の読み取り専用マウント、`./logs`への書き込み権限、UID/GID、およびメモリ上限を用いた検査である。
自己検査は、`config.toml`の検証、ログ書き込み、USI（Universal Shogi Interface）の握手、`info string network_sha256`と`<期待SHA256>`の完全一致、短時間の通常探索、先読みと`stop`による応答回収、および`quit`での子プロセス終了を確認する。

## 定常起動と更新時の切り替え手順

初回配備や停止状態からの定常起動では、前節の自己検査を通した後に`docker compose up -d --no-build`で起動し、本節末尾の手順で`docker ps`と起動直後の`logs/lishogi-bot.log`を確認する。

稼働中の環境でcrates.ioの公開版エンジン、またはHugging Face Hubの固定リビジョンURLとSHA-256で指定する評価ネットを更新するときは、新イメージをビルドする前に現在稼働している`bot`コンテナのイメージIDを調べ、取得したイメージIDへ直接、切り戻し用の`rollback`タグを付けておく。

```console
docker compose ps -q bot
docker inspect --format '{{.Image}}' <稼働中コンテナID>
docker tag <稼働中イメージID> minase-lishogi-bot-bridge:rollback
```

続いて`tools/lishogi-bot/Dockerfile`の対象箇所を書き換え、稼働中のコンテナを止めずに前節のビルドと2段階の`--self-check`を完了させる。
切り替えの直前に、次の3点を確認する。

1. `/api/account/playing?nb=50`を照会して進行中の全対局ID、手番、および残り時間を記録し、進行中のリアルタイム対局が0局であることを確かめる。
2. `docker compose top bot`で実行中の`minase`子プロセスがないこと（通信対局の探索中でないこと）を確かめる。
3. `logs/lishogi-bot.log`および直近の`logs/games/*.log`の末尾で、`challenge dispatch`に対応する完了行がまだ出ていない挑戦の受諾や拒否のPOST、ならびに未完了の着手や投了のPOSTがないことを確かめる。

対局と送信が止まっていることを確認したら、旧コンテナを停止して新コンテナを起動し、[停止サービスの再起動確認の教訓](../lessons/restart-stopped-services-explicitly-and-check-them.md)に従って`docker ps`と起動直後の`logs/lishogi-bot.log`を確認する。

```console
docker compose stop
docker compose up -d --no-build
docker ps
tail -n 50 logs/lishogi-bot.log
```

起動直後の`logs/lishogi-bot.log`に`Account connected`と`connection_id=1 connected`が記録され、切り替え前に記録した進行中の全通信対局IDが`event=GameStartEvent`として漏れなく取り込まれていることを確認する。

## 異常時の即時切り戻し

切り替え後に、無照合の再送、手番の誤認、時計換算の異常、先読みの停止不能、再接続ループ、または進行中の通信対局の脱落を検知した場合は、直ちにコンテナを停止して控えておいた`rollback`タグ（または旧配備ディレクトリ）へ戻す。

```console
docker compose down
docker tag minase-lishogi-bot-bridge:rollback minase-lishogi-bot-bridge:latest
docker compose up -d --no-build
docker ps
tail -n 50 logs/lishogi-bot.log
```

切り戻し後も`logs/lishogi-bot.log`で進行中の全通信対局IDが再取得されたことを照合する。

## 公開対局の事後照合

新版の配備やブリッジ改修の後は、観測期間中に受諾または引き継いだ全対局を母数として次の2つを照合する。

第1に、`logs/lishogi-bot.log`と`logs/games/<対局ID>.log`を検査し、`USI < info string error`、`bestmove`の欠落、無照合の再送やHTTP 400エラー、`Worker error`、`Engine watchdog expired`、子プロセスの残存（`docker compose top bot`で確認）、および`minase-bot`側の時間切れ負けがいずれも0件であることを確認する。
あわせて、秒読み付き対局やフィッシャー加算対局で、時計が動き始める3手目（第3半手）以降の各手番において、ストリーム受信から着手POST完了までの経過時間がその手番の開始時点の利用可能時間を下回っていることを確認する。

第2に、完走した対局の棋譜を`https://lishogi.org/api/games/user/<Bot名>?perfType=chushogi&moves=true`（`Accept: application/x-ndjson`）で取得し、`minase --protocol usi`に`setoption name RuleSet value lishogi`を設定したうえで初期局面から最終手まで`position`を与えて再生する。
全着手がエラーなく受理されること、盤上の規則による終局（詰み、ステイルメイト、王駒捕獲、反復、駒枯れ、裸玉）では[独自の照会コマンド](usi-commands.md)である`state`の出力がサーバの終局状態と一致すること、および投了による終局でBot側が敗者の対局では該当する対局ログで最後に採用された結果が`bestmove resign`であることを確かめる。
