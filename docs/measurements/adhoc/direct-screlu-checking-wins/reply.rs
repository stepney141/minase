// Append this entry point to the helpers from direct-screlu-short-wins/defend.rs.
fn main() {
    let data = read(Path::new(
        "data/matches/direct-screlu-evaluation-corrected-vs-v260-stc/pairs/00000000000000000124.json",
    ));
    let turns = data["games"][1]["turns"].as_array().unwrap();
    assert_eq!(turns[372]["response"]["usi"], "4e3f4f");
    let mut g = Game::new(Rules::LISHOGI);
    for s in data["opening"]["moves"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_str().unwrap())
        .chain(
            turns[..372]
                .iter()
                .map(|t| t["response"]["usi"].as_str().unwrap()),
        )
    {
        let m = usi::parse(g.position(), s).unwrap();
        assert_eq!(g.play(m).unwrap(), GameStatus::Ongoing);
    }
    assert_eq!(g.position().side_to_move(), Color::Black);
    let generator = MoveGenerator::new(g.rules().moves);
    let play = usi::parse(g.position(), "4d3c").unwrap();
    let first_check = g.position().gives_check(&generator, play);
    assert_eq!(g.play(play).unwrap(), GameStatus::Ongoing);
    let mut count = 0;
    let replies = g.legal_moves();
    assert_eq!(replies.len(), 69);
    for reply in replies {
        let mut branch = g.clone();
        assert_eq!(branch.play(reply).unwrap(), GameStatus::Ongoing);
        let holds_three = survives(&branch, Color::White, 3, &mut count, &generator);
        assert_eq!(
            holds_three,
            usi::text_generated(g.position(), reply) == "6a5b"
        );
        if holds_three {
            assert!(!survives(&branch, Color::White, 5, &mut count, &generator));
        }
    }
    eprintln!("4d3c check={first_check}, 69 replies, visited={count}");
    let response = usi::parse(g.position(), "6a5b").unwrap();
    assert_eq!(g.play(response).unwrap(), GameStatus::Ongoing);
    let mut moves = g.legal_moves();
    moves.sort_by_key(|&m| {
        let name = usi::text_generated(g.position(), m);
        !matches!(name.as_str(), "4e4d" | "4e3d")
    });
    for m in moves {
        let name = usi::text_generated(g.position(), m);
        let mut a = g.clone();
        assert_eq!(a.play(m).unwrap(), GameStatus::Ongoing);
        let mut avoids = Vec::new();
        let replies = a.legal_moves();
        assert!(!replies.is_empty());
        let mut visited = 0;
        for &reply in &replies {
            let mut b = a.clone();
            b.play(reply).unwrap();
            if survives(&b, Color::White, 3, &mut visited, &generator) {
                avoids.push(usi::text_generated(a.position(), reply));
                if !matches!(name.as_str(), "4e4d" | "4e3d") {
                    break;
                }
            }
        }
        println!(
            "{}",
            json!({"attack":name, "check":g.position().gives_check(&generator, m),
                   "legal":replies.len(), "avoids":avoids, "visited":visited})
        );
    }
}
