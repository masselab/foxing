mod support;

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use axum::Router;
use domain::UserRole;
use http_body_util::BodyExt;
use support::{session_cookie, TestApp, TEST_ADMIN_USERNAME};
use tower::ServiceExt;
use uuid::Uuid;

struct Reply {
    status: StatusCode,
    location: Option<String>,
    body: String,
}

async fn send(router: &Router, request: Request<Body>) -> Reply {
    let response = router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let location = response
        .headers()
        .get(header::LOCATION)
        .map(|value| value.to_str().unwrap().to_string());
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    Reply {
        status,
        location,
        body: String::from_utf8_lossy(&bytes).into_owned(),
    }
}

fn get(uri: &str, token: Option<&str>) -> Request<Body> {
    let mut builder = Request::builder().uri(uri);
    if let Some(token) = token {
        builder = builder.header(header::COOKIE, session_cookie(token));
    }
    builder.body(Body::empty()).unwrap()
}

fn post_form(uri: &str, token: Option<&str>, form: &str) -> Request<Body> {
    let mut builder = Request::builder()
        .method("POST")
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .header(header::ACCEPT, "text/html");
    if let Some(token) = token {
        builder = builder.header(header::COOKIE, session_cookie(token));
    }
    builder.body(Body::from(form.to_string())).unwrap()
}

async fn sign_in(app: &TestApp, username: &str, password: &str) -> String {
    let issued = app
        .state
        .login_use_case
        .execute(username, password)
        .await
        .expect("sign in");
    issued.token.as_str().to_string()
}

async fn user_id(app: &TestApp, username: &str) -> Uuid {
    app.state
        .user_repo
        .get_by_username(username)
        .await
        .unwrap()
        .expect("user exists")
        .id
}

async fn session_is_alive(app: &TestApp, token: &str) -> bool {
    send(&app.anonymous_router, get("/account", Some(token)))
        .await
        .status
        == StatusCode::OK
}

#[tokio::test]
async fn admin_creates_a_member_who_can_sign_in() {
    let app = TestApp::builder().language("fr").build().await;

    let created = send(
        &app.router,
        post_form(
            "/settings/users",
            None,
            "username=camille&password=lecture-2026&role=member",
        ),
    )
    .await;
    assert_eq!(created.status, StatusCode::SEE_OTHER);
    assert_eq!(
        created.location.as_deref(),
        Some("/settings/users?status=created")
    );

    let page = send(&app.router, get("/settings/users?status=created", None)).await;
    assert_eq!(page.status, StatusCode::OK);
    assert!(page.body.contains("Gestion des utilisateurs"));
    assert!(page.body.contains("Compte créé."));
    assert!(page.body.contains("camille"));
    assert!(page.body.contains(TEST_ADMIN_USERNAME));
    assert!(page.body.contains("Membre"));

    let member = app
        .state
        .user_repo
        .get_by_username("camille")
        .await
        .unwrap();
    assert_eq!(member.map(|user| user.role), Some(UserRole::Member));
    sign_in(&app, "camille", "lecture-2026").await;
}

#[tokio::test]
async fn creation_refusals_name_the_field_and_keep_the_draft() {
    let app = TestApp::builder().language("fr").build().await;

    let duplicate = send(
        &app.router,
        post_form(
            "/settings/users",
            None,
            &format!("username={TEST_ADMIN_USERNAME}&password=lecture-2026&role=admin"),
        ),
    )
    .await;
    assert_eq!(duplicate.status, StatusCode::CONFLICT);
    assert!(duplicate.body.contains("déjà pris"));

    let short = send(
        &app.router,
        post_form(
            "/settings/users",
            None,
            "username=dominique&password=abc&role=member",
        ),
    )
    .await;
    assert_eq!(short.status, StatusCode::BAD_REQUEST);
    assert!(short.body.contains("de 6 à 128 caractères"));
    assert!(short.body.contains("value=\"dominique\""));

    let bad_name = send(
        &app.router,
        post_form(
            "/settings/users",
            None,
            "username=a+b&password=lecture-2026&role=member",
        ),
    )
    .await;
    assert_eq!(bad_name.status, StatusCode::BAD_REQUEST);
    assert!(bad_name.body.contains("de 3 à 50 caractères"));
    assert_eq!(app.state.user_repo.count().await.unwrap(), 1);
}

#[tokio::test]
async fn members_cannot_manage_users_but_reach_their_account() {
    let app = TestApp::builder().language("fr").build().await;
    send(
        &app.router,
        post_form(
            "/settings/users",
            None,
            "username=camille&password=lecture-2026&role=member",
        ),
    )
    .await;
    let member = sign_in(&app, "camille", "lecture-2026").await;
    let admin_id = user_id(&app, TEST_ADMIN_USERNAME).await;

    let listing = send(&app.anonymous_router, get("/settings/users", Some(&member))).await;
    assert_eq!(listing.status, StatusCode::FORBIDDEN);
    let deletion = send(
        &app.anonymous_router,
        post_form(
            &format!("/settings/users/{admin_id}/delete"),
            Some(&member),
            "",
        ),
    )
    .await;
    assert_eq!(deletion.status, StatusCode::FORBIDDEN);
    assert_eq!(app.state.user_repo.count().await.unwrap(), 2);

    let account = send(&app.anonymous_router, get("/account", Some(&member))).await;
    assert_eq!(account.status, StatusCode::OK);
    assert!(account.body.contains("Mon compte"));
    assert!(account.body.contains("camille"));
}

