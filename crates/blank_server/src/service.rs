//! Talking to the sign-in service over HTTPS, or plain HTTP to a stand-in on this computer.

use std::time::Duration;

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use blank_protocol::SignInFailure;
use rand::{RngExt, distr::Alphanumeric};
use sha2::{Digest, Sha256};
use tokio::sync::Mutex;

/// How long one request to the service may take.
const REQUEST_WAIT: Duration = Duration::from_secs(10);

/// The scope Blank asks the service for.
const SCOPE: &str = "openid profile email offline_access";

/// Why work with the service did not get through.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Broken {
    /// The service could not be reached.
    Unreachable,
    /// The service answered, and refused.
    Refused,
}

impl Broken {
    /// The failure a sign-in attempt reports for this.
    pub(crate) fn failure(self) -> SignInFailure {
        match self {
            Broken::Unreachable => SignInFailure::Unreachable,
            Broken::Refused => SignInFailure::Refused,
        }
    }
}

/// One sign-in attempt: where the browser goes, and the secrets to remember until it
/// comes back. It has no `Debug`, so that the secrets are never printed by accident.
pub(crate) struct Started {
    /// The browser's sign-in address.
    pub(crate) url: String,
    /// The PKCE verifier the token trade needs.
    pub(crate) verifier: String,
    /// The state the callback must bring back.
    pub(crate) state: String,
}

/// The client for one sign-in service.
pub(crate) struct Service {
    issuer: String,
    client: String,
    http: Option<reqwest::Client>,
    /// Where the browser signs in, once the service's settings have been read.
    authorization: Mutex<Option<String>>,
}

impl Service {
    /// A client for the service at `issuer`, as the app `client`.
    pub(crate) fn new(issuer: String, client: String) -> Service {
        let http = reqwest::Client::builder()
            .timeout(REQUEST_WAIT)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .ok();
        Service {
            issuer,
            client,
            http,
            authorization: Mutex::new(None),
        }
    }

    /// Begins an attempt that returns to `redirect`: makes fresh attempt secrets and
    /// answers the browser's address with what to remember until it comes back.
    pub(crate) async fn begin(&self, redirect: &str) -> Result<Started, Broken> {
        let authorization = self.authorization().await?;
        let verifier = random_text(64);
        let state = random_text(48);
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        let mut url = reqwest::Url::parse(&authorization).map_err(|_| Broken::Refused)?;
        url.query_pairs_mut()
            .append_pair("client_id", &self.client)
            .append_pair("response_type", "code")
            .append_pair("redirect_uri", redirect)
            .append_pair("scope", SCOPE)
            .append_pair("state", &state)
            .append_pair("code_challenge", &challenge)
            .append_pair("code_challenge_method", "S256");
        Ok(Started {
            url: url.to_string(),
            verifier,
            state,
        })
    }

    /// The service's authorization address, read from its settings once and kept.
    async fn authorization(&self) -> Result<String, Broken> {
        if let Some(address) = self.authorization.lock().await.clone() {
            return Ok(address);
        }
        let origin = origin_of(&self.issuer).ok_or(Broken::Refused)?;
        let address = format!(
            "{}/.well-known/openid-configuration",
            self.issuer.trim_end_matches('/')
        );
        let http = self.http.as_ref().ok_or(Broken::Unreachable)?;
        if !allowed(&address) {
            return Err(Broken::Refused);
        }
        let answer = http
            .get(&address)
            .send()
            .await
            .map_err(|_| Broken::Unreachable)?;
        if !answer.status().is_success() {
            return Err(Broken::Refused);
        }
        let document: serde_json::Value = answer.json().await.map_err(|_| Broken::Refused)?;
        let address = document
            .get("authorization_endpoint")
            .and_then(|value| value.as_str())
            .filter(|address| allowed(address) && on_origin(address, &origin))
            .ok_or(Broken::Refused)?
            .to_string();
        *self.authorization.lock().await = Some(address.clone());
        Ok(address)
    }
}

/// Whether an address may be spoken to: HTTPS, or plain HTTP to a stand-in on this
/// computer.
fn allowed(address: &str) -> bool {
    let Ok(url) = reqwest::Url::parse(address) else {
        return false;
    };
    match url.scheme() {
        "https" => url.username().is_empty() && url.password().is_none(),
        "http" => {
            url.host_str() == Some("127.0.0.1")
                && url.port().is_some()
                && url.username().is_empty()
                && url.password().is_none()
        }
        _ => false,
    }
}

/// The issuer's own origin, when it is an address Blank may speak to.
fn origin_of(issuer: &str) -> Option<String> {
    if !allowed(issuer) {
        return None;
    }
    let url = reqwest::Url::parse(issuer).ok()?;
    Some(url.origin().ascii_serialization())
}

/// Whether `address` belongs to the origin, and not to another host or scheme.
fn on_origin(address: &str, origin: &str) -> bool {
    reqwest::Url::parse(address).is_ok_and(|url| url.origin().ascii_serialization() == origin)
}

/// A fresh secret of `length` letters and digits from the system's random source.
fn random_text(length: usize) -> String {
    rand::rng()
        .sample_iter(&Alphanumeric)
        .take(length)
        .map(char::from)
        .collect()
}
