//! What noeo knows: words only, no files, no network, no other crate.

/// A thought as it lies in the store. Nobody has checked yet who may see it, and it has no way to its words.
pub struct Sealed {
    text: String,
    open: bool,
}

/// Something the asker may see. Only [`Sealed::unseal`] makes one.
#[derive(Debug, PartialEq, Eq)]
pub struct Visible(String);

/// The key of the graph. It has no `Debug` and no `Display`, so it can't end up in a log.
pub struct Key([u8; 32]);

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

impl Key {
    /// Wraps the bytes of a key.
    #[must_use]
    pub const fn new(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }
    /// How long it is.
    #[must_use]
    pub const fn size(&self) -> usize {
        self.0.len()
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
}
