//! How signing in to Blank stands, the attempts under way and the kept account.

use std::sync::Mutex;

use blank_protocol::{AccountStanding, SignInService};

/// The server's sign-in state.
pub(crate) struct SignIn {
    /// How signing in stands now.
    standing: Mutex<AccountStanding>,
}

impl SignIn {
    /// A server that asks for no sign-in with `None`, or one that asks with `service`.
    pub(crate) fn new(service: Option<SignInService>) -> SignIn {
        let standing = match service {
            Some(_) => AccountStanding::SignedOut { failed: None },
            None => AccountStanding::NotAsked,
        };
        SignIn {
            standing: Mutex::new(standing),
        }
    }

    /// How signing in stands.
    pub(crate) fn standing(&self) -> AccountStanding {
        self.standing.lock().unwrap().clone()
    }
}
