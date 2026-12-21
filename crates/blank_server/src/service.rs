//! Talking to the sign-in service over HTTPS, or plain HTTP to a stand-in on this computer.

use std::time::Duration;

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

    /// Where the browser signs in for a callback at `redirect`.
    pub(crate) async fn begin(&self, redirect: &str) -> Result<String, Broken> {
        let authorization = self.authorization().await?;
        let mut url = reqwest::Url::parse(&authorization).map_err(|_| Broken::Refused)?;
        url.query_pairs_mut()
            .append_pair("client_id", &self.client)
            .append_pair("response_type", "code")
            .append_pair("redirect_uri", redirect)
            .append_pair("scope", SCOPE);
        Ok(url.to_string())
    }

    /// The service's authorization address, read from its settings once and kept.
    async fn authorization(&self) -> Result<String, Broken> {
        if let Some(address) = self.authorization.lock().await.clone() {
            return Ok(address);
        }
        let address = format!(
            "{}/.well-known/openid-configuration",
            self.issuer.trim_end_matches('/')
        );
        let http = self.http.as_ref().ok_or(Broken::Unreachable)?;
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
            .ok_or(Broken::Refused)?
            .to_string();
        *self.authorization.lock().await = Some(address.clone());
        Ok(address)
    }
}
