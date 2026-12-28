# 教訓の索引

作業で詰まった箇所から得た汎用的な教訓を個別の文書に記録し、この索引では作業の種類ごとの節に分けて1行1項目で一覧する。
設計書の作成や実装の着手や委任をはじめ、測定、学習、最適化、外部エンジンの接続、長時間実行の運用、およびリリースなどの作業を始める前に、該当する節を読む。
節の位置は `grep -n '^## ' docs/lessons/README.md` で調べられるので、全体を読む必要はない。
どの教訓を個別文書として切り出すかの基準、各教訓文書の4つの見出しの書式、および教訓を自動検査へ昇格させる規則は、`docs-driven-dev` スキルの `references/lessons.md` に従う。
このスキルを導入していない環境では、公開リポジトリ [`docs-driven-dev`](https://github.com/stepney141/docs-driven-dev) の `references/lessons.md` を参照する。

## Rustの実装とテスト

Rustのコードやテストを書くとき、およびそれらを実装役のエージェントへ委任するときに読む。

- [外部入力でパニックしない](no-panic-on-external-input.md) — 外部から受ける値は専用エラーへ変換し、バイト添字、桁あふれし得る換算、`unreachable!`、黙示的補完を外部入力の経路に置かない。
- [不正状態を作れる公開型を避ける](checked-constructors-for-public-types.md) — 不変条件を持つ公開型はフィールドを非公開にし、検査つきコンストラクタだけで構築し、0を認めない数値は`NonZero`型で受ける。
- [スレッドを所有するハンドルはDropで回収する](join-threads-on-drop.md) — スレッドを生成する型が唯一の回収責任者となり、`Drop`でも停止とjoinを行い、パニック時は残るワーカーへ停止を通知する。
- [エラーを文字列へ失わない](typed-errors-over-strings.md) — 失敗の原因ごとに専用エラー型で分類を保持し、文字列化はプロトコル出力の直前に限る。
- [最小対応版は実際のツールチェーンで検査する](verify-msrv-with-toolchain.md) — `rust-version`の宣言や引き上げはその版のツールチェーンで全ターゲットを検査してから確定する。
- [並行処理の回帰テストは連続実行で確認する](repeat-concurrency-regression-tests.md) — スケジューリング依存の不具合を修正したら回帰テストを10回以上連続で通してから採用する。
- [回帰テストは修正を外して失敗を確認する](confirm-regression-test-fails-without-fix.md) — 回帰テストを追加したら修正を一時的に外して失敗することを確認してから採用する。
- [移動だけの再編は出力と試験名の一致で確かめる](verify-move-only-reorganization.md) — 処理を変えない移動の再編は、経過時間の欄を除くbench出力（または固定シードの出力）の全行一致と試験名の末尾の集合の一致で確かめ、NPSが揺れを外れたら`nm --size-sort`で生成コードを比べる。
- [探索のテストは学習済みの埋め込みネットに依存させない](search-tests-use-a-fixed-net.md) — 探索のテストは`test_network()`の固定ネット（コードで組み立てるA型のLayerStack）で書き、期待値を学習で変わる重みに結びつけず、ネットのファイルの読み込みと識別子を確かめるテストも固定ネットのファイル`nets/test-layer-stack.bin`で書く。
- [試験用の固定ネットは、後段の出力が整数の除算の後にも評価値に現れる大きさにする](keep-the-dense-output-of-a-test-network-visible-after-integer-division.md) — 固定ネットの後段の寄与が`fv_scale`の除算の後にも数十cp残り駒割が支配する範囲に重みを選び、その性質を試験に固定し、固定ネットを替えて落ちた探索の試験の検査を外さない。
- [合成データのテストの許容誤差は標準誤差から決め、入力を中立な値に固定しない](derive-synthetic-test-tolerance-from-standard-error.md) — 乱数で合成したデータで推定値を検査するときは標準誤差を先に見積もって許容誤差を3σ以上にし、式の各項は解析解を計算できる事例で0でない値を与えて検査する。
- [合法手生成を疑似利きへ置き換える判定では、置き換えが成り立たない規則の例外を固定例で試験する](pin-rule-exceptions-when-replacing-generation-with-attacks.md) — 疑似利きや部分的な生成への置き換えは乱数対局の突き合わせだけで確かめず、獅子の捕獲制限や先獅子のように置き換えが成り立たない例外ごとに食い違いの固定例を書き、置き換えの誤りを入れて試験が失敗することを確かめる。
- [ヒープの破壊は、検出された場所ではなく書き込んだ場所を監視点で探す](find-the-writer-of-heap-corruption-with-a-watchpoint.md) — glibcがヒープの破壊を検出して異常終了したら、手元で再現する構成を探してgdbの下で壊れる8バイトに監視点を置き、書き込んだコードのスタックを記録し、修正は異常終了の回数ではなく書き込みの有無で確かめる。
- [テストは判断のある段で、その段の入力で検査する](test-each-decision-at-the-stage-that-makes-it.md) — テストを設計するときは確かめたい判断がある段を先に特定してその段の入力で検査し、判断のない段は小さな値の代表例で受け渡しだけを確かめる。
- [判断を関数や型へ切り出してテストを値の検査へ移すときは、配線の代表例と診断の文言の検査を残す](keep-a-wiring-example-and-the-diagnostic-text-when-moving-tests-to-extracted-decisions.md) — 切り出した関数の変異に加えて、本番の呼び出し元が結果を使わない変異と、表示の実装が別の原因の文言を返す変異を入れ、置き換える前のテストが検出していた誤りを置き換えた後も検出することを確かめる。
- [`git bisect run`でgitを呼ぶテストを実行するときは、`GIT_DIR`を外す](unset-git-dir-when-running-tests-under-git-bisect-run.md) — `git bisect run`、フック、またはgitの別名から、内部で`git`を呼ぶテストを実行するときは`env -u GIT_DIR -u GIT_WORK_TREE -u GIT_PREFIX`を付け、実行の後に`core.bare`と新しい参照を確かめる。

## 探索の変更と採否測定

探索または時間管理を変更するとき、および採否の測定や診断の基準を計画するときに読む。

- [採否測定の条件で改良が発動することを実装前に確認する](measure-feature-activation-before-sprt.md) — 探索改良は実装前に採否測定の思考制限で発動するかをbenchで確かめ、発動しなければ条件変更か先送りにする。
- [隣接する基本シードは1局ずれた同じ対局列を生む](derive-seed-adjacent-collision.md) — 複数の基本シードで生成や測定を走らせるときは、基本シードを対局数以上離し、合わせる前にサマリの統計を突き合わせる。
- [効果量が極端な対は測定条件の比較情報を持たない](calibration-card-needs-contested-pair.md) — 条件比較のカードには勝敗が割れる拮抗した対を選び、全勝または全敗が予想される対を使わない。
- [対局条件に合う集計手順を保存済みの対局記録で確かめる](verify-results-commands-on-a-completed-run.md)。測定結果を文書にまとめるときは、思考制限や再開履歴が異なる条件ごとに集計し、勝敗と得点分布を対局実行時の出力と照合する。
- [時間管理を変える前に保存記録から時計を再構成する](reconstruct-clock-from-match-records.md) — 時間管理を変更する前に、保存済み実行ディレクトリの思考時間から時計を再構成し、手数帯ごとの到達深さ、残り時間、および停止理由の分布を数えてから設計する。
- [手数に比例する固定費は超長手数の対局で時間切れを起こす](per-move-overhead-grows-with-game-length.md) — エンジンの1手あたりの固定費は対局長に依存しない大きさに保ち、時間管理を変えたら手数上限に近い着手列を1手ずつ与えて固定費が安全余裕の内側に収まることを確認する。
- [保守的な適用除外は実装直後に除外率を測ってから確定する](measure-conservative-guard-coverage.md) — 規則依存や安全性を理由に適用を除外する条件は、実装直後にbenchで条件ごとの除外件数を測り、規則が実際に働く場合だけに限定してから採否測定へ進む。
- [枝刈りの閾値は条件付き誤り率ではなく失う良手の割合で選ぶ](select-thresholds-by-recall-loss.md) — 閾値を診断から選ぶときは失う良い結果の割合を指標にし、閾値が良い結果の基礎率を上回っていないことを先に検査する。
- [失う良手の割合は深さの上限のない再帰での枝刈りの損失を抑えない](recall-loss-does-not-bound-recursive-pruning.md) — 失う良い結果の割合で閾値を選ぶ規則は残り深さに上限のある枝刈りに限り、静止探索のような再帰の枝刈りでは根の評価値の差を直接比べるか最も控えめな候補を選ぶ。
- [診断の適格基準は現行構成に当ててから固定する](validate-diagnostic-rule-on-current-config.md) — 候補選びの適格基準は本診断の前に現行構成へ同じ標本で当て、現行構成が適格にならない基準は相対基準へ置き換えてから固定する。
- [探索木の終局判定は審判層の裁定を共有する](share-terminal-adjudication-with-the-referee.md) — 探索木の終局判定は審判層の裁定を呼ぶか審判の状態を進めて得て、近似を残すなら正確な裁定を先に適用して近似の結果に印を付け、乱数対局の各手で審判層との一致を試験で固定する。
- [採否の判定条件は候補の式にも事前に当てて試算する](simulate-acceptance-criteria-on-the-candidate.md) — 判定条件を固定する前に各指標の期待値を候補の式か短い模擬から試算し、候補が構造上満たせない条件があれば候補か条件を診断前に改める。
- [打ち切り上限は残り時間の割合でも抑える](cap-hard-limit-by-remaining-fraction.md) — hardには残り時間の一定割合の項を必ず残し、時間管理の変更は採否測定と同じ負荷のスモークテストで時間切れ0件を確かめてから測定へ進む。
- [予算の機構を変えたら総思考時間と使い残しを現行と比べる](compare-total-time-usage-before-sprt.md) — 予算の機構を変える候補は、採否測定前のスモークテストで総思考時間が現行の90〜110%に収まり完了深さがどの帯でも下回らないことを確かめ、中断方式では中断が着手を変えた割合も数える。
- [探索値と静的評価の差を学習するときは戦術上の利得を除外する](correction-history-exclude-tactical-gains.md) — 最善手が捕獲手のノードと王駒に利きが届くノードを更新から除外し、候補は補正を使う場面と同じ母集団の予測誤差で比べる。
- [探索の不具合は手法の契約違反に限って分類する](classify-bugs-by-method-contract.md) — 探索の監査で不具合とするのは実装が手法自身の契約に反する場合に限り、近似が真の値を外す例は改良の候補として通常の段階ゲートにかける。
- [不採用の枝刈りは数え方を点検し、係数を調整し直してから捨てる](retune-rejected-pruning-before-discarding.md) — 負けた枝刈りは数える対象と保護する手をbenchの計数で点検し、係数を既存の係数とまとめて調整し直した候補で採否を判定し、改良だけを取り除いた版との対局で帰属を確かめる。
- [不採用の比較候補はマージの前に戻し、採用候補との差分を確かめる](revert-rejected-candidates-before-merge.md) — 既定値を切り替える比較の候補は採用の候補から切った別のブランチで作り、同じブランチに積んだら`H0`の時点で戻し、マージの前に採用の候補との差分と重みファイルのSHA-256の一致を確かめる。
- [スモークテストの指標は破棄局とエンジンの起動直後の手を分けて見る](separate-discarded-games-and-engine-startup-in-smoke-metrics.md) — 対局記録の手数帯ごとの完了深さは破棄ペアを除いて数えて同一局面の対比較を主な根拠にし、思考時間の超過の最大値は各局の最初の数手と測定開始時の一斉起動の手を分けて集計する。
- [推論と重ね合わせた葉の収集にも時刻の打ち切りを入れる](time-check-collection-during-pipelined-inference.md) — 時間の予算を判定する探索のループを並行化したら、判定の間に挟まる処理をすべて数えて収集の途中でもsoftで打ち切り、採否測定と同じ同時対局数の短い秒読みのスモークテストで時間切れ0件を確かめる。
- [予算切れの未解決を難問と数える前に、小さな解が分かっている事例で探索の空回りを確かめる](check-search-stalls-on-cases-with-known-small-answers.md) — 探索が予算切れで未解決を返したら、改良を始める前に訪問数と生成した状態数の比を個票で確かめ、小さな解が分かっている事例で打ち切った時点の状態に解がないかを調べ、未解決の理由には新しい状態の生成と再訪の内訳を出す。

## 速度の計測と最適化

速度を測るとき、および高速化を検討するときに読む。

- [置換表なしの静止探索は捕獲木の重複を全列挙する](qsearch-dag-without-tt.md) — 速度や並列化を論じる前にbenchで置換表を照会するノードの割合を数え、大半が置換表を使わない経路なら先にその経路へ置換表を適用する。
- [速度指標の計測区間に大容量メモリの確保を含めない](bench-allocation-outside-timing.md) — benchでは置換表を計測区間外で1個を使い回し、確保サイズを変えても指標が動かないことを確認する。
- [速度比較のbenchは性能コアへ固定して測る](pin-bench-to-performance-core.md) — 共用の測定機でbenchを比べるときは`taskset`で同じ性能コアへ固定し、3回の値の幅が比べたい差より十分小さいことを確かめる。
- [段階生成の固定費は件数の削減率から見積もらない](staged-generation-fixed-cost.md) — 段階化した生成はperfでノードごとの固定費を包含時間で測り、探索中に不変な順位や表は探索開始時に前計算する。
- [PGOのプロファイルはrustcラッパーで対象クレートにだけ適用する](pgo-profile-path-via-wrapper.md) — コンパイラへ渡すファイルは`build.rustc-wrapper`で`--crate-name`を見て対象クレートにだけ付け、パスはラッパーの位置から解決する。
- [ハイブリッドCPUのperfは性能コアの表を計測区間の処理だけで正規化する](perf-hybrid-cpu-normalize-search-samples.md) — `perf report`が事象ごとに分ける表のうち性能コアの表を使い、`bench::main`から呼ばれた`libc`（置換表クリア）を除いて探索関数の自己時間を正規化する。
- [計測用の共有カウンタはマルチスレッドの速度を歪める](shared-probe-counter-distorts-threads.md) — 計測用のカウンタはワーカーごとの局所変数に置いて探索後に合算し、速度は計測コードなしのバイナリで測り直して、計測コードつきの実行からは回数の比だけを読む。
- [局所最適化では呼び出し元の機械語も比較する](check-caller-codegen-for-local-optimizations.md) — 局所最適化による退行では呼び出し元の機械語も調べ、インライン属性を変えるなら現行方式にも同じ属性を付けた対照を測る。
- [明示的SIMDの前に自動ベクトル化の機械語を確かめる](check-autovectorization-before-explicit-simd.md) — SIMDライブラリの導入を検討する前に、対象の核を`#[inline(never)]`にした診断用ビルドの機械語で命令名ごとの出現数を数え、候補のライブラリで同じ核を書いた検証用のcrateの出現数と比べ、命令数が減るかコンパイラが出さない命令を使う核に限って試作する。
- [インライン展開されたSHA-256はSSEとAVXの混在の罰で遅くなる](sse-avx-transition-penalty-in-inlined-sha.md) — SSE形式しかない命令（SHA-NIなど）で計算するクレートの処理は`#[inline(never)]`の薄い関数に閉じ込め、検査和が遅いときは`assists.sse_avx_mix`を数えて`vzeroupper`の有無を機械語で確かめる。
- [探索木を変えない高速化は親との交互測定5回で選別する](alternate-speed-rounds-against-parent.md) — 段階ごとの速度による選別では`bench_compare.py`で局面別の一致を確かめ、候補と親を`--rounds 5`で交互に測って増分が親の幅を超える段階だけを残し、まとめた版を段階ゲートにかける。
- [ビルド設定を変えた後はコミットのビルドを混ぜて比べない](do-not-mix-builds-across-cargo-config-changes.md) — `.cargo/config.toml`のビルド設定が変わった後は、キャッシュ済みのビルドと新しいビルドを混ぜて比べず、変更前の設定のビルドが要るときはリポジトリの外のworktreeでビルドする。
- [同じ実行ファイルを再現するときは依存ライブラリに埋め込まれる日時もそろえる](match-embedded-build-times-when-reproducing-binaries.md)。過去の実行ファイルを再現するには、同じ日時を指定して新しいビルド先で依存ライブラリから作り直し、SHA-256を照合する。
- [perfの採取周期はイベントごとに指定する](set-perf-sampling-period-per-event.md)。異なる周期で複数のイベントを採取するときは各イベントの`period=`で指定し、集計前に`perf evlist -v`で実際の周期を確認する。
- [学習器のGPUの計算を変えた版は、同じ機械の他の処理を止め、GPUが律速になるスレッド数でも速さを比べる](compare-trainer-speed-with-co-resident-load-stopped-and-gpu-bound-threads.md) — 版の実学習の速さはBotや対局の測定を止めて順序を入れ替えた2組以上で測り、本番のスレッド数に加えて供給がGPUの上限を上回るスレッド数でも、局面数の合計÷`training_seconds`の合計で比べる。
- [交互測定は長さのそろった組だけを同時に走らせ、始める前に共有のメモリ枠の空きを確かめる](run-alternating-timings-alone-and-check-the-shared-memory-slice-first.md) — 採否に使う交互測定の前に`compute.slice`のほかの利用者と自分の全ジョブの合計が`MemoryHigh`を下回ることを確かめ、同時に走らせるのは所要時間がほぼ同じ交互測定だけにし、測定中は`memory.pressure`を記録する。
- [教師生成を速くする変更は、benchではなく教師生成の負荷で効果を判断する](judge-teacher-generation-speedups-on-teacher-generation.md) — 教師生成を速くするための変更は、試作の段階で本番と同じノード数と同時対局数の教師生成のサイクル数の対比較で効果を判定し、`bench`の結果や行数などの削減率から効果を見積もらない。

## 評価関数の学習とGPU

評価関数を設計または学習するとき、およびGPUで計算するときに読む。

- [検証損失の近さは駒価値の正しさを保証しない](validation-loss-hides-material-distortion.md) — 学習した評価関数をGSPRTへ出す前に、教師探索値との平均絶対誤差と駒種を1つ除いた局面の評価で駒価値の歪みを点検する。
- [ランダム初期化の評価関数では探索が止まらない](random-init-net-stalls-search.md) — 既定の探索が使う推論コードは学習済み重みと同じコミットで入れ、ランダム初期化の重みは一致テストと参照実装の照合にだけ使う。起動引数で選ぶ探索方式のネットは例外とする。
- [GPUを要する学習はcodexへ委任しない](run-gpu-training-outside-codex-sandbox.md) — codexのサンドボックスからGPUは見えないので、学習器のコードだけを委任し、学習の実行は本環境で直接行う。
- [GeForceのGPUで学習する大きな中間配列を倍精度にしない](avoid-float64-tensors-on-geforce-gpu.md) — 損失の中間配列は埋め込みと同じ単精度で計算し、倍精度は集約後の小さな値に限り、学習前に1更新の時間と最大GPUメモリを試走で測る。
- [学習前に1エポックのステップ数を確認する](check-steps-per-epoch-before-training.md) — 局面数÷バッチサイズで1エポックのステップ数を計算し、総ステップ数が数千回以上になる設定にしてから学習曲線を評価する。
- [NNUE第1層の既定初期化がclipped ReLUを飽和させる](nnue-first-layer-init-saturation.md) — 疎特徴を加算する第1層は発火数の平方根の逆数を上限の目安に小さく初期化し、停滞時はデータを増やす前に活性化の飽和率を測る。
- [先行エンジンの量子化の尺度は勝率尺度に照らして確かめる](check-quantization-scale-against-the-win-rate-scale.md) — 重みの型と尺度を先行エンジンから流用するときは、活性化の1.0が何cpにあたるかを比べ、本学習の前に整数化の段ごとの誤差を測って見直す。
- [教師不足と判定する前に学習曲線を確認する](check-learning-before-blaming-data.md) — 訓練損失の低下と過学習への転化を学習曲線で確認し、どちらも見られなければ学習器の欠陥を先に疑う。
- [検証分割を変えたら旧分割の重みを基準にしない](validation-split-change-invalidates-old-baseline.md) — 検証分割を変更したら、旧分割で学習した重みを新分割での比較基準に使わない。
- [対局内で一定な教師成分は関係を表せるモデルに記憶される](game-constant-target-memorization.md) — 駒の組や隠れ層を持つ評価関数の学習では対局結果を教師に混ぜず探索値だけを使い、混ぜるなら対局単位の検証損失を1エポック目から監視する。
- [診断値は独立した参照値と照合する](compare-diagnostics-with-independent-reference.md)。診断項目ごとに参照値と停止条件を定め、照合対象だけを変えた入力が拒否されることを回帰テストで固定する。
- [学習する重みの範囲を保存形式に合わせる](training-weights-must-fit-export-format.md)。学習の最適化領域を保存範囲と一致させ、書き出しで配列を足すときは和が収まるように配列ごとの範囲を決め、射影を導入する場合は条件を明示して再学習し、候補診断後に棋力測定で採否を判定する。
- [停止条件と後続手順を一緒に確認する](check-stop-and-resumption-rules-together.md)。診断で停止した場合の原因調査、再学習、および再開条件を原文で確認し、全候補の扱いが確定してから最終測定へ進む。
- [平均ペナルティで制約充足を判定しない](mean-penalty-does-not-guarantee-constraints.md)。保存候補の違反件数と最大違反幅を独立に計算し、調べた母集団を明示して事前の判定規則に従う。
- [先行実装から評価項目や教師生成の処理を借りるときは計算経路と前提も調べる](survey-computation-path-of-borrowed-terms.md) — 先行実装の機能や処理ごとに、依存するデータ構造、費用を払う時点、他の処理との共有、および前提にする探索の振る舞いと対局の性質を一次情報で調べてminaseと照合し、成り立たなければ土台を先に作る案、前提に合わせて変える案、および借りない案を実装前に比べる。
- [GPUカーネルの内側のループで倍精度を使わない](no-f64-in-gpu-kernel-inner-loops.md) — GeForceでは倍精度が単精度の1/64なので、局面数×発火数×幅で回る積和は単精度で書き、倍精度は局面方向で相殺する和に限り、ステップごとの定数はホストで計算して渡す。
- [縮約の順序はGPU側で固定の木として定義する](define-reduction-order-on-the-gpu.md) — GPUとCPU参照を同じ加算順で一致させるときは、GPUで速い固定の木を順序の定義にしてCPU参照がそれを真似る。CPUの順をGPUが真似ると直列化して遅くなる。
- [AdamWの更新をCPUとGPUで比べるときは、CPUの参照の順伝播をGPUと同じ順の単精度にし、局面方向の和だけを倍精度にする](match-cpu-reference-precision-to-the-gpu-before-comparing-adamw-updates.md) — 打ち消し合う勾配の成分の丸めの差をAdamWが学習率程度の更新の差へ拡大するので、CPUの参照は順伝播と局面ごとの積をGPUと同じ順の単精度で、局面方向の和だけを倍精度で計算し、許容差は緩めない。
- [パラメータの大きな構造を学ぶ前に、教師1本で保存と再開のメモリと1回の更新の時間を測る](measure-memory-and-update-time-with-one-teacher-file-before-a-large-network-run.md) — 大きな構造を足したら、本番と同じ幅とバッチで、教師1本の学習と再開の`memory.stat`の`anon`の最大と、`bench-step --profile`の1回の更新の区間ごとの時間を測って本番の上限と所要時間を見積もり、大きな配列は中間のバイト列を作らずにファイルと直接読み書きする。
- [カーネルの遅さを直したら、同じ書き方をしている別の構造のカーネルも測る](apply-a-kernel-speed-fix-to-sibling-structures.md) — GPUのカーネルの遅さを直したら、同じ書き方の別の構造と入力特徴集合のカーネルを探して`bench-step --profile`で区間ごとの時間を測り、同じ型の遅さには同じ修正を当てて両方を測り直す。
- [再開の設定ハッシュに予算を含めない](resume-hash-excludes-budgets.md) — 再開の照合は軌跡を変える設定だけで行い、エポック数、patience、時間の上限、ワーカー数は含めない。
- [罰則の発火率が低いことは補助損失が不要であることを意味しない](low-penalty-activation-does-not-mean-the-penalty-is-unneeded.md) — 制約を課す補助損失を外すときは、働いている状態での発火率を根拠にせず、外した設定で学んで制約の指標を同じ標本で測ってから判断し、指標は書き出し時の検査として残す。
- [ネットの汎化の差は対局単位の対応のある比較で測る](compare-nets-with-paired-game-bootstrap.md) — 学習したネットの汎化差や検証の損失を比べるときは、同じ対局の抽出をすべてのネットに当てる対応のあるブートストラップで差の区間を求め、ネットごとの区間の重なりで判断しない。
- [低精度の推論の照合の許容誤差は学習したネットの出力で決める](judge-low-precision-inference-on-trained-outputs.md) — FP16などの照合の許容誤差は学習した重みの出力で確かめてから固定し、logitではなく下流が使う確率と勝率で照合し、ランダム初期化の重みは並びのずれの検出にだけ使う。
- [判定規則の誤判定は、差がないと分かっている比較で確かめる](use-a-same-net-control-for-distribution-rules.md) — 判定規則の誤判定を確かめるときは同じネットや同じコミットを本番と同じ比較の構造でもう1回測り、棋力が同程度であることを指標の差が0であることの根拠にしない。
- [書き出し直したONNXのバイト列の一致は書き出した機械でのみ確かめる](compare-reexported-onnx-bytes-only-on-the-exporting-machine.md) — チェックポイントと書き出したネットのバイト列の対応は書き出した機械で1回だけ確かめ、ほかの機械ではその機械の参照の出力を基準に推論だけを照合し、機械をまたぐ同一性はファイルの検査和で確かめる。
- [コンパイルした学習の数値は、本番と同じGPUとbf16で確かめる](check-compiled-training-numerics-on-the-gpu-in-bf16.md) — `torch.compile`などに通す変更はCPUの試験に加えてGPUのbf16の勾配を求めて有限であることと誤差を確かめ、再開の一致は空のコンパイルのキャッシュの別々のプロセスでGPUで確かめ、GPUのfp32どうしはTF32を切った計算との差を基準に読む。
- [torchrunのワーカーは、torchrunのプロセスグループとは別に止める](kill-torchrun-workers-through-their-own-sessions.md) — `torchrun`はワーカーを別のセッションで起動するので、止める前に子孫のPIDを集めて各プロセスグループへ信号を送り、止めた後に集めたPIDが残っていないことを確かめる。

## 外部エンジンと通信

外部エンジンやブリッジを接続するとき、および通信対局の時計を調整するときに読む。

- [xboardの-autoflagは値を取らない](xboard-autoflag-argtrue.md) — xboardで時間切れ検出を有効にするときは`-autoCallFlag true`を書き、`-autoflag`に値を続けない。
- [外部エンジンは接続前に棋譜照合と着手転送で検証する](verify-external-engine-before-cecp-match.md) — `cecp:`で外部エンジンを接続する前に、自己対局棋譜の審判層照合と`usermove`転送の盤面一致を確認する。
- [外部エンジンの固定時間は時間切れ判定との余裕を本測定前に見積もる](fixed-time-forfeit-margin.md) — 外部エンジンに固定時間を与えるときは、中断上限と時間切れ判定の差を仕様から求め、差が数%以下なら時間切れの扱いを測定前に決めてから本測定へ進む。
- [ブリッジ経由のエンジン起動は設定どおりに起動されることを実際に確かめる](verify-bridge-launch-path.md) — 外部ブリッジからのエンジン起動は、その起動関数を配備と同じ環境で実際に呼んで握手まで確かめ、引数を要するエンジンは引数を固定したラッパーを起動対象にする。
- [通信の余裕は遅れの分布の裾から決める](derive-network-margin-from-latency-tail.md) — 通信を挟む時計の余裕は運用ログで測った遅れの分布の裾から決め、1局で上限まで考える手数を掛けた時間切れの確率で分位点を選ぶ。

## 機械と長時間実行の運用

測定機で重い処理を始めるとき、数時間を超える処理を始めるとき、および機械を借りるときに読む。

- [長時間の生成は生成コミットを固定したworktreeで実行する](pin-generation-binary-to-worktree.md) — 数時間を超える生成や測定は、対象コミットを固定したworktreeのバイナリから実行する。
- [測定機で重い計算を始める前に進行中の測定を確認する](check-running-measurements-before-cpu-load.md) — CPUを多く使う処理の前に`pgrep -af '[m]inase (match run|spsa)|[m]atch_runner|[s]psa_runner'`で進行中の測定を確かめ、走っていればスレッド数（ビルドの並列数と検査内の探索スレッドの和、niceは数えない）を空きコア数以内に抑えるか終了を待ち、ONNX RuntimeのCPUの推論は`taskset`でコアを限り、GPUの時間を測る前は`nvidia-smi --query-compute-apps`でほかにGPUを使うプロセスがないことを確かめる。
- [判断を待つ前に借りた機械を止める](stop-rented-machines-before-waiting-for-a-decision.md) — 借りた機械の長い処理には正常終了でも異常終了でも機械を止める処理を連鎖させ、利用者の判断を仰ぐ前にはファイルを受け取って機械を止める。
- [機械を借りる前に現行のコードの全負荷の速さを測り直す](remeasure-generation-speed-with-current-code-before-renting.md) — 借りる機械の費用は、本番と同じコミットと同時実行数で短時間動かして全体の処理速度と常駐メモリを測ってから見積もり、最初の出力が見積もりから大きく外れたら報告して進め方を決める。
- [借りた機械の速さは、最初の1単位の所要時間で確かめる](check-rented-machine-speed-on-the-first-unit.md) — 借りた機械の最初の1単位の所要時間を同じ機種の実績と比べ、見積りの費用や期限に収まらない遅さなら、その単位を受け入れた後に止めて、機械を除外して借り直す。
- [借りた機械は、貸し手のAPIの認証が切れても止められるようにしておく](keep-a-way-to-stop-rented-machines-without-the-rental-api.md) — 借りた機械を貸し手のAPIの認証の有効期間より長く動かすときは、認証なしで機械を止める経路と成果物を回収する経路を先に用意し、認証が切れる見込みの時刻を利用者に伝える。
- [対局と並行する処理はメモリの上限を課したサービスで動かす](cap-memory-of-work-beside-a-running-match.md) — 持ち時間のある対局と並行する学習や診断は、対局中の空きメモリを`free`で確かめて`MemoryMax`と`MemorySwapMax=0`のサービスで動かし、学習は`--buckets`で上限に収め、収まらない診断は対局の後に回す。
- [転送の時間の上限は、固定の秒数にせず、ファイルの大きさと見込む速さから求める](derive-transfer-time-limits-from-size.md) — 転送の時間の上限は、バイト数を見込む最低の速さで割った時間に余裕を足して求め、送る処理と受け取る処理で同じ規則を使う。
- [測定のために止めたサービスは、trapに頼らず明示的に起動し直し、起動したことを確かめる](restart-stopped-services-explicitly-and-check-them.md) — Botなどを止めるスクリプトは、本体の成否を変数に受けてから明示的に起動し直して終了状態を返し、終了後に`docker ps`で動いていることを確かめる。
- [SSHで背景のジョブを起動するときは、背景化する並び全体の標準入出力を切り離す](detach-every-command-backgrounded-over-ssh.md) — 前処理を別の行に書いて背景化する1つのコマンドに3つのリダイレクトを付け、起動する関数はジョブの終了前に戻ることを実際の`bash`で試験する。
- [vast.aiの出品は、1回の照会に見つからなくても借りられないとは限らない](requery-vast-offers-before-treating-them-as-unavailable.md) — vast.aiの1回の照会に出品がないことを借りられない証拠とせず、指定の出品が見つからずに止まったスクリプトは同じ引数で起動し直し、出品の数や価格は数回の照会の和集合で比べる。

## 文書とリリース

調査メモや設計書で引用するとき、外部のデータを比較の基準に使うとき、およびリリース設定を変更するときに読む。

- [参照実装の手元の複製は未コミットの改変を確認してから引用する](verify-reference-checkout-is-pristine.md) — 参照実装を手元の複製から引用するときは`git status --short`で改変がないことを確かめ、改変があれば`git show <コミット>:<パス>`で当該コミットの内容を読む。
- [リリース設定は使い捨てのクローンで本番を実行して確かめる](rehearse-release-config-in-a-clone.md) — release.tomlを変更したら、リモートを外したクローンで`cargo release --execute`を走らせ、件名、タグ、変更履歴を確かめてから採用する。
- [比較に使う外部のデータは、置き場所の名前ではなく、記録した規模と照合値で同定する](identify-external-data-by-recorded-size-and-checksum.md) — 比較や照合の基準に外部のデータを使う前に、調査メモが記録した規模または照合値と突き合わせ、再取得に認証が要るデータは`data/`の下に置いてSHA-256を記録する。
- [文書の引用には版を固定した出所と元のライセンスを書く](cite-quotes-with-pinned-source-and-license.md) — 調査メモや設計書に第三者のコードや文章を逐語または訳して引用するときは、版を固定したURL、版、および元のライセンスを明示し、出所を示せない引用は要旨に改める。
