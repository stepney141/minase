//! B≥2のbucketによる一様シャッフル（一時ファイルの経路）の受け入れテスト。
//!
//! 期待値は設計書`docs/plans/out-of-core-shuffle.md`の「設計判断」「検証」と、
//! フェーズ2の仕様（一時ファイルの配置、読み戻しの経路、乱数と順列、学習器の変更）から導く。
//! B=1の経路（`Dataset`）を等価性の基準に使い、一時ファイルの経路の出力は写さない。

mod common;

use clap::Parser;
use common::{mnsd, training};
use minase::training::records::{Header, Origin, TeacherKind};
use minase_core::{Color, PieceCode, PieceKind, PositionBuilder, Square};
use minase_trainer::data::{
    BucketAssigner, Dataset, EpochReader, Error, Lookahead, Outcome, Sample, SpillRecord,
    SpillStore, floyd_sample, rao_sandelius_order,
};
use minase_trainer::nnue::data::{FeatureSet, Observations};
use std::{
    collections::BTreeSet,
    fs,
    num::NonZeroUsize,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};

static NEXT: AtomicU64 = AtomicU64::new(0);

/// テストごとの一時ディレクトリ。破棄時に中身ごと消す。
struct Temp(PathBuf);

impl Temp {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "spill-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        Self(root)
    }
    fn join(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const LAMBDA: f64 = 0.75;

fn lookahead() -> Option<Lookahead> {
    Some(Lookahead::new(0.9, 40).unwrap())
}

fn one() -> NonZeroUsize {
    NonZeroUsize::new(1).unwrap()
}

fn far() -> Instant {
    instant_anchor() + Duration::from_secs(3600)
}

#[expect(
    clippy::disallowed_methods,
    reason = "スピルの処理に指定する期限の起点を取る"
)]
fn instant_anchor() -> Instant {
    Instant::now()
}

/// 0..gamesの対局番号を持つ独立な局面を1局面1対局で並べたMNSD。
/// 検証分割はヘッダのシードと対局番号で決まるので、`independent`が区分を保つ。
fn records(seed: u64, network: [u8; 32], games: u32) -> Vec<u8> {
    let header = Header::new(
        minase_core::Rules::JCSA,
        "1".repeat(40),
        network,
        TeacherKind::AlphaBeta,
        200,
        seed,
    )
    .unwrap();
    let mut samples = Vec::new();
    for game in 0..games {
        let side = if game % 2 == 0 {
            Color::Black
        } else {
            Color::White
        };
        let mut builder = PositionBuilder::new(side);
        for (file, rank, color, kind) in [
            (4, 0, Color::Black, PieceKind::King),
            (7, 11, Color::White, PieceKind::King),
            ((game % 12) as u8, 3, Color::Black, PieceKind::Pawn),
            (
                ((game / 12 + 6) % 12) as u8,
                8,
                Color::White,
                PieceKind::Pawn,
            ),
            (((game + 3) % 12) as u8, 6, Color::Black, PieceKind::Rook),
        ] {
            builder
                .put(
                    Square::new(file, rank).unwrap(),
                    PieceCode::new(color, kind).unwrap(),
                )
                .unwrap();
        }
        let outcome = match (game % 3, side) {
            (0, _) => Outcome::Draw,
            (1, Color::Black) | (2, Color::White) => Outcome::Win,
            _ => Outcome::Loss,
        };
        samples.push(
            Sample::from_position(
                &builder.finish().unwrap(),
                ((game * 97) % 801) as i16 - 400,
                outcome,
                game,
                (game % 8) as u16,
                Origin::RandomSelfplay,
            )
            .unwrap(),
        );
    }
    mnsd::independent(header, &samples)
}

/// 入力ファイル群と一時ファイルの置き場所。
struct Data {
    temp: Temp,
    paths: Vec<PathBuf>,
    scratch: PathBuf,
}

impl Data {
    /// (ヘッダのシード, 重みの検査和, 対局数)ごとに1ファイルを書く。
    fn new(files: &[(u64, [u8; 32], u32)]) -> Self {
        Self::from_records(
            files
                .iter()
                .map(|&(seed, network, games)| records(seed, network, games)),
        )
    }

