# 開発用のコンテナの手引き

本書は、minaseの開発と確認を、作業機のDockerコンテナの中で行う手順を定める。
作業機とは開発者が手元で使うArch Linuxの計算機のことであり、コンテナの外側の作業機をホストと呼ぶ。
コンテナはリポジトリ直下の`Dockerfile`から作るイメージ`minase-dev`を使い、この方式を選んだ理由は[実行環境のADR](../adr/install-the-zero-toolchain-with-setup-sh-on-rented-machines-and-build-the-workstation-image-from-it.md)にある。

AlphaZero型探索の学習と自己対局は、Google Colabやvast.aiで借りるGPUつきの機械で動かし、それらの機械には`tools/train/zero/setup.sh`で実行環境を導入する。
`minase-dev`イメージは、vast.aiで借りる機械と同じベースイメージ（Ubuntu 24.04）の上で同じ`setup.sh`を実行して作るため、コンテナの中で通った確認は借りる機械と同じOSと同じ版のライブラリの下で通ったことになる。

イメージには、Ubuntu 24.04の上に、Pythonのパッケージ管理ツールであるuv、Rustのツールチェーン、Pythonの依存パッケージを入れた仮想環境、およびニューラルネットワーク（以下、ネット）の推論ライブラリであるONNX Runtimeが入っている。
これらは`/opt/minase-zero`に置かれ、`/opt/minase-zero/env.sh`を読み込むと使えるようになる。
minase本体と、学習器が教師ファイルを読むための拡張モジュール`mnsd_reader`はイメージに入っていないので、コンテナの中でソースからビルドする。

## 1. 前提

ホストには、Docker、Docker Compose、およびNVIDIA Container Toolkitを導入しておく。
GPUはCDI（Container Device Interface）の名前`nvidia.com/gpu=all`でコンテナへ渡すので、`docker info`の「Discovered Devices」にこの名前が出ることを確かめる。
動作は、Docker 29.9.2、Docker Compose 5.6.0、およびNVIDIA Container Toolkit 1.20.1で確かめた。

1つのコンテナは、1つの作業ツリーだけを扱う。
作業ツリーとは、リポジトリの本体のディレクトリ、またはgitのworktreeの1つである。
別の作業ツリーで作業するときは、その作業ツリーで別のコンテナを起動する。

## 2. .envを書く

作業ツリーの直下で次のコマンドを実行し、`compose.yml`が要求する5つの変数を`.env`へ書き足す。
リポジトリの本体の`.env`にはほかの用途の行があるので、上書きせずに追記する。

```console
cat >> .env <<EOF
COMPOSE_PROJECT_NAME=minase-$(basename "$PWD")
MINASE_UID=$(id -u)
MINASE_GID=$(id -g)
MINASE_TREE=$(git rev-parse --show-toplevel)
MINASE_GIT_DIR=$(git rev-parse --path-format=absolute --git-common-dir)
EOF
```

`compose.yml`は作業ツリー直下の`.env`からこれら5つの変数を読み、1つでも欠けていれば起動を拒む。
`.env`はgitの管理外なので、作業ツリーごとに書く。

| 変数 | 中身 |
|---|---|
| `COMPOSE_PROJECT_NAME` | composeのプロジェクトの名前。ボリュームの名前がここから付くので、作業ツリーごとに違う名前にする。 |
| `MINASE_UID`、`MINASE_GID` | ホストの利用者のUIDとGID。コンテナの中の処理はこの利用者で動く。 |
| `MINASE_TREE` | 扱う作業ツリーの絶対パス。 |
| `MINASE_GIT_DIR` | リポジトリの本体の`.git`の絶対パス。 |

## 3. イメージを作り、コンテナを起動する

作業ツリーの直下で次を実行し、イメージのビルド、コンテナの起動、および対話シェルの開始を行う。

```console
docker compose build
docker compose up -d dev
docker compose exec dev bash
```

対話シェルを開かずに`bash -c`で1つのコマンドを実行するときは、`/opt/minase-zero/env.sh`を自分で読み込む（`-T`は端末を割り当てない指定）。

```console
docker compose exec -T dev bash -c 'source /opt/minase-zero/env.sh && cargo fmt --all --check'
```

`docker compose build`はイメージを作って`minase-dev:local`と名付ける。
初回は依存パッケージの約7 GBを取得するため作業機の回線で約4分かかったが、イメージはどの作業ツリーからも同じ名前で使うのでビルドは1回でよい。

