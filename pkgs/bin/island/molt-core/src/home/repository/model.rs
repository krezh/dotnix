use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RepositoryKind {
    Git,
    Jj,
}

impl RepositoryKind {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Git => "Git",
            Self::Jj => "jj",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RepositoryStatus {
    pub kind: RepositoryKind,
    pub upstream: String,
    pub incoming: usize,
    pub local: usize,
    /// Every incoming commit, newest first.
    pub commits: Vec<Commit>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Commit {
    pub id: String,
    pub author: String,
    /// Unix seconds.
    pub time: i64,
    pub summary: String,
}

/// The commit a flake was built from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Revision {
    pub id: String,
    /// Files differed from the commit, so it does not tell the whole source.
    pub changed: bool,
}
