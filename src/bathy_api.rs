//! Bathymetry endpoints under `/api/v1/bathymetry`. Reads serve the cache only and never fetch.

use crate::api::{blocking, parse_bbox, ApiError};
use crate::app::AppState;
use crate::bathy::{depth_below, expand_bbox, m_per_deg_lon, reference_for, Mosaic, Reference, M_PER_DEG};
use crate::ingest::{tokens_match, TOKEN_HEADER};
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;

pub const MAX_GRID_CELLS: usize = 65_536;
pub const DEFAULT_GRID_CELLS: usize = 16_384;
pub const MAX_PROFILE_SAMPLES: usize = 1000;
pub const DEFAULT_PROFILE_SAMPLES: usize = 200;

#[derive(Deserialize, Default)]
pub struct BathyParams {
    bbox: Option<String>,
    max_cells: Option<usize>,
    lat1: Option<f64>,
    lon1: Option<f64>,
    lat2: Option<f64>,
    lon2: Option<f64>,
    samples: Option<usize>,
}

/// Source list with attributions for the tiles that were used.
fn sources_json(st: &AppState, m: &Mosaic) -> Vec<Value> {
    m.sources()
        .into_iter()
        .map(|(name, dataset, res_m)| {
            json!({ "name": name, "dataset": dataset, "res_m": res_m, "attribution": st.bathy.attribution(&name) })
        })
        .collect()
}

/// Grid shape for a bbox: about `cells` cells, square in metres.
pub fn grid_shape(b: [f64; 4], cells: usize) -> (usize, usize) {
    let lat = (b[1] + b[3]) / 2.0;
    let w = ((b[2] - b[0]) * m_per_deg_lon(lat)).max(1e-9);
    let h = ((b[3] - b[1]) * M_PER_DEG).max(1e-9);
    let cells = cells.clamp(1, MAX_GRID_CELLS) as f64;
    let nx = ((cells * w / h).sqrt().round() as usize).clamp(1, cells as usize);
    let ny = ((cells / nx as f64).floor() as usize).max(1);
    (nx, ny)
}

/// Depths on a regular grid over `b`, rows north→south, columns west→east, at cell centres.
pub fn depth_grid(m: &Mosaic, r: &Reference, b: [f64; 4], nx: usize, ny: usize) -> Vec<Option<f64>> {
    let dx = (b[2] - b[0]) / nx as f64;
    let dy = (b[3] - b[1]) / ny as f64;
    let mut out = Vec::with_capacity(nx * ny);
    for row in 0..ny {
        let lat = b[3] - (row as f64 + 0.5) * dy;
        for col in 0..nx {
            let lon = b[0] + (col as f64 + 0.5) * dx;
            out.push(m.elevation(lat, lon).and_then(|(e, _)| depth_below(r.level_m, e)));
        }
    }
    out
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// Range of bed elevations found at sample points (None when no cached data covers any of them).
#[derive(Default)]
struct ElevStats {
    min: Option<f64>,
    max: Option<f64>,
}

impl ElevStats {
    fn add(&mut self, e: f64) {
        self.min = Some(self.min.map_or(e, |m| m.min(e)));
        self.max = Some(self.max.map_or(e, |m| m.max(e)));
    }
}

/// Why depths are or are not available, so the client can explain it:
/// `none` = nothing cached here; `no_depth` = elevation data is cached but none of it lies below the
/// water level (typical of inland water where the grid records the water surface, not the bed);
/// `ok` = depths available.
fn availability(stats: &ElevStats, covered: bool) -> &'static str {
    if covered {
        "ok"
    } else if stats.min.is_some() {
        "no_depth"
    } else {
        "none"
    }
}

fn elevation_json(stats: &ElevStats) -> Value {
    json!({ "min_m": stats.min.map(round2), "max_m": stats.max.map(round2) })
}

