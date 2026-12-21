//! How signing in to Blank stands, the attempts under way and the kept account.

use std::sync::Mutex;

use blank_protocol::{AccountStanding, SignInService};

use crate::service::Service;

/// The server's sign-in state.
pub(crate) struct SignIn {
    /// The client for the sign-in service, or `None` when no sign-in is asked for.
    service: Option<Service>,
    /// How signing in stands now.
    standing: Mutex<AccountStanding>,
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
            standing: Mutex::new(standing),
        }
    }

    /// The client for the sign-in service, when this server asks for sign-in.
    pub(crate) fn service(&self) -> Option<&Service> {
        self.service.as_ref()
    }

    /// How signing in stands.
    pub(crate) fn standing(&self) -> AccountStanding {
        self.standing.lock().unwrap().clone()
    }
}
