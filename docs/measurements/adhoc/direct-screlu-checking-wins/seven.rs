// Append this entry point to the helpers from direct-screlu-short-wins/defend.rs.
fn main() {
    for raw in std::io::stdin().lines() {
        let r: Value = serde_json::from_str(&raw.unwrap()).unwrap();
        if r["result"] == "win" {
            continue;
        }
        let name = r["run"].as_str().unwrap();
        let n = r["pair"].as_u64().unwrap();
        let game = r["game"].as_u64().unwrap() as usize;
        let hand = r["hand"].as_u64().unwrap() as usize;
        let data = read(
            &Path::new("data/matches")
                .join(name)
                .join(format!("pairs/{n:020}.json")),
        );
        let turns = data["games"][game - 1]["turns"].as_array().unwrap();
        let mut g = Game::new(match r["rule"].as_str().unwrap() {
            "lishogi" => Rules::LISHOGI,
            "JCSA" => Rules::JCSA,
            _ => panic!(),
        });
        for step in data["opening"]["moves"]
            .as_array()
            .unwrap()
            .iter()
            .chain(turns[..hand - 1].iter().map(|t| &t["response"]["usi"]))
            .chain([&r["move"]])
        {
            let m = usi::parse(g.position(), step.as_str().unwrap()).unwrap();
            assert_eq!(g.play(m).unwrap(), GameStatus::Ongoing);
        }
        let defender = g.position().side_to_move();
        let generator = MoveGenerator::new(g.rules().moves);
        let mut replies = g.legal_moves();
        assert!(!replies.is_empty());
        assert_eq!(replies.len(), r["defenses"].as_object().unwrap().len());
        replies.sort_by_cached_key(|&reply| {
            let text = usi::text_generated(g.position(), reply);
            match r["defenses"][text]["status"].as_str().unwrap() {
                "nomate" => 0,
                "unknown" => 1,
                "mate" => 2,
                _ => panic!(),
            }
        });
        let mut visited = 0;
        let escape = replies.into_iter().find(|&m| {
            let mut branch = g.clone();
            branch.play(m).unwrap();
            survives(&branch, defender, 5, &mut visited, &generator)
        });
        println!(
            "{}",
            json!({"index":r["index"], "move":r["move"], "labels":r["labels"],
             "avoids_seven":escape.map(|m| usi::text_generated(g.position(), m)), "visited":visited})
        );
    }
}
