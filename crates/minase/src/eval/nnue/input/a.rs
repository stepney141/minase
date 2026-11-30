use super::{AnchorError, FeatureSet, Indexer};
use crate::eval::features::FEATURE_COUNT;
use minase_core::{Color, Position};

/// Identity [`Indexer`] for [`FeatureSet::A`] that maps each base feature index in `0..13_680`
/// directly to the same first-layer row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct A;

impl Indexer for A {
    const FEATURE_SET: FeatureSet = FeatureSet::A;
    type Context = ();

    fn context(_: &Position, _: Color) -> Result<(), AnchorError> {
        Ok(())
    }

    fn row((): (), base: usize) -> Option<usize> {
        assert!(base < FEATURE_COUNT, "base feature out of range");
        Some(base)
    }

    fn check_search_root(_: &Position) -> Result<(), AnchorError> {
        Ok(())
    }
}
