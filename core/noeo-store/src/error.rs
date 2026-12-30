use core::fmt;
use noeo_model::Id;

/// Why something couldn't be done. Never holds words, a path or a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// There is no graph in this file.
    Missing,
    /// There is a graph in this file already.
    Exists,
    /// This key doesn't open it. Without the right key a damaged file looks the same.
    WrongKey,
    /// Another program has it open.
    InUse,
    /// The system gives no random numbers.
    Random,
    /// Nothing that fits here has this id.
    Unknown(Id),
    /// Something else has this id already.
    Taken(Id),
    /// It would end up inside itself, or connected with itself.
    Circle(Id),
    /// They are connected in this way already, by this one.
    Connected(Id),
    /// What is kept under this id can't be read.
    Damaged(Id),
    /// The graph refused, with the code Grafeo gives for it.
    Graph(&'static str),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing => f.write_str("there is no graph here: make one first"),
            Self::Exists => f.write_str("there is a graph here already: open it instead"),
            Self::WrongKey => f.write_str("this key doesn't open the graph, or the file is damaged: try the recovery key, then a copy"),
            Self::InUse => f.write_str("another program has the graph open: close that one first"),
            Self::Random => f.write_str("the system gives no random numbers: restart it"),
            Self::Unknown(id) => write!(f, "nothing that fits here has the id {id}: add that first"),
            Self::Taken(id) => write!(f, "something else has the id {id}: make a new one"),
            Self::Circle(id) => write!(f, "{id} leads back to where it starts: choose another"),
            Self::Connected(id) => write!(f, "{id} connects these in the same way: keep that one"),
            Self::Damaged(id) => {
                write!(f, "what is kept under {id} can't be read: put back a copy")
            }
            Self::Graph(code) => write!(f, "the graph refused with {code}: look it up at Grafeo"),
        }
    }
}
impl core::error::Error for Error {}

impl From<grafeo::Error> for Error {
    /// Only the code: the message can hold a path or a value.
    fn from(e: grafeo::Error) -> Self {
        match e.error_code().as_str() {
            "GRAFEO-S004" => Self::InUse,
            code => Self::Graph(code),
        }
    }
}