    fn from_records(files: impl IntoIterator<Item = Vec<u8>>) -> Self {
        let temp = Temp::new();
        let mut paths = Vec::new();
        for (i, bytes) in files.into_iter().enumerate() {
            let path = temp.join(&format!("records-{i}.bin"));
            fs::write(&path, bytes).unwrap();
            paths.push(path);
        }
        let scratch = temp.join("scratch");
        fs::create_dir(&scratch).unwrap();
        Self {
            temp,
            paths,
            scratch,
        }
    }
    /// 2つの教師の分類にまたがる2ファイル。
    fn two_files() -> Self {
        Self::new(&[(11, [2; 32], 150), (12, [3; 32], 140)])
    }
    fn dataset(&self) -> Dataset {
        Dataset::open(&self.paths, lookahead(), one())
            .unwrap()
            .with_lambda(LAMBDA)
            .unwrap()
    }
    fn store(&self, buckets: u32, bucket_positions: u64) -> SpillStore {
        SpillStore::create(
            &self.paths,
            lookahead(),
            one(),
            &self.scratch,
            buckets,
            bucket_positions,
        )
        .unwrap()
        .with_lambda(LAMBDA)
        .unwrap()
    }
    fn scratch_entries(&self) -> Vec<PathBuf> {
        fs::read_dir(&self.scratch)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect()
    }
}

/// 読み戻した局面の教師情報が、同じ通し番号のB=1の局面とビット単位で一致することを確かめる。
fn assert_same_as_dataset(dataset: &Dataset, record: &SpillRecord) {
    assert_eq!(record.sample, dataset.record(record.index).unwrap());
    assert_eq!(
        record.teacher_score.to_bits(),
        dataset.teacher_score(record.index).unwrap().to_bits(),
        "index {}",
        record.index
    );
    assert_eq!(
        record.teacher_class,
        dataset.teacher_class(record.index).unwrap()
    );
}

/// 訓練局面の通し番号をファイル順に集める。
fn file_order(store: &SpillStore) -> Vec<u64> {
    let mut indices = Vec::new();
    store
        .for_each_training(|record| {
            indices.push(record.index);
            Ok(())
        })
        .unwrap();
    indices
}

/// 読み手からbatch件ずつ全チャンクを取り出す。
fn drain(mut reader: EpochReader<'_>, batch: usize) -> Vec<Vec<SpillRecord>> {
    let mut chunks = Vec::new();
    while let Some(chunk) = reader.next_chunk(batch).unwrap() {
        chunks.push(chunk);
    }
    chunks
}

fn epoch_chunks(store: &SpillStore, seed: u64, epoch: u64, batch: usize) -> Vec<Vec<SpillRecord>> {
    drain(
        store
            .epoch(seed, epoch, far())
            .unwrap()
            .expect("the deadline is far away"),
        batch,
    )
}

/// 仕様の順列: ファイル順の訓練局面0..nをrao_sandelius_orderで並べ、通し番号へ写す。
fn expected_order(training: &[u64], buckets: u32, seed: u64, epoch: u64) -> Vec<u64> {
    rao_sandelius_order(training.len(), buckets, seed, epoch)
        .into_iter()
        .map(|i| training[i])
        .collect()
}

/// ファイル順の訓練局面に振られるbucketごとの局面数。
fn bucket_sizes(n: usize, buckets: u32, seed: u64, epoch: u64) -> Vec<u64> {
    let mut assigner = BucketAssigner::new(seed, epoch, buckets);
    let mut sizes = vec![0_u64; buckets as usize];
    for _ in 0..n {
        let bucket = assigner.next();
        assert!(bucket < buckets);
        sizes[bucket as usize] += 1;
    }
    sizes
}

/// 最後以外のチャンクが満杯で、チャンク数がceil(N / batch)であることを確かめる。
fn assert_chunk_shape(chunks: &[Vec<SpillRecord>], n: usize, batch: usize) {
    assert_eq!(chunks.len(), n.div_ceil(batch), "n={n}, batch={batch}");
    for chunk in &chunks[..chunks.len() - 1] {
        assert_eq!(chunk.len(), batch);
    }
    assert_eq!(chunks.last().unwrap().len(), n - batch * (chunks.len() - 1));
}

fn indices(chunks: &[Vec<SpillRecord>]) -> Vec<u64> {
    chunks.iter().flatten().map(|record| record.index).collect()
}

fn sha256_hex(indices: &[u64]) -> String {
    let bytes: Vec<u8> = indices
        .iter()
        .flat_map(|index| index.to_le_bytes())
        .collect();
    minase_trainer::nn::hex(&minase_trainer::nn::sha256(&bytes))
}

