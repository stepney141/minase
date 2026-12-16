/// Export selected samples at fixed weights. Never perform coefficient fitting.
pub fn run(args: Args) -> Result<()> {
    use std::io::{BufWriter, Write};
    validate_args(&args)?;
    let base = fs::read(&args.base)?;
    let identity = serde_json::to_value(file_identity(&args.base)?)?;
    let dir = args.output_dir;
    fs::create_dir_all(&dir)?;
    let mut outputs = Vec::new();
    for key in ["training", "tau_selection", "decision"] {
        outputs.push(BufWriter::new(fs::File::create_new(dir.join(key))?));
    }
    println!("{}", identity["checksum"]);
    for (index, path) in args.data.iter().enumerate() {
        let file = load_file(path, index, args.seed, &base)?;
        println!("{}", file.identity);
        for game in file.games {
            let k = match split(args.seed, file.header_seed, game.game) {
                Split::Training => 0,
                Split::TauSelection => 1,
                Split::Decision => 2,
            };
            for (i, p) in game.positions.iter().enumerate() {
                let mut row = [0_u8; 8 + PARAMETERS];
                row[..2].copy_from_slice(&i16::try_from(p.evaluation).unwrap().to_le_bytes());
                row[2] = p.sample.ply().try_into().unwrap();
                row[3] = p.features.q as u8;
                row[4] = (p.target() * 2.0) as u8;
                row[5] = u8::try_from(p.side()).unwrap();
                row[7] = u8::try_from(game.file).unwrap();
                if i == 0 {
                    row[6] = u8::try_from(game.positions.len()).unwrap();
                }
                for &(j, x) in &p.features.counts {
                    assert_eq!(f64::from(x as i8), x);
                    row[8 + j] = x as i8 as u8;
                }
                outputs[k].write_all(&row)?;
            }
        }
    }
    for out in &mut outputs {
        out.flush()?;
    }
    Ok(())
}
