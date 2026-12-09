use super::Searcher;

impl Searcher {
    pub(crate) fn has_histories_for_test(&self) -> bool {
        matches!(self, Self::AlphaBeta(engine) if engine.histories.is_some())
    }
}