// ---- 検証2: 各訓練局面がちょうど1回ずつ、B=1と同じ教師情報で渡される ----

#[test]
fn spill_store_checks_bucket_count_without_starting_epoch() {
    let data = Data::new(&[(11, [2; 32], 1)]);
    let open = |buckets| SpillStore::create(&data.paths, None, one(), &data.scratch, buckets, 1);
    for buckets in [1, 4097] {
        assert!(
            matches!(open(buckets), Err(Error::Invalid(_))),
            "B={buckets}"
        );
    }
    for buckets in [2, 4096] {
        let store = open(buckets).unwrap_or_else(|error| panic!("B={buckets}: {error}"));
        let [directory]: [PathBuf; 1] = data.scratch_entries().try_into().unwrap();
        assert!(!directory.join("epoch").exists(), "B={buckets}");
        assert_eq!(store.training_count(), 1);
    }
}

#[test]
fn epochs_preserve_records_across_bucket_and_batch_boundaries() {
    let small = Data::new(&[(11, [2; 32], 4)]);
    let sparse = Data::new(&[(11, [2; 32], 3)]);
    // B=3 straddles a batch of 3; B=5 has empty and singleton buckets.
    for (data, n, buckets, seed, epoch, batch, leading_sizes) in [
        (&small, 4, 3, 7, 0, 3, &[1, 1, 2][..]),
        (&sparse, 3, 5, 3, 0, 2, &[]),
    ] {
        let dataset = data.dataset();
        let training = dataset.training_indices();
        assert_eq!(training.len(), n);
        let store = data.store(buckets, n as u64);
        assert_eq!(file_order(&store), training);
        let sizes = bucket_sizes(n, buckets, seed, epoch);
        if !leading_sizes.is_empty() {
            assert_eq!(sizes, leading_sizes);
        } else {
            assert!(sizes.contains(&0));
            assert!(sizes.contains(&1));
        }
        let chunks = epoch_chunks(&store, seed, epoch, batch);
        assert_chunk_shape(&chunks, n, batch);
        let presented = indices(&chunks);
        assert_eq!(presented, expected_order(training, buckets, seed, epoch));
        let mut sorted = presented;
        sorted.sort_unstable();
        assert_eq!(sorted, training);
        for record in chunks.iter().flatten() {
            assert_same_as_dataset(&dataset, record);
        }
    }
}

fn paired_records(seed: u64, network: u8, validation_game: u32, scores: [i16; 2]) -> Vec<u8> {
    use minase::training::records::{
        Entry, Exclusion, GameRecord, Outcome as GameOutcome, Policy, Value,
    };
    use minase_core::{Game, GameResult, Position, Rules, WinReason};

    let header = Header::new(
        minase_core::Rules::JCSA,
        "1".repeat(40),
        [network; 32],
        TeacherKind::AlphaBeta,
        200,
        seed,
    )
    .unwrap();
    let game = Game::from_position(Rules::JCSA, Position::initial());
    let mv = minase::training::records::sorted_legal_moves(&game).unwrap()[0];
    let side = game.position().side_to_move();
    // 訓練対局0〜3は、先頭の手番側から見て1敗3勝にする。
    let games = [0, 1, 2, 3, validation_game]
        .into_iter()
        .map(|number| {
            GameRecord::new(
                number,
                Origin::RandomSelfplay,
                GameOutcome::Game(GameResult::Win {
                    winner: if number == 0 { side.opposite() } else { side },
                    reason: WinReason::Resignation,
                }),
                0,
                game.position().clone(),
                [(Some(mv), scores[0]), (None, scores[1])]
                    .into_iter()
                    .map(|(mv, score)| {
                        Entry::new(
                            mv,
                            Value::AlphaBeta(score),
                            Exclusion::None,
                            Policy::None,
                            None,
                        )
                        .unwrap()
                    })
                    .collect(),
            )
            .unwrap()
        })
        .collect::<Vec<_>>();
    mnsd::bytes(header, &games)
}

