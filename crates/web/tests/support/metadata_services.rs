use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use base64::Engine;
use infrastructure::online_metadata::{ApiKey, OnlineMetadataServices, Url};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::net::TcpListener;

pub const ONE_PIXEL_PNG: &str =
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
pub const NOT_AN_IMAGE_COVER: &str = "666";
pub const GOOGLE_BOOKS_KEY: &str = "test-key";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Behaviour {
    Answers,
    FailsWithStatus,
    Hangs,
    AnswersTooMuch,
}

#[derive(Clone)]
struct StandIn {
    open_library: Behaviour,
    google_books: Behaviour,
    requests: Arc<Mutex<Vec<String>>>,
}

pub struct MetadataStandIns {
    pub base: Url,
    requests: Arc<Mutex<Vec<String>>>,
}

impl MetadataStandIns {
    pub async fn start(open_library: Behaviour, google_books: Behaviour) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind stand-in");
        let address = listener.local_addr().expect("stand-in address");
        let requests = Arc::new(Mutex::new(Vec::new()));
        let state = StandIn {
            open_library,
            google_books,
            requests: requests.clone(),
        };
        let router = Router::new()
            .route("/search.json", get(open_library_search))
            .route("/works/:file", get(open_library_work))
            .route("/b/id/:file", get(open_library_cover))
            .route("/books/v1/volumes", get(google_volumes))
            .route("/books/content", get(google_cover))
            .with_state(state);
        tokio::spawn(async move {
            axum::serve(listener, router).await.expect("serve stand-in");
        });
        Self {
            base: Url::parse(&format!("http://{address}")).expect("stand-in URL"),
            requests,
        }
    }

    pub fn services(&self) -> OnlineMetadataServices {
        OnlineMetadataServices {
            open_library: self.base.clone(),
            open_library_covers: self.base.clone(),
            google_books: self.base.clone(),
            google_books_covers: self.base.clone(),
            google_books_api_key: ApiKey::new(GOOGLE_BOOKS_KEY),
        }
    }

    pub fn requests(&self) -> Vec<String> {
        self.requests.lock().expect("requests lock").clone()
    }
}

fn png() -> Vec<u8> {
    base64::engine::general_purpose::STANDARD
        .decode(ONE_PIXEL_PNG)
        .expect("fixture PNG")
}

async fn misbehave(behaviour: Behaviour) -> Option<Response> {
    match behaviour {
        Behaviour::Answers => None,
        Behaviour::FailsWithStatus => {
            Some((StatusCode::INTERNAL_SERVER_ERROR, "upstream broke").into_response())
        }
        Behaviour::Hangs => {
            tokio::time::sleep(Duration::from_secs(30)).await;
            Some(StatusCode::OK.into_response())
        }
        Behaviour::AnswersTooMuch => Some(
            (
                [("content-type", "application/json")],
                format!(
                    "{{\"docs\":[],\"items\":[],\"pad\":\"{}\"}}",
                    "x".repeat(4 * 1024 * 1024)
                ),
            )
                .into_response(),
        ),
    }
}

fn record(state: &StandIn, path: &str, query: &HashMap<String, String>) {
    let mut keys: Vec<_> = query
        .iter()
        .map(|(key, value)| format!("{key}={value}"))
        .collect();
    keys.sort();
    state
        .requests
        .lock()
        .expect("requests lock")
        .push(format!("{path}?{}", keys.join("&")));
}

async fn open_library_search(
    State(state): State<StandIn>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    record(&state, "/search.json", &query);
    if let Some(response) = misbehave(state.open_library).await {
        return response;
    }
    axum::Json(serde_json::json!({
        "numFound": 2,
        "docs": [
            {
                "key": "/works/OL1W",
                "title": "Dune",
                "author_name": ["Frank Herbert"],
                "first_publish_year": 1965,
                "publisher": ["Chilton Books"],
                "isbn": ["0441172717"],
                "language": ["eng", "fre"],
                "cover_i": 42,
                "editions": {
                    "numFound": 1,
                    "docs": [{
                        "title": "Dune",
                        "publisher": ["Pocket"],
                        "isbn": ["2266320483", "9782266320481"],
                        "language": ["fre"],
                        "publish_date": ["October 2021"],
                        "cover_i": 43
                    }]
                }
            },
            {
                "key": "/works/OL2W",
                "title": "Dune Messiah",
                "author_name": ["Frank Herbert"],
                "first_publish_year": 1969
            }
        ]
    }))
    .into_response()
}

async fn open_library_work(State(state): State<StandIn>, Path(file): Path<String>) -> Response {
    record(&state, &format!("/works/{file}"), &HashMap::new());
    match file.as_str() {
        "OL1W.json" => axum::Json(serde_json::json!({
            "description": {"type": "/type/text", "value": "A desert planet and its spice."}
        }))
        .into_response(),
        _ => axum::Json(serde_json::json!({"title": "Dune Messiah"})).into_response(),
    }
}

async fn open_library_cover(State(state): State<StandIn>, Path(file): Path<String>) -> Response {
    record(&state, &format!("/b/id/{file}"), &HashMap::new());
    if file.starts_with(NOT_AN_IMAGE_COVER) {
        return ([("content-type", "image/jpeg")], "<html>not a cover</html>").into_response();
    }
    ([("content-type", "image/png")], png()).into_response()
}

async fn google_volumes(
    State(state): State<StandIn>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    record(&state, "/books/v1/volumes", &query);
    if let Some(response) = misbehave(state.google_books).await {
        return response;
    }
    axum::Json(serde_json::json!({
        "kind": "books#volumes",
        "items": [{
            "id": "gb-Dune_1",
            "volumeInfo": {
                "title": "Dune",
                "subtitle": "Le cycle de Dune 1",
                "authors": ["Frank Herbert"],
                "publisher": "Robert Laffont",
                "publishedDate": "2012-03-01",
                "description": "<p>Sur <b>Arrakis</b>, l&#39;épice.</p>",
                "industryIdentifiers": [
                    {"type": "ISBN_10", "identifier": "2221127566"},
                    {"type": "ISBN_13", "identifier": "9782221127568"}
                ],
                "language": "fr",
                "imageLinks": {"thumbnail": "http://books.google.com/books/content?id=gb-Dune_1"}
            }
        }]
    }))
    .into_response()
}

async fn google_cover(
    State(state): State<StandIn>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    record(&state, "/books/content", &query);
    ([("content-type", "image/png")], png()).into_response()
}
