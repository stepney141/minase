//! Compare the arrangements at all teacher entries, including the opening.
use minase::training::records::{Reader, encode_board};
use std::{
    collections::HashMap,
    env,
    fs::{self, File},
    io::BufReader,
};

fn main() {
    let mut args = env::args().skip(1);
    let raw = fs::read(args.next().unwrap()).unwrap();
    assert!(raw.len().is_multiple_of(145));
    let mut boards = HashMap::new();
    for row in raw.chunks_exact(145) {
        let squares: [u8; 144] = row[1..].try_into().unwrap();
        assert!((1..=3).contains(&row[0]));
        assert!(squares.iter().all(|&piece| piece < 128));
        assert!(boards.insert(squares, row[0]).is_none());
    }
    assert!(!boards.is_empty());
    for path in args {
        let mut reader = Reader::new(BufReader::new(File::open(&path).unwrap())).unwrap();
        assert_eq!(
            reader.header().generation_commit(),
            "31c2a465820007fe0136471cc5d239bd7202f8a1"
        );
        let mut games = 0;
        let mut counts = [0u64; 4];
        let mut matched = [0u64; 4];
        while let Some(game) = reader.read_game().unwrap() {
            let mut hit = 0;
            for (ply, p) in game.positions().iter().enumerate() {
                let mut cells = encode_board(p).unwrap();
                for c in &mut cells {
                    *c &= 127;
                }
                if let Some(&kind) = boards.get(&cells) {
                    let moves = game.record().entries()[..ply]
                        .iter()
                        .zip(game.positions())
                        .map(|(e, pos)| {
                            minase_core::notation::usi::text_generated(
                                pos,
                                e.played_move().unwrap(),
                            )
                        })
                        .collect::<Vec<_>>();
                    eprintln!(
                        "{} {} {} {} {} {:?} {}",
                        reader.header().seed(),
                        games + 1,
                        game.record().start_ply(),
                        ply,
                        kind,
                        encode_board(p).unwrap(),
                        moves.join(" ")
                    );
                    hit |= kind;
                    counts[kind as usize] += 1;
                } else {
                    counts[0] += 1;
                }
            }
            games += 1;
            matched[hit as usize] += 1;
        }
        assert_eq!(games, reader.header().game_count());
        assert_eq!(counts.iter().sum::<u64>(), reader.header().entry_count());
        println!(
            "{} {} {} {:?} {:?}",
            reader.header().seed(),
            games,
            reader.header().entry_count(),
            counts,
            matched
        );
    }
}