#[test]
fn spill_store_matches_the_in_memory_dataset_bit_for_bit() {
    // シード11の対局4とシード22の対局6は検証集合に入る。
    let data = Data::from_records([
        paired_records(11, 2, 4, [1000, -2000]),
        paired_records(22, 3, 6, [500, -1000]),
    ]);
    let dataset = data.dataset();
    let store = data.store(3, 1_000);
    let training = dataset.training_indices();
    let validation = dataset.validation_indices();
    assert_eq!(training.len(), 16);
    assert_eq!(validation.len(), 4);

    // 次の手の負の探索値は、先頭局面の手番の視点に直すと正になる。
    let assert_scores = |record: &SpillRecord| {
        let expected = [
            [(1000, 2000.0_f32), (-2000, -2000.0_f32)],
            [(500, 1000.0_f32), (-1000, -1000.0_f32)],
        ];
        let (source, teacher) =
            expected[record.teacher_class as usize][usize::from(record.sample.ply())];
        assert_eq!(
            (record.sample.score(), record.teacher_score.to_bits()),
            (source, teacher.to_bits()),
            "record {}",
            record.index
        );
    };

    assert_eq!(store.training_count(), training.len() as u64);
    assert_eq!(store.validation_count(), validation.len() as u64);
    assert_eq!(store.record_count(), dataset.record_count());
    assert_eq!(store.buckets(), 3);
    assert_eq!(store.bucket_positions(), 1_000);
    assert_eq!(
        store.paths().collect::<Vec<_>>(),
        dataset.paths().collect::<Vec<_>>()
    );
    assert!(store.headers().eq(dataset.headers()));
    assert_eq!(store.teacher_classes(), dataset.teacher_classes());
    assert_eq!(store.teacher_classes().len(), 2);
    assert_eq!(store.teacher_lambdas(), dataset.teacher_lambdas());
    assert_eq!(store.training_indices_sha256(), sha256_hex(training));
    assert_eq!(store.validation_indices_sha256(), sha256_hex(validation));

    let mut seen = Vec::new();
    store
        .for_each_training(|record| {
            assert_scores(&record);
            assert_same_as_dataset(&dataset, &record);
            seen.push(record.index);
            Ok(())
        })
        .unwrap();
    assert_eq!(seen, training);

    let chunk = 3;
    let chunks = store
        .validation_chunks(chunk)
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_chunk_shape(&chunks, validation.len(), chunk);
    assert_eq!(indices(&chunks), validation);
    for record in chunks.iter().flatten() {
        assert_scores(record);
        assert_same_as_dataset(&dataset, record);
    }
    let seen: BTreeSet<_> = seen.into_iter().collect();
    let validated: BTreeSet<_> = validation.iter().copied().collect();
    assert!(seen.is_disjoint(&validated));
    assert!(seen.union(&validated).copied().eq(0..store.record_count()));

    let spilled = store.estimate_teacher_cp_per_logit().unwrap();
    let memory = dataset.estimate_teacher_cp_per_logit().unwrap();
    assert_eq!(spilled.len(), 2);
    assert_eq!(memory.len(), 2);
    assert_ne!(
        memory[0].unwrap().value.to_bits(),
        memory[1].unwrap().value.to_bits(),
        "the two teacher classes must have distinct reference scales"
    );
    for (left, right) in spilled.iter().zip(&memory) {
        let left = left.expect("λ > 0 estimates every class");
        let right = right.unwrap();
        assert_eq!(left.value.to_bits(), right.value.to_bits());
        assert_eq!(
            (left.at_search_bound, right.at_search_bound),
            (false, false)
        );
    }

    {
        let feature_set = FeatureSet::A;
        let memory = Observations::compute(&dataset, feature_set).unwrap();
        let spilled = Observations::from_positions(
            store.training_records().map(|record| {
                Ok::<_, minase_trainer::nnue::data::Error>(record?.sample.to_position()?)
            }),
            feature_set,
        )
        .unwrap();
        assert_eq!(spilled.canonical_counts(), memory.canonical_counts());
        assert_eq!(spilled.input_counts(), memory.input_counts());
    }
}

// ---- 検証3: 順列の一様性と再現性 ----

/// 0..5の順列をLehmer符号で0..120へ写す。
fn rank(permutation: &[usize]) -> usize {
    let mut rank = 0;
    for (i, &value) in permutation.iter().enumerate() {
        let smaller = permutation[i + 1..].iter().filter(|&&v| v < value).count();
        rank = rank * (permutation.len() - i) + smaller;
    }
    rank
}

