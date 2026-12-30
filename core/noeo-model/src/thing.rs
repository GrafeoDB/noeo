//! What somebody keeps, and what connects it.
use crate::Share;
use core::fmt;

/// 128 random bits, made on the device. Says nothing about what it belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Id(pub [u8; 16]);

impl fmt::Display for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.iter().try_for_each(|b| write!(f, "{b:02x}"))
    }
}

/// A moment, with the clock of the place where it was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Moment {
    /// Milliseconds since 1970, in universal time.
    pub ms: i64,
    /// How many minutes the clock there was ahead of universal time.
    pub zone: i16,
}

/// How exactly a moment is known.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exact {
    /// To the minute.
    Minute,
    /// Only the day.
    Day,
    /// Only the month.
    Month,
    /// Only the year.
    Year,
}

/// Who did something.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Author {
    /// The person whose noeo it is.
    Owner,
    /// noeo by itself.
    Noeo,
    /// One agent.
    Agent(Id),
}

/// Who did it, and when.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    /// Who.
    pub by: Author,
    /// When.
    pub at: Moment,
}

/// Somewhere on earth.
#[derive(Clone, PartialEq)]
pub struct Place {
    /// What it is called.
    pub name: String,
    /// Degrees north.
    pub lat: f64,
    /// Degrees east.
    pub lon: f64,
}

/// A thought, or anything else that is kept: a person, a project, a page.
#[derive(Clone, PartialEq)]
pub struct Thing {
    /// Stays the same for as long as it exists.
    pub id: Id,
    /// What it is.
    pub kind: Id,
    /// Exactly as it was added.
    pub text: String,
    /// Its one place: a branch, or a thing that holds others.
    pub home: Option<Id>,
    /// When it happened.
    pub when: Moment,
    /// How exactly that is known.
    pub exact: Exact,
    /// Where it happened.
    pub place: Option<Place>,
    /// The address of a page, a video or a file.
    pub url: Option<String>,
    /// How many seconds into the video or podcast.
    pub second: Option<u32>,
    /// Who may read it, apart from what its home says.
    pub share: Share,
    /// An agent proposed it, and it waits for a yes.
    pub waits: bool,
}

/// What connects two things.
#[derive(Clone, PartialEq, Eq)]
pub struct Link {
    /// Stays the same for as long as it exists.
    pub id: Id,
    /// How they are connected.
    pub way: Id,
    /// Where it starts.
    pub from: Id,
    /// Where it goes.
    pub to: Id,
    /// More about it, such as a role in a project. Can be empty.
    pub note: String,
}