`docker compose up -d dev`は、準備のサービス`dev-init`を先に1回動かしてから開発用のサービス`dev`を起動する。
`dev-init`はビルド出力などを置く4つの名前つきボリューム（中身は7節）の所有者をホストの利用者に合わせる。
`dev`は起動時に、導入するツールとパッケージの版を決める作業ツリーのファイルがイメージ作成時のものと同じかを検査し（5節）、違えば起動せずに終わるため、起動しなかったときは`docker compose logs dev`で理由を読む。

`docker compose exec dev bash`で開いた対話シェルは、対話シェルの設定ファイル経由で`/opt/minase-zero/env.sh`を読み込んだ状態で、作業ツリーの直下から始まる。
作業ツリーとリポジトリ本体の`.git`はホストと同じ絶対パスにマウントされるため、本体の`.git`を絶対パスで参照するgitのworktreeでもコンテナ内でgitが動く。
コンテナの中で作ったファイルはホストの利用者の所有になり、ホストからそのまま編集できる。

## 4. コンテナの中でビルドと確認を行う

### `mnsd_reader`のビルド

最初に、`mnsd_reader`をビルドして`/opt/minase-zero`の仮想環境へ入れる。

```console
tools/train/zero/sync-env.sh
```

仮想環境は名前つきボリュームの外にあるので、`docker compose down`などでコンテナを作り直すとイメージの状態へ戻る。
コンテナを作り直したとき、および`mnsd_reader`のソースかそれが依存するminaseのクレートを変えたときは、同じスクリプトを実行し直す。

### Rustのビルドとマージ前の検査

Rustのビルドと確認は、ホストと同じコマンドで行う。
テストランナーcargo-nextestはイメージに入っていないので、コンテナの中のシェルで次のコマンドを実行して導入する。

```console
curl -LsSf https://get.nexte.st/0.9.152/linux | tar zxf - -C "$CARGO_HOME/bin"
```