#[test]
fn rao_sandelius_order_is_uniform_over_the_120_permutations_of_five() {
    const TRIALS: u64 = 1_200_000;
    let mut counts = [0_u64; 120];
    for epoch in 0..TRIALS {
        let order = rao_sandelius_order(5, 3, 20_261_016, epoch);
        let mut sorted = order.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, [0, 1, 2, 3, 4], "epoch {epoch}");
        counts[rank(&order)] += 1;
    }
    let expected = TRIALS as f64 / 120.0;
    let chi_square: f64 = counts
        .iter()
        .map(|&count| (count as f64 - expected).powi(2) / expected)
        .sum();
    assert!(counts.iter().all(|&count| count > 0));
    // 自由度119、有意水準0.001の臨界値。
    assert!(chi_square < 173.6, "chi-square {chi_square}");
}

#[test]
fn bucket_assigner_draws_each_bucket_uniformly() {
    const DRAWS: u64 = 700_000;
    let mut assigner = BucketAssigner::new(5, 9, 7);
    let mut counts = [0_u64; 7];
    for _ in 0..DRAWS {
        counts[assigner.next() as usize] += 1;
    }
    let expected = DRAWS as f64 / 7.0;
    let chi_square: f64 = counts
        .iter()
        .map(|&count| (count as f64 - expected).powi(2) / expected)
        .sum();
    // 自由度6、有意水準0.001の臨界値。
    assert!(chi_square < 22.46, "chi-square {chi_square}: {counts:?}");
}

// ---- 検証用の標本: Floydの方法 ----

#[test]
fn floyd_sample_chooses_every_subset_uniformly() {
    const TRIALS: u64 = 200_000;
    // 0..5から2個を選ぶ10通りの部分集合。
    let mut counts = std::collections::BTreeMap::new();
    for seed in 0..TRIALS {
        *counts
            .entry(floyd_sample(5, 2, seed).unwrap())
            .or_insert(0_u64) += 1;
    }
    assert_eq!(counts.len(), 10);
    let expected = TRIALS as f64 / 10.0;
    let chi_square: f64 = counts
        .values()
        .map(|&count| (count as f64 - expected).powi(2) / expected)
        .sum();
    // 自由度9、有意水準0.001の臨界値。
    assert!(chi_square < 27.88, "chi-square {chi_square}");
}

#[test]
fn validation_sample_reads_the_floyd_selection_in_ascending_order() {
    let data = Data::two_files();
    let dataset = data.dataset();
    let store = data.store(3, 1_000);
    let validation = dataset.validation_indices();
    let v = validation.len();
    assert!(v > 4);
    let records = store.validation_sample(4, 5).unwrap();
    let expected: Vec<_> = floyd_sample(v as u64, 4, 5)
        .unwrap()
        .into_iter()
        .map(|i| validation[i as usize])
        .collect();
    assert!(records.iter().map(|r| r.index).eq(expected));
    for record in &records {
        assert_same_as_dataset(&dataset, record);
    }
    // 検証局面の数を超える要求は全検証局面を昇順に返す。
    let all = store.validation_sample(v + 10, 5).unwrap();
    assert_eq!(all.iter().map(|r| r.index).collect::<Vec<_>>(), validation);
}

// ---- 検証4: 上限超過、切断、後始末 ----

#[test]
fn epoch_overflow_reports_the_lowest_bucket_and_cleans_up() {
    let data = Data::new(&[(11, [2; 32], 150)]);
    let n = data.dataset().training_indices().len();
    assert_eq!(n, 141);
    assert_eq!(bucket_sizes(n, 3, 1, 1), [48, 53, 40]);

    // At limit 47, buckets 0 and 1 overflow; 1 is bigger but must not be reported.
    // At limit 52, only bucket 1 overflows.
    for (limit, expected_bucket, expected_positions) in [(47, 0, 48), (52, 1, 53)] {
        let store = data.store(3, limit);
        let directory = store.directory().to_path_buf();
        let result = store.epoch(1, 1, far());
        assert!(result.is_err(), "expected overflow for limit {limit}");
        let error = result.err().unwrap();
        let Error::BucketOverflow {
            bucket,
            positions,
            limit: reported_limit,
            buckets,
        } = &error
        else {
            panic!("expected BucketOverflow for limit {limit}, got {error:?}");
        };
        assert_eq!(
            (*bucket, *positions, *reported_limit, *buckets),
            (expected_bucket, expected_positions, limit, 3),
            "limit {limit}"
        );
        let message = error.to_string();
        let words = message
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|word| !word.is_empty())
            .collect::<Vec<_>>();
        for (label, value) in [
            ("bucket", u64::from(expected_bucket)),
            ("positions", expected_positions),
            ("limit", limit),
            ("B", 3),
        ] {
            let value = value.to_string();
            assert!(
                words
                    .windows(2)
                    .any(|pair| pair == [label, &value] || pair == [&value, label]),
                "limit {limit}: missing {label}={value} in {message:?}"
            );
        }
        drop(store);
        assert!(
            !directory.exists(),
            "limit {limit}: {}",
            directory.display()
        );
        assert!(data.scratch.is_dir(), "limit {limit}");
        assert_eq!(
            data.scratch_entries(),
            Vec::<PathBuf>::new(),
            "limit {limit}"
        );
    }
}

