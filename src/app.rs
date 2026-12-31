//! Router assembly, health endpoint, and server runner with graceful shutdown.

use crate::db::Db;
use crate::bathy_worker::Bathy;
use crate::{api, assets, bathy_api, ingest};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{json, Value};
use std::future::Future;
use std::sync::Arc;

pub struct AppState {
    pub db: Arc<Db>,
    pub token: String,
    pub bathy: Arc<Bathy>,
}

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

async fn health() -> Json<Value> {
    Json(json!({ "status": "ok", "version": VERSION }))
}

pub fn router(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/healthz", get(health))
        .route("/api/v1/ingest", post(ingest::ingest))
        .route("/api/v1/sensors", get(api::sensors))
        .route("/api/v1/observations", get(api::observations))
        .route("/api/v1/aggregates", get(api::aggregates))
        .route("/api/v1/transect", get(api::transect))
        .route("/api/v1/summary", get(api::summary))
        .route("/api/v1/export.csv", get(api::export_csv))
        .route("/api/v1/bathymetry/grid", get(bathy_api::grid))
        .route("/api/v1/bathymetry/profile", get(bathy_api::profile))
        .route("/api/v1/bathymetry/status", get(bathy_api::status))
        .route("/api/v1/bathymetry/refresh", post(bathy_api::refresh))
        .fallback(assets::serve)
        .with_state(state)
}

/// Serves until `shutdown` resolves, letting in-flight requests finish first.
pub async fn serve<F>(listener: tokio::net::TcpListener, app: Router, shutdown: F) -> std::io::Result<()>
where
    F: Future<Output = ()> + Send + 'static,
{
    axum::serve(listener, app).with_graceful_shutdown(shutdown).await
}

#[cfg(test)]
pub fn test_state(token: &str) -> (tempfile::TempDir, Arc<AppState>) {
    let (dir, db) = crate::db::testutil::temp_db();
    (
        dir,
        Arc::new(AppState { db: Arc::new(db), token: token.to_string(), bathy: Bathy::disabled(crate::bathy_worker::BathyOptions::default()) }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use http_body_util::BodyExt;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tower::ServiceExt;

    #[tokio::test]
    async fn health_reports_version_without_auth() {
        let (_d, st) = test_state("s");
        let resp = router(st)
            .oneshot(Request::builder().uri("/healthz").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let b = resp.into_body().collect().await.unwrap().to_bytes();
        let v: Value = serde_json::from_slice(&b).unwrap();
        assert_eq!(v["status"], "ok");
        assert_eq!(v["version"], VERSION);
    }

    #[tokio::test]
    async fn shutdown_lets_an_inflight_request_finish() {
        async fn slow() -> &'static str {
            tokio::time::sleep(std::time::Duration::from_millis(400)).await;
            "done"
        }
        let app = Router::new().route("/slow", get(slow));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let (tx, rx) = tokio::sync::oneshot::channel::<()>();
        let server = tokio::spawn(serve(listener, app, async move {
            let _ = rx.await;
        }));

        let mut sock = tokio::net::TcpStream::connect(addr).await.unwrap();
        sock.write_all(b"GET /slow HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n").await.unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        tx.send(()).unwrap(); // request is now in flight

        let mut out = String::new();
        sock.read_to_string(&mut out).await.unwrap();
        assert!(out.starts_with("HTTP/1.1 200"), "{out}");
        assert!(out.ends_with("done"), "{out}");
        tokio::time::timeout(std::time::Duration::from_secs(5), server).await.unwrap().unwrap().unwrap();
    }

    #[tokio::test]
    async fn index_is_served_from_embedded_assets() {
        let (_d, st) = test_state("s");
        let resp = router(st)
            .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        assert!(resp.headers()["content-type"].to_str().unwrap().starts_with("text/html"));
    }
}
