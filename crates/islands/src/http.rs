use gloo_net::http::{Request, RequestBuilder, Response};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
struct ErrorBody {
    error: String,
}

async fn failure_message(response: Response, fallback: &str) -> String {
    let body = response.text().await.unwrap_or_default();
    let message = serde_json::from_str::<ErrorBody>(&body)
        .map(|parsed| parsed.error)
        .unwrap_or(body);
    if message.trim().is_empty() {
        fallback.to_string()
    } else {
        message
    }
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
    response.json::<R>().await.map_err(|error| error.to_string())
}

fn json_request<B: Serialize>(builder: RequestBuilder, body: &B) -> Result<Request, String> {
    builder.json(body).map_err(|error| error.to_string())
}

pub async fn get_json<R: DeserializeOwned>(url: &str, fallback: &str) -> Result<R, String> {
    decode(send(Request::get(url).build().map_err(|e| e.to_string())?, fallback).await?).await
}

pub async fn post_json<B: Serialize, R: DeserializeOwned>(
    url: &str,
    body: &B,
    fallback: &str,
) -> Result<R, String> {
    let request = json_request(Request::post(url), body)?;
    decode(send(request, fallback).await?).await
}

pub async fn post_json_ignoring_response<B: Serialize>(
    url: &str,
    body: &B,
    fallback: &str,
) -> Result<(), String> {
    let request = json_request(Request::post(url), body)?;
    send(request, fallback).await.map(|_| ())
}

pub async fn post_empty<R: DeserializeOwned>(url: &str, fallback: &str) -> Result<R, String> {
    let request = Request::post(url).build().map_err(|e| e.to_string())?;
    decode(send(request, fallback).await?).await
}

pub async fn post_empty_ignoring_response(url: &str, fallback: &str) -> Result<(), String> {
    let request = Request::post(url).build().map_err(|e| e.to_string())?;
    send(request, fallback).await.map(|_| ())
}

pub async fn patch_json<B: Serialize, R: DeserializeOwned>(
    url: &str,
    body: &B,
    fallback: &str,
) -> Result<R, String> {
    let request = json_request(Request::patch(url), body)?;
    decode(send(request, fallback).await?).await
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

pub async fn get_html_fragment(url: &str, signal: &web_sys::AbortSignal) -> Result<String, FragmentFailure> {
    let request = Request::get(url)
        .header("Accept", "text/html")
        .abort_signal(Some(signal))
        .build()
        .map_err(|_| FragmentFailure::Unavailable)?;
    let response = request.send().await.map_err(|_| FragmentFailure::Unavailable)?;
    if response.status() == UNAUTHORIZED || landed_on_login(&response) {
        return Err(FragmentFailure::SessionExpired);
    }
    if !response.ok() {
        return Err(FragmentFailure::Unavailable);
    }
    response.text().await.map_err(|_| FragmentFailure::Unavailable)
}
