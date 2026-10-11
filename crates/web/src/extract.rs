use crate::error::ErrorResponse;
use axum::async_trait;
use axum::extract::rejection::{
    FormRejection, JsonRejection, PathRejection, QueryRejection,
};
use axum::extract::multipart::MultipartRejection;
use axum::extract::{FromRequest, FromRequestParts, Request};
use axum::http::request::Parts;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;

pub trait DescribedRejection {
    fn status(&self) -> StatusCode;
    fn body_text(&self) -> String;
}

macro_rules! described_rejection {
    ($($rejection:ty),+) => {
        $(
            impl DescribedRejection for $rejection {
                fn status(&self) -> StatusCode {
                    <$rejection>::status(self)
                }

                fn body_text(&self) -> String {
                    <$rejection>::body_text(self)
                }
            }
        )+
    };
}

described_rejection!(
    JsonRejection,
    FormRejection,
    QueryRejection,
    PathRejection,
    MultipartRejection
);

pub struct RejectedInput {
    status: StatusCode,
    message: String,
}

impl RejectedInput {
    pub fn from_rejection<R: DescribedRejection>(rejection: R) -> Self {
        let status = match rejection.status() {
            StatusCode::UNPROCESSABLE_ENTITY => StatusCode::BAD_REQUEST,
            other => other,
        };
        Self {
            status,
            message: rejection.body_text(),
        }
    }
}

impl IntoResponse for RejectedInput {
    fn into_response(self) -> Response {
        (self.status, Json(ErrorResponse::new(self.message))).into_response()
    }
}

pub struct Checked<E>(pub E);

#[async_trait]
impl<S, E> FromRequest<S> for Checked<E>
where
    S: Send + Sync,
    E: FromRequest<S>,
    E::Rejection: DescribedRejection,
{
    type Rejection = RejectedInput;

    async fn from_request(request: Request, state: &S) -> Result<Self, Self::Rejection> {
        E::from_request(request, state)
            .await
            .map(Checked)
            .map_err(RejectedInput::from_rejection)
    }
}

#[async_trait]
impl<S, E> FromRequestParts<S> for Checked<E>
where
    S: Send + Sync,
    E: FromRequestParts<S>,
    E::Rejection: DescribedRejection,
{
    type Rejection = RejectedInput;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        E::from_request_parts(parts, state)
            .await
            .map(Checked)
            .map_err(RejectedInput::from_rejection)
    }
}
