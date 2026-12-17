//! Export a completed boundary with the same quantizer as the trainer.
use minase_trainer::nnue::layerstack::{Checkpoint, export};
use std::{env, error::Error, fs::File, io::Write};

fn main() -> Result<(), Box<dyn Error>> {
    let [source, seed, boundary, output]: [String; 4] = env::args()
        .skip(1)
        .collect::<Vec<_>>()
        .try_into()
        .map_err(|_| "expected checkpoint, seed, boundary and output")?;
    let checkpoint = Checkpoint::read(source)?;
    let cfg = &checkpoint.settings;
    let k: u64 = boundary.parse()?;
    assert!(k <= 8);
    assert_eq!(cfg.seed, seed.parse::<u64>()?);
    assert_eq!(cfg.rules.to_string(), "L1,L2,P0,P3,R1,E1,E3");
    assert_eq!(cfg.scale.divisor(), 11);
    assert_eq!(cfg.scale.teacher(), 733.1159421542734);
    assert_eq!(cfg.lambda, 1.0);
    assert_eq!(checkpoint.progress.completed_superbatches, k);
    assert_eq!(checkpoint.progress.completed_steps, k * 9565);
    let data = export(&checkpoint.parameters, cfg.scale)?;
    let mut file = File::create_new(output)?;
    file.write_all(&data)?;
    file.sync_all()?;
    Ok(())
}