pub async fn grid(State(st): State<Arc<AppState>>, Query(q): Query<BathyParams>) -> Result<Response, ApiError> {
    let b = parse_bbox(q.bbox.as_deref().ok_or_else(|| ApiError::bad("bbox is required"))?)?;
    let (nx, ny) = grid_shape(b, q.max_cells.unwrap_or(DEFAULT_GRID_CELLS));
    let st2 = st.clone();
    let body = blocking(move || {
        let margin = st2.bathy.opts.margin_m;
        let mosaic = st2.db.bathy_in_bbox(expand_bbox(b, margin))?;
        let r = reference_for(&st2.db, &mosaic, expand_bbox(b, margin), st2.bathy.opts.water_level)?;
        let depths = depth_grid(&mosaic, &r, b, nx, ny);
        let mut stats = ElevStats::default();
        let (dx, dy) = ((b[2] - b[0]) / nx as f64, (b[3] - b[1]) / ny as f64);
        for row in 0..ny {
            for col in 0..nx {
                let (lat, lon) = (b[3] - (row as f64 + 0.5) * dy, b[0] + (col as f64 + 0.5) * dx);
                if let Some((e, _)) = mosaic.elevation(lat, lon) {
                    stats.add(e);
                }
            }
        }
        let max_depth = depths.iter().flatten().fold(None, |a: Option<f64>, &d| Some(a.map_or(d, |a| a.max(d))));
        Ok(json!({
            "bbox": b,
            "nx": nx,
            "ny": ny,
            "covered": max_depth.is_some(),
            "availability": availability(&stats, max_depth.is_some()),
            "elevation": elevation_json(&stats),
            "max_depth": max_depth.map(round2),
            "depths": depths.into_iter().map(|d| d.map(round2)).collect::<Vec<_>>(),
            "reference": r,
            "sources": sources_json(&st2, &mosaic),
        }))
    })
    .await?;
    Ok(Json(body).into_response())
}

pub async fn profile(State(st): State<Arc<AppState>>, Query(q): Query<BathyParams>) -> Result<Response, ApiError> {
    let (Some(lat1), Some(lon1), Some(lat2), Some(lon2)) = (q.lat1, q.lon1, q.lat2, q.lon2) else {
        return Err(ApiError::bad("lat1, lon1, lat2 and lon2 are required"));
    };
    for (name, v, lim) in [("lat1", lat1, 90.0), ("lat2", lat2, 90.0), ("lon1", lon1, 180.0), ("lon2", lon2, 180.0)] {
        if !(v.abs() <= lim) {
            return Err(ApiError::bad(format!("{name} is out of range")));
        }
    }
    let t = crate::geo::Transect::new(lat1, lon1, lat2, lon2)
        .ok_or_else(|| ApiError::bad("start and end must be different points"))?;
    let n = q.samples.unwrap_or(DEFAULT_PROFILE_SAMPLES).clamp(2, MAX_PROFILE_SAMPLES);
    let bbox = [lon1.min(lon2), lat1.min(lat2), lon1.max(lon2), lat1.max(lat2)];
    let body = blocking(move || {
        let area = expand_bbox(bbox, st.bathy.opts.margin_m);
        let mosaic = st.db.bathy_in_bbox(area)?;
        let r = reference_for(&st.db, &mosaic, area, st.bathy.opts.water_level)?;
        let mut stats = ElevStats::default();
        let samples: Vec<Value> = (0..n)
            .map(|i| {
                let f = i as f64 / (n - 1) as f64;
                let (lat, lon) = (lat1 + (lat2 - lat1) * f, lon1 + (lon2 - lon1) * f);
                let hit = mosaic.elevation(lat, lon);
                if let Some((e, _)) = hit {
                    stats.add(e);
                }
                let depth = hit.and_then(|(e, _)| depth_below(r.level_m, e));
                let source = hit.and_then(|(_, t)| t.source.clone());
                json!({ "along_m": round2(t.length_m * f), "depth": depth.map(round2), "source": source })
            })
            .collect();
        let covered = samples.iter().any(|s| !s["depth"].is_null());
        Ok(json!({
            "length_m": round2(t.length_m),
            "covered": covered,
            "availability": availability(&stats, covered),
            "elevation": elevation_json(&stats),
            "samples": samples,
            "reference": r,
            "sources": sources_json(&st, &mosaic),
        }))
    })
    .await?;
    Ok(Json(body).into_response())
}

pub async fn status(State(st): State<Arc<AppState>>) -> Result<Response, ApiError> {
    let body = blocking(move || st.bathy.status(&st.db)).await?;
    Ok(Json(body).into_response())
}