/// 一時ファイルを末尾からcutバイト切り詰める。
fn truncate(path: &Path, cut: u64) {
    let file = fs::OpenOptions::new().write(true).open(path).unwrap();
    let len = file.metadata().unwrap().len();
    assert!(len > cut, "{}", path.display());
    file.set_len(len - cut).unwrap();
}

fn assert_spill_error<T: std::fmt::Debug>(result: Result<T, Error>, path: &Path) {
    match result {
        Err(Error::Spill { path: reported, .. }) => assert_eq!(reported, path),
        other => panic!("expected Spill for {}, got {other:?}", path.display()),
    }
}

/// エポックの開始から全チャンクの読み出しまでを1つの結果にする。
fn read_whole_epoch(store: &SpillStore) -> Result<usize, Error> {
    let mut reader = store.epoch(2, 0, far())?.expect("the deadline is far away");
    let mut count = 0;
    while let Some(chunk) = reader.next_chunk(16)? {
        count += chunk.len();
    }
    Ok(count)
}

const CUTS: [u64; 2] = [minase_trainer::data::spill::RECORD_LEN as u64, 1];

#[test]
fn truncated_training_spill_is_detected_before_a_short_epoch() {
    for cut in CUTS {
        let data = Data::new(&[(11, [2; 32], 60)]);
        let store = data.store(3, 1_000);
        let path = store.directory().join("train-0.bin");
        truncate(&path, cut);
        assert_spill_error(read_whole_epoch(&store), &path);
        let directory = store.directory().to_path_buf();
        drop(store);
        assert!(!directory.exists(), "cut={cut}");
    }
}

#[test]
fn truncated_validation_spill_is_detected() {
    for cut in CUTS {
        let data = Data::two_files();
        let store = data.store(3, 1_000);
        let path = store.directory().join("validation-0.bin");
        truncate(&path, cut);
        let v = store.validation_count() as usize;
        assert_spill_error(store.validation_sample(v, 1), &path);
    }
}

#[test]
fn run_directory_layout_and_its_removal_on_drop() {
    let data = Data::new(&[(11, [2; 32], 60)]);
    let dataset = data.dataset();
    let first = data.store(3, 1_000);
    let second = data.store(3, 1_000);
    assert_ne!(first.directory(), second.directory());
    for store in [&first, &second] {
        let directory = store.directory();
        assert_eq!(directory.parent().unwrap(), data.scratch);
        let name = directory.file_name().unwrap().to_str().unwrap();
        let parts: Vec<_> = name.split('-').collect();
        assert_eq!(parts.len(), 4, "{name}");
        assert_eq!(parts[0], "nnue");
        assert!(parts[1].parse::<u64>().is_ok(), "{name}");
        assert_eq!(parts[2], std::process::id().to_string());
        assert!(parts[3].parse::<u64>().is_ok(), "{name}");
        // 仕様はpidを10進で書くとだけ定めるので、末尾の改行は許す。
        assert_eq!(
            fs::read_to_string(directory.join("lock"))
                .unwrap()
                .trim_end_matches('\n'),
            std::process::id().to_string()
        );
        let record = minase_trainer::data::spill::RECORD_LEN as u64;
        assert_eq!(record, 138);
        let length = |name: &str| fs::metadata(directory.join(name)).unwrap().len();
        assert_eq!(
            length("train-0.bin"),
            dataset.training_indices().len() as u64 * record
        );
        assert_eq!(
            length("validation-0.bin"),
            dataset.validation_indices().len() as u64 * record
        );
    }
    let directories = [
        first.directory().to_path_buf(),
        second.directory().to_path_buf(),
    ];
    epoch_chunks(&first, 1, 0, 8);
    drop(first);
    assert!(!directories[0].exists());
    assert!(directories[1].exists());
    drop(second);
    assert!(!directories[1].exists());
    assert!(data.scratch.is_dir());
    assert!(data.scratch_entries().is_empty());
}

