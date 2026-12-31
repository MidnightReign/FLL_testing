use anyhow::{Context, Result};
use clap::Parser;
use std::sync::Arc;
use waterwatch::app::{self, AppState, VERSION};
use waterwatch::config::Config;
use waterwatch::db::Db;

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let term = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut s) => {
                s.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    #[cfg(not(unix))]
    let term = std::future::pending::<()>();
    tokio::select! { _ = ctrl_c => {}, _ = term => {} }
    eprintln!("shutting down...");
}

#[tokio::main]
async fn main() -> Result<()> {
    let cfg = Config::parse();
    let token = cfg.require_token().map_err(anyhow::Error::msg)?;
    let db = Db::open(&cfg.db)?;
    let db = Arc::new(db);
    let sources = waterwatch::bathy_sources::from_names(&cfg.bathy_sources)?;
    let names: Vec<String> = sources.iter().map(|s| s.name().to_string()).collect();
    let bathy = waterwatch::bathy_worker::Bathy::start(db.clone(), cfg.bathy_options(), sources)?;
    if bathy.enabled() {
        eprintln!("bathymetry: fetching around sensors from {}", names.join(", "));
    } else {
        eprintln!("bathymetry: retrieval off (cached data is still served)");
    }
    let state = Arc::new(AppState { db, token, bathy });

    let addr = cfg.bind_addr();
    let listener = tokio::net::TcpListener::bind(&addr)
        .await
        .with_context(|| format!("binding {addr}"))?;
    eprintln!("waterwatch {VERSION} listening on http://{addr}  (database: {})", cfg.db.display());
    app::serve(listener, app::router(state), shutdown_signal()).await?;
    eprintln!("stopped cleanly");
    Ok(())
}