導入先の`$CARGO_HOME/bin`（`/opt/minase-zero/.runtime/cargo/bin`であり、`env.sh`が`PATH`に加える）はイメージの中にあって名前つきボリュームの外にあるため、コンテナを作り直したら導入し直す。
版`0.9.152`は継続的インテグレーション（CI）と[テスト運用の手引き](testing-operations.md#マージ前の検査)が使う版であり、手引きの版が変わったら合わせて変える。

[テスト運用の手引き](testing-operations.md#マージ前の検査)が定めるマージ前の検査も、ホストと同じコマンドのままコンテナの中で実行できる。
そのうち整形の検査、静的検査であるclippyの最初の3つの構成、およびRustのテストの2コマンドは次のとおりである（clippyを複数構成で実行する理由は同手引きにある）。

```console
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --workspace --lib --bins -- -D warnings
cargo clippy -p minase --all-targets --features search-stats,tuning -- -D warnings
cargo nextest run --workspace
scripts/ci/run_feature_only_tests.sh
```

### GPUを使う確認

GPUを使う確認も、コンテナの中で実行できる。
作業機のGPUで通ることを確かめてある確認は、次の3つである。

- αβ探索の評価関数であるNNUEの学習器のGPU試験（[NNUE学習の応用運用とリファレンス](nnue-training-operations.md#gpuありの検査)）
- `tools/train/zero`のAlphaZero型探索の学習器`minase_zero`の試験（CPU試験群とGPU試験`tests.cuda_encoding`）
- [ネットの出力の照合](alphazero-network-check.md)

最初の2つは次のコマンドで実行し、3つ目はリンク先の手引きの手順で実行する。

```console
cargo test -p minase-trainer -- --ignored gpu_ --test-threads=1
(cd tools/train/zero && uv run --frozen python -m tests.strict_run && uv run --frozen python -m unittest -v tests.cuda_encoding)
```

`tests.strict_run`は、`unittest discover -s tests -t .`と同じ規則で集めたCPU実行可能な`minase_zero`の試験をすべて実行し、失敗した試験か飛ばした試験が1件でもあれば0でない終了コードで終わる。
`unittest`は飛ばした試験があっても成功で終わるため、CIの`zero`ジョブも`tests.strict_run`で実行しており、この試験群に条件によって飛ばす試験はない。

`tests.cuda_encoding`は、局面をネットの入力面へ符号化する処理をNVIDIAのGPU計算基盤CUDAの上で照合する試験であり、ファイル名が`unittest discover`の収集規則（`test*.py`）に合わないため名指しして実行する。
CUDAが使えない環境で実行すると、この試験は飛ばされずに失敗する。

### 対局ハーネスとビルド出力の分離

エンジン同士を対局させて棋力を測る対局ハーネス`minase match run`の`commit:<コミット>`指定もコンテナの中で使える。
この指定を受けたハーネスは、そのコミットのソースをビルドし、実行ファイルを作業ツリーの`target/match-cache/`に保存して使い回す。

コンテナの中のビルド出力は、ホストでビルドした実行ファイルがコンテナより新しいglibcに依存し得るため、ホストのものと分けている。
作業ツリーの`target/`と`tools/train/zero/mnsd_reader/target/`には名前つきボリュームがかぶさっており、コンテナ内のビルドはボリュームへ書かれてホスト側の同パスは変わらない。
ホスト側にこの2ディレクトリがないままボリュームをかぶせるとDockerがroot所有の空ディレクトリを作るため、ディレクトリがなければ`dev-init`が先にホスト利用者の所有で作る。

コンテナの中のビルドと試験も作業機のCPUを使うので、重い処理の前にはホストと同じく[進行中の測定を確かめる](../lessons/check-running-measurements-before-cpu-load.md)。

## 5. 環境の入力を変えたとき

環境の入力を変えたときと、環境の入力が違うブランチへ切り替えたときは、その作業ツリーでイメージとコンテナを作り直す。

```console
docker compose build
docker compose up -d dev
```

コンテナが作り直されるので、続けて4節の`tools/train/zero/sync-env.sh`を実行し直す。

環境の入力とは、導入するツールとパッケージの版を決める`tools/train/zero/`の5ファイル（`setup.sh`、`env.sh`、`pyproject.toml`、`uv.lock`、`.python-version`）である。
イメージは作成時の環境の入力の写しを`/opt/minase-zero/`に持ち、`tools/train/zero/check-env-inputs.sh`が作業ツリーの5ファイルとバイト列で比べて違うファイルがあればパスを出して異常で終わる。
この検査は、`dev`の起動時と`sync-env.sh`の最初に行われる。

この検査があるのは、作業ツリーの`uv.lock`がイメージのものと違うまま同期すると、uvがイメージの仮想環境のパッケージを黙って入れ替えるからである。
同じ理由でコンテナには`UV_NO_SYNC=1`を設定してあり、`uv run`は仮想環境を変えず、仮想環境を変えるのは`sync-env.sh`だけである。

`minase-dev:local`という名前は作業ツリーの間で共用するため、環境の入力が違う2つの作業ツリーのコンテナを同時には使えない。
環境の入力を変える作業は、`master`へマージするまでその作業ツリーだけで確かめる。

## 6. コンテナの中で行わないこと

次の4つの操作は、本体のコンテナの中では行わない。

| 操作 | 実行場所と理由 | コンテナ内での挙動と設定 |
|---|---|---|
| gitのコミットとpush | ホストで行う。コンテナにはgitの利用者名とメールアドレスを設定していないためである。 | `git status`、`git log`、`git diff`のような読み取りは使える。ただしホストの利用者のgit設定がないため、利用者ごとの除外設定で隠しているファイルは`git status`に未追跡として出る。 |
| worktreeの作成、削除、および`git worktree prune` | ホストで行う。コンテナからはマウントした作業ツリーの外が見えず、作成したworktreeがホストから見えない場所に置かれ得るためである。 | 見えないworktreeの記録を`git gc`が消さない設定（`gc.worktreePruneExpire=never`）をコンテナ内のgitに入れてある。 |
| ほかの作業ツリーのビルド | その作業ツリーのコンテナで行う（本体のコンテナの中ではビルドしない）。リポジトリ本体の`data/worktrees/`配下にあるworktreeは本体のコンテナから見えるが、そのビルド出力ディレクトリにはボリュームがかぶさっていないためである。 | 各作業ツリーごとに、その作業ツリーのコンテナを起動してビルドする。 |
| `minase_zero run-cycles`とvast.aiの起動スクリプトの実行 | ホストで行う。どちらも作業機のSSH鍵、vast.aiの認証、および学習データを置くNAS（Network Attached Storage）を必要とするためである。 | これらの鍵、認証情報、およびNASはコンテナに渡していない。 |

## 7. 止めるとき、消すとき

コンテナの停止と削除は、ボリュームを残すか消すかでコマンドを使い分ける。

```console
docker compose down       # コンテナを止めて削除する。ボリュームは残る
docker compose down -v    # ボリュームも削除する
```

ボリュームには、`target/`と`mnsd_reader/target/`のビルド出力、uvのキャッシュを含むホームのディレクトリ、およびcargoが取得したクレートが入っている。
ボリュームを残しておけば、次にコンテナを起動したときにクレートの取得とビルドを最初からやり直さずに済むが、4節の`sync-env.sh`はその場合も実行し直す。
worktreeを削除するときは、先にそのworktreeで`docker compose down -v`を実行してボリュームを残さない。
