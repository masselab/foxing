use crate::lang::Lang;
use crate::problem::{refusal_for_status, InvalidInput};
use gloo_net::http::{Request, RequestBuilder, Response};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
struct ErrorBody {
    error: String,
    code: Option<String>,
    invalid_input: Option<InvalidInput>,
}

pub struct Failure {
    pub message: String,
    pub code: Option<String>,
    pub status: Option<u16>,
    pub invalid_input: Option<InvalidInput>,
}

impl Failure {
    fn unsent(message: String) -> Self {
        Self {
            message,
            code: None,
            status: None,
            invalid_input: None,
        }
    }

    pub fn reason(&self, lang: Lang) -> Option<String> {
        match (self.invalid_input, self.status) {
            (Some(problem), _) => Some(problem.describe(lang)),
            (None, Some(status)) => refusal_for_status(lang, status).map(str::to_string),
            (None, None) => None,
        }
    }

    pub fn explained(&self, lang: Lang, headline: &str) -> String {
        match self.reason(lang) {
            Some(reason) => format!("{headline}{}{reason}", lang.pick(" : ", ": ")),
            None => format!("{headline}."),
        }
    }
}

async fn failure(response: Response, fallback: &str) -> Failure {
    let status = response.status();
    let body = response.text().await.unwrap_or_default();
    let (message, code, invalid_input) = match serde_json::from_str::<ErrorBody>(&body) {
        Ok(parsed) => (parsed.error, parsed.code, parsed.invalid_input),
        Err(_) => (body, None, None),
    };
    let message = if message.trim().is_empty() {
        fallback.to_string()
    } else {
        message
    };
    Failure {
        message,
        code,
        status: Some(status),
        invalid_input,
    }
}

async fn send_reporting_failure(request: Request, fallback: &str) -> Result<Response, Failure> {
    let response = request
        .send()
        .await
        .map_err(|error| Failure::unsent(error.to_string()))?;
    if response.ok() {
        Ok(response)
    } else {
        Err(failure(response, fallback).await)
    }
}

async fn failure_message(response: Response, fallback: &str) -> String {
    failure(response, fallback).await.message
}

async fn checked(response: Response, fallback: &str) -> Result<Response, String> {
    if response.ok() {
        Ok(response)
    } else {
        Err(failure_message(response, fallback).await)
    }
}

async fn send(request: gloo_net::http::Request, fallback: &str) -> Result<Response, String> {
    let response = request.send().await.map_err(|error| error.to_string())?;
    checked(response, fallback).await
}

async fn decode<R: DeserializeOwned>(response: Response) -> Result<R, String> {
    response
        .json::<R>()
        .await
        .map_err(|error| error.to_string())
}

fn json_request<B: Serialize>(builder: RequestBuilder, body: &B) -> Result<Request, String> {
    builder.json(body).map_err(|error| error.to_string())
}

pub async fn get_json<R: DeserializeOwned>(url: &str, fallback: &str) -> Result<R, String> {
    decode(
        send(
            Request::get(url).build().map_err(|e| e.to_string())?,
            fallback,
        )
        .await?,
    )
    .await
}

pub async fn get_json_reporting_failure<R: DeserializeOwned>(
    url: &str,
    fallback: &str,
) -> Result<R, Failure> {
    let request = Request::get(url)
        .build()
        .map_err(|error| Failure::unsent(error.to_string()))?;
    send_reporting_failure(request, fallback)
        .await?
        .json::<R>()
        .await
        .map_err(|error| Failure::unsent(error.to_string()))
}

pub async fn post_json_reporting_failure<B: Serialize>(
    url: &str,
    body: &B,
    fallback: &str,
) -> Result<(), Failure> {
    let request = json_request(Request::post(url), body).map_err(Failure::unsent)?;
    send_reporting_failure(request, fallback).await.map(|_| ())
}

async fn send_json_explaining_failure<B: Serialize, R: DeserializeOwned>(
    builder: RequestBuilder,
    body: &B,
    fallback: &str,
) -> Result<R, Failure> {
    let request = json_request(builder, body).map_err(Failure::unsent)?;
    let response = send_reporting_failure(request, fallback).await?;
    response
        .json::<R>()
        .await
        .map_err(|error| Failure::unsent(error.to_string()))
}

pub async fn post_json_explaining_failure<B: Serialize, R: DeserializeOwned>(
    url: &str,
    body: &B,
    fallback: &str,
) -> Result<R, Failure> {
    send_json_explaining_failure(Request::post(url), body, fallback).await
}

pub async fn post_empty<R: DeserializeOwned>(url: &str, fallback: &str) -> Result<R, String> {
    let request = Request::post(url).build().map_err(|e| e.to_string())?;
    decode(send(request, fallback).await?).await
}

pub async fn post_empty_ignoring_response(url: &str, fallback: &str) -> Result<(), String> {
    let request = Request::post(url).build().map_err(|e| e.to_string())?;
    send(request, fallback).await.map(|_| ())
}

pub async fn put_json_ignoring_response<B: Serialize>(
    url: &str,
    body: &B,
    fallback: &str,
) -> Result<(), String> {
    send(json_request(Request::put(url), body)?, fallback)
        .await
        .map(|_| ())
}

pub async fn delete_ignoring_response(url: &str, fallback: &str) -> Result<(), String> {
    let request = Request::delete(url).build().map_err(|e| e.to_string())?;
    send(request, fallback).await.map(|_| ())
}

pub async fn patch_json<B: Serialize, R: DeserializeOwned>(
    url: &str,
    body: &B,
    fallback: &str,
) -> Result<R, Failure> {
    send_json_explaining_failure(Request::patch(url), body, fallback).await
}

pub async fn put_json<B: Serialize, R: DeserializeOwned>(
    url: &str,
    body: &B,
    fallback: &str,
) -> Result<R, Failure> {
    send_json_explaining_failure(Request::put(url), body, fallback).await
}

pub enum FragmentFailure {
    SessionExpired,
    Unavailable,
}

const LOGIN_PATH: &str = "/login";
const UNAUTHORIZED: u16 = 401;

fn landed_on_login(response: &Response) -> bool {
    response.redirected()
        && web_sys::Url::new(&response.url()).is_ok_and(|url| url.pathname() == LOGIN_PATH)
}

pub async fn get_html_fragment(
    url: &str,
    signal: &web_sys::AbortSignal,
) -> Result<String, FragmentFailure> {
    let request = Request::get(url)
        .header("Accept", "text/html")
        .abort_signal(Some(signal))
        .build()
        .map_err(|_| FragmentFailure::Unavailable)?;
    let response = request
        .send()
        .await
        .map_err(|_| FragmentFailure::Unavailable)?;
    if response.status() == UNAUTHORIZED || landed_on_login(&response) {
        return Err(FragmentFailure::SessionExpired);
    }
    if !response.ok() {
        return Err(FragmentFailure::Unavailable);
    }
    response
        .text()
        .await
        .map_err(|_| FragmentFailure::Unavailable)
}
