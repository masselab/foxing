use domain::{DomainError, MetadataSource, UpstreamFailure, UpstreamProblem};
use reqwest::{redirect, Client, StatusCode, Url};
use serde::de::DeserializeOwned;
use std::time::Duration;

const USER_AGENT: &str = concat!(
    "Foxing/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/masselab/foxing)"
);

#[derive(Clone, Copy, Debug)]
pub struct OnlineLookupLimits {
    pub timeout: Duration,
    pub connect_timeout: Duration,
    pub max_json_bytes: u64,
    pub max_cover_bytes: u64,
    pub max_redirects: usize,
}

impl Default for OnlineLookupLimits {
    fn default() -> Self {
        Self {
            timeout: Duration::from_secs(10),
            connect_timeout: Duration::from_secs(5),
            max_json_bytes: 2 * 1024 * 1024,
            max_cover_bytes: 5 * 1024 * 1024,
            max_redirects: 5,
        }
    }
}

#[derive(Clone, Debug)]
pub struct BoundedHttp {
    client: Client,
    limits: OnlineLookupLimits,
}

pub(super) fn failure(
    source: MetadataSource,
    problem: UpstreamProblem,
    detail: String,
) -> DomainError {
    DomainError::Upstream(UpstreamFailure {
        source,
        problem,
        status: None,
        detail,
    })
}

fn request_failure(source: MetadataSource, error: reqwest::Error) -> DomainError {
    let problem = if error.is_timeout() {
        UpstreamProblem::TimedOut
    } else {
        UpstreamProblem::Unreachable
    };
    let error = error.without_url();
    failure(source, problem, format!("request failed: {error}"))
}

impl BoundedHttp {
    pub fn new(limits: OnlineLookupLimits) -> Result<Self, DomainError> {
        let client = Client::builder()
            .user_agent(USER_AGENT)
            .timeout(limits.timeout)
            .connect_timeout(limits.connect_timeout)
            .redirect(redirect::Policy::limited(limits.max_redirects))
            .build()
            .map_err(|error| {
                DomainError::Internal(format!("Cannot build the HTTP client: {error}"))
            })?;
        Ok(Self { client, limits })
    }

    pub fn limits(&self) -> OnlineLookupLimits {
        self.limits
    }

    pub async fn get_bytes(
        &self,
        source: MetadataSource,
        url: Url,
        max_bytes: u64,
    ) -> Result<Vec<u8>, DomainError> {
        let mut response = self
            .client
            .get(url)
            .send()
            .await
            .map_err(|error| request_failure(source, error))?;
        let status = response.status();
        if status != StatusCode::OK {
            return Err(DomainError::Upstream(UpstreamFailure {
                source,
                problem: UpstreamProblem::ErrorStatus,
                status: Some(status.as_u16()),
                detail: format!("answered HTTP {status}"),
            }));
        }
        let too_large = || {
            failure(
                source,
                UpstreamProblem::TooLarge,
                format!("answer is larger than {max_bytes} bytes"),
            )
        };
        if response
            .content_length()
            .is_some_and(|length| length > max_bytes)
        {
            return Err(too_large());
        }
        let mut body = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|error| request_failure(source, error))?
        {
            if body.len() as u64 + chunk.len() as u64 > max_bytes {
                return Err(too_large());
            }
            body.extend_from_slice(&chunk);
        }
        Ok(body)
    }

    pub async fn get_json<T: DeserializeOwned>(
        &self,
        source: MetadataSource,
        url: Url,
    ) -> Result<T, DomainError> {
        let body = self
            .get_bytes(source, url, self.limits.max_json_bytes)
            .await?;
        serde_json::from_slice(&body).map_err(|error| {
            failure(
                source,
                UpstreamProblem::InvalidResponse,
                format!("answer is not the expected JSON: {error}"),
            )
        })
    }
}
