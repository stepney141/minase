# AlphaZero型探索で借りる機械の操作の手引き

本書は、AlphaZero型探索の学習と自己対局に使うGPUの機械を、開発に使う作業機から操作して借り、環境を導入し、ファイルを転送し、計算を実行し、終了するまでの手順を定める。
主たる対象は、Google Colab（以下、Colab）の有料プランで借りるGPUつきの仮想機械である。
本書ではこれをColab機と呼ぶ。
vast.aiで時間単位で借りるレンタル機の手順は7.1節に書き、まだ実機で確かめていないRunpodについては使う前の規則だけを7.2節に書く。

方式を選んだ理由は[Colab機の借り方のADR](../adr/rent-colab-gpus-through-the-cli-and-keep-state-on-the-nas.md)と[実行環境のADR](../adr/install-the-zero-toolchain-with-setup-sh-on-rented-machines-and-build-the-workstation-image-from-it.md)にある。
手順の根拠になった実測の値は[実現性の実測の記録](../measurements/alphazero-environment/alphazero-feasibility.md)にある。

## 1. 準備

作業機で次の4点を整える。

- **Colab CLIの導入と確認**：Googleが公開するColabのコマンドラインツール`colab`（google-colab-cli、版0.7.5で動作を確かめた）を導入する。導入後、`colab usage`で計算単位（compute unit、以下CU）の残高と消費レートが表示されることを確かめる。
- **OAuth認証と再認証**：認証はOAuthであり、トークンは`~/.config/colab-cli/token.json`に保存される。`colab`のコマンドが401または403を返したら、利用者が端末で`colab usage`を実行して認証し直す。`colab auth`と`colab drivemount`は端末での人手の操作を要するため、手順には使わない。
- **SSH鍵の確認**：Colab機へのSSHは`colab ssh --proxy-mode`を経由し、`colab`は`~/.ssh/id_ed25519`の公開鍵を接続の要求に添えて送る。rsyncで転送する前に、対応する秘密鍵がパスフレーズなしで使えるか、ssh-agentに登録されていることを確かめる。
- **NASの保管先**：学習データ、チェックポイント、およびネットの保管先は、作業機にNFSでマウントしたNASの`/mnt/synology_nas/minase/alphazero/`とする。

## 2. 機械を借りる

Colab機は、名前を付けて借りる。
名前を省くとランダムな名前が付き、後のコマンドで対象のセッションを取り違えやすいからである。

```console
colab new -s <名前> --gpu L4
colab usage
```

借りたら、GPUの種別が指定どおりかを確かめる。
指定と異なるGPUが割り当てられた場合は、そのセッションを止めて借り直す。

```console
echo 'import subprocess; print(subprocess.run("nvidia-smi --query-gpu=name,memory.total,driver_version,compute_cap --format=csv; nproc", shell=True, capture_output=True, text=True).stdout)' \
  | colab exec -s <名前> --timeout 60
```

`colab new`が割当拒否（HTTP 412や400）で失敗した場合は仮想機械がないためCUを消費しない。
一方、タイムアウトや通信断で作成の結果が不明になった場合はサーバ側に割当が残り得るため、認証が有効な状態で割当一覧（`colab usage`の`Active assignments`や`scripts/colab/colab_query.py status`）を確かめてから次へ進む。
同じ日に3回続けて指定した種別を借りられなければ、手動の運用では利用者へ報告して種別を決め直し、無人の改善ループ（[操作の手引き](loop.md)）ではColabを無効化したうえで、vast.aiの予算枠が残っていればvast.aiへ切り替える。

### 指定できるGPU種別と消費レート

`--gpu`に指定できるのは`T4`、`L4`、`G4`、`H100`、`A100`である。
誤った値を指定すると、`colab`は警告なしにA100を借りる。

2026年10月27日時点で、利用者のプラン（Google AI Pro）での割り当て可否と`colab usage`が示した消費レートは次のとおりである。
L4、A100、およびG4の3台は同時に借りられた。

| GPU種別 | 割り当て可否 | 消費レート | 備考 |
|---|---|---|---|
| L4 | 可 | 1.54 CU/時 | 1回目の学習で使用 |
| A100 | 可 | 5.30 CU/時 | 誤った種別指定時のフォールバック先 |
| G4 | 可 | 8.90 CU/時 | GPUはNVIDIA RTX PRO 6000 Blackwell Server Edition |
| H100 | 不可 | 未計測（記載なし） | 割当または利用資格がないとして拒否された |

