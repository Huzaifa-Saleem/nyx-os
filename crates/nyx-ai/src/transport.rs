//! Blocking HTTP transport for live provider calls. Compiled only with the
//! `net` feature.
//!
//! Providers stay async (`Provider::complete`), but the underlying send is a
//! blocking `ureq` call. That's fine for the single-request path and keeps the
//! dependency surface tiny; a fully-async transport can replace this later
//! without touching the trait.

use crate::provider::{HttpRequestSpec, ProviderError};

/// Perform the request and return `(status, body)`. Non-2xx responses are
/// returned as `Ok((status, body))` so the caller's `parse_response` can turn
/// them into a structured [`ProviderError::Upstream`].
pub fn send(spec: &HttpRequestSpec) -> Result<(u16, String), ProviderError> {
    let mut req = ureq::request(spec.method, &spec.url);
    for (k, v) in &spec.headers {
        req = req.set(k, v);
    }
    match req.send_string(&spec.body) {
        Ok(resp) => {
            let status = resp.status();
            let body = resp
                .into_string()
                .map_err(|e| ProviderError::Network(e.to_string()))?;
            Ok((status, body))
        }
        // ureq treats 4xx/5xx as an error; unwrap it back into (status, body).
        Err(ureq::Error::Status(code, resp)) => {
            let body = resp.into_string().unwrap_or_default();
            Ok((code, body))
        }
        Err(ureq::Error::Transport(t)) => Err(ProviderError::Network(t.to_string())),
    }
}
