mod support;

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use domain::UserRole;
use http_body_util::BodyExt;
use support::{minimal_epub, session_cookie, upload_epub, TestApp};
use tower::ServiceExt;
use uuid::Uuid;

struct Client<'a> {
    app: &'a TestApp,
    session: String,
}

impl Client<'_> {
    async fn send(
        &self,
        method: &str,
        uri: &str,
        body: Option<serde_json::Value>,
    ) -> (StatusCode, String) {
        let mut request = Request::builder()
            .method(method)
            .uri(uri)
            .header(header::COOKIE, session_cookie(&self.session));
        if body.is_some() {
            request = request.header(header::CONTENT_TYPE, "application/json");
        }
        let request = request
            .body(body.map_or_else(Body::empty, |json| Body::from(json.to_string())))
            .unwrap();
        let response = self
            .app
            .anonymous_router
            .clone()
            .oneshot(request)
            .await
            .unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (status, String::from_utf8_lossy(&bytes).into_owned())
    }

    async fn create_shelf(&self, name: &str, shared: bool) -> (StatusCode, serde_json::Value) {
        let (status, body) = self
            .send(
                "POST",
                "/api/shelves",
                Some(serde_json::json!({ "name": name, "shared": shared })),
            )
            .await;
        (status, serde_json::from_str(&body).unwrap_or_default())
    }

    async fn shelves(&self, query: &str) -> Vec<serde_json::Value> {
        let (status, body) = self
            .send("GET", &format!("/api/shelves{query}"), None)
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        serde_json::from_str(&body).unwrap()
    }
}

fn id_of(shelf: &serde_json::Value) -> Uuid {
    shelf["id"].as_str().unwrap().parse().unwrap()
}

async fn book(app: &TestApp, title: &str) -> Uuid {
    let file_id = upload_epub(
        app,
        minimal_epub(
            title,
            "Ursula K. Le Guin",
            "<html><body><p>x</p></body></html>",
        ),
    )
    .await;
    app.book_id_of(file_id).await
}

