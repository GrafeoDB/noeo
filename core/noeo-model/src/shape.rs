//! What the owner sees as taxonomy and ontology: all of it can be changed.
use crate::Id;

/// Who may read it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Share {
    /// Nothing was decided: what is above it counts.
    Inherit,
    /// Only the owner.
    Private,
    /// Agents too.
    Shared,
}

/// What a word stands for. All of it can be empty.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Meaning {
    /// One meaning, in the owner's words.
    pub means: String,
    /// What it is easily taken for, but isn't.
    pub not: String,
    /// Other names for the same.
    pub also: Vec<String>,
    /// What it has to do with, without being above or below it.
    pub related: Vec<Id>,
}

/// A place in the tree.
#[derive(Clone, PartialEq, Eq)]
pub struct Branch {
    /// Stays the same when its name changes.
    pub id: Id,
    /// What it is called.
    pub name: String,
    /// The branch or project above it.
    pub home: Option<Id>,
    /// The words it is recognised by.
    pub words: Vec<String>,
    /// Which colour of the palette. Without one it takes the colour above it.
    pub colour: Option<u8>,
    /// Who may read what is in it.
    pub share: Share,
    /// What it stands for.
    pub meaning: Meaning,
}

/// What something can be.
#[derive(Clone, PartialEq, Eq)]
pub struct Kind {
    /// Stays the same when its name changes.
    pub id: Id,
    /// What it is called.
    pub name: String,
    /// The words it is recognised by.
    pub words: Vec<String>,
    /// Never shared, whatever its home says.
    pub closed: bool,
    /// Has a name that others mention, as a person has.
    pub named: bool,
    /// Other things can live in it, as in a project.
    pub holds: bool,
    /// What it stands for.
    pub meaning: Meaning,
}

/// How two things can be connected.
#[derive(Clone, PartialEq, Eq)]
pub struct LinkType {
    /// Stays the same when its name changes.
    pub id: Id,
    /// How it reads from the start: "cares about".
    pub name: String,
    /// How it reads from the other end: "matters to".
    pub back: String,
    /// The kinds it can start from. Empty means any.
    pub from: Vec<Id>,
    /// The kinds it can go to. Empty means any.
    pub to: Vec<Id>,
    /// If what it goes to is private, so is where it starts.
    pub guards: bool,
    /// What it stands for.
    pub meaning: Meaning,
}