#[tokio::test]
async fn admin_changes_role_resets_password_and_deletes_a_member() {
    let app = TestApp::builder().language("fr").build().await;
    send(
        &app.router,
        post_form(
            "/settings/users",
            None,
            "username=camille&password=lecture-2026&role=member",
        ),
    )
    .await;
    let camille = user_id(&app, "camille").await;
    let camille_session = sign_in(&app, "camille", "lecture-2026").await;

    let promoted = send(
        &app.router,
        post_form(
            &format!("/settings/users/{camille}/role"),
            None,
            "role=admin",
        ),
    )
    .await;
    assert_eq!(
        promoted.location.as_deref(),
        Some("/settings/users?status=role")
    );
    let promoted_user = app
        .state
        .user_repo
        .get_by_id(camille)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(promoted_user.role, UserRole::Admin);
    assert!(session_is_alive(&app, &camille_session).await);

    let reset = send(
        &app.router,
        post_form(
            &format!("/settings/users/{camille}/password"),
            None,
            "password=nouveau-2026",
        ),
    )
    .await;
    assert_eq!(
        reset.location.as_deref(),
        Some("/settings/users?status=password")
    );
    assert!(!session_is_alive(&app, &camille_session).await);
    assert!(app
        .state
        .login_use_case
        .execute("camille", "lecture-2026")
        .await
        .is_err());
    sign_in(&app, "camille", "nouveau-2026").await;

    let deleted = send(
        &app.router,
        post_form(&format!("/settings/users/{camille}/delete"), None, ""),
    )
    .await;
    assert_eq!(
        deleted.location.as_deref(),
        Some("/settings/users?status=deleted")
    );
    assert!(app
        .state
        .user_repo
        .get_by_id(camille)
        .await
        .unwrap()
        .is_none());

    let gone = send(
        &app.router,
        post_form(&format!("/settings/users/{camille}/delete"), None, ""),
    )
    .await;
    assert_eq!(gone.status, StatusCode::NOT_FOUND);
    assert!(gone.body.contains("n'existe plus"));
}

#[tokio::test]
async fn admin_cannot_demote_or_delete_their_own_account_from_the_list() {
    let app = TestApp::builder().language("fr").build().await;
    let admin_id = user_id(&app, TEST_ADMIN_USERNAME).await;

    for (action, form) in [
        ("role", "role=member"),
        ("delete", ""),
        ("password", "password=autre-2026"),
    ] {
        let refused = send(
            &app.router,
            post_form(&format!("/settings/users/{admin_id}/{action}"), None, form),
        )
        .await;
        assert_eq!(refused.status, StatusCode::FORBIDDEN, "{action}");
        assert!(refused.body.contains("Mon compte"), "{action}");
    }
    let admin = app
        .state
        .user_repo
        .get_by_id(admin_id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(admin.role, UserRole::Admin);
}

#[tokio::test]
async fn members_change_their_own_password_and_close_their_other_sessions() {
    let app = TestApp::builder().language("fr").build().await;
    send(
        &app.router,
        post_form(
            "/settings/users",
            None,
            "username=camille&password=lecture-2026&role=member",
        ),
    )
    .await;
    let phone = sign_in(&app, "camille", "lecture-2026").await;
    let laptop = sign_in(&app, "camille", "lecture-2026").await;

    let wrong = send(
        &app.anonymous_router,
        post_form(
            "/account/password",
            Some(&laptop),
            "current_password=pas-le-bon&new_password=nouveau-2026&confirm_password=nouveau-2026",
        ),
    )
    .await;
    assert_eq!(wrong.status, StatusCode::FORBIDDEN);
    assert!(wrong.body.contains("mot de passe actuel est incorrect"));

    let mismatch = send(
        &app.anonymous_router,
        post_form(
            "/account/password",
            Some(&laptop),
            "current_password=lecture-2026&new_password=nouveau-2026&confirm_password=nouveau-2027",
        ),
    )
    .await;
    assert_eq!(mismatch.status, StatusCode::BAD_REQUEST);
    assert!(mismatch.body.contains("ne sont pas identiques"));

    let changed = send(
        &app.anonymous_router,
        post_form(
            "/account/password",
            Some(&laptop),
            "current_password=lecture-2026&new_password=nouveau-2026&confirm_password=nouveau-2026",
        ),
    )
    .await;
    assert_eq!(changed.status, StatusCode::SEE_OTHER);
    assert_eq!(
        changed.location.as_deref(),
        Some("/account?status=password")
    );

    assert!(session_is_alive(&app, &laptop).await);
    assert!(!session_is_alive(&app, &phone).await);
    let confirmation = send(
        &app.anonymous_router,
        get("/account?status=password", Some(&laptop)),
    )
    .await;
    assert!(confirmation.body.contains("Mot de passe changé"));
    sign_in(&app, "camille", "nouveau-2026").await;
}

#[tokio::test]
async fn users_tab_is_listed_in_english() {
    let app = TestApp::new().await;
    let page = send(
        &app.router,
        Request::builder()
            .uri("/settings/users")
            .header(header::ACCEPT_LANGUAGE, "en")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(page.status, StatusCode::OK);
    assert!(page.body.contains("User management"));
    assert!(page.body.contains("Add a user"));
    assert!(page.body.contains("href=\"/settings/users\""));
}
