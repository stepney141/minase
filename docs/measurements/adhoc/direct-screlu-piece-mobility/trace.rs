//! Follow the initial rook on 3c and bishop on 3b through the first 160 plies.
use minase_core::{
    Color, Game, PieceKind, Rules, Square, notation::usi, rules::parse_rule_set, to_sfen,
};
use serde_json::{Value, json};
use std::fs;

fn coord(s: Square) -> String {
    format!("{}{}", 12 - s.file(), char::from(b'l' - s.rank()))
}

fn main() {
    let dir = std::path::PathBuf::from("data/matches/direct-screlu-combined-vs-v350-stc");
    let pair: Value =
        serde_json::from_slice(&fs::read(dir.join("pairs/00000000000000000005.json")).unwrap())
            .unwrap();
    let game = &pair["games"][1];
    assert_eq!(game["candidate_color"], "white");
    let seq = pair["opening"]["moves"].as_array().unwrap().iter().chain(
        game["turns"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| &m["response"]["usi"]),
    );
    let mut position =
        Game::new(Rules::from_codes(&parse_rule_set("L1,L2,P0,P3,R1,E1,E3").unwrap()).unwrap());
    let mut pieces = [Square::new(9, 9).unwrap(), Square::new(9, 10).unwrap()];
    for (ply, step) in seq.take(160).enumerate() {
        let p = position.position();
        let m = usi::parse(p, step.as_str().unwrap()).unwrap();
        if p.side_to_move() == Color::White {
            let mut info = vec![];
            for (s, k) in pieces.into_iter().zip([PieceKind::Rook, PieceKind::Bishop]) {
                let t = p.piece_at(s).unwrap();
                assert_eq!(t.color(), Some(Color::White));
                assert_eq!(t.kind(), Some(k));
                let own = p.pieces_of(Color::White);
                let dest = (p.piece_control(s) & !own)
                    .into_iter()
                    .map(coord)
                    .collect::<Vec<_>>();
                let mut attacks = vec![];
                for ally in p.piece_control(s) & own {
                    for enemy in p.attackers_to_by(Color::Black, ally, p.occupied()) {
                        assert!(p.piece_control(enemy).contains(ally));
                        attacks.push([coord(ally), coord(enemy)]);
                    }
                }
                info.push(json!({"origin":coord(s),"destinations":dest,"guard":attacks}));
            }
            println!(
                "{}",
                json!({"ply":ply+1,"board":to_sfen(p),"move":step,"pieces":info})
            );
        }
        for s in &mut pieces {
            if m.from == *s {
                assert!(!m.promote);
                *s = m.to;
            }
        }
        position.play(m).unwrap();
    }
}
