//! Fit additive piece-square corrections to recorded self-play results with logistic regression.
//!
//! We fit owner-relative rank and file effects jointly after calibrating the base engine's
//! integer scores. Games have equal weight. Validation games are reserved for measuring loss
//! on the serialized networks. A separate split selects the prior standard deviation before
//! rounding. A second output replaces just the unpromoted dragon horse's increments with their
//! occupancy-weighted mean. No trained weights or game records are embedded in this command.
//!
//! # Reading `summary.json`
//!
//! `base`, `data` (in command-line order) and `outputs` identify the byte streams by SHA-256.
//! `outcomes` counts all input games by termination category, including adjudications. In
//! contrast, `games` and `positions` count only selected games and positions in each split.
//! `calibration.cp_per_logit` contains one scale for each 20-ply band from 60–79 to
//! 140–159 plies. Divide the side-to-move score by the scale and add that side's
//! `calibration.side_intercept` to get the predicted logit.
//!
//! A game's loss is the mean binary cross-entropy over its selected positions. The target
//! for a draw is 0.5. For prior standard deviation τ in engine points, fitting minimizes the
//! sum of training game losses plus the sum of squared rank and file coefficients divided
//! by 2τ². Reported losses are means over games, without the penalty. `tau_losses` and
//! `tau_selection_base_loss` use the selection split before rounding. `decision` measures
//! the base and both reloaded integer networks on a third split.
//!
//! Each row of `rank_coefficients` and `file_coefficients` corresponds to one entry of
//! `kinds`. Add the two coefficients to get the table increment in points. In a direct
//! network only the midgame table changes, so its contribution to the score decreases as
//! pieces leave the board. LayerStack uses the full increment. Ranks start at the owner's
//! back rank and share the final bin from the seventh rank onwards. Files use distance
//! from the two central files. `horse.counts` lists the squares from the owner's first file
//! to the twelfth, back rank first in each file. `horse.mean` is an increment in *integer table
//! units*: 8 per point for direct networks, `fv_scale` per point for LayerStack. Round
//! each increment before averaging, rounding ties to even in both steps.

mod error;
mod input;
mod regression;
mod solver;
mod table;

pub use error::Error;
type Result<T> = std::result::Result<T, Error>;

use crate::nn::{hex, sha256};
use input::{Dataset, Game};
use minase::eval::{features::FEATURE_COUNT, nnue::Network};
use regression::{Calibration, calibrate, fit_rows, mean_loss};
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    fs,
    io::Write,
    path::{Path, PathBuf},
};
use table::{HorseCounts, KINDS, Layout, PARAMETERS, RANK_PARAMETERS, by_square};

#[derive(Clone, Copy)]
struct Tau {
    spread: f64,
    precision: f64,
}

impl std::str::FromStr for Tau {
    type Err = Error;
    fn from_str(s: &str) -> Result<Self> {
        let spread = s.parse::<f64>()?;
        let precision = (1.0 / spread) / spread;
        if spread <= 0.0 || !precision.is_finite() || precision <= 0.0 {
            return Err(Error::InvalidTau(spread));
        }
        Ok(Self { spread, precision })
    }
}

/// Inputs to a reproducible game-outcome regression on one A network.
#[derive(clap::Args)]
pub struct Args {
    /// 補正前の重み（DSA1またはA型LayerStack）。
    #[arg(long)]
    base: PathBuf,
    /// 同じ条件で生成した乱数開始の自己対局教師（MNSD版3、指定順）。
    #[arg(long,required=true,num_args=1..)]
    data: Vec<PathBuf>,
    /// 正規事前分布の標準偏差の候補（点、正の有限値、重複不可）。
    #[arg(long,required=true,num_args=1..,allow_negative_numbers=true)]
    tau: Vec<Tau>,
    /// 局面抽出と訓練・正則化選択の分割に使う乱数の種。
    #[arg(long)]
    seed: u64,
    /// 新しく作るディレクトリ。親は存在し、出力先は存在しないこと。
    #[arg(long)]
    output_dir: PathBuf,
    /// 訓練用の棋譜の20〜96手後、4手ごとに両軍の未成の龍馬の位置を数える。
    #[arg(
        long,
        required_unless_present = "horse_counts",
        conflicts_with = "horse_counts"
    )]
    horse_from_training: bool,
    /// 未成の龍馬の度数144個のJSON配列。持ち主の1筋最下段から筋ごとに並べる。
    #[arg(long)]
    horse_counts: Option<PathBuf>,
}

