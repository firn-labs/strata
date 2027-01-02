//! Who is calling: what both services need to agree on (ACCESS-11).
//!
//! `strata-server` owns accounts and sessions. The workflow engine passes a
//! caller's credentials on to `GET /auth/me` and works with the [`Identity`]
//! it gets back.

use serde::{Deserialize, Serialize};

use crate::Actor;

/// The cookie a browser session is kept in.
pub const SESSION_COOKIE: &str = "strata_session";

/// The signed-in caller, as returned by `GET /auth/me`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Identity {
    pub user: String,
    pub display_name: String,
    pub groups: Vec<String>,
    /// May manage accounts, folders, and policies. Being an administrator
    /// does not by itself open anybody's documents.
    pub administrator: bool,
    /// A Strata service rather than a person.
    pub service: bool,
}

impl Identity {
    pub fn into_actor(self) -> Actor {
        Actor {
            user: self.user,
            groups: self.groups,
            via: None,
        }
    }
}

/// The token in an `Authorization: Bearer <token>` header.
pub fn bearer_token(authorization: &str) -> Option<&str> {
    let (scheme, token) = authorization.split_once(' ')?;
    scheme.eq_ignore_ascii_case("bearer").then(|| token.trim())
}

/// The value of cookie `name` in a `Cookie` header.
pub fn cookie<'a>(header: &'a str, name: &str) -> Option<&'a str> {
    header
        .split(';')
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(key, _)| *key == name)
        .map(|(_, value)| value)
}

/// Whether a browser sent this request from another origin's page.
///
/// Browsers attach cookies by themselves, so changes authorized by a cookie
/// must come from our own pages. Takes the `Sec-Fetch-Site`, `Origin`, and
/// `Host` headers; the first is missing on plain HTTP, and clients that are
/// not browsers send neither of the first two.
pub fn is_cross_origin(fetch_site: Option<&str>, origin: Option<&str>, host: Option<&str>) -> bool {
    match (fetch_site, origin) {
        (Some(site), _) => !matches!(site, "same-origin" | "none"),
        (None, Some(origin)) => origin.split_once("://").map(|(_, rest)| rest) != host,
        (None, None) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_credentials_in_headers() {
        assert_eq!(bearer_token("Bearer abc"), Some("abc"));
        assert_eq!(bearer_token("Basic abc"), None);
        assert_eq!(
            cookie("a=1; strata_session=x=y", SESSION_COOKIE),
            Some("x=y")
        );
        assert_eq!(cookie("not_strata_session=x", SESSION_COOKIE), None);
    }

    #[test]
    fn recognizes_requests_from_other_origins() {
        let host = Some("dms.example:8000");
        assert!(!is_cross_origin(None, None, host));
        assert!(!is_cross_origin(Some("same-origin"), None, host));
        assert!(is_cross_origin(Some("same-site"), None, host));
        assert!(!is_cross_origin(
            None,
            Some("http://dms.example:8000"),
            host
        ));
        assert!(is_cross_origin(None, Some("http://dms.example:9000"), host));
        assert!(is_cross_origin(None, Some("null"), host));
    }
}
