//! Cloud endpoints always resolve identity from a bearer token, never from request account fields.
use crate::cloud::{Cloud, CloudError, Credentials};
use laravel::{http::Response, http::middleware::LimitBody, prelude::*};
use lexora_sync::PushRequest;
use serde_json::json;
use std::sync::Arc;

#[laravel::query]
#[derive(Debug)]
struct CursorQuery {
    #[serde(default)]
    cursor: String,
}

pub(crate) fn routes(route: &mut Router, cloud: Arc<Cloud>) {
    let register = cloud.clone();
    route
        .post("/v1/auth/register", move |request: Request| {
            let cloud = register.clone();
            async move {
                let input = match decode::<Credentials>(&request) {
                    Ok(v) => v,
                    Err(_) => return failure(CloudError::Invalid),
                };
                match cloud.register(input, &request.ip().to_string()).await {
                    Ok(session) => success(session),
                    Err(e) => failure(e),
                }
            }
        })
        .middleware(LimitBody::bytes(8192));
    let login = cloud.clone();
    route
        .post("/v1/auth/login", move |request: Request| {
            let cloud = login.clone();
            async move {
                let input = match decode::<Credentials>(&request) {
                    Ok(v) => v,
                    Err(_) => return failure(CloudError::Invalid),
                };
                match cloud.login(input).await {
                    Ok(session) => success(session),
                    Err(e) => failure(e),
                }
            }
        })
        .middleware(LimitBody::bytes(8192));
    let delete = cloud.clone();
    route
        .post("/v1/account/delete", move |request: Request| {
            let cloud = delete.clone();
            async move {
                let input = match decode::<Credentials>(&request) {
                    Ok(v) => v,
                    Err(_) => return failure(CloudError::Invalid),
                };
                match cloud.delete_account(request.bearer_token(), input).await {
                    Ok(()) => success(json!({"deleted":true})),
                    Err(e) => failure(e),
                }
            }
        })
        .middleware(LimitBody::bytes(8192));
    let logout = cloud.clone();
    route.post("/v1/auth/logout", move |request: Request| {
        let cloud = logout.clone();
        async move {
            match cloud.logout(request.bearer_token()).await {
                Ok(()) => success(json!({"logged_out":true})),
                Err(e) => failure(e),
            }
        }
    });
    let account = cloud.clone();
    route.get("/v1/account", move |request: Request| {
        let cloud = account.clone();
        async move {
            match cloud.authenticate(request.bearer_token()).await {
                Ok(account) => success(account),
                Err(e) => failure(e),
            }
        }
    });
    let ai_meta = cloud.clone();
    route.get("/v1/ai/provider", move |request: Request| {
        let cloud = ai_meta.clone();
        async move {
            if let Err(e) = cloud.authenticate(request.bearer_token()).await {
                return failure(e);
            }
            match crate::ai::metadata() {
                Ok(value) => success(value),
                Err(e) => failure(e),
            }
        }
    });
    let ai = cloud.clone();
    route
        .post("/v1/ai/explain", move |request: Request| {
            let cloud = ai.clone();
            async move {
                let account = match cloud.authenticate(request.bearer_token()).await {
                    Ok(a) => a,
                    Err(e) => return failure(e),
                };
                if let Err(e) = cloud.attempt(&format!("ai:{}", account.id)) {
                    return failure(e);
                }
                let input = match decode::<crate::ai::Explain>(&request) {
                    Ok(v) => v,
                    Err(_) => return failure(CloudError::Invalid),
                };
                match crate::ai::explain(input).await {
                    Ok(value) => success(value),
                    Err(e) => failure(e),
                }
            }
        })
        .middleware(LimitBody::bytes(20 * 1024));
    let translation = cloud.clone();
    route
        .post("/v1/ai/translate", move |request: Request| {
            let cloud = translation.clone();
            async move {
                let account = match cloud.authenticate(request.bearer_token()).await {
                    Ok(account) => account,
                    Err(error) => return failure(error),
                };
                if let Err(error) = cloud.attempt(&format!("ai:{}", account.id)) {
                    return failure(error);
                }
                let input = match decode::<crate::ai::Translate>(&request) {
                    Ok(input) => input,
                    Err(_) => return failure(CloudError::Invalid),
                };
                match crate::ai::translate(input).await {
                    Ok(output) => success(output),
                    Err(error) => failure(error),
                }
            }
        })
        .middleware(LimitBody::bytes(16 * 1024));
    let push = cloud.clone();
    route
        .post("/v1/sync/push", move |request: Request| {
            let cloud = push.clone();
            async move {
                let account = match cloud.authenticate(request.bearer_token()).await {
                    Ok(a) => a,
                    Err(e) => return failure(e),
                };
                let input = match decode::<PushRequest>(&request) {
                    Ok(v) => v,
                    Err(_) => return failure(CloudError::Invalid),
                };
                match cloud.push(&account, input).await {
                    Ok(response) => success(response),
                    Err(e) => failure(e),
                }
            }
        })
        .middleware(LimitBody::bytes(2 * 1024 * 1024));
    route.get(
        "/v1/sync/pull",
        move |Query(query): Query<CursorQuery>, request: Request| {
            let cloud = cloud.clone();
            async move {
                let account = match cloud.authenticate(request.bearer_token()).await {
                    Ok(a) => a,
                    Err(e) => return failure(e),
                };
                let cursor = if query.cursor.is_empty() {
                    0
                } else {
                    match query.cursor.parse() {
                        Ok(v) => v,
                        Err(_) => return failure(CloudError::Invalid),
                    }
                };
                match cloud.pull(&account, cursor).await {
                    Ok(response) => success(response),
                    Err(e) => failure(e),
                }
            }
        },
    );
}
fn success(value: impl serde::Serialize) -> Response {
    let mut response = Json(value).into_response();
    response.headers_mut().insert(
        "cache-control",
        laravel::axum::http::HeaderValue::from_static("no-store"),
    );
    response
}
fn failure(error: CloudError) -> Response {
    let (code, status) = error.code();
    (
        StatusCode::from_u16(status).expect("cloud error HTTP status is valid"),
        Json(json!({"error":code})),
    )
        .into_response()
}

fn decode<T: serde::de::DeserializeOwned>(request: &Request) -> Result<T, ()> {
    let value = request.json::<serde_json::Value>().map_err(|_| ())?;
    serde_json::from_value(value).map_err(|_| ())
}
