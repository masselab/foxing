use crate::security::forwarded_as_https;
use axum::http::header::HOST;
use axum::http::{HeaderMap, Uri};
use domain::DomainError;

const MAX_AUTHORITY_LENGTH: usize = 255;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublicOrigin(String);

impl PublicOrigin {
    pub fn of_request(
        uri: &Uri,
        headers: &HeaderMap,
        served_over_https: bool,
    ) -> Result<Self, DomainError> {
        let authority = match uri.authority() {
            Some(authority) => authority.as_str(),
            None => headers
                .get(HOST)
                .ok_or_else(|| {
                    DomainError::ValidationError("The request names no host".to_string())
                })?
                .to_str()
                .map_err(|_| {
                    DomainError::ValidationError("The request host is not ASCII".to_string())
                })?,
        };
        if authority.is_empty()
            || authority.len() > MAX_AUTHORITY_LENGTH
            || !authority.bytes().all(is_authority_byte)
        {
            return Err(DomainError::ValidationError(
                "The request host is not a valid host name".to_string(),
            ));
        }
        let scheme = if served_over_https || forwarded_as_https(headers) {
            "https"
        } else {
            "http"
        };
        Ok(Self(format!("{scheme}://{authority}")))
    }

    pub fn url_of(&self, path: &str) -> String {
        format!("{}{path}", self.0)
    }
}

fn is_authority_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b':' | b'[' | b']')
}
