//! Setting up an AI: what Blank can do by itself, and installing a program or starting its
//! own sign-in.

/// What Blank can do by itself to set up one AI on this computer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Offers {
    /// Whether Blank can install the AI's program.
    pub install: bool,
    /// Whether Blank can start the AI's own sign-in.
    pub sign_in: bool,
}

/// Says what Blank can do by itself to set up the AI named `agent`. An AI this copy of
/// Blank cannot run offers neither.
pub fn offers(agent: &str) -> Offers {
    match agent {
        crate::CLAUDE => Offers {
            install: cfg!(unix),
            sign_in: cfg!(unix),
        },
        _ => Offers {
            install: false,
            sign_in: false,
        },
    }
}
