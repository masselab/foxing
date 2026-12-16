use super::upstream_error;
use chrono::{DateTime, Utc};
use domain::{DeviceAuthorization, DomainError, HardcoverTokens};
use oauth2::basic::BasicClient;
use oauth2::{
    AuthType, ClientId, DeviceAuthorizationUrl, EndpointNotSet, EndpointSet, HttpRequest,
    HttpResponse, RefreshToken, RevocationUrl, Scope, StandardDeviceAuthorizationResponse,
    TokenResponse, TokenUrl,
};

pub const HARDCOVER_SCOPES: [&str; 4] = [
    "read:me:content",
    "read:catalog",
    "read:library",
    "write:library",
];

type DeviceClient =
    BasicClient<EndpointNotSet, EndpointSet, EndpointNotSet, EndpointSet, EndpointSet>;

pub(super) struct HardcoverOauth {
    http: reqwest::Client,
    client: DeviceClient,
}

async fn send(http: reqwest::Client, request: HttpRequest) -> Result<HttpResponse, reqwest::Error> {
    let (parts, body) = request.into_parts();
    let response = http
        .request(parts.method, parts.uri.to_string())
        .headers(parts.headers)
        .body(body)
        .send()
        .await?;
    let mut answer = HttpResponse::new(Vec::new());
    *answer.status_mut() = response.status();
    *answer.headers_mut() = response.headers().clone();
    *answer.body_mut() = response.bytes().await?.to_vec();
    Ok(answer)
}

fn endpoint<T>(
    api_url: &str,
    path: &str,
    wrap: fn(String) -> Result<T, oauth2::url::ParseError>,
) -> Result<T, DomainError> {
    wrap(format!("{api_url}{path}")).map_err(|e| upstream_error("configuration", e))
}

fn expiry(seconds: Option<std::time::Duration>) -> Option<DateTime<Utc>> {
    seconds
        .and_then(|duration| chrono::Duration::from_std(duration).ok())
        .map(|duration| Utc::now() + duration)
}

impl HardcoverOauth {
    pub(super) fn new(
        http: reqwest::Client,
        client_id: &str,
        api_url: &str,
    ) -> Result<Self, DomainError> {
        let client = BasicClient::new(ClientId::new(client_id.to_string()))
            .set_auth_type(AuthType::RequestBody)
            .set_device_authorization_url(endpoint(
                api_url,
                "/oauth2/device",
                DeviceAuthorizationUrl::new,
            )?)
            .set_token_uri(endpoint(api_url, "/oauth2/token", TokenUrl::new)?)
            .set_revocation_url(endpoint(api_url, "/oauth2/revoke", RevocationUrl::new)?);
        Ok(Self { http, client })
    }

    fn tokens(response: &oauth2::basic::BasicTokenResponse) -> HardcoverTokens {
        HardcoverTokens {
            access_token: response.access_token().secret().clone(),
            refresh_token: response.refresh_token().map(|token| token.secret().clone()),
            expires_at: expiry(response.expires_in()),
        }
    }

    pub(super) async fn begin_device_authorization(
        &self,
    ) -> Result<DeviceAuthorization, DomainError> {
        let details: StandardDeviceAuthorizationResponse = self
            .client
            .exchange_device_code()
            .add_scopes(HARDCOVER_SCOPES.map(|scope| Scope::new(scope.to_string())))
            .request_async(&|request| send(self.http.clone(), request))
            .await
            .map_err(|e| upstream_error("sign-in", e))?;
        Ok(DeviceAuthorization {
            user_code: details.user_code().secret().clone(),
            verification_uri: details.verification_uri().to_string(),
            verification_uri_complete: details
                .verification_uri_complete()
                .map(|uri| uri.secret().clone()),
            expires_at: expiry(Some(details.expires_in())).unwrap_or_else(Utc::now),
            handle: serde_json::to_string(&details).map_err(|e| upstream_error("sign-in", e))?,
        })
    }

    pub(super) async fn await_device_tokens(
        &self,
        authorization: &DeviceAuthorization,
    ) -> Result<HardcoverTokens, DomainError> {
        let details: StandardDeviceAuthorizationResponse =
            serde_json::from_str(&authorization.handle)
                .map_err(|e| upstream_error("sign-in", e))?;
        let response = self
            .client
            .exchange_device_access_token(&details)
            .request_async(
                &|request| send(self.http.clone(), request),
                tokio::time::sleep,
                None,
            )
            .await
            .map_err(|e| match e {
                oauth2::RequestTokenError::ServerResponse(answer) => {
                    DomainError::AuthorizationError(format!(
                        "Hardcover sign-in was not completed: {}",
                        answer.error()
                    ))
                }
                other => upstream_error("sign-in", other),
            })?;
        Ok(Self::tokens(&response))
    }

    pub(super) async fn refresh(
        &self,
        tokens: &HardcoverTokens,
    ) -> Result<HardcoverTokens, DomainError> {
        let refresh = tokens.refresh_token.clone().ok_or_else(|| {
            DomainError::AuthenticationError(
                "The Hardcover sign-in expired; connect the account again".to_string(),
            )
        })?;
        let response = self
            .client
            .exchange_refresh_token(&RefreshToken::new(refresh))
            .request_async(&|request| send(self.http.clone(), request))
            .await
            .map_err(|e| match e {
                oauth2::RequestTokenError::ServerResponse(_) => DomainError::AuthenticationError(
                    "The Hardcover sign-in expired; connect the account again".to_string(),
                ),
                other => upstream_error("sign-in refresh", other),
            })?;
        let mut renewed = Self::tokens(&response);
        if renewed.refresh_token.is_none() {
            renewed.refresh_token = tokens.refresh_token.clone();
        }
        Ok(renewed)
    }

    pub(super) async fn revoke(&self, tokens: &HardcoverTokens) -> Result<(), DomainError> {
        let (token, hint) = match &tokens.refresh_token {
            Some(refresh) => (refresh.as_str(), "refresh_token"),
            None => (tokens.access_token.as_str(), "access_token"),
        };
        let revocation_url = self.client.revocation_url().url().clone();
        let response = self
            .http
            .post(revocation_url)
            .form(&[
                ("token", token),
                ("token_type_hint", hint),
                ("client_id", self.client.client_id().as_str()),
            ])
            .send()
            .await
            .map_err(|e| upstream_error("sign-out", e))?;
        if response.status().is_success() {
            Ok(())
        } else {
            Err(upstream_error("sign-out", response.status()))
        }
    }
}
