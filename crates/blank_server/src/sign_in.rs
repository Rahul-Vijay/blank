//! How signing in to Blank stands, the attempts under way and the kept account.

use std::sync::Mutex;

use blank_protocol::{AccountStanding, SignInService};

use crate::service::{Service, Started};

/// One sign-in attempt that waits for the browser to come back. It has no `Debug`, so that
/// its secrets are never printed by accident.
pub(crate) struct Attempt {
    /// The PKCE verifier the token trade needs.
    pub(crate) verifier: String,
    /// The state the callback must bring back.
    pub(crate) state: String,
    /// The address the browser comes back to.
    pub(crate) redirect: String,
}

/// What the sign-in state holds now.
struct State {
    /// How signing in stands now.
    standing: AccountStanding,
    /// The attempt that waits for the browser, if one does.
    attempt: Option<Attempt>,
}

/// The server's sign-in state.
pub(crate) struct SignIn {
    /// The client for the sign-in service, or `None` when no sign-in is asked for.
    service: Option<Service>,
    /// How signing in stands and the attempt that waits.
    state: Mutex<State>,
}

impl SignIn {
    /// A server that asks for no sign-in with `None`, or one that asks with `service`.
    pub(crate) fn new(service: Option<SignInService>) -> SignIn {
        let service = service.map(|service| Service::new(service.issuer, service.client));
        let standing = if service.is_some() {
            AccountStanding::SignedOut { failed: None }
        } else {
            AccountStanding::NotAsked
        };
        SignIn {
            service,
            state: Mutex::new(State {
                standing,
                attempt: None,
            }),
        }
    }

    /// The client for the sign-in service, when this server asks for sign-in.
    pub(crate) fn service(&self) -> Option<&Service> {
        self.service.as_ref()
    }

    /// How signing in stands.
    pub(crate) fn standing(&self) -> AccountStanding {
        self.state.lock().unwrap().standing.clone()
    }

    /// Keeps `standing` as how signing in stands and says whether it changed.
    pub(crate) fn set_standing(&self, standing: AccountStanding) -> bool {
        let mut state = self.state.lock().unwrap();
        let changed = state.standing != standing;
        state.standing = standing;
        changed
    }

    /// Remembers an attempt that waits, replacing any earlier one.
    pub(crate) fn remember(&self, started: Started, redirect: String) {
        self.state.lock().unwrap().attempt = Some(Attempt {
            verifier: started.verifier,
            state: started.state,
            redirect,
        });
    }

    /// Takes the waiting attempt when `shown` is its state, compared without stopping at
    /// the first byte that differs. A wrong state leaves the attempt waiting.
    pub(crate) fn take_attempt(&self, shown: &str) -> Option<Attempt> {
        let mut state = self.state.lock().unwrap();
        let attempt = state.attempt.as_ref()?;
        if !crate::shared::same(shown.as_bytes(), attempt.state.as_bytes()) {
            return None;
        }
        state.attempt.take()
    }
}
