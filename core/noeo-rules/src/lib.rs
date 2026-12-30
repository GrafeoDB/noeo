//! What may be seen, and why. Pure functions: the same question always gives the same answer.
use noeo_model::{Sealed, Visible};

/// Leaves out everything the asker may not see, before anything is counted or ranked.
#[must_use]
pub fn visible(all: Vec<Sealed>) -> Vec<Visible> {
    all.into_iter().filter_map(Sealed::unseal).collect()
}
