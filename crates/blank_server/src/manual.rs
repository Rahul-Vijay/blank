//! The manual an AI reads before it works in a workspace. The `guide` tool gives it: where
//! it begins, and one topic at a time.

/// Where the manual begins: what a workspace is, the tools, and how to work.
const START: &str = include_str!("../manual/start.md");

/// What an AI is told before its first request: who it works for and how to work in Blank.
const BRIEFING: &str = include_str!("../manual/briefing.md");

/// The manual's topics, by name.
const TOPICS: [(&str, &str); 12] = [
    ("lists", include_str!("../manual/lists.md")),
    ("sheets", include_str!("../manual/sheets.md")),
    ("facts", include_str!("../manual/facts.md")),
    ("changes", include_str!("../manual/changes.md")),
    ("rows", include_str!("../manual/rows.md")),
    ("cards", include_str!("../manual/cards.md")),
    ("editing", include_str!("../manual/editing.md")),
    ("layout", include_str!("../manual/layout.md")),
    ("pages", include_str!("../manual/pages.md")),
    ("actions", include_str!("../manual/actions.md")),
    ("people", include_str!("../manual/people.md")),
    ("files", include_str!("../manual/files.md")),
];

/// Where the manual begins.
pub(crate) fn start() -> &'static str {
    START
}

/// What an AI is told before its first request.
pub(crate) fn briefing() -> &'static str {
    BRIEFING
}

/// One topic of the manual. `None` when it has no topic with this name.
pub(crate) fn topic(name: &str) -> Option<&'static str> {
    TOPICS
        .iter()
        .find(|(topic, _)| topic.eq_ignore_ascii_case(name))
        .map(|(_, text)| *text)
}

/// The names of the topics, as a sentence lists them.
pub(crate) fn topics() -> String {
    TOPICS.map(|(name, _)| name).join(", ")
}