/// `POST /api/v1/bathymetry/refresh`: requires the ingest secret (causes outbound requests and writes).
pub async fn refresh(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Result<Response, ApiError> {
    let supplied = headers.get(TOKEN_HEADER).map(|v| v.as_bytes()).unwrap_or(b"");
    if !tokens_match(supplied, st.token.as_bytes()) {
        return Ok((StatusCode::UNAUTHORIZED, Json(json!({ "error": "missing or invalid ingest token" }))).into_response());
    }
    let enabled = st.bathy.enabled();
    let queued = blocking(move || st.bathy.refresh(&st.db)).await?;
    Ok(Json(json!({ "queued": queued, "enabled": enabled })).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{router, AppState};
    use crate::bathy::{grid_points, Tile, TileKey, TileState};
    use crate::bathy_worker::{Bathy, BathyOptions};
    use crate::db::testutil::temp_db;
    use axum::body::Body;
    use axum::http::Request;
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    async fn call(app: &axum::Router, method: &str, uri: &str, token: Option<&str>) -> (StatusCode, Value) {
        let mut b = Request::builder().method(method).uri(uri);
        if let Some(t) = token {
            b = b.header(TOKEN_HEADER, t);
        }
        let resp = app.clone().oneshot(b.body(Body::empty()).unwrap()).await.unwrap();
        let s = resp.status();
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        (s, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
    }

    /// Two adjacent tiles with bed elevation = -1000·(lon − 20.0) (deeper eastward), plus water level 0.
    fn state_with_tiles(bathy: Arc<Bathy>) -> (tempfile::TempDir, Arc<AppState>) {
        let (dir, db) = temp_db();
        for tx in [2000, 2001] {
            let key = TileKey { tx, ty: 1000 };
            let mut t = Tile::empty(key, TileState::Ok);
            t.n = 5;
            t.elev = grid_points(key, 5).into_iter().map(|(_, lon)| (-1000.0 * (lon - 20.0)) as f32 - 1.0).collect();
            t.source = Some("fake".into());
            t.dataset = Some("Fake DEM".into());
            t.res_m = Some(250.0);
            db.bathy_put(&t).unwrap();
        }
        (dir, Arc::new(AppState { db: Arc::new(db), token: "secret".into(), bathy }))
    }

    #[test]
    fn grid_shape_respects_cell_budget() {
        let (nx, ny) = grid_shape([0.0, 0.0, 0.02, 0.01], 200);
        assert!(nx * ny <= 200 && nx > ny);
        let (nx, ny) = grid_shape([0.0, 0.0, 1.0, 1.0], 10_000_000);
        assert!(nx * ny <= MAX_GRID_CELLS);
    }

    #[tokio::test]
    async fn grid_spans_tile_boundary_and_reports_empty_areas() {
        let (_d, st) = state_with_tiles(Bathy::disabled(BathyOptions::default()));
        let app = router(st);
        let (s, v) = call(&app, "GET", "/api/v1/bathymetry/grid?bbox=20.005,10.002,20.015,10.008&max_cells=40", None).await;
        assert_eq!(s, StatusCode::OK);
        assert_eq!(v["covered"], true);
        let (nx, ny) = (v["nx"].as_u64().unwrap() as usize, v["ny"].as_u64().unwrap() as usize);
        let d = v["depths"].as_array().unwrap();
        assert_eq!(d.len(), nx * ny);
        assert!(d.iter().all(|x| x.is_number()), "tile boundary left a gap: {d:?}");
        // deeper to the east (last column) than west (first column)
        assert!(d[nx - 1].as_f64().unwrap() > d[0].as_f64().unwrap());
        assert_eq!(v["reference"]["kind"], "msl");
        assert_eq!(v["availability"], "ok");
        assert_eq!(v["sources"][0]["dataset"], "Fake DEM");

        let (s, v) = call(&app, "GET", "/api/v1/bathymetry/grid?bbox=50,50,50.01,50.01", None).await;
        assert_eq!(s, StatusCode::OK);
        assert_eq!(v["covered"], false);
        assert_eq!(v["availability"], "none");
        assert!(v["depths"].as_array().unwrap().iter().all(Value::is_null));

        let (_, v) = call(&app, "GET", "/api/v1/bathymetry/grid?bbox=20,10,20.02,10.01&max_cells=99999999", None).await;
        assert!(v["nx"].as_u64().unwrap() * v["ny"].as_u64().unwrap() <= MAX_GRID_CELLS as u64);
        assert_eq!(call(&app, "GET", "/api/v1/bathymetry/grid", None).await.0, StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn cached_surface_above_water_level_is_reported_as_no_depth() {
        // inland case: the grid holds a water surface ~48 m above sea level, no sensor calibrates it
        let (dir, db) = temp_db();
        let key = TileKey { tx: 2000, ty: 1000 };
        let mut t = Tile::empty(key, TileState::Ok);
        t.n = 2;
        t.elev = vec![48.0; 4];
        t.source = Some("ncei".into());
        db.bathy_put(&t).unwrap();
        let st = Arc::new(AppState { db: Arc::new(db), token: "s".into(), bathy: Bathy::disabled(BathyOptions::default()) });
        let app = router(st);
        let (_, v) = call(&app, "GET", "/api/v1/bathymetry/grid?bbox=20.002,10.002,20.008,10.008&max_cells=4", None).await;
        assert_eq!(v["covered"], false);
        assert_eq!(v["availability"], "no_depth");
        assert_eq!(v["elevation"]["min_m"], 48.0);
        let (_, v) = call(&app, "GET", "/api/v1/bathymetry/profile?lat1=10.005&lon1=20.002&lat2=10.005&lon2=20.008", None).await;
        assert_eq!(v["availability"], "no_depth");
        drop(dir);
    }

    #[tokio::test]
    async fn profile_samples_along_a_line() {
        let opts = BathyOptions { water_level: Some(0.0), ..Default::default() };
        let (_d, st) = state_with_tiles(Bathy::disabled(opts));
        let app = router(st);
        let (s, v) = call(&app, "GET", "/api/v1/bathymetry/profile?lat1=10.005&lon1=20.002&lat2=10.005&lon2=20.018&samples=5", None).await;
        assert_eq!(s, StatusCode::OK);
        let smp = v["samples"].as_array().unwrap();
        assert_eq!(smp.len(), 5);
        assert_eq!(smp[0]["along_m"], 0.0);
        // depth = 1000·(lon−20) + 1 at level 0: 3 m at the start, 19 m at the end
        assert!((smp[0]["depth"].as_f64().unwrap() - 3.0).abs() < 0.05);
        assert!((smp[4]["depth"].as_f64().unwrap() - 19.0).abs() < 0.05);
        assert_eq!(smp[2]["source"], "fake");
        assert_eq!(v["reference"]["kind"], "override");
        assert!((v["length_m"].as_f64().unwrap() - 0.016 * M_PER_DEG * 10.005f64.to_radians().cos()).abs() < 1.0);
        assert_eq!(call(&app, "GET", "/api/v1/bathymetry/profile?lat1=1&lon1=1&lat2=1&lon2=1", None).await.0, StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn status_and_refresh() {
        use crate::bathy_sources::fake::{Behavior, FakeSource};
        let (_d, st0) = state_with_tiles(Bathy::disabled(BathyOptions::default()));
        let fake: Box<dyn crate::bathy_sources::BathySource> = Box::new(FakeSource::new("fake", Behavior::Flat(-2.0, 2)));
        let bathy = Bathy::start(st0.db.clone(), BathyOptions::default(), vec![fake]).unwrap();
        let st = Arc::new(AppState { db: st0.db.clone(), token: "secret".into(), bathy });
        let app = router(st.clone());
        let (s, v) = call(&app, "GET", "/api/v1/bathymetry/status", None).await;
        assert_eq!(s, StatusCode::OK);
        assert_eq!(v["tiles"]["ok"], 2);
        assert_eq!(v["enabled"], true);

        let (s, _) = call(&app, "POST", "/api/v1/bathymetry/refresh", None).await;
        assert_eq!(s, StatusCode::UNAUTHORIZED);
        assert!(st.db.bathy_meta().unwrap().iter().all(|m| !m.stale));
        let (s, v) = call(&app, "POST", "/api/v1/bathymetry/refresh", Some("secret")).await;
        assert_eq!(s, StatusCode::OK);
        assert_eq!(v["queued"], 2);
        // old data stays readable while queued, then gets replaced by the fake's flat grid
        let mut replaced = false;
        for _ in 0..200 {
            let t = st.db.bathy_get(TileKey { tx: 2000, ty: 1000 }).unwrap().unwrap();
            assert_eq!(t.state, TileState::Ok);
            if !t.stale && t.elev == vec![-2.0; 4] {
                replaced = true;
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        }
        assert!(replaced);
    }
}
