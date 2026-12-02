# zeroと同梱のPythonのテストの基点検査

変異の一覧と結果は [mutations.md](mutations.md)、DDPの時間の内訳は [ddp-timing.md](ddp-timing.md) にある。
`cases.py` は置き換え、基点の対象テスト、およびフェーズ5で担当する予定のテストを定める。
`patches/` には基点用の個別差分、`logs/` には名指しのコマンドと出力、`verdicts.tsv` には各判定と失敗の根拠を保存した。

## zeroの環境

追跡ファイルに変更がなく、HEADが `e473d33598004e6c7a6b712c8da182543a5bf01c` の作業ツリーのルートで実行する。
`setup.sh` は、ネイティブONNX Runtimeの書庫を再取得せず、masterの展開済みの環境を `cp -al` で写す。
共有inodeへ書き込まないよう、この作業ツリーのCargoキャッシュを `cp -a --reflink=auto` で独立させ、Pythonの `.lock` もこの側で別のinodeへ置き換える。
masterの仮想環境は使用しない。

```bash
h="$PWD/docs/measurements/test-granularity-fixes/test-granularity-fixes-phase0/python"
"$h/setup.sh" 2>&1 | tee "$h/logs/setup.log"
```

実行したときは `.runtime/bin/uv` がなかったため、`tools/train/zero/setup.sh` のインストールコマンドで `uv 0.13.4` を導入した。
コンテナの環境入力の照合は行わず、`env.sh` を読み、`CUDA_VISIBLE_DEVICES=` と `CARGO_BUILD_JOBS=2` を設定して `nice -n 10 uv sync --frozen` を実行した。
最初の実行は `minase-mnsd-reader` のビルド後、3.2 GiBのTensorRTのwheelがまだ取得できていない段階で、実行器の300秒の上限に達した。
`.runtime` と作りかけの `.venv` を消さず、次のように同じ同期を再実行した。

```bash
(cd tools/train/zero && source ./env.sh &&
    export CUDA_VISIBLE_DEVICES= CARGO_BUILD_JOBS=2 PYTHONDONTWRITEBYTECODE=1 UV_HTTP_TIMEOUT=600 &&
    nice -n 10 uv sync --frozen &&
    nice -n 10 .venv/bin/python -c 'import minase_mnsd_reader, torch; print(minase_mnsd_reader.__file__, torch.__version__, torch.cuda.is_available())')
```

再実行で47パッケージが入った。
`minase-mnsd-reader` はこの作業ツリーの `tools/train/zero/mnsd_reader` を入力としてビルドし、この作業ツリーの `.venv` から読み込んだ。
Pythonは3.13.16、Rustは1.98.0、PyTorchは2.11.0+cu130で、GPUを隠した状態の `torch.cuda.is_available()` は `False` だった（初回、再実行）。

`maturin` が同梱Rust crateの `mnsd_reader/Cargo.lock` を更新する場合がある。
今回は `minase` の版が2.6.0から3.2.0へ、`minase-core` の版が0.2.0から0.3.1へ変わった。
作業前に差分がなかったこの2行だけを、拡張をインストールしてから元に戻した。
再現時も `git diff -- tools/train/zero/mnsd_reader/Cargo.lock` で自分のビルドが作った差分を確認し、元に戻してから変異を当てる。

masterの `.runtime` と `.venv` について、相対パス、型、モード、inode、サイズ、更新時刻、およびシンボリックリンクの行先の一覧を、作業前と環境作成後に指紋化した。
指紋は一致しなかった。
作業開始後の新しい更新時刻を持つmasterの項目は、02:32:03の `.runtime/cargo/.global-cache` とその親ディレクトリだけだった。
作業ツリー側のCargoキャッシュのinodeはmasterと異なり、同ファイルを更新したのは同期中の02:11:28だった。
共有しているPython実行ファイルは同じinode、作業ツリー側のPythonロックは別のinodeであり、masterの `.venv` には開始後の更新時刻を持つ項目がなかった（メタデータ）。
master側のCargoキャッシュの更新は戻していない。
終了時にも新しい更新時刻を持つのは同じ2項目だけで、master側の更新時刻は03:09:29、作業ツリー側のキャッシュは02:11:28のままだった（最終メタデータ）。

## 再現手順

```bash
h="$PWD/docs/measurements/test-granularity-fixes/test-granularity-fixes-phase0/python"
(cd tools/train/zero && source ./env.sh && cd ../../.. &&
    export CUDA_VISIBLE_DEVICES= PYTHONDONTWRITEBYTECODE=1 TORCHINDUCTOR_COMPILE_THREADS=2 CARGO_BUILD_JOBS=2 &&
    python3 "$h/run.py" --control GC16 GC17 GC18 GC19 GC20 GC21 GC22 GC23)
(cd tools/train/zero && source ./env.sh && cd ../../.. &&
    export CUDA_VISIBLE_DEVICES= PYTHONDONTWRITEBYTECODE=1 TORCHINDUCTOR_COMPILE_THREADS=2 CARGO_BUILD_JOBS=2 &&
    python3 "$h/run.py" GC18-B1)
python3 -B "$h/render.py"
```

