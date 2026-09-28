use axum::http::header::{AUTHORIZATION, COOKIE};
use axum::http::HeaderMap;
use base64::prelude::*;
use chrono::Duration;
use domain::User;
use std::path::PathBuf;

pub const SESSION_COOKIE: &str = "calibre_session";

#[derive(Clone, Debug)]
pub struct SecurityConfig {
    pub allow_plugin_upload: bool,
    pub import_root: Option<PathBuf>,
    pub secure_cookies: bool,
    pub session_ttl: Duration,
}

impl Default for SecurityConfig {
    fn default() -> Self {
        Self {
            allow_plugin_upload: false,
            import_root: None,
            secure_cookies: false,
            session_ttl: Duration::days(30),
        }
    }
}

impl SecurityConfig {
    pub fn session_cookie(&self, token: &str) -> String {
        format!(
            "{SESSION_COOKIE}={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age={}{}",
            self.session_ttl.num_seconds(),
            self.secure_attribute()
        )
    }

    pub fn expired_session_cookie(&self) -> String {
        format!(
            "{SESSION_COOKIE}=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0{}",
            self.secure_attribute()
        )
    }

    fn secure_attribute(&self) -> &'static str {
        if self.secure_cookies {
            "; Secure"
        } else {
            ""
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct CurrentUser(pub Option<User>);

pub fn session_token_from(headers: &HeaderMap) -> Option<String> {
    headers
        .get_all(COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|header| header.split(';'))
        .filter_map(|cookie| cookie.trim().strip_prefix(SESSION_COOKIE)?.strip_prefix('='))
        .map(|token| token.trim().to_string())
        .find(|token| !token.is_empty())
}

pub struct BasicCredentials {
    pub username: String,
    pub password: String,
}

pub fn basic_credentials_from(headers: &HeaderMap) -> Option<BasicCredentials> {
    let encoded = headers
        .get(AUTHORIZATION)?
        .to_str()
        .ok()?
        .strip_prefix("Basic ")?;
    let decoded = String::from_utf8(BASE64_STANDARD.decode(encoded.trim()).ok()?).ok()?;
    let (username, password) = decoded.split_once(':')?;
    Some(BasicCredentials {
        username: username.to_string(),
        password: password.to_string(),
    })
}

pub fn is_safe_redirect_target(target: &str) -> bool {
    target.starts_with('/') && !target.starts_with("//") && !target.contains('\\')
}

pub fn percent_encode_component(raw: &str) -> String {
    raw.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => {
                (b as char).to_string()
            }
            other => format!("%{other:02X}"),
        })
        .collect()
}