## 3. ソースを転送して環境を導入する

### ソース書庫の作成と転送

minaseのソースは、Colab機でリポジトリを取得せずに、作業機で固定したコミットから`git archive`で作った書庫を送る。

```console
git -C <worktree> archive --format=tar -o /mnt/synology_nas/minase/alphazero/src/minase-<コミット>.tar <コミット>
```

ファイルの転送には、`colab ssh --proxy-mode`をOpenSSHのProxyCommandにしたrsyncを使う。

```console
RSH="ssh -o ProxyCommand='colab ssh --proxy-mode -s <名前>' -o ControlMaster=auto -o ControlPath=/tmp/colab-cm-<名前> -o ControlPersist=900 -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR"
rsync -a -e "$RSH" /mnt/synology_nas/minase/alphazero/src/minase-<コミット>.tar root@colab:/content/minase.tar
```

転送には次の制約と実測がある。

- **`colab upload`の制限**：`colab upload`は5 GBのファイルの転送でHTTP 500を返して失敗したため、大きなファイルには使わない。数十MBまでのファイルなら`colab upload`と`colab download`でも送れる。
- **同時SSH接続数の制限**：Colab機は同時に1本の`colab ssh`しか受け付けず、2本目の接続はHTTP 429（「Already-active SSH session」）で拒否される。このため`RSH`はOpenSSHのControlMasterで1本の接続を共有する設定にし、同じColab機へのsshとrsyncを同時に2つ起動しない。
- **初回接続の切断事例**：2026年10月28日には、借りた直後の最初の接続が2分で切れ、やり直すと通ったことがある。
- **回線速度と圧縮転送**：作業機の回線では、作業機からColab機への転送が約6.2 MB/秒、Colab機から作業機への転送が約9.7 MB/秒であった。学習データは圧縮したまま送り、Colab機で展開する。

### 環境の導入とビルド

Colab機では書庫を展開し、`tools/train/zero/setup.sh`で環境を導入してから、学習器の拡張モジュールとminaseをビルドする。
次のコマンドは、`colab ssh -s <名前>`で開いたColab機のシェルで実行するか、4節の方法によりバックグラウンドで起動する。

```console
mkdir -p /content/src && tar -xf /content/minase.tar -C /content/src
bash /content/src/tools/train/zero/setup.sh
source /content/src/tools/train/zero/env.sh
/content/src/tools/train/zero/sync-env.sh
cd /content/src && cargo build --release --bin minase
```

各スクリプトの役割は次のとおりである。

- **`setup.sh`**：uv、固定した版のRustのツールチェーン、uvのロックファイルが固定するPythonの依存パッケージ、およびMicrosoftの配布物のONNX Runtimeを導入し、版を表示して終わる。導入先はすべて`tools/train/zero/`の下の`.runtime/`と`.venv/`であり、ホームのディレクトリには何も置かない。
- **`env.sh`**：導入したuvとRustのツールチェーンを`PATH`に加え、`cargo`が使うツールチェーンの版を固定する。あわせて、ONNX Runtimeの共有ライブラリを`ORT_DYLIB_PATH`に、TensorRT、CUDA、およびcuDNNの共有ライブラリを`LD_LIBRARY_PATH`に設定するため、minaseのGPU推論を使うコマンドはこの設定の下で実行する。
- **`sync-env.sh`**：`env.sh`を読み込んだ後に実行し、学習器がMNSD（minaseの教師データと検証用データの形式）を読む拡張モジュール`minase_mnsd_reader`を`tools/train/zero/mnsd_reader/`からビルドして導入する。`setup.sh`では入らず、`setup.sh`を実行し直すと仮想環境から外れるため、その後には必ず`env.sh`を読み込んでから`sync-env.sh`を実行し直す。

新しいColab機での導入の所要時間は、L4で81秒、A100で214秒、G4で96〜98秒であり、minaseのビルドは40〜82秒であった。
ただし2026年10月28日から29日に借りた3台のL4では、依存パッケージの取得だけで2分2秒、10分52秒、14分30秒かかり、取得時間は日と機械によって大きく変わった（[試走の記録](../measurements/alphazero-rl/alphazero-rl-trial.md)）。

