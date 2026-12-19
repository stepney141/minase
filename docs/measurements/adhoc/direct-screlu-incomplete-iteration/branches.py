"""Record large branches and the window of unfinished root passes."""
from pathlib import Path

directory = Path("crates/minase/src/search/alphabeta")
def insert(name, pattern, extra, after=False):
    p = directory/name
    s = p.read_text()
    if s.count(pattern) != 1:
        raise ValueError((name, pattern, s.count(pattern)))
    p.write_text(s.replace(pattern, pattern+extra if after else extra+pattern))


insert("root.rs", "                let Some((best_move, score)) = self.search_root(", """
                eprintln!("start {iteration_depth} {window_depth} {} {} {}", window.alpha, window.beta, self.nodes);
""")
insert("negamax.rs", """        self.pv[(ply + 1) as usize].clear();
        // 親から一致し続ける手順だけを辿る""", """        let trace_start = self.nodes;
""")
insert("negamax.rs", "        let mut research_depth = depth - 1;", """        let trace_first = self.nodes;
        let trace_value = score;
""")
insert("negamax.rs", "        if update_post_lmr {", """        let trace_narrow = self.nodes;
        let trace_retry = score;
""")
insert("negamax.rs", """        score
    }
}

/// 最善値が負の詰み帯""", """        if self.nodes - trace_start >= 50000 || score.is_none() {
            let text = minase_core::notation::usi::text_generated(position, mv);
            eprintln!("branch {} {trace_start} {ply} {depth} {first_depth} {research_depth} {text} {first} {alpha} {beta} {trace_first} {trace_narrow} {trace_value:?} {trace_retry:?} {score:?}", self.nodes);
        }
""")