`run.py` は、`git show` で得た基点と置き換えから差分を作る。
作業中にHEADが `14a36d1f` へ進んだため、再開時にはzero、測定の道具、関連するRustソースと依存の入力が基点と一致することを確認した（空の差分の記録）。
スクリプトはこれらのパスに基点からの差分がある場合は実行せず、再開後のログには測定の基点と実行時のHEADをそれぞれ記録する。
`git apply --check` の後に1件だけ適用し、実行後は `git apply -R` で戻し、そのファイルの `git diff --exit-code HEAD` を確かめる。
GC16〜GC21はこの作業ツリーの `.venv/bin/python`、GC22とGC23はシステムの `python3` を使う。
スクリプトは `nice -n 10` を付け、`unittest -v` に完全修飾した名前を1件ずつ渡す。
同時に複数のテストを実行しない。
`control-*.log` に未変異の場合を記録した。
点検で名指しされた対象はすべて未変異で通過した。
追加で実行した `test_preclip_gradients_are_independent_of_world_size` だけは、2ランクの `gradient_worker` が180秒の期限を超えた。
このワーカーは `train_new` と `_validate_batches` を通らないため、GC18の変異の判定には用いなかった（対照のログ）。
時間切れ、構文エラー、名前違い、対象のテストが動いていない実行は検出に入れない。
終了コードの代表には `minase_zero` を直接起動する `init` などの拒否を使う。
torchrun経由の拒否だけでは、ワーカーが2を返してもランチャーの終了コードが1になるため、`GC16-B1` を検出できない。
ここでの経過時間は各実行のログにあるが、DDP以外の時間の内訳、常駐メモリ、プロセス数、およびファイル作成の操作数は測っていない。
最初の一括実行の外側の期限は `GC17-B3` の実行中に達した。
その未完ログは `logs/GC17-B3-outer-deadline.log` として残し、対応する変異が戻っていることを確認したうえで未完分から実行した。

## 点検と基点の対応

点検の一覧は `docs/audits/test-granularity-2026-12-02/core-trainer-python.md`、点検時の測定は同じディレクトリの `measurements.md` にある。
点検の `164b79fe` と本記録の `e473d335` の間で、`tools/train/zero/` と `docs/measurements/alphazero-inference-transfer/` の追跡ファイルに差分はない。

- GC16：共有の `setUpClass` は対象の各1件の前にも、1ランクと2ランクそれぞれの連続学習、中断、再開を行う。診断標本の拒否は全体と最新サイクルで別にあり、全体の標本を空にすると両方の条件に当たる。
- GC17：`test_resume_rejects_changed_sampling_conditions` が書き換える欄は常に `config` にある。シードを書き換えた行は再抽出で `sample_sha256` が変わることを確かめるが、再計算した値を保ったまま保存 `state` の欄だけを壊す例とは異なる。
- GC18：`test_samples_accepts_latest_or_positive_integer` は学習2回に加え、過大な整数 `90429193` が丸まらず実データの上限で拒否されることも確かめる。`12 / 4` が2ランクで割り切れない例は設計書で明示されたが、入力自体は `test_invalid_batch_conditions_fail_before_loading` に既にある。`ReplayBufferTests` に末尾の順序、過大標本、1バッチちょうどの直接の検査もある。
- GC19：点検の `lr_worker.py` の2件は、基点では `test_learning_rate_contract_in_torchrun` がワーカーモジュールごと起動する。ワーカーには同じ学習率の再開、変更した学習率の拒否、ONNXの再生成も含む3件目がある。次サイクル境界の基点は累計245から4更新ずつで、累計249は最初のサイクル終了時に到達する。別の同一サイクル再開例は247から始め、249で中断する。
- GC20：外部評価の必須引数の検査は、装置の構文上の選択肢と、構文上は正しい `cuda` が実行時に使えない場合も同じテストで扱う。書き出しと分散学習の必須引数のテストも本文は既にプロセス内である。
- GC21：コンパイル回数を測るワーカーはtorchrunを使わず、実際に `SingleDeviceStrategy` で学習する。最終診断はコンパイル済みラッパーを再利用するのではなく、更新を反映した元のネットを `eval` にして使う。「1グラフ」は診断専用グラフを加えない契約である。基点のコンパイル用fixtureは最新ファイルだけで、過去と最新の診断集合を区別しない。
- GC22：ログでは両ストリームが同じファイルへ書かれるが、報告へ渡すのはキャプチャした標準出力だけである。点検の3件とは別に `test_stderr_cannot_supply_missing_stdout_fields` があり、標準エラーだけに正しい報告を置く。
- GC23：対象の偶奇のテストは絶対番号4と5を一括指定する。開始が偶数なら相対番号でも順序が一致するので、絶対番号1から追記する既存の `test_round_start_appends_new_round_without_regenerating_previous_round` も必要である。