// ---- 検証5（ストアの範囲）: 振り分けの途中の中断 ----

#[test]
fn expired_deadline_abandons_the_distribution_and_a_later_epoch_restarts_it() {
    let data = Data::two_files();
    let store = data.store(3, 1_000);
    let training = file_order(&store);
    let past = instant_anchor()
        .checked_sub(Duration::from_secs(1))
        .unwrap();
    for epoch in [0, 4] {
        assert!(
            store.epoch(9, epoch, past).unwrap().is_none(),
            "epoch {epoch}: an expired deadline must not yield a reader"
        );
        let chunks = epoch_chunks(&store, 9, epoch, 50);
        assert_chunk_shape(&chunks, training.len(), 50);
        assert_eq!(indices(&chunks), expected_order(&training, 3, 9, epoch));
    }
}

// ---- 検証4と5（学習コマンド）----

#[derive(Parser)]
struct TrainArguments {
    #[command(flatten)]
    args: minase_trainer::nnue::train::Args,
}

/// `nnue train`を`--device cpu`の小さな学習として準備する。
struct Training {
    data: Data,
}

impl Training {
    fn new() -> Self {
        // 320対局のうちseed=11の検証対局を除いた訓練局面を33件ずつのバッチに分ける。
        let data = Data::new(&[(11, [2; 32], 320)]);
        Self { data }
    }
    fn path(&self, name: &str) -> String {
        self.data.temp.join(name).to_str().unwrap().to_owned()
    }
    fn args(&self, output: &str, extra: &[&str]) -> minase_trainer::nnue::train::Args {
        let fixed = [
            "minase-trainer".to_owned(),
            "--rules".into(),
            "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard".into(),
            "--data".into(),
            self.data.paths[0].to_str().unwrap().into(),
            "--output-dir".into(),
            self.path(output),
            "--teacher-cp-per-logit".into(),
            "1072.65".into(),
            "--lambda".into(),
            "0.75".into(),
            "--device".into(),
            "cpu".into(),
            "--batch".into(),
            "33".into(),
            "--batches-per-superbatch".into(),
            "5".into(),
            "--validation-superbatches".into(),
            "1".into(),
            "--lr-schedule".into(),
            "cosine:3:0.1".into(),
            "--validation-sample".into(),
            "24".into(),
            "--lookahead-gamma".into(),
            "0.9".into(),
            "--lookahead-plies".into(),
            "40".into(),
        ];
        let threads = if extra.contains(&"--threads") {
            vec![]
        } else {
            vec!["--threads".to_owned(), "2".to_owned()]
        };
        let values = fixed
            .into_iter()
            .chain(threads)
            .chain(extra.iter().map(|value| (*value).to_owned()));
        TrainArguments::try_parse_from(values).unwrap().args
    }
    fn scratch(&self) -> String {
        self.data.scratch.to_str().unwrap().to_owned()
    }
}

fn find_source<'a, E: std::error::Error + 'static>(
    mut error: &'a (dyn std::error::Error + 'static),
) -> Option<&'a E> {
    loop {
        if let Some(found) = error.downcast_ref::<E>() {
            return Some(found);
        }
        error = error.source()?;
    }
}

