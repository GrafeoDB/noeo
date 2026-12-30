//! The messages between the parts. It only takes what was checked: a [`Visible`], never a sealed thought.
use noeo_model::Visible;

/// Puts an answer into bytes.
#[must_use]
pub fn answer(found: &Visible) -> Vec<u8> {
    found.text().as_bytes().to_vec()
}
