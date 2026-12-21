//! Signing in to Blank through the browser: the catcher and the browser opener.

use blank_protocol::SignInService;

/// Blank's own sign-in service: the Clerk app that Blank's accounts are kept in.
pub fn blank_sign_in() -> SignInService {
    SignInService {
        issuer: "https://precise-amoeba-9249.clerk.accounts.dev".to_string(),
        client: "aHIFq16uQUsxdyNY".to_string(),
    }
}
