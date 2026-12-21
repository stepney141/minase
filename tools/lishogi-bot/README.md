# lishogi Bot専用ブリッジとDocker配備一式

本ディレクトリは、オンライン対局サイトlishogiのHTTPによるBot向けAPI（Bot API）と、中将棋エンジン`minase`が標準入出力で用いる通信規約（Universal Shogi Interface、以下USI）を仲介する専用ブリッジ`lishogi_bot`、および本番コンテナの配備定義を収める。
ブリッジ本体とテストは外部パッケージに依存せず、Python 3.11の標準ライブラリだけで動作する。

## ディレクトリ構成

本ディレクトリは、ブリッジ本体の`lishogi_bot/`、テスト一式の`tests/`、および直下のDocker配備定義からなる。
`lishogi_bot/`には、外部入出力を行わない状態機械と判定の層（`config.py`、`types.py`、`challenge.py`、`coordinator.py`、`clock.py`、`session.py`）と、HTTPS通信、子プロセス、およびスレッドを駆動する層（`http_client.py`、`usi_process.py`、`runner.py`、`__main__.py`）を置く。
`tests/`には、スキップや実行0件を失敗扱いにするテストランナー`strict_run.py`、実際の対局から採取したイベント列のデータ`fixtures/`、ユニットテスト`unit/`、および実際の`minase`実行ファイルとつなぐ統合テスト`integration/`を置く。
直下の`Dockerfile`、`compose.yml`、`config.toml`、および`.env.example`は、本番運用機向けのDocker配備定義である。

## ローカルでのテスト実行

リポジトリのルートで次のコマンドを順に実行すると、ユニットテストに続いて`minase`をビルドし、実際のエンジンを起動する統合テストを実行できる。

```console
python3 tools/lishogi-bot/tests/strict_run.py unit
cargo build --locked -p minase --bin minase
MINASE_BIN="$PWD/target/debug/minase" MINASE_TEST_NET="$PWD/crates/minase/nets/test-layer-stack.bin" python3 tools/lishogi-bot/tests/strict_run.py integration
```

## 本番イメージのビルド、自己検査、および起動

`Dockerfile`は、crates.io上の固定版`minase`をビルドし、Hugging Face HubからSHA-256を照合したうえで取得した評価ネットとあわせてイメージに組み込む。
エンジンのビルド時に実行機のCPU命令セットへ合わせる`-C target-cpu=native`を指定しているため、イメージは実際に稼働させる運用機上でビルドする。
`.env`に`LISHOGI_BOT_TOKEN`、ホスト側ユーザーの`id -u`と`id -g`、および資源上限を設定し、ログ出力先のディレクトリ`logs/games`を作成してからイメージをビルドする（トークン設定前にビルドだけを行う場合は`LISHOGI_BOT_TOKEN=build-only`を一時指定する）。
ビルド直後には、認証トークンを与えずにネットワークを遮断した単独イメージの`--self-check`と、`compose.yml`の本番マウントを用いた`--self-check`の両方を実行し、設定ファイルの検証、非rootユーザー`app`でのログ書き込み、評価ネットのSHA-256の完全一致を含むUSIの握手、短時間の通常探索と先読みの停止、および子プロセスの回収を確かめる。

```console
cd tools/lishogi-bot
cp .env.example .env
# .env の LISHOGI_BOT_TOKEN、UID/GID、およびメモリ・CPU 上限を設定する
mkdir -p logs/games
docker compose build
docker run --rm --network none minase-lishogi-bot-bridge:latest --self-check --log-dir /tmp/self-check-logs --expected-net-sha256 546d2085eeadd7bf54f4e2d3dbe777cdbf6e77698ce3187377b17a2cf3f483c7
docker compose run --rm --no-deps --entrypoint python3 -e LISHOGI_BOT_TOKEN= bot -m lishogi_bot --self-check --expected-net-sha256 546d2085eeadd7bf54f4e2d3dbe777cdbf6e77698ce3187377b17a2cf3f483c7
```

既存のコンテナから切り替える場合は、進行中のリアルタイム対局、ならびに通信対局における未完了の探索や着手のHTTP POST送信がないことを確認して旧コンテナを停止してから、`docker compose up -d --no-build`で常駐コンテナを起動する。
全体ログは`logs/lishogi-bot.log`に、対局ごとの詳細ログは`logs/games/<対局ID>.log`に出力される。
更新時の事前記録、異常検知時の切り戻し、および公開対局の事後照合の手順については、[lishogi Botの運用手引き](../../docs/guides/lishogi-bot.md)を参照する。
