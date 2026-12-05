use crate::client_address::{ClientSignInLimit, NetworkGateways, TrustedProxies, UnknownClientNotice};
use application::LoginThrottlePolicy;
use axum::http::header::{ACCEPT, AUTHORIZATION, COOKIE};
use axum::http::HeaderMap;
use base64::prelude::*;
use chrono::Duration;
use domain::User;
use std::path::PathBuf;

pub const SESSION_COOKIE: &str = "foxing_session";

#[derive(Clone, Debug)]
pub struct SecurityConfig {
    pub allow_plugin_upload: bool,
    pub import_root: Option<PathBuf>,
    pub secure_cookies: bool,
    pub session_ttl: Duration,
    pub trusted_proxies: TrustedProxies,
    pub network_gateways: NetworkGateways,
    pub client_signin_limit: ClientSignInLimit,
    pub unknown_client_notice: UnknownClientNotice,
    pub login_throttle: LoginThrottlePolicy,
}

impl Default for SecurityConfig {
    fn default() -> Self {
        Self {
            allow_plugin_upload: false,
            import_root: None,
            secure_cookies: false,
            session_ttl: Duration::days(30),
            trusted_proxies: TrustedProxies::default(),
            network_gateways: NetworkGateways::default(),
            client_signin_limit: ClientSignInLimit::On,
            unknown_client_notice: UnknownClientNotice::default(),
            login_throttle: LoginThrottlePolicy::STANDARD,
        }
    }
}

impl SecurityConfig {
    pub fn session_cookie(&self, token: &str, request_headers: &HeaderMap) -> String {
        format!(
            "{SESSION_COOKIE}={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age={}{}",
            self.session_ttl.num_seconds(),
            self.secure_attribute(request_headers)
        )
    }

    pub fn expired_session_cookie(&self, request_headers: &HeaderMap) -> String {
        format!(
            "{SESSION_COOKIE}=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0{}",
            self.secure_attribute(request_headers)
        )
    }

    fn secure_attribute(&self, request_headers: &HeaderMap) -> &'static str {
        if self.secure_cookies || forwarded_as_https(request_headers) {
            "; Secure"
        } else {
            ""
        }
    }
}

pub fn forwarded_as_https(headers: &HeaderMap) -> bool {
    headers
        .get("x-forwarded-proto")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(',').next())
        .is_some_and(|proto| proto.trim().eq_ignore_ascii_case("https"))
}

#[derive(Clone, Debug)]
pub struct CurrentUser(pub Option<User>);

pub fn session_token_from(headers: &HeaderMap) -> Option<String> {
    headers
        .get_all(COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|header| header.split(';'))
        .filter_map(|cookie| {
            cookie
                .trim()
                .strip_prefix(SESSION_COOKIE)?
                .strip_prefix('=')
        })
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
    target.starts_with('/')
        && !target.starts_with("//")
        && !target.contains('\\')
        && !target.chars().any(char::is_control)
}

pub fn percent_encode_path(raw: &str) -> String {
    let mut encoded = String::with_capacity(raw.len());
    for byte in raw.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => {
                encoded.push(char::from(byte));
            }
            other => encoded.push_str(&format!("%{other:02X}")),
        }
    }
    encoded
}

pub fn prefers_html(headers: &HeaderMap) -> bool {
    headers
        .get(ACCEPT)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|accept| accept.contains("text/html"))
}
