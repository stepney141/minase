use super::UsiProtocol;
use crate::search::Searcher;

/// Checks that an idle native alpha-beta session has neither a loaded network nor search tables.
pub fn assert_unprepared_alpha_beta(protocol: &UsiProtocol) {
    let searcher = protocol.searcher.as_ref().unwrap();
    assert!(matches!(searcher, Searcher::AlphaBeta(_)));
    assert!(searcher.network().is_none());
    assert!(searcher.transposition_table().is_none());
    assert!(!searcher.has_histories_for_test());
}