## 4. 計算を実行する

数分を超える計算は、3節の`RSH`のsshで、`setsid`によって端末から切り離して起動し、標準入出力をすべてファイルへ向ける。
切り離さないと、sshが計算の終わるまで戻らない。

```console
eval "$RSH root@colab" "'setsid nohup bash /content/job.sh > /content/job.out 2>&1 < /dev/null &'"
eval "$RSH root@colab" "'tail -n 20 /content/job.out'"
```

実行と監視は次の規則で行う。

- **ジョブスクリプトの配置**：`/content/job.sh`は実行するコマンドを並べたシェルスクリプトであり、3節の方法で前もってColab機へ送っておく。
- **進捗の確認**：進み具合は、出力ファイルの末尾を表示する短いsshで確かめ、各呼び出しには`timeout`で時間の上限を付ける。
- **`colab exec`を使わない理由**：`colab exec`はColab機のPythonカーネルでコードを実行する別経路であり、`subprocess.Popen`で同様に切り離して起動もできる。しかし2026年10月28日には待機のために繰り返し呼んだ`colab exec`が応答しなくなったため、起動と待機には使わない。
- **強化学習の実行器**：強化学習のサイクルは、学習器の`minase_zero run-cycles`（`tools/train/zero/minase_zero/runner.py`）が、この節と5節の手順で生成、学習、および出力の照合の起動、確定したファイルの受け取り、ならびにサイクルの記録の追記を順に行う。引数と、機械を替えたときの再開の規則は、同じモジュールのdocstringにある。

### セッションの終了期限と放置時の回収

セッションには、借りた時刻からの終了期限を設ける。
期限は、進捗測定を含まないセッションでは8時間、進捗測定を含むセッションでは連続動作を確かめた時間以内である12時間とする。
8時間は、Colabのよくある質問が一般の上限とする12時間に余裕を持たせた値である。
残り時間か残高が次の処理の見込みに足りなければ、新しい処理を始めずに5節の終了手順へ移る。

2026年10月27日の確認では、無人で負荷（GPUの推論とCPUの探索）をかけたL4のセッションが、借りてから12時間8分の間、Colab側に切断されずに動いた。
この間、作業機からは20分ごとにすぐに終わる`colab exec`を実行して状態を確かめた。
Colabは上限を公表しておらず、上限は利用状況によって変わり得るため、期限を延ばす前には確認をやり直す。

一方、2026年10月29日には、実行器が19時11分（UTC）に止まった後、計算も接続もないまま置いたL4のセッションが、22時51分までにColab側に回収されていた。
回収された時刻は分からず、回収までの間の消費は止まらない。
このため、計算を止めた後に利用者の判断などで待つときは、必要なファイルを受け取ってから5節の手順でセッションを止め、待つ間に機械を借りたままにしない。

### 4.1 強化学習のサイクル

強化学習のサイクルを起動し、経過を確かめ、止めて再開する手順は、[深層強化学習を回す手引き](alphazero-training.md)にある。

## 5. 結果を受け取って終了する

### 結果の受け取りと検査和の照合

結果のファイルは、Colab機で検査和を求めてから、3節で定義した`RSH`を使うrsyncでNASの一時ファイルへ受け取る。
作業機で受け取ったファイルの検査和を照合し、一致したときだけ名前を変えて確定させる。
一致しなければ確定させずに処理を止める。

```console
echo 'import subprocess; print(subprocess.run("sha256sum /content/<ファイル>", shell=True, capture_output=True, text=True).stdout)' \
  | colab exec -s <名前> --timeout 120
rsync -a -e "$RSH" root@colab:/content/<ファイル> /mnt/synology_nas/minase/alphazero/<置き場所>/.<ファイル>.tmp
sha256sum /mnt/synology_nas/minase/alphazero/<置き場所>/.<ファイル>.tmp
mv /mnt/synology_nas/minase/alphazero/<置き場所>/.<ファイル>.tmp /mnt/synology_nas/minase/alphazero/<置き場所>/<ファイル>
```

### セッションの終了

作業を終えるときは、理由によらず、必要なファイルをすべて受け取って検査和を確かめてからセッションを止める。
止めた後に`colab usage`で消費レートが減ったことを、`colab sessions`で止め忘れたセッションがないことを確かめる。

