use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Form, Json, Router};
use infrastructure::hardcover::HardcoverConfig;
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

fn parse_time(raw: &str) -> chrono::DateTime<chrono::FixedOffset> {
    chrono::DateTime::parse_from_rfc3339(raw).unwrap()
}

pub const KNOWN_ISBN: &str = "9780441013593";
pub const HARDCOVER_USERNAME: &str = "lecteur";

#[derive(Clone, Debug, PartialEq)]
pub struct GraphqlCall {
    pub operation: String,
    pub variables: Value,
    pub authorization: String,
}

#[derive(Default)]
pub struct Recorded {
    pub token_polls: usize,
    pub calls: Vec<GraphqlCall>,
    pub revoked: Vec<String>,
    pub library: Vec<Value>,
}

#[derive(Clone, Default)]
struct StandIn {
    recorded: Arc<Mutex<Recorded>>,
}

impl StandIn {
    fn library_changes(&self, variables: &Value) -> Vec<Value> {
        let since = variables["since"].as_str().map(parse_time);
        let asks_for_known = variables["isbns"]
            .as_array()
            .is_some_and(|isbns| isbns.iter().any(|isbn| isbn == KNOWN_ISBN));
        self.recorded
            .lock()
            .unwrap()
            .library
            .iter()
            .filter(|entry| {
                asks_for_known && Some(parse_time(entry["updated_at"].as_str().unwrap())) > since
            })
            .cloned()
            .collect()
    }

    fn count_token_poll(&self) -> usize {
        let mut recorded = self.recorded.lock().unwrap();
        recorded.token_polls += 1;
        recorded.token_polls
    }
}

pub struct HardcoverStandIn {
    pub config: HardcoverConfig,
    recorded: Arc<Mutex<Recorded>>,
}

impl HardcoverStandIn {
    pub async fn start() -> Self {
        let stand_in = StandIn::default();
        let recorded = Arc::clone(&stand_in.recorded);
        let router = Router::new()
            .route("/oauth2/device", post(device))
            .route("/oauth2/token", post(token))
            .route("/oauth2/revoke", post(revoke))
            .route("/v1/graphql", post(graphql))
            .with_state(stand_in);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        Self {
            config: HardcoverConfig {
                client_id: "foxing-test-client".to_string(),
                api_url: format!("http://{address}"),
            },
            recorded,
        }
    }

    pub fn calls(&self, operation: &str) -> Vec<GraphqlCall> {
        self.recorded
            .lock()
            .unwrap()
            .calls
            .iter()
            .filter(|call| call.operation == operation)
            .cloned()
            .collect()
    }

    pub fn shelve(&self, status_id: i64, updated_at: &str) {
        self.recorded.lock().unwrap().library.push(json!({
            "id": 900,
            "book_id": 70,
            "edition_id": 7,
            "status_id": status_id,
            "updated_at": updated_at,
            "book": { "editions": [{ "isbn_13": KNOWN_ISBN }] }
        }));
    }

    pub fn revoked(&self) -> Vec<String> {
        self.recorded.lock().unwrap().revoked.clone()
    }
}

#[derive(Deserialize)]
struct DeviceForm {
    client_id: String,
}

#[derive(Deserialize)]
struct TokenForm {
    grant_type: String,
}

#[derive(Deserialize)]
struct RevokeForm {
    token: String,
}

async fn device(Form(form): Form<DeviceForm>) -> Json<Value> {
    assert_eq!(form.client_id, "foxing-test-client");
    Json(json!({
        "device_code": "device-code-1",
        "user_code": "WDJB-MJHT",
        "verification_uri": "https://hardcover.app/link",
        "verification_uri_complete": "https://hardcover.app/link?code=WDJB-MJHT",
        "expires_in": 900,
        "interval": 1
    }))
}

fn tokens(generation: usize) -> Json<Value> {
    Json(json!({
        "access_token": format!("hc_at_{generation}"),
        "refresh_token": format!("hc_rt_{generation}"),
        "token_type": "bearer",
        "expires_in": 604800
    }))
}

async fn token(State(stand_in): State<StandIn>, Form(form): Form<TokenForm>) -> Response {
    if form.grant_type == "refresh_token" {
        return tokens(2).into_response();
    }
    if stand_in.count_token_poll() == 1 {
        (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "authorization_pending" })),
        )
            .into_response()
    } else {
        tokens(1).into_response()
    }
}

async fn revoke(State(stand_in): State<StandIn>, Form(form): Form<RevokeForm>) -> StatusCode {
    stand_in.recorded.lock().unwrap().revoked.push(form.token);
    StatusCode::OK
}

async fn graphql(
    State(stand_in): State<StandIn>,
    headers: axum::http::HeaderMap,
    Json(body): Json<Value>,
) -> Json<Value> {
    let operation = body["operationName"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    let variables = body["variables"].clone();
    let authorization = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .to_string();
    let added_before = !stand_in
        .recorded
        .lock()
        .unwrap()
        .calls
        .iter()
        .any(|call| call.operation == "AddToLibrary");
    stand_in.recorded.lock().unwrap().calls.push(GraphqlCall {
        operation: operation.clone(),
        variables: variables.clone(),
        authorization,
    });
    let library = stand_in.library_changes(&variables);
    let data = match operation.as_str() {
        "Me" => json!({ "me": [{ "id": 42, "username": HARDCOVER_USERNAME }] }),
        "EditionByIsbn" if variables["isbn"] == KNOWN_ISBN => {
            json!({ "editions": [{ "id": 7, "book_id": 70 }] })
        }
        "EditionByIsbn" => json!({ "editions": [] }),
        "LibraryEntry" if added_before => json!({ "user_books": [] }),
        "LibraryEntry" => json!({ "user_books": [{ "id": 900 }] }),
        "AddToLibrary" => json!({ "insert_user_book": { "id": 900, "error": null } }),
        "LibraryChanges" => json!({ "user_books": library }),
        "SetStatus" => json!({ "update_user_book": { "id": variables["id"], "error": null } }),
        other => panic!("unexpected Hardcover operation {other}"),
    };
    Json(json!({ "data": data }))
}