## フェーズ5で検出を保つ条件

- GC16：学習前後の状態を重い共有fixtureではなく、小さな正しいチェックポイント、`summary.json` の存在、および既知バイトを持つ出力先で表す。出力先の不変はエラーの種類からは分からない。失敗時のOS終了コードと標準エラーの行数には、学習を始める前に失敗する実CLIを1件残す。診断標本の全体と最新の拒否を分ける場合は、後者だけが空の例と、両方が空なら全体の不足として報告する例を区別する。
- GC17：`state` と `config` のそれぞれだけが変更された行を置く。ハッシュの照合だけでは抽出順を誤った生成側を検出できないため、シードから取り出した順序とリトルエンディアンの符号化から独立に求めた値を使う。比較関数だけでは呼び出しの省略を検出できない。実再開で元のMNSDから再計算したこと、拒否後のチェックポイントのバイト不変、およびsummaryを作らないことを確かめる。
- GC18：CLIで `latest`、1および丸められてはならない大きい整数の値と型を確認し、読込側でちょうど全件、ちょうど1バッチ、およびその隣接値を区別する。バッチ12、ミクロバッチ4、2ランク、指定標本数12の拒否は、指定標本数を使う誤りとバッチの大きさを使う誤りの両方を検出する。バッチ16、ミクロバッチ4、2ランク、指定標本数17の受理では、標本数だけを理由に拒む逆側の誤りを区別できる。数値を直接与えるだけでは、入口がランク数を1で固定する誤りを検出できない。2ランクの拒否を小さな実CLIで1件残し、非既定の整数が学習の件数と記録へ届く代表は別に残す。
- GC19：式の検査だけでは更新の後で学習率を変える誤り、一方の群を変えない誤り、および次サイクルの更新数の破棄を検出できない。初期の学習率の異なる2群について実際の更新直前を観測し、累計249の前後でログとチェックポイントを照合する。同一サイクルで再開したONNXの一致と、保存した基準率の不一致の拒否は別の契約である。
- GC20：各サブコマンドを本物の解析器に与えて必須引数を個別に欠かす。装置をCPUとCUDAに限定することと、構文上の `cuda` が実行時にCPUへ差し替えられないことは別の判断である。後者を欠けた入力名で検査すると先にファイルのエラーになるため、装置の診断のテストは対象の実行時検査に届く入力だけを用意する。正常なモデルの読み書きは既存の代表に残す。
- GC21：同じ形の実更新を2回以上行い、元のキーで更新済みの重みが保存されたことを読み戻す。コンパイル数は診断3種類とONNXの書き出しが終わるまで数える。形が同じ2更新だけでは診断でのみ生じる別グラフを検出できない。最新と全体の診断対象の取り違えは、最新ファイルだけでは区別できないため、過去と最新の診断に異なる標本を含む例を確保する。勾配の道具には初期化だけを与える。
  実際に `GC21-B2` は既存のリプレイの診断テストでも生存した。保存された選択順と対局の診断条件を照合すると、現在の入力には最新側の対局32はあるが、抽出されて診断に入る過去側の対局がない（標本の照合）。
- GC22：`_report` の直接検査では標準出力と標準エラーの取り違え、プロセスの終了状態、および検査に失敗したときの削除を検出できない。標準エラーだけに妥当な報告がある失敗、同じ非ゼロ終了で報告が完全な成功、および棋譜のバイト不変を偽の生成器で守る。凍結済みスクリプトを書き換える必要はない。
- GC23：絶対番号が奇数の周から単独で実行する。後の周だけ重複する例は、その周の生成先を置かず、最初の周の生成先と記録の不変まで見る。事前結果から順序を確認するテストだけでは、発行したargvのシードや実際に発行した順と記録が対応するかは分からない。奇数周を含む小さい偽の生成器の実経路で、各発行のargvを共通の追記ログにも記録し、各行の順序、変種、シードを照合する。

## 編集範囲

成果物はこのディレクトリだけに置いた。
本番の挙動、公開API、既存テスト、凍結済みスクリプト、および先行3範囲の成果物に恒久的な変更は加えていない。
終了時の追跡ファイルに差分はなかった。
`git status --short` には主エージェントの未追跡の `docs/measurements/test-granularity-fixes/` が出たが、その内容は変更していない（出力）。