fn unique_taus(taus: &[Tau]) -> Result<()> {
    for (i, tau) in taus.iter().enumerate() {
        if taus[..i].iter().any(|t| t.spread == tau.spread) {
            return Err(Error::DuplicateTau(tau.spread));
        }
    }
    Ok(())
}

fn parse_counts(bytes: &[u8]) -> Result<HorseCounts> {
    let cells: Vec<u64> = serde_json::from_slice(bytes)?;
    HorseCounts::new(
        cells
            .try_into()
            .map_err(|v: Vec<u64>| Error::Counts(v.len()))?,
    )
}

// min_by は同値なら先に指定した候補を採る。
fn best_index(losses: &[f64]) -> Result<usize> {
    losses
        .iter()
        .enumerate()
        .min_by(|a, b| a.1.total_cmp(b.1))
        .map(|(i, _)| i)
        .ok_or(Error::MissingTau)
}

fn layout(net: &Network) -> Result<Layout> {
    match net {
        Network::Direct(_) => Ok(Layout::Direct),
        Network::LayerStack(n) => Ok(Layout::LayerStack(n.fv_scale())),
        Network::Simple(_) => Err(Error::UnsupportedNetwork),
    }
}

fn check_output(path: &Path) -> std::io::Result<()> {
    use std::io::{Error as IoError, ErrorKind};
    let parent = path.parent().ok_or(ErrorKind::InvalidInput)?;
    if !parent.as_os_str().is_empty() && !fs::metadata(parent)?.is_dir() {
        return Err(ErrorKind::NotADirectory.into());
    }
    match fs::symlink_metadata(path) {
        Ok(_) => Err(IoError::from(ErrorKind::AlreadyExists)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

// 集計が存在するのは重み2本を正常に保存し終えたときだけ。
fn write_outputs(dir: &Path, fitted: &[u8], mean: &[u8], summary: &[u8]) -> Result<()> {
    fs::create_dir(dir).map_err(|e| Error::Output(dir.into(), e))?;
    for (name, content) in [
        ("fitted.bin", fitted),
        ("mean-horse.bin", mean),
        ("summary.json", summary),
    ] {
        let path = dir.join(name);
        fs::File::create_new(&path)
            .and_then(|mut f| f.write_all(content))
            .map_err(|e| Error::Output(path, e))?;
    }
    Ok(())
}

fn checksum(raw: &[u8]) -> String {
    hex(&sha256(raw))
}

// 呼び出し元が検査和の計算や重みの複製に使うのは、復号したのと同じバイト列。
fn read<T>(path: &Path, decode: impl FnOnce(&[u8]) -> Result<T>) -> Result<(T, Vec<u8>)> {
    fs::read(path)
        .map_err(Error::Io)
        .and_then(|raw| Ok((decode(&raw)?, raw)))
        .map_err(|e| Error::Input(path.into(), Box::new(e)))
}

fn read_inputs(args: &Args, net: &Network, kind: Layout) -> Result<(Dataset, Vec<Value>)> {
    let mut paths = HashSet::new();
    let mut dataset = Dataset::default();
    let mut files = Vec::new();
    for path in &args.data {
        let path = path
            .canonicalize()
            .map_err(|e| Error::Input(path.clone(), Box::new(e.into())))?;
        if !paths.insert(path.clone()) {
            return Err(Error::DuplicatePath(path));
        }
        let (header, raw) = read(&path, |raw| {
            dataset.ingest(raw, args.seed, kind, |position| Ok(net.evaluate(position)?))
        })?;
        files.push(json!({"sha256":checksum(&raw),"header":header}));
    }
    dataset.require_splits()?;
    Ok((dataset, files))
}

fn apply(
    base: &[u8],
    delta: &[i32; FEATURE_COUNT],
    games: &[Game],
    c: &Calibration,
) -> Result<(Vec<u8>, f64)> {
    let net = match Network::decode(base)? {
        Network::Direct(n) => Network::Direct(n.with_midgame_deltas(delta)?),
        Network::LayerStack(n) => Network::LayerStack(n.with_psqt_deltas(delta)?),
        Network::Simple(_) => return Err(Error::UnsupportedNetwork),
    };
    let bytes = net.encode();
    let decoded = Network::decode(&bytes)?;
    let loss = mean_loss(games, c, |p| {
        Ok(f64::from(decoded.evaluate(&p.sample.to_position()?)?))
    })?;
    Ok((bytes, loss))
}

/// Writes both corrected networks and their summary to a new directory.
///
/// The output files are `fitted.bin`, `mean-horse.bin` and `summary.json`. Preserving the order of
/// teacher files and prior candidates is necessary to reproduce floating-point reductions and ties.
///
/// # Errors
///
/// Returns an error for incompatible, repeated or insufficient data, invalid options, numerical
/// failures, unrepresentable corrections or I/O failures. Existing output directories are rejected.
/// File access and decoding errors name the offending input. A write failure can leave partial
/// files. Only use outputs after the command succeeds.
pub fn run(args: Args) -> Result<()> {
    unique_taus(&args.tau)?;
    check_output(&args.output_dir).map_err(|e| Error::Output(args.output_dir.clone(), e))?;
    let external = args
        .horse_counts
        .as_ref()
        .map(|path| -> Result<_> {
            let (counts, raw) = read(path, parse_counts)?;
            Ok((counts, json!({"sha256":checksum(&raw)})))
        })
        .transpose()?;
    let ((kind, net), base) = read(&args.base, |raw| {
        let net = Network::decode(raw)?;
        Ok((layout(&net)?, net))
    })?;
    let (dataset, files) = read_inputs(&args, &net, kind)?;
    let (horse, source) = match external {
        Some(pair) => pair,
        None => {
            debug_assert!(args.horse_from_training);
            (HorseCounts::new(dataset.horses)?, json!("training"))
        }
    };
    let counts = |f: fn(&[Game]) -> usize| {
        json!({
            "training":f(&dataset.training),"tau_selection":f(&dataset.selection),"decision":f(&dataset.decision)
        })
    };
    let games = counts(<[Game]>::len);
    let positions = counts(|groups| groups.iter().map(|g| g.len()).sum());

    let c = calibrate(&dataset.training)?;
    let rows = fit_rows(dataset.training, &c);
    let mut fits = Vec::new();
    let mut losses = Vec::new();
    let mut tau_losses = Vec::new();
    for tau in &args.tau {
        let theta = solver::newton(&rows, PARAMETERS, tau.precision, "correction")?;
        let loss = mean_loss(&dataset.selection, &c, |p| {
            Ok(f64::from(p.evaluation) + p.features.correction(&theta))
        })?;
        fits.push(theta);
        losses.push(loss);
        tau_losses.push(json!({"tau":tau.spread,"loss":loss}));
    }
    drop(rows);
    let pick = best_index(&losses)?;
    let theta = &fits[pick];
    let mut delta = by_square(theta, kind)?;
    let (fitted, loss) = apply(&base, &delta, &dataset.decision, &c)?;
    let mean = horse.apply(&mut delta);
    let (uniform, mean_loss_after) = apply(&base, &delta, &dataset.decision, &c)?;
    let before = |games: &[Game]| mean_loss(games, &c, |p| Ok(f64::from(p.evaluation)));
    let report = json!({
        "base":checksum(&base),"architecture":kind,"data":files,"seed":args.seed,
        "games":games,"positions":positions,"outcomes":dataset.endings,
        "calibration":c,"taus":args.tau.iter().map(|t|t.spread).collect::<Vec<_>>(),
        "tau_selection_base_loss":before(&dataset.selection)?,"tau_losses":tau_losses,
        "selected_tau":args.tau[pick].spread,"kinds":KINDS,
        "rank_coefficients":theta[..RANK_PARAMETERS].as_chunks::<7>().0,
        "file_coefficients":theta[RANK_PARAMETERS..].as_chunks::<6>().0,
        "horse":{"source":source,"counts":horse.cells.as_slice(),"mean":mean},
        "decision":{"base":before(&dataset.decision)?,"fitted":loss,"mean_horse":mean_loss_after},
        "outputs":{"fitted.bin":checksum(&fitted),"mean-horse.bin":checksum(&uniform)}
    });
    write_outputs(
        &args.output_dir,
        &fitted,
        &uniform,
        &serde_json::to_vec_pretty(&report)?,
    )?;
    println!(
        "tau={} horse={} decision={}",
        args.tau[pick].spread, mean, report["decision"]
    );
    Ok(())
}

#[cfg(test)]
mod tests;
