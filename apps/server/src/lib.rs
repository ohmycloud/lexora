//! Dictionary, optional account, sync and AI endpoints; offline clients remain independent.

use std::sync::Arc;
mod ai;
mod cloud;
mod cloud_routes;

use laravel::{Application, prelude::*};
use lexora_dictionary::{Dictionary, PackageError};
use serde_json::json;

#[laravel::query]
#[derive(Debug)]
struct SearchQuery {
    #[serde(default)]
    q: String,
    #[serde(default = "default_limit")]
    limit: usize,
}

fn default_limit() -> usize {
    20
}

/// Creates dictionary routes and optional PostgreSQL-backed account, sync and AI endpoints.
///
/// # Errors
/// Returns an error if the bundled dictionary fails validation.
pub fn application() -> Result<Application, PackageError> {
    build(std::env::var("LEXORA_DATABASE_URL").ok())
}

/// Configures an isolated PostgreSQL backend, useful for local deployment and integration tests.
///
/// # Errors
/// Returns a package validation error before any listener is started.
pub fn application_with_database(url: &str) -> Result<Application, PackageError> {
    build(Some(url.to_owned()))
}

fn build(database: Option<String>) -> Result<Application, PackageError> {
    let cloud = Arc::new(cloud::Cloud::new(database));
    let dictionary = Arc::new(Dictionary::bundled()?);
    Ok(Application::configure().with_envs([("APP_DEBUG", "false")])
        .with_middleware(|middleware, _| {
            // Sync events are immutable JSON: trimming notes or rewriting empty
            // dictionary fields would change their payload and break idempotency.
            middleware.remove::<laravel::http::middleware::TrimStrings>();
            middleware.remove::<laravel::http::middleware::ConvertEmptyStringsToNull>();
        })
        .with_routing(move |routing, _| {
            routing.health("/up");
            routing.api(move |route: &mut Router| {
                cloud_routes::routes(route,cloud);

                let search_dictionary = Arc::clone(&dictionary);
                route.get("/v1/dictionary/search", move |Query(query): Query<SearchQuery>| {
                    let dictionary = Arc::clone(&search_dictionary);
                    async move {
                        if query.q.chars().count() > 256 {
                            return (StatusCode::UNPROCESSABLE_ENTITY, Json(json!({"error": "query_too_long"}))).into_response();
                        }
                        Json(json!({"query": query.q, "data": dictionary.search(&query.q, query.limit)})).into_response()
                    }
                });
                let entry_dictionary = Arc::clone(&dictionary);
                route.get("/v1/dictionary/lexemes/{id}", move |request: Request| {
                    let dictionary = Arc::clone(&entry_dictionary);
                    async move {
                        match request.route("id").and_then(|id| dictionary.entry(id)) {
                            Some(entry) => Json(json!({"data": entry})).into_response(),
                            None => (StatusCode::NOT_FOUND, Json(json!({"error": "lexeme_not_found"}))).into_response(),
                        }
                    }
                });
                route.get("/v1/dictionary/packages", move || {
                    let dictionary = Arc::clone(&dictionary);
                    async move {
                        let sources = std::iter::once(&dictionary.package().source).chain(&dictionary.package().additional_sources).collect::<Vec<_>>();
                        Json(json!({"data": sources, "entry_count": dictionary.package().entries.len()}))
                    }
                });
            });
        }).create())
}
