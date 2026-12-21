mod collator;

use std::error::Error;
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, BufReader, Write};
use std::path::Path;

use mate_search_branch_certificates_tool::{certificate::BranchId, dump::Reader, puzzle::{Puzzle, csv_move}};

const USAGE: &str = "branch-certificate-collator --puzzle USI_PUZZLE --public FILE|- --dump FILE --ply PLY --move FROM,TO,MID,PROMOTE [--public-sha256 HEX]\n\
    Use the same SFEN and upper-bound USI moves as for branch-certificates init.\n\
    Public CP9 input must be decompressed; '-' reads standard input.\n\
    Without --public-sha256 the digest is reported but no comparison is established.\n\
    An opened reply counts only if its destination was recorded.";
type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn main() -> Result<()> {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let (pairs, rest) = args.as_chunks::<2>();
    if !rest.is_empty() { return Err(USAGE.into()); }
    let (mut puzzle, mut public, mut dump, mut ply, mut departure, mut checksum) = (None, None, None, None, None, None);
    for [flag, value] in pairs {
        let repeated = match flag.to_str() {
            Some("--puzzle") => puzzle.replace(Path::new(value)).is_some(),
            Some("--public") => public.replace(Path::new(value)).is_some(),
            Some("--dump") => dump.replace(Path::new(value)).is_some(),
            Some("--ply") => ply.replace(value.to_str().ok_or("invalid --ply")?.parse::<std::num::NonZeroU64>()?.get()).is_some(),
            Some("--move") => departure.replace(csv_move(value.to_str().ok_or("invalid --move")?)?).is_some(),
            Some("--public-sha256") => {
                let text = value.to_str().ok_or("invalid --public-sha256")?;
                if text.len() != 64 || !text.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
                    return Err("--public-sha256 requires 64 lowercase hexadecimal digits".into());
                }
                checksum.replace(text).is_some()
            }
            _ => return Err(USAGE.into()),
        };
        if repeated { return Err(format!("repeated argument {}", flag.to_string_lossy()).into()); }
    }
    let puzzle = Puzzle::from_usi(&fs::read_to_string(puzzle.ok_or(USAGE)?)?)?;
    let public = public.ok_or(USAGE)?;
    let dump = Reader::new(BufReader::new(File::open(dump.ok_or(USAGE)?)?))?;
    let branch = BranchId::new(ply.ok_or(USAGE)?, departure.ok_or(USAGE)?);
    let report = if public == Path::new("-") {
        collator::run(&puzzle, branch, io::stdin().lock(), dump, checksum)?
    } else {
        collator::run(&puzzle, branch, File::open(public)?, dump, checksum)?
    };
    let mut out = io::stdout().lock();
    serde_json::to_writer(&mut out, &report)?;
    writeln!(out)?;
    Ok(())
}
