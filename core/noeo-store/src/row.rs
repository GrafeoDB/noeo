//! How what noeo knows lies in the graph. What is empty isn't there at all.
use grafeo::Value;
use noeo_model::{Author, Branch, Exact, Id, Kind, Link, LinkType, Meaning, Share, Stamp, Thing};

pub(crate) type Columns = Vec<(&'static str, Value)>;

pub(crate) trait Row {
    const LABEL: &'static str;
    fn id(&self) -> Id;
    fn columns(&self) -> Columns;
    fn home(&self) -> Option<Id> {
        None
    }
    /// What it names, and what that has to be.
    fn needs(&self) -> Needs;
}
/// What has to be there when the action is done.
pub(crate) type Needs = Vec<(Id, &'static [&'static str])>;

impl Row for Branch {
    const LABEL: &'static str = "Branch";
    fn id(&self) -> Id {
        self.id
    }
    fn columns(&self) -> Columns {
        let mut c = vec![("name", Value::from(self.name.as_str()))];
        c.extend(texts("words", &self.words));
        c.extend(self.colour.map(|n| ("colour", Value::from(i64::from(n)))));
        c.extend(share(self.share));
        c.extend(meaning(&self.meaning));
        c
    }
    fn home(&self) -> Option<Id> {
        self.home
    }
    fn needs(&self) -> Needs {
        related(&self.meaning)
    }
}

impl Row for Thing {
    const LABEL: &'static str = "Thing";
    fn id(&self) -> Id {
        self.id
    }
    fn columns(&self) -> Columns {
        let mut c = vec![
            ("kind", id(self.kind)),
            ("text", Value::from(self.text.as_str())),
            ("when", Value::from(self.when.ms)),
            ("zone", Value::from(i64::from(self.when.zone))),
            (
                "exact",
                Value::from(match self.exact {
                    Exact::Minute => "minute",
                    Exact::Day => "day",
                    Exact::Month => "month",
                    Exact::Year => "year",
                }),
            ),
        ];
        if let Some(p) = &self.place {
            c.extend([
                ("place", Value::from(p.name.as_str())),
                ("lat", Value::from(p.lat)),
                ("lon", Value::from(p.lon)),
            ]);
        }
        c.extend(self.url.as_deref().map(|u| ("url", Value::from(u))));
        c.extend(self.second.map(|s| ("second", Value::from(i64::from(s)))));
        c.extend(share(self.share));
        c.extend(yes("waits", self.waits));
        c
    }
    fn home(&self) -> Option<Id> {
        self.home
    }
    fn needs(&self) -> Needs {
        vec![(self.kind, &["Kind"])]
    }
}

impl Row for Kind {
    const LABEL: &'static str = "Kind";
    fn id(&self) -> Id {
        self.id
    }
    fn columns(&self) -> Columns {
        let mut c = vec![("name", Value::from(self.name.as_str()))];
        c.extend(texts("words", &self.words));
        c.extend(yes("closed", self.closed));
        c.extend(yes("named", self.named));
        c.extend(yes("holds", self.holds));
        c.extend(meaning(&self.meaning));
        c
    }
    fn needs(&self) -> Needs {
        related(&self.meaning)
    }
}

impl Row for LinkType {
    const LABEL: &'static str = "LinkType";
    fn id(&self) -> Id {
        self.id
    }
    fn columns(&self) -> Columns {
        let mut c = vec![("name", Value::from(self.name.as_str()))];
        c.extend(text("back", &self.back));
        c.extend(ids("from", &self.from));
        c.extend(ids("to", &self.to));
        c.extend(yes("guards", self.guards));
        c.extend(meaning(&self.meaning));
        c
    }
    fn needs(&self) -> Needs {
        let mut needs = related(&self.meaning);
        needs.extend(
            self.from
                .iter()
                .chain(&self.to)
                .map(|kind| (*kind, ["Kind"].as_slice())),
        );
        needs
    }
}

pub(crate) fn link(it: &Link) -> Columns {
    let mut c = vec![("uid", id(it.id)), ("way", id(it.way))];
    c.extend(text("note", &it.note));
    c
}

pub(crate) fn id(id: Id) -> Value {
    Value::Bytes(id.0.into())
}
fn yes(name: &'static str, it: bool) -> Option<(&'static str, Value)> {
    it.then_some((name, Value::from(true)))
}
fn text(name: &'static str, it: &str) -> Option<(&'static str, Value)> {
    (!it.is_empty()).then(|| (name, Value::from(it)))
}
fn list(name: &'static str, it: Vec<Value>) -> Option<(&'static str, Value)> {
    (!it.is_empty()).then(|| (name, Value::List(it.into())))
}
fn texts(name: &'static str, it: &[String]) -> Option<(&'static str, Value)> {
    list(name, it.iter().map(|s| Value::from(s.as_str())).collect())
}
fn ids(name: &'static str, it: &[Id]) -> Option<(&'static str, Value)> {
    list(name, it.iter().copied().map(id).collect())
}
fn share(it: Share) -> Option<(&'static str, Value)> {
    match it {
        Share::Inherit => None,
        Share::Private => Some(("share", Value::from("private"))),
        Share::Shared => Some(("share", Value::from("shared"))),
    }
}
fn meaning(it: &Meaning) -> impl Iterator<Item = (&'static str, Value)> {
    [
        text("means", &it.means),
        text("not", &it.not),
        texts("also", &it.also),
        ids("related", &it.related),
    ]
    .into_iter()
    .flatten()
}
fn related(it: &Meaning) -> Needs {
    it.related
        .iter()
        .map(|id| (*id, ["Branch", "Kind", "LinkType"].as_slice()))
        .collect()
}
/// Only what [`id`] made.
pub(crate) fn uid(it: &Value) -> Option<Id> {
    it.as_bytes()?.try_into().ok().map(Id)
}
/// The names of the parts that changed.
pub(crate) fn names(parts: &[&str]) -> Value {
    Value::List(parts.iter().map(|p| Value::from(*p)).collect())
}

/// Under which names it says who and when.
pub(crate) const MADE: [&str; 3] = ["made_by", "made", "made_zone"];
pub(crate) const UNTIL: [&str; 3] = ["until_by", "until", "until_zone"];
/// What never changes.
pub(crate) const KEPT: [&str; 4] = ["uid", "made_by", "made", "made_zone"];

pub(crate) fn stamp(names: [&'static str; 3], it: Stamp) -> Columns {
    let by = match it.by {
        Author::Owner => Value::from("owner"),
        Author::Noeo => Value::from("noeo"),
        Author::Agent(a) => id(a),
    };
    names
        .into_iter()
        .zip([
            by,
            Value::from(it.at.ms),
            Value::from(i64::from(it.at.zone)),
        ])
        .collect()
}