```console
colab stop -s <名前>
colab usage
colab sessions
```

止めたセッションの仮想機械はファイルごと破棄され、CUの消費も止まる。

## 6. 1サイクルの所要時間とCUを見積もり直す

1手の探索回数、ネットの大きさ、GPU種別、またはCPUの構成を変えて、その機械の構成ではまだ測っていないときは、`minase_zero run-cycles`で1サイクルを実際に回す試走を行い、かかった時間とCUから見積もる。
処理ごとの速さを別々に測って合計する方法は使わない。
処理ごとの値の合計には、並列化の効率、推論との受け渡し、記録の書き込み、および手数の上限に達して除く対局が含まれないため、合計の値で判定できず、結局は試走が必要になるからである。

試走は本線を汚さないように、`--cycles-dir`に本線以外の名前を指定した別の系列で行う（先例は[学習技法の導入の試走](../measurements/alphazero-restart-techniques/alphazero-restart-techniques-trial.md)）。
ただし2回目の学習の始めは別の系列で試走せず、系列`cycles-rl2-az`の最初のセッションをサイクル3で区切って時間と料金を確かめる（[2回目の実行の設計書](../plans/alphazero-rl-2.md)のフェーズ2、2026年11月16日の利用者の決定）。

見積もりの読み方と按分の規則は次のとおりである。

- **1サイクルの時間とCU**：所要時間は`cycles.jsonl`に相当する記録の`elapsed_seconds`と`interval`から、CUは同じ区間の残高の差から読む。
- **初回のみの固定時間**：機械の起動、環境の導入、ビルド、およびTensorRTのエンジンの作成は1台の機械に1回だけかかるため、1サイクルの時間とは別に数える。
- **進捗測定の按分**：進捗測定の時間は、1手800シミュレーションの200ペアを同じ機械の条件で測った値を、10サイクルに1回の頻度に合わせて10で割り、1サイクルに按分する。ただしセッションの終了期限の判定には割らない値を使う。

## 7. レンタル機

### 7.1 vast.ai

vast.aiの機械は、起動スクリプトで借り、環境を導入し、実行器を走らせ、結果を受け取って削除する。

方式を選んだ理由は[vast.aiの実行器のADR](../adr/run-zero-cycles-on-vast-ai-until-the-deadline-and-delete-the-machine-after-a-verified-final-fetch.md)にあり、実測の値は[vast.aiの測定](../measurements/alphazero-multi-gpu/alphazero-multi-gpu-vast.md)にある。
vast.aiのアカウント、CLI、2要素認証、およびコンテナのCPUの割当に関する運用上の注意は、[SPSAの手引き](spsa.md)の8節にある。

#### 起動スクリプトの使い分けと生成前照合

用途と障害状況に応じて、次の起動スクリプトを使い分ける。

