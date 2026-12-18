//! What Today shows. Plain data, filled in by whatever prepares the rows.

/// Where a Today row stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemState {
    /// Prepared and waiting for a person.
    Waiting,
    /// Something does not add up. A person should look before approving.
    NeedsLook,
    /// Blank chose not to act, and the row says why. There is nothing to approve.
    Held,
    /// A person approved it.
    Approved,
    /// It could not be applied. The row says what happened.
    Failed,
}

/// One row on Today.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TodayItem {
    pub id: i64,
    pub state: ItemState,
    /// Who or what the row is about.
    pub name: String,
    /// A few words beside the name: what happened and when.
    pub meta: String,
    /// What will be done, or why nothing was, in a sentence or two.
    pub plan: String,
    /// The sentence shown in place of the plan once the row is approved.
    pub done: Option<String>,
    /// A figure written the way it should be read, such as an amount of money.
    pub amount: Option<String>,
    /// How many things one approval covers, when it is more than one.
    pub count: Option<u32>,
    /// When it was approved, in words that follow "Approved", such as "just now".
    pub approved: Option<String>,
    /// What the row is based on.
    pub proof: Option<Proof>,
}

impl TodayItem {
    /// Whether the row still asks a person to decide.
    pub fn asks(&self) -> bool {
        matches!(self.state, ItemState::Waiting | ItemState::NeedsLook)
    }
}

/// What a row is based on, shown when the row is opened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Proof {
    /// Where it came from and when.
    pub source: String,
    /// The source's own words, in order. Marked pieces are the words a fact was read from.
    pub quote: Vec<QuotePiece>,
    pub facts: Vec<Fact>,
    /// What a batch covers, one line each.
    pub lines: Vec<ProofLine>,
    /// A closing line under the lines, such as how many more there are.
    pub more: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuotePiece {
    pub text: String,
    pub marked: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fact {
    pub label: String,
    pub value: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProofLine {
    pub name: String,
    pub detail: String,
    pub amount: String,
}
