use super::upstream_error;
use domain::DomainError;
use graphql_client::{QueryBody, Response};
use serde::de::DeserializeOwned;

pub(super) struct GraphqlClient {
    http: reqwest::Client,
    endpoint: String,
}

impl GraphqlClient {
    pub(super) fn new(http: reqwest::Client, endpoint: String) -> Self {
        Self { http, endpoint }
    }

    pub(super) async fn run<D: DeserializeOwned>(
        &self,
        access_token: &str,
        operation_name: &'static str,
        query: &'static str,
        variables: serde_json::Value,
    ) -> Result<D, DomainError> {
        let body = QueryBody {
            variables,
            query,
            operation_name,
        };
        let response = self
            .http
            .post(&self.endpoint)
            .bearer_auth(access_token)
            .json(&body)
            .send()
            .await
            .map_err(|e| upstream_error(operation_name, e))?;
        let status = response.status();
        if status == reqwest::StatusCode::UNAUTHORIZED {
            return Err(DomainError::AuthenticationError(
                "Hardcover refused the saved sign-in; connect the account again".to_string(),
            ));
        }
        if !status.is_success() {
            return Err(upstream_error(operation_name, status));
        }
        let parsed: Response<D> = response
            .json()
            .await
            .map_err(|e| upstream_error(operation_name, e))?;
        if let Some(error) = parsed.errors.unwrap_or_default().into_iter().next() {
            return Err(upstream_error(operation_name, error.message));
        }
        parsed
            .data
            .ok_or_else(|| upstream_error(operation_name, "empty answer"))
    }
}
