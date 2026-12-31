//! Web client files embedded in the executable.

use axum::body::Body;
use axum::http::{header, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use rust_embed::RustEmbed;

#[derive(RustEmbed)]
#[folder = "web/"]
struct Assets;

fn file_response(path: &str, cache: &'static str) -> Option<Response> {
    let file = Assets::get(path)?;
    let mime = mime_guess::from_path(path).first_or_octet_stream();
    Some(
        Response::builder()
            .header(header::CONTENT_TYPE, mime.as_ref())
            .header(header::CACHE_CONTROL, cache)
            .body(Body::from(file.data.into_owned()))
            .unwrap(),
    )
}

/// Serves embedded files; `/` is the app. Unknown `/api/` paths are a JSON 404, other unknown
/// paths are 404 as well (the client is a static multi-file app, not a router).
pub async fn serve(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    if path.starts_with("api/") {
        return (
            StatusCode::NOT_FOUND,
            [(header::CONTENT_TYPE, "application/json")],
            r#"{"error":"not found"}"#,
        )
            .into_response();
    }
    let path = if path.is_empty() { "index.html" } else { path };
    // vendored libraries never change for a given build; app files should refresh promptly
    let cache = if path.starts_with("vendor/") { "public, max-age=86400" } else { "no-cache" };
    file_response(path, cache)
        .unwrap_or_else(|| (StatusCode::NOT_FOUND, "not found").into_response())
}
