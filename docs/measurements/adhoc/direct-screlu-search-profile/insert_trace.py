"""Trace root search passes in an extracted tree used only for this measurement."""
from pathlib import Path

source = Path("crates/minase/src/search/alphabeta/root.rs")
text = source.read_text()
for key, insertion in (
    ("                let Some((best_move, score)) = self.search_root(",
     """                let trace_before = self.nodes;
"""),
    ("                if score <= window.alpha {",
     """                let trace_best = minase_core::notation::usi::text(
                    position, best_move, &self.generator,
                ).expect("root best move");
                eprintln!(
                    "pass {iteration_depth} {window_depth} {} {} {score} {trace_best} {} {}",
                    window.alpha, window.beta, self.nodes - trace_before, self.nodes
                );
"""),
    ("            if reference.is_none() && index > 0 && score > alpha_before {",
     """            let trace_move = minase_core::notation::usi::text(
                &position, mv, &self.generator,
            ).expect("root move");
            eprintln!(
                "move {index} {trace_move} {nodes} {score} {alpha_before} {beta}",
            );
"""),
):
    if text.count(key) != 1:
        raise ValueError(key)
    text = text.replace(key, insertion + key)
source.write_text(text)