#[tokio::test]
async fn shared_and_private_shelves_keep_to_their_owners_and_filter_the_catalog() {
    let app = TestApp::builder().file_database().build().await;
    let admin = Client {
        app: &app,
        session: app.admin_session.clone().unwrap(),
    };
    let member = Client {
        app: &app,
        session: app
            .session_of_new_user("shelf_member", UserRole::Member)
            .await,
    };
    let earthsea = book(&app, "A Wizard of Earthsea").await;
    let dispossessed = book(&app, "The Dispossessed").await;

    let (status, shared) = admin.create_shelf("  À   lire ", true).await;
    assert_eq!(status, StatusCode::CREATED, "{shared}");
    assert_eq!(shared["name"], "À lire");
    assert_eq!(shared["shared"], true);
    let shared = id_of(&shared);
    assert_eq!(
        admin.create_shelf("à LIRE", true).await.0,
        StatusCode::CONFLICT
    );
    let (status, private) = member.create_shelf("À lire", false).await;
    assert_eq!(status, StatusCode::CREATED, "{private}");
    let private = id_of(&private);
    assert_eq!(
        member.create_shelf("Club", true).await.0,
        StatusCode::FORBIDDEN
    );
    let (status, refused) = member.create_shelf("   ", false).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(refused["invalid_input"]["field"], "shelf_name", "{refused}");

    for _ in 0..2 {
        let (status, body) = member
            .send(
                "PUT",
                &format!("/api/shelves/{private}/books/{earthsea}"),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    }
    assert_eq!(
        member
            .send(
                "PUT",
                &format!("/api/shelves/{shared}/books/{earthsea}"),
                None
            )
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    for book_id in [earthsea, dispossessed] {
        let (status, body) = admin
            .send(
                "PUT",
                &format!("/api/shelves/{shared}/books/{book_id}"),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    }
    assert_eq!(
        admin
            .send(
                "PUT",
                &format!("/api/shelves/{shared}/books/{}", Uuid::new_v4()),
                None
            )
            .await
            .0,
        StatusCode::NOT_FOUND
    );

    let seen_by_member = member.shelves("").await;
    let summary: Vec<(&str, bool, bool, u64)> = seen_by_member
        .iter()
        .map(|shelf| {
            (
                shelf["name"].as_str().unwrap(),
                shelf["shared"].as_bool().unwrap(),
                shelf["manageable"].as_bool().unwrap(),
                shelf["book_count"].as_u64().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        summary,
        [("À lire", true, false, 2), ("À lire", false, true, 1)]
    );
    assert_eq!(admin.shelves("").await.len(), 1);
    let holding = member.shelves(&format!("?book_id={dispossessed}")).await;
    let holds: Vec<bool> = holding
        .iter()
        .map(|shelf| shelf["holds_book"].as_bool().unwrap())
        .collect();
    assert_eq!(holds, [true, false]);

    for (method, uri, body) in [
        ("GET", format!("/?shelf={private}"), None),
        ("GET", format!("/opds/shelves/{private}"), None),
        (
            "PATCH",
            format!("/api/shelves/{private}"),
            Some(serde_json::json!({ "name": "Mine" })),
        ),
        ("DELETE", format!("/api/shelves/{private}"), None),
    ] {
        assert_eq!(
            admin.send(method, &uri, body).await.0,
            StatusCode::NOT_FOUND,
            "{method} {uri}"
        );
    }

    let (status, page) = member
        .send("GET", &format!("/?shelf={private}"), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(page.contains("A Wizard of Earthsea") && !page.contains("The Dispossessed"));
    assert!(
        !page.contains("Étagère : À lire"),
        "the menu replaces the filter chip"
    );
    let picker = &page[page.find("id=\"shelf-select\"").expect(&page)..];
    let picker = &picker[..picker.find("</select>").unwrap()];
    let shared_group = picker.find("<optgroup label=\"Partagées\">").expect(picker);
    let private_group = picker
        .find("<optgroup label=\"Mes étagères\">")
        .expect(picker);
    assert!(shared_group < private_group, "{picker}");
    assert!(
        picker.contains(&format!("value=\"/?shelf={private}\" selected")),
        "{picker}"
    );
    assert!(
        picker.contains("À lire (2)") && picker.contains("À lire (1)"),
        "{picker}"
    );
    let (_, admin_page) = admin.send("GET", "/", None).await;
    assert!(!admin_page.contains("Mes étagères"), "{admin_page}");
    let (_, listed) = member
        .send("GET", &format!("/api/books?shelf={shared}"), None)
        .await;
    assert_eq!(
        serde_json::from_str::<Vec<serde_json::Value>>(&listed)
            .unwrap()
            .len(),
        2
    );

    let (status, navigation) = member.send("GET", "/opds/shelves", None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        navigation.contains(&format!("href=\"/opds/shelves/{private}\"")),
        "{navigation}"
    );
    assert!(navigation.contains(&format!("href=\"/opds/shelves/{shared}\"")));
    let (_, feed) = member
        .send("GET", &format!("/opds/shelves/{private}"), None)
        .await;
    assert!(feed.contains("A Wizard of Earthsea") && !feed.contains("The Dispossessed"));
    let (_, root) = member.send("GET", "/opds?format=xml", None).await;
    assert!(root.contains("href=\"/opds/shelves\""), "{root}");

    let (status, renamed) = member
        .send(
            "PATCH",
            &format!("/api/shelves/{private}"),
            Some(serde_json::json!({ "name": "Été" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{renamed}");
    let path = format!("/api/shelves/{private}/books/{earthsea}");
    assert_eq!(
        member.send("DELETE", &path, None).await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        member.send("DELETE", &path, None).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        member
            .send("DELETE", &format!("/api/shelves/{private}"), None)
            .await
            .0,
        StatusCode::NO_CONTENT
    );

    assert_eq!(
        admin
            .send("DELETE", &format!("/api/books/{dispossessed}"), None)
            .await
            .0,
        StatusCode::NO_CONTENT
    );
    let remaining = admin.shelves("").await;
    assert_eq!(remaining[0]["book_count"], 1);
    let books: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM books")
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_eq!(books, 1);
}