#[test]
fn cpu_spill_training_resumed_mid_epoch_matches_the_uninterrupted_run() {
    let training = Training::new();
    let scratch = training.scratch();
    let other_scratch = training.path("other-scratch");
    fs::create_dir(&other_scratch).unwrap();
    let buckets = [
        "--buckets",
        "3",
        "--bucket-positions",
        "1000",
        "--scratch-dir",
        &scratch,
    ];
    let mut continuous = buckets.to_vec();
    continuous.extend(["--superbatches", "2"]);
    minase_trainer::nnue::layerstack::trainer::run(training.args("continuous", &continuous))
        .unwrap();

    let mut first = buckets.to_vec();
    first.extend(["--superbatches", "1"]);
    minase_trainer::nnue::layerstack::trainer::run(training.args("resumed", &first)).unwrap();
    assert_eq!(
        training::logs(&training.data.temp.join("resumed"))
            .iter()
            .map(|row| row["superbatch"].as_u64().unwrap())
            .collect::<Vec<_>>(),
        [0, 1]
    );
    // 順列を変えない容量と作業ディレクトリは再開時に変えてよい。
    let resumed_dir = training.path("resumed");
    minase_trainer::nnue::layerstack::trainer::run(training.args(
        "resumed",
        &[
            "--buckets",
            "3",
            "--bucket-positions",
            "2000",
            "--scratch-dir",
            &other_scratch,
            "--superbatches",
            "2",
            "--threads",
            "3",
            "--resume",
            &resumed_dir,
        ],
    ))
    .unwrap();

    let left = training.data.temp.join("continuous");
    let right = training.data.temp.join("resumed");
    let a = minase_trainer::nnue::layerstack::Checkpoint::read(left.join("latest.npz")).unwrap();
    let b = minase_trainer::nnue::layerstack::Checkpoint::read(right.join("latest.npz")).unwrap();
    assert_eq!(a.parameters, b.parameters);
    assert_eq!(a.optimizer, b.optimizer);
    assert_eq!(
        fs::read(left.join("nnue.bin")).unwrap(),
        fs::read(right.join("nnue.bin")).unwrap()
    );
    let continuous_log = training::logs(&left);
    let resumed_log = training::logs(&right);
    assert_eq!(
        continuous_log
            .iter()
            .map(|row| row["superbatch"].as_u64().unwrap())
            .collect::<Vec<_>>(),
        [0, 1, 2]
    );
    assert_eq!(continuous_log.len(), resumed_log.len());
    for (a, b) in continuous_log.iter().zip(&resumed_log) {
        for key in ["superbatch", "steps", "total_steps"] {
            assert_eq!(a[key], b[key], "{key}");
        }
        for key in ["train_loss", "validation_loss"] {
            assert_eq!(
                a[key].as_f64().map(f64::to_bits),
                b[key].as_f64().map(f64::to_bits),
                "{key}"
            );
        }
    }
    // 1 superbatchは指定した5更新であり、教師の量に依存しない。
    let steps = 5;
    assert_eq!(continuous_log[1]["steps"].as_u64().unwrap(), steps);
    assert_eq!(
        continuous_log[2]["total_steps"].as_u64().unwrap(),
        2 * steps
    );

    let config = training::document(right.join("config.json"));
    assert_eq!(config["settings"]["buckets"], 3);
    assert!(config["settings"].get("bucket_positions").is_none());
    assert!(config["settings"].get("scratch_dir").is_none());
    assert_eq!(config["resumes"].as_array().unwrap().len(), 1);
    assert_eq!(config["resumes"][0]["completed_superbatches"], 1);
    assert_eq!(config["resumes"][0]["bucket_positions"], 2000);
    assert_eq!(config["resumes"][0]["scratch_dir"], other_scratch.as_str());

    // 正常終了した学習は作業ディレクトリを残さない。
    assert!(training.data.scratch_entries().is_empty());
    assert_eq!(fs::read_dir(&other_scratch).unwrap().count(), 0);
}

#[test]
fn missing_or_non_directory_scratch_dir_fails_before_training() {
    let training = Training::new();
    let file = training.path("not-a-directory");
    fs::write(&file, b"").unwrap();
    for (i, scratch) in [training.path("missing"), file].into_iter().enumerate() {
        let output = format!("output-{i}");
        let result = minase_trainer::nnue::layerstack::trainer::run(training.args(
            &output,
            &[
                "--buckets",
                "3",
                "--bucket-positions",
                "1000",
                "--scratch-dir",
                &scratch,
                "--superbatches",
                "1",
            ],
        ));
        assert!(result.is_err(), "{scratch}");
        let output = training.data.temp.join(&output);
        assert!(!output.join("latest.npz").exists());
        assert!(!output.join("training.jsonl").exists());
    }
    assert!(!training.data.temp.join("missing").exists());
}

#[test]
fn training_removes_its_run_directory_after_a_bucket_overflow() {
    let training = Training::new();
    let scratch = training.scratch();
    let error = minase_trainer::nnue::layerstack::trainer::run(training.args(
        "output",
        &[
            "--buckets",
            "3",
            "--bucket-positions",
            "1",
            "--scratch-dir",
            &scratch,
            "--superbatches",
            "1",
        ],
    ))
    .expect_err("one position per bucket cannot hold the training set");
    assert!(
        matches!(
            find_source::<Error>(error.as_ref()),
            Some(Error::BucketOverflow {
                limit: 1,
                buckets: 3,
                ..
            })
        ),
        "{error}"
    );
    assert!(training.data.scratch_entries().is_empty());
    assert!(training.data.scratch.is_dir());
}
