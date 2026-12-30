//! The one gate to the graph: nothing else opens it.
use grafeo::{Config, DurabilityMode, EncryptionConfig, GrafeoDB, KeyChain, NodeId, Session};
use noeo_model::{Branch, Id, Kind, Link, LinkType, Stamp, Thing};
use noeo_rules as _;
use std::{path::Path, sync::Arc};

#[cfg(test)]
mod back;
mod error;
mod row;
#[cfg(test)]
mod tests;
mod write;

pub use error::Error;

/// The key of the graph. It has no `Debug` and no `Display`, so it can't end up in a log.
pub struct Key([u8; 32]);
impl Key {
    /// Wraps the bytes of a key.
    #[must_use]
    pub const fn new(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }
}
impl Drop for Key {
    fn drop(&mut self) {
        self.0 = [0; 32];
        // Without this the compiler may leave out the line above, because nobody reads it any more
        core::hint::black_box(&self.0);
    }
}

/// One thing to do to the graph. What has an id that isn't there yet is new, and a home comes before what lives in it.
pub enum Act {
    /// Adds or changes a place in the tree.
    Branch(Branch),
    /// Adds or changes something that is kept.
    Thing(Thing),
    /// Adds or changes what something can be.
    Kind(Kind),
    /// Adds or changes how two things can be connected.
    LinkType(LinkType),
    /// Connects two things. A connection never changes: take it away and make another.
    Connect(Link),
    /// Takes a connection away. It stays known, with its end.
    Disconnect {
        /// Where it starts.
        from: Id,
        /// The connection.
        link: Id,
    },
}

/// Makes an id that no other device makes as well.
///
/// # Errors
///
/// [`Error::Random`] when the system gives no random numbers.
pub fn new_id() -> Result<Id, Error> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).map_err(|_| Error::Random)?;
    Ok(Id(bytes))
}

/// The node that says which device this is. Its id is the only one that isn't random.
const GRAPH: Id = Id([0; 16]);

/// An open graph. Closed when it is dropped.
pub struct Store {
    db: GrafeoDB,
}

impl Store {
    /// Makes a new graph, or finishes one that was stopped while it was being made.
    ///
    /// # Errors
    ///
    /// [`Error::Exists`] when there is a graph in this file already.
    pub fn create(file: &Path, key: Key) -> Result<Self, Error> {
        let db = connect(file, key)?;
        let session = db.session();
        session.create_property_index("uid")?;
        if find(&session, GRAPH)?.is_some() {
            return Err(Error::Exists);
        }
        session.create_node_with_props(
            &["Graph"],
            [("uid", row::id(GRAPH)), ("device", row::id(new_id()?))],
        )?;
        drop(session);
        Ok(Self { db })
    }

    /// Opens a graph.
    ///
    /// # Errors
    ///
    /// [`Error::Missing`], [`Error::WrongKey`] or [`Error::InUse`].
    pub fn open(file: &Path, key: Key) -> Result<Self, Error> {
        if !file.is_file() {
            return Err(Error::Missing);
        }
        let db = connect(file, key)?;
        if find(&db.session(), GRAPH)?.is_none() {
            return Err(Error::Missing);
        }
        Ok(Self { db })
    }

    /// Does all of it, or nothing when one of them can't be done. After this it is on the disk.
    ///
    /// # Errors
    ///
    /// Says which act can't be done, and why.
    pub fn act(&mut self, stamp: Stamp, acts: &[Act]) -> Result<(), Error> {
        let mut session = self.db.session();
        session.begin_transaction()?;
        // A session that is dropped halfway takes back everything it did
        let mut write = write::Write::start(&session, stamp)?;
        for act in acts {
            match act {
                Act::Branch(x) => write.put(x)?,
                Act::Thing(x) => write.put(x)?,
                Act::Kind(x) => write.put(x)?,
                Act::LinkType(x) => write.put(x)?,
                Act::Connect(x) => write.connect(x)?,
                Act::Disconnect { from, link } => write.disconnect(*from, *link)?,
            }
        }
        write.end()?;
        Ok(session.commit()?)
    }
}

fn connect(file: &Path, key: Key) -> Result<GrafeoDB, Error> {
    let config = Config::persistent(file)
        .with_encryption(EncryptionConfig::new(Arc::new(KeyChain::new(key.0))))
        // Grafeo's own default writes to the disk every so often. Here nothing counts as kept before it is there
        .with_wal_durability(DurabilityMode::Sync);
    drop(key);
    GrafeoDB::with_config(config).map_err(|e| match e.into() {
        Error::Graph("GRAFEO-X002") => Error::WrongKey,
        e => e,
    })
}

fn find(session: &Session, id: Id) -> Result<Option<NodeId>, Error> {
    let found: Vec<NodeId> = session.find_nodes_by_property("uid", &row::id(id))?;
    Ok(found.first().copied())
}
