//! The one gate to the graph.
use grafeo as _;
use noeo_model::Sealed;
use noeo_rules::visible;

/// How many thoughts the asker may know of.
#[must_use]
pub fn count(all: Vec<Sealed>) -> usize {
    visible(all).len()
}
