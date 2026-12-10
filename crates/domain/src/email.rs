use crate::errors::DomainError;
use crate::invalid_input::{InputField, InputProblem, InvalidInput};
use serde::{Deserialize, Serialize};
use std::fmt;

const MIN_LENGTH: usize = 5;
const MAX_LENGTH: usize = 254;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct EmailAddress(String);

impl EmailAddress {
    pub fn parse(raw: &str) -> Result<Self, DomainError> {
        let candidate = raw.trim();
        let invalid = |reason: &'static str| {
            DomainError::InvalidInput(InvalidInput::new(
                InputField::EmailAddress,
                InputProblem::Malformed { reason },
            ))
        };
        if !(MIN_LENGTH..=MAX_LENGTH).contains(&candidate.len()) {
            return Err(invalid("length must be between 5 and 254 characters"));
        }
        if candidate
            .chars()
            .any(|c| c.is_whitespace() || c.is_control())
        {
            return Err(invalid("must not contain whitespace"));
        }
        let (local, domain) = candidate
            .split_once('@')
            .ok_or_else(|| invalid("must contain '@'"))?;
        if local.is_empty() || domain.contains('@') {
            return Err(invalid(
                "must contain exactly one '@' after a non-empty local part",
            ));
        }
        let domain_is_dotted = domain.contains('.')
            && !domain.starts_with('.')
            && !domain.ends_with('.')
            && !domain.contains("..");
        if !domain_is_dotted {
            return Err(invalid("domain must contain a '.' between labels"));
        }
        Ok(Self(candidate.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for EmailAddress {
    type Error = DomainError;

    fn try_from(raw: String) -> Result<Self, Self::Error> {
        Self::parse(&raw)
    }
}

impl From<EmailAddress> for String {
    fn from(email: EmailAddress) -> Self {
        email.0
    }
}

impl fmt::Display for EmailAddress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::EmailAddress;

    #[test]
    fn accepts_ordinary_addresses_and_trims() {
        assert_eq!(
            EmailAddress::parse("  reader@kindle.com ")
                .unwrap()
                .as_str(),
            "reader@kindle.com"
        );
    }

    #[test]
    fn rejects_malformed_addresses() {
        for bad in [
            "",
            "a@b",
            "no-at.example",
            "@example.com",
            "a@@example.com",
            "a@example.",
            "a@.example.com",
            "a b@example.com",
            "a@exa..mple.com",
        ] {
            assert!(EmailAddress::parse(bad).is_err(), "accepted {bad:?}");
        }
    }
}
