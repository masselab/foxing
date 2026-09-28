use axum::response::IntoResponse;
use domain::DomainError;
use http_body_util::BodyExt;
use web::error::AppError;

#[tokio::test]
async fn server_faults_never_leak_internal_details() {
    for fault in [
        DomainError::RepositoryError("UNIQUE constraint failed: users.secret_column".to_string()),
        DomainError::StorageError("/srv/private/library/path".to_string()),
        DomainError::Internal("argon2 parameter failure".to_string()),
    ] {
        let response = AppError(fault).into_response();
        assert_eq!(
            response.status(),
            axum::http::StatusCode::INTERNAL_SERVER_ERROR
        );
        let body = response.into_body().collect().await.unwrap().to_bytes();
        let text = String::from_utf8(body.to_vec()).unwrap();
        assert_eq!(text, r#"{"error":"Internal server error"}"#);
    }
}
