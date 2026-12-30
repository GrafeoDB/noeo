//! What noeo knows: words only, no files, no network, no other crate.
//!
//! What can hold the owner's words has no `Debug`, so it can't end up in a log or an error by accident.
mod shape;
mod thing;

pub use shape::{Branch, Kind, LinkType, Meaning, Share};
pub use thing::{Author, Exact, Id, Link, Moment, Place, Stamp, Thing};

/// A thought as it lies in the store. Nobody has checked yet who may see it, and it has no way to its words.
pub struct Sealed {
    text: String,
    open: bool,
}

/// Something the asker may see. Only [`Sealed::unseal`] makes one.
#[derive(Debug, PartialEq, Eq)]
pub struct Visible(String);

impl Sealed {
    /// A thought, straight from the store.
    #[must_use]
    pub const fn new(text: String, open: bool) -> Self {
        Self { text, open }
    }
    /// The words, if the asker may read them. Nothing at all if not: hidden means absent.
    #[must_use]
    pub fn unseal(self) -> Option<Visible> {
        self.open.then_some(Visible(self.text))
    }
}

impl Visible {
    /// The words themselves.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_means_absent() {
        assert_eq!(Sealed::new("a dream".into(), false).unseal(), None);
        assert_eq!(
            Sealed::new("a plan".into(), true).unseal().unwrap().text(),
            "a plan"
        );
    }

    #[test]
    fn an_id_reads_as_32_letters_and_digits() {
        let mut bytes = [0; 16];
        bytes[0] = 0xab;
        bytes[15] = 7;
        assert_eq!(Id(bytes).to_string(), "ab000000000000000000000000000007");
    }
}