- **基本の起動スクリプト**：`docs/measurements/alphazero-multi-gpu/launch-vast.py`（後の「起動する」に示すコマンドの基準）。
- **2回目の学習の起動スクリプト**：上記を複製して生成前の照合を加えた`docs/measurements/alphazero-rl-2/alphazero-rl-2-sessions/launch-vast.py`。
- **ONNX Runtime 404時の代替スクリプト**：`docs/measurements/alphazero-rl-gpu-speedup/alphazero-rl-gpu-speedup-before/launch-vast.py`（引数は2回目の学習の起動スクリプトと同じで、`--trainer-probe`は付けない）。ONNX RuntimeのGitHubリポジトリ`microsoft/onnxruntime`は2026年11月17日のUTC時点からリリース配布ファイルも含めて全体が404を返し、2026年11月29日時点でも戻っていない（[onnx/onnx#8842](https://github.com/onnx/onnx/issues/8842)）。このため`setup.sh`がONNX Runtime 1.31.1の書庫を取得できず上の2つのスクリプトは失敗するので、この間は書庫をNASの`src/`から送って照合してから展開する代替スクリプトを使う。

2回目の学習の起動スクリプトとONNX Runtime 404時の代替スクリプトは、どちらも導入を終えてから実行器を起動するまでの間に生成前の照合を行う。
そのセッションの最初のサイクルの生成に使うネットについて、借りた機械のONNX RuntimeのCPUとTensorRTのFP16の出力をNASのPyTorch出力を基準として照合する（[出力の照合の手引き](alphazero-network-check.md)の1節）。
照合の出力はNASの`<系列>/cycle-NNNN/pre-generation-check-<インスタンスの番号>/`（`NNNN`はそのセッションの最初のサイクル番号）へ受け取り、不合格または受け取り失敗の場合は実行器を起動せず機械を削除する。

なお、PyPIには`onnxruntime-gpu` 1.31.1のホイールが残っているが、`env.sh`の書庫と同じCUDA 13向けのビルドかは確かめていない。

#### 出品を選ぶ

次の条件で照会し、1時間あたりの料金（`dph_total`）の安い順に選ぶ。
借りる前に、出品の料金と回すサイクルの範囲の見込みを利用者に示して承認を得る。

```console
vastai search offers 'num_gpus=4 gpu_name=RTX_4090 reliability>0.98 verified=true rentable=true direct_port_count>=1 cuda_vers>=13.0 disk_space>=100 cpu_cores_effective>=32 cpu_ram>=128 duration>=1 pcie_bw>=20' \
  --type on-demand --raw --limit 200
```

出品の選定には次の条件と理由がある。

- **GPUの枚数と標準メモリ**：GPUは1枚、2枚、または4枚の同じ機種に限る（学習のミクロバッチの数4をGPUの枚数で割り切るため）。照会結果の`gpu_ram`がその機種の標準値（RTX 4090なら24,564 MiB）である出品を選ぶ。メモリ増設のRTX 4090（`gpu_ram`が49,140 MiB）には4枚のうち1枚だけメモリ表示が違う機械があり、minaseが起動時に同一機種かつ同一メモリのGPUであることを検査するため推論器を作れなかった。
- **ドライバ、ディスク、貸出期限**：NVIDIAのドライバはCUDA 13に対応する版580以上、ディスクは100 GB、貸出期限（`duration`）は回すサイクルの範囲より長くする。
- **PCIeの帯域（`pcie_bw`）**：10.5 GB/sの機械では、推論の入出力の転送を減らした後も生成が20.9 GB/sの機械の約0.92倍の速さ（[生成の速さの測定](../measurements/alphazero-inference-transfer/alphazero-inference-transfer-generation-speed.md)）、学習の更新も約0.59倍の速さ（[vast.aiの測定](../measurements/alphazero-multi-gpu/alphazero-multi-gpu-vast.md)）にとどまったため、下限を入れる。ただし`pcie_bw`は出品ごとに測り直されて変わるため、目安として使う。
- **回線速度と所在地**：料金が近い出品が複数あるときは、`inet_down`と`inet_up`が大きく作業機から近い場所のものを選ぶ。2026年11月12日に借りた中国の機械では、機械から作業機への転送が毎秒約1.25 MBであり、PyPIとcrates.ioからの取得を含む拡張モジュールのビルドに15分かかった（[vast.aiでのイメージの確認](../measurements/docker-environment/docker-environment-vast.md)）。
- **リプレイバッファの転送時間**：作業機からvast.aiの機械への転送は毎秒約5.5 MBであり、リプレイバッファの上限の約29 GBを新しい機械へ送るには約90分かかる。
- **照会と作成の間隔**：安い出品はすぐに借りられるため、照会と作成の間を空けない。照会の直後でも`no_such_ask`で断られることがあり、その場合は照会し直す。

なお、10.5 GB/sの機械では生成器と`minase dev nn-eval`が出力を書き終えた後の終了処理で異常終了することもあったが、原因はortクレートのrc.13であり、rc.15へ上げて直したため出品の条件にはしない（[ortの版と環境の寿命のADR](../adr/hold-the-onnx-runtime-environment-until-process-exit-through-ort-rc15.md)）。

#### 起動する

起動スクリプトは、作業機で`nohup setsid`により端末から切り離して走らせ、標準出力と標準エラーをファイルへ向ける。
2回目の学習ではスクリプトのパスを前述の2回目の学習用または404時の代替スクリプトに読み替える。

```console
python3 docs/measurements/alphazero-multi-gpu/launch-vast.py --offer <出品のID> --label <ラベル> \
  --image nvidia/cuda:13.0.3-base-ubuntu24.04 --hours <自己停止までの時間> --commit <40桁のコミット> \
  --root /mnt/synology_nas/minase/alphazero --salvage-dir /mnt/synology_nas/minase/alphazero/salvage \
  -- <run-cyclesの引数のうち--machine、--vast-instance、--deadline、--rootを除いたもの>
```

起動と環境導入の挙動は次のとおりである。

- **終了期限の設定**：起動スクリプトは作成時に自己停止を予約し、自己停止の時刻と出品の貸出期限の早いほうを終了期限として実行器へ渡す。
- **標準の導入と所要時間**：導入は`docs/measurements/alphazero-multi-gpu/vast-setup.sh`で行い、パッケージの導入、`tools/train/zero/setup.sh`、`sync-env.sh`による拡張モジュールのビルド、および`minase`のビルドを実施する。測った機械では11〜15分かかった。
- **ONNX Runtime書庫の事前転送**：GitHubからの書庫の取得が毎秒約80 KBしか出ない機械もあった。`env.sh`の`ORT_VERSION`の書庫を作業機で取得して機械へ送り、`env.sh`の`ORT_SHA256`と照合してから`/workspace/src/tools/train/zero/.runtime/`へ展開しておくと`setup.sh`は取得を省き、この形にした機械の導入は約4分で終わった。リポジトリが404になった後は、作業機に残っていた書庫`onnxruntime-linux-x64-gpu_cuda13-1.31.1.tgz`を`env.sh`の`ORT_SHA256`と照合してNASの`src/`に置き、代替スクリプトがこの形で導入する。
- **Dockerイメージを使わない理由**：`Dockerfile`から作ったイメージをvast.aiの機械に取得させる方式は、2026年11月12日に試して採らなかった（[実行環境のADR](../adr/install-the-zero-toolchain-with-setup-sh-on-rented-machines-and-build-the-workstation-image-from-it.md)）。

#### 終わり方

終了時の回収、削除、および料金の集計は次のとおりである。

- **実行器終了後の回収と削除**：実行器が終わると、起動スクリプトは異常終了時も含め、稼働中の工程が残っていなければ機械の`/workspace/az`の下でNASにないファイルを`--salvage-dir`の下のインスタンス番号のディレクトリへ受け取り、検査和を照合してから機械を削除する（稼働中の工程が残っている場合やその確認に失敗した場合は機械を残す）。
- **受け取りまたは照合に失敗した場合**：機械を削除せずに残し、起動スクリプトは異常終了する。この場合は、自己停止の時刻までに受け取り直して検査和を確かめてから、`scripts/vast/common/common.py`の`destroy`で削除する。
- **2要素認証の切れで削除に失敗した場合**：起動スクリプトはコンテナ専用の鍵で停止を要求してから異常終了する。利用者に`vastai tfa login`で認証し直してもらってから削除する。
- **接続不能または導入失敗の場合**：SSHが使えない機械と導入に失敗した機械は、起動スクリプトが削除する。
- **記録と料金の算出**：各機械の出来事と、作成の直後および削除の直前のインスタンス情報の全体は、NASの`vast-instances.jsonl`に残る。1サイクルの料金は、この情報の`dph_total`（ディスクの保管料を含む1時間あたりの料金）に稼働した時間を掛け、転送料を加えて求める。

### 7.2 Runpod

Runpodの機械はまだ使っていない。
使う前に、候補のGPU種別の機械を短時間借り、起動から導入とビルドを終えるまでの時間と転送の時間を測り、時間単価を記録する。

それまでは、次の規則で扱う。

- **環境導入と操作**：事業者が公開するUbuntuとCUDAのイメージの上で、Colab機と同じく`tools/train/zero/setup.sh`と`sync-env.sh`を実行する。作業機からは公式CLI`runpodctl`で操作し、ファイルの転送はSSH越しのrsyncで行う。
- **機械の選定とrsync**：公開IPとTCPポートを使う完全なSSH接続ができる機械を選び、rsyncを作業機と機械の両方に導入する。
- **実行器の拡張**：実行器`minase_zero run-cycles`の機械の種類は`colab`と`vast`だけなので、Runpodでは接続の部分を実行器へ足してから試走する。
- **終了時の破棄**：作業を終えるときは、必要なファイルを受け取って検査和を確かめてから、`terminate`で機械を破棄する。停止しただけの機械には記憶領域の保管料がかかり続けるからである。
