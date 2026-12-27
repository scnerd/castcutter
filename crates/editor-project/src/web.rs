//! How the app reaches the web.

use std::time::Duration;
use ureq::config::ConfigBuilder;
use ureq::tls::{RootCerts, TlsConfig};
use ureq::typestate::AgentScope;

/// An agent that gives up on one answer after `patience`. It trusts what the computer trusts, since
/// some networks and virus scanners put a certificate of their own in between.
pub(crate) fn agent(patience: Duration) -> ConfigBuilder<AgentScope> {
    let trust = TlsConfig::builder()
        .root_certs(RootCerts::PlatformVerifier)
        .build();
    ureq::Agent::config_builder()
        .timeout_global(Some(patience))
        .tls_config(trust)
}

/// Whether an address is on this computer, which a proxy could not reach.
pub(crate) fn is_here(url: &str) -> bool {
    let Ok(uri) = url.parse::<ureq::http::Uri>() else {
        return false;
    };
    matches!(uri.host(), Some(host) if host == "localhost" || host == "[::1]" || host.starts_with("127."))
}

#[cfg(test)]
mod tests {
    use super::is_here;

    #[test]
    fn a_model_on_this_computer_is_asked_without_a_proxy() {
        assert!(is_here("http://localhost:11434/v1"));
        assert!(is_here("http://127.0.0.1:8080/v1"));
        assert!(is_here("http://[::1]:11434/v1"));
        assert!(!is_here("https://api.example.com/v1"));
        assert!(!is_here("http://localhost.example.com/v1"));
    }
}
