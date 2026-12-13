//! Addresses of the Spotify Web API and accounts service.
//!
//! Normal use always talks to Spotify over HTTPS. Controlled tests can point
//! either service at a local fixture with `SPOTIFY_TUI_API_BASE_URL` or
//! `SPOTIFY_TUI_ACCOUNTS_BASE_URL`, like the existing Spotifyd control
//! overrides. Only plain HTTP on a loopback address is accepted, and any other
//! value is an error rather than being ignored, so an override can never send
//! a token to another host or quietly fall back to Spotify.

use std::{env, ffi::OsString};

use thiserror::Error;
use url::{Host, Url};

pub const API_BASE_URL_ENV: &str = "SPOTIFY_TUI_API_BASE_URL";
pub const ACCOUNTS_BASE_URL_ENV: &str = "SPOTIFY_TUI_ACCOUNTS_BASE_URL";

const API_BASE_URL: &str = "https://api.spotify.com/v1/";
const ACCOUNTS_BASE_URL: &str = "https://accounts.spotify.com/";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SpotifyEndpoints {
    api: Url,
    accounts: Url,
    local_override: bool,
}

impl SpotifyEndpoints {
    pub(crate) fn from_environment() -> Result<Self, EndpointError> {
        Self::from_values(
            env::var_os(API_BASE_URL_ENV),
            env::var_os(ACCOUNTS_BASE_URL_ENV),
        )
    }

    fn from_values(
        api: Option<OsString>,
        accounts: Option<OsString>,
    ) -> Result<Self, EndpointError> {
        let local_override = api.is_some() || accounts.is_some();
        Ok(Self {
            api: base_url(API_BASE_URL_ENV, api, API_BASE_URL)?,
            accounts: base_url(ACCOUNTS_BASE_URL_ENV, accounts, ACCOUNTS_BASE_URL)?,
            local_override,
        })
    }

    pub(crate) fn api(&self, path: &str) -> Result<Url, url::ParseError> {
        self.api.join(path)
    }

    pub(crate) fn authorize_url(&self) -> Url {
        self.accounts
            .join("authorize")
            .expect("a validated base URL accepts a relative path")
    }

    pub(crate) fn token_url(&self) -> Url {
        self.accounts
            .join("api/token")
            .expect("a validated base URL accepts a relative path")
    }

    /// A loopback test service has no certificate, so plain HTTP is allowed
    /// only while an override is in effect.
    pub(crate) const fn allows_plain_http(&self) -> bool {
        self.local_override
    }
}

fn base_url(
    variable: &'static str,
    value: Option<OsString>,
    default: &str,
) -> Result<Url, EndpointError> {
    let Some(value) = value else {
        return Ok(Url::parse(default).expect("Spotify base URLs are valid"));
    };
    let text = value.to_string_lossy().into_owned();
    let invalid = || EndpointError {
        variable,
        value: text.clone(),
    };
    let mut url = Url::parse(&text).map_err(|_| invalid())?;
    let loopback = match url.host() {
        Some(Host::Ipv4(address)) => address.is_loopback(),
        Some(Host::Ipv6(address)) => address.is_loopback(),
        Some(Host::Domain(_)) | None => false,
    };
    if url.scheme() != "http"
        || !loopback
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(invalid());
    }
    if !url.path().ends_with('/') {
        let path = format!("{}/", url.path());
        url.set_path(&path);
    }
    Ok(url)
}

#[derive(Debug, Clone, Error, PartialEq, Eq)]
#[error(
    "{variable} must be an http:// URL on 127.0.0.1 or [::1] for a local test service, not '{value}'"
)]
pub struct EndpointError {
    variable: &'static str,
    value: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn endpoints(
        api: Option<&str>,
        accounts: Option<&str>,
    ) -> Result<SpotifyEndpoints, EndpointError> {
        SpotifyEndpoints::from_values(api.map(OsString::from), accounts.map(OsString::from))
    }

    #[test]
    fn without_overrides_every_request_goes_to_spotify_over_https() {
        let endpoints = endpoints(None, None).expect("defaults are valid");

        assert_eq!(
            endpoints.api("me/player/play").unwrap().as_str(),
            "https://api.spotify.com/v1/me/player/play"
        );
        assert_eq!(
            endpoints.authorize_url().as_str(),
            "https://accounts.spotify.com/authorize"
        );
        assert_eq!(
            endpoints.token_url().as_str(),
            "https://accounts.spotify.com/api/token"
        );
        assert!(!endpoints.allows_plain_http());
    }

    #[test]
    fn loopback_overrides_replace_each_service_independently() {
        let endpoints = endpoints(Some("http://127.0.0.1:4100/v1"), Some("http://[::1]:4200/"))
            .expect("loopback overrides are accepted");

        assert_eq!(
            endpoints.api("search").unwrap().as_str(),
            "http://127.0.0.1:4100/v1/search"
        );
        assert_eq!(
            endpoints.token_url().as_str(),
            "http://[::1]:4200/api/token"
        );
        assert!(endpoints.allows_plain_http());

        let api_only = self::endpoints(Some("http://127.0.0.1:4100/v1/"), None).unwrap();
        assert_eq!(
            api_only.authorize_url().as_str(),
            "https://accounts.spotify.com/authorize"
        );
    }

    #[test]
    fn overrides_that_could_leave_the_machine_are_rejected() {
        for value in [
            "https://127.0.0.1:4100/v1/",
            "http://localhost:4100/v1/",
            "http://192.168.1.10:4100/v1/",
            "http://api.spotify.com/v1/",
            "http://user:secret@127.0.0.1:4100/v1/",
            "http://127.0.0.1:4100/v1/?debug=1",
            "not a url",
            "",
        ] {
            let error =
                endpoints(Some(value), None).expect_err("a non-loopback override must be rejected");
            assert!(
                error.to_string().contains(API_BASE_URL_ENV),
                "error should name the variable: {error}"
            );
            assert!(endpoints(None, Some(value)).is_err(), "{value}");
        }
    }
}
