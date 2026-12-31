//! Reading a request body, and saying why one could not be read (`db:PR12.27`).

use axum::Json;
use axum::body::{Body, Bytes};
use axum::extract::{FromRequest, Request};
use axum::http::StatusCode;
use openehr_store::StoreError;
use serde::de::DeserializeOwned;

use crate::controllers::Refusal;

/// A JSON body, as [`Json`] reads it: the same content types, size limit and
/// status codes. A body that is refused is answered with the reason.
#[derive(Debug)]
pub struct JsonBody<T>(pub T);

impl<S: Send + Sync, T: DeserializeOwned> FromRequest<S> for JsonBody<T> {
    type Rejection = Refusal;

    async fn from_request(request: Request, state: &S) -> Result<Self, Refusal> {
        let (parts, body) = request.into_parts();
        let body = Bytes::from_request(Request::from_parts(parts.clone(), body), state)
            .await
            .map_err(|refused| Refusal(refused.status(), refused.body_text()))?;
        let request = Request::from_parts(parts, Body::from(body.clone()));
        let refused = match Json::from_request(request, state).await {
            Ok(Json(value)) => return Ok(Self(value)),
            Err(refused) => refused,
        };
        // `Json`'s own text for these quotes the body, so the reason is found again.
        let detail = match refused.status() {
            StatusCode::BAD_REQUEST | StatusCode::UNPROCESSABLE_ENTITY => {
                serde_json::from_slice::<T>(&body).err().map(unread)
            }
            _ => Some(refused.body_text()),
        };
        let detail = detail.unwrap_or_default();
        Err(Refusal(refused.status(), detail))
    }
}

/// The kind of failure and where it is, with nothing that the body holds.
#[must_use]
pub fn unread(error: serde_json::Error) -> String {
    StoreError::Json(error).to_string()
}
