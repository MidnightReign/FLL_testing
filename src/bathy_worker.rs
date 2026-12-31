//! Background bathymetry fetching: one OS thread fed by a channel, so slow or unreachable
//! sources never touch request handling. Ingest calls [`Bathy::ensure_around`], which only checks
//! an in-memory set and enqueues missing tiles.

use crate::bathy::{tiles_around, Tile, TileKey, TileState};
use crate::bathy_sources::{attribution_for, BathySource, Fetched};
use crate::db::Db;
use anyhow::Result;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashSet};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const BACKOFF_START_S: i64 = 300;
pub const BACKOFF_MAX_S: i64 = 86_400;
const SWEEP_EVERY: Duration = Duration::from_secs(60);

#[derive(Debug, Clone)]
pub struct BathyOptions {
    pub margin_m: f64,
    pub water_level: Option<f64>,
    pub max_tiles: usize,
}

impl Default for BathyOptions {
    fn default() -> Self {
        BathyOptions { margin_m: 1000.0, water_level: None, max_tiles: 2000 }
    }
}

enum Msg {
    Tile(TileKey),
    Sweep,
}

#[derive(Default)]
struct Stats {
    cap_hit: bool,
    last_error: BTreeMap<String, String>,
}

/// Shared handle kept in the app state.
pub struct Bathy {
    pub opts: BathyOptions,
    /// (name, attribution) of configured sources, in order.
    pub sources: Vec<(String, String)>,
    tx: Option<Mutex<Sender<Msg>>>,
    /// Tiles cached (any state) or queued.
    known: Mutex<HashSet<TileKey>>,
    stats: Mutex<Stats>,
}

pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Retry delay after `attempts` consecutive failures: 5 min, doubling, capped at 24 h.
pub fn backoff(attempts: i64) -> i64 {
    let a = attempts.clamp(1, 20) as u32;
    (BACKOFF_START_S.saturating_mul(1i64 << (a - 1))).min(BACKOFF_MAX_S)
}

/// Fetches one tile, trying sources in order, and stores the outcome. Returns what was stored.
/// Errors from individual sources are reported through `on_error(source, message)`.
pub fn process_tile(
    db: &Db,
    sources: &[Box<dyn BathySource>],
    key: TileKey,
    now: i64,
    mut on_error: impl FnMut(&str, &str),
) -> Result<Tile> {
    let existing = db.bathy_get(key)?;
    let mut errors = 0;
    for s in sources {
        match s.fetch(key) {
            Ok(Fetched::Grid { n, elev, res_m, dataset }) if elev.len() == n * n && n >= 2 => {
                let mut t = Tile::empty(key, TileState::Ok);
                t.source = Some(s.name().to_string());
                t.dataset = dataset;
                t.res_m = Some(res_m);
                t.n = n;
                t.elev = elev;
                t.fetched_at = Some(now);
                db.bathy_put(&t)?;
                return Ok(t);
            }
            Ok(Fetched::Grid { .. }) => {
                errors += 1;
                on_error(s.name(), "returned a malformed grid");
            }
            Ok(Fetched::NoCoverage) => {}
            Err(e) => {
                errors += 1;
                on_error(s.name(), &format!("{e:#}"));
            }
        }
    }
    let t = if errors == 0 {
        let mut t = Tile::empty(key, TileState::Nodata);
        t.fetched_at = Some(now);
        t
    } else {
        let attempts = existing.as_ref().map(|e| e.attempts).unwrap_or(0) + 1;
        // A failed refresh keeps the previously cached grid readable.
        let mut t = match existing {
            Some(e) if e.state == TileState::Ok => e,
            _ => Tile::empty(key, TileState::Failed),
        };
        t.attempts = attempts;
        t.next_retry = Some(now + backoff(attempts));
        t.last_error = Some(format!("{errors} source(s) failed"));
        t
    };
    db.bathy_put(&t)?;
    Ok(t)
}

impl Bathy {
    /// A handle that never fetches (retrieval off, or no sources).
    pub fn disabled(opts: BathyOptions) -> Arc<Bathy> {
        Arc::new(Bathy { opts, sources: vec![], tx: None, known: Mutex::new(HashSet::new()), stats: Mutex::default() })
    }

    pub fn enabled(&self) -> bool {
        self.tx.is_some()
    }

    /// Starts the worker thread and enqueues tiles around every existing sensor.
    pub fn start(db: Arc<Db>, opts: BathyOptions, sources: Vec<Box<dyn BathySource>>) -> Result<Arc<Bathy>> {
        if sources.is_empty() {
            return Ok(Bathy::disabled(opts));
        }
        let known: HashSet<TileKey> = db.bathy_meta()?.into_iter().map(|m| m.key).collect();
        let (tx, rx) = mpsc::channel::<Msg>();
        let bathy = Arc::new(Bathy {
            opts,
            sources: sources.iter().map(|s| (s.name().to_string(), s.attribution().to_string())).collect(),
            tx: Some(Mutex::new(tx)),
            known: Mutex::new(known),
            stats: Mutex::default(),
        });
        let worker = bathy.clone();
        let wdb = db.clone();
        std::thread::Builder::new().name("bathymetry".into()).spawn(move || {
            let mut handle = |key: TileKey| {
                let r = process_tile(&wdb, &sources, key, now(), |src, msg| {
                    eprintln!("bathymetry: {src}: tile {},{}: {msg}", key.tx, key.ty);
                    let mut st = worker.stats.lock().unwrap_or_else(|e| e.into_inner());
                    st.last_error.insert(src.to_string(), msg.to_string());
                });
                if let Err(e) = r {
                    eprintln!("bathymetry: storing tile {},{} failed: {e:#}", key.tx, key.ty);
                }
            };
            let sweep = |handle: &mut dyn FnMut(TileKey)| {
                let t = now();
                if let Ok(meta) = wdb.bathy_meta() {
                    for m in meta {
                        let due = m.next_retry.map_or(true, |r| r <= t);
                        if due && (m.state == TileState::Failed || m.stale) {
                            handle(m.key);
                        }
                    }
                }
            };
            loop {
                match rx.recv_timeout(SWEEP_EVERY) {
                    Ok(Msg::Tile(k)) => {
                        // skip tiles that became fresh meanwhile (e.g. queued twice across a restart)
                        match wdb.bathy_get(k) {
                            Ok(Some(t)) if !t.stale && t.state != TileState::Failed => {}
                            _ => handle(k),
                        }
                    }
                    Ok(Msg::Sweep) | Err(RecvTimeoutError::Timeout) => sweep(&mut handle),
                    Err(RecvTimeoutError::Disconnected) => break,
                }
            }
        })?;
        for s in db.list_sensors(None, None)? {
            bathy.ensure_around(s.lat, s.lon);
        }
        bathy.send(Msg::Sweep);
        Ok(bathy)
    }

    fn send(&self, m: Msg) {
        if let Some(tx) = &self.tx {
            let _ = tx.lock().unwrap_or_else(|e| e.into_inner()).send(m);
        }
    }

    /// Enqueues uncached tiles within the margin of a point. Never blocks on the network.
    pub fn ensure_around(&self, lat: f64, lon: f64) {
        if !self.enabled() || !lat.is_finite() || !lon.is_finite() {
            return;
        }
        let mut fresh = vec![];
        {
            let mut known = self.known.lock().unwrap_or_else(|e| e.into_inner());
            for k in tiles_around(lat, lon, self.opts.margin_m) {
                if known.contains(&k) {
                    continue;
                }
                if known.len() >= self.opts.max_tiles {
                    self.stats.lock().unwrap_or_else(|e| e.into_inner()).cap_hit = true;
                    break;
                }
                known.insert(k);
                fresh.push(k);
            }
        }
        for k in fresh {
            self.send(Msg::Tile(k));
        }
    }

    pub fn known_tiles(&self) -> usize {
        self.known.lock().unwrap_or_else(|e| e.into_inner()).len()
    }

    /// Marks every cached tile for refetching and wakes the worker. Returns the count.
    pub fn refresh(&self, db: &Db) -> Result<usize> {
        if !self.enabled() {
            return Ok(0);
        }
        let n = db.bathy_mark_all_stale()?;
        self.send(Msg::Sweep);
        Ok(n)
    }

    pub fn status(&self, db: &Db) -> Result<Value> {
        let meta = db.bathy_meta()?;
        let count = |s: TileState| meta.iter().filter(|m| m.state == s).count();
        let stats = self.stats.lock().unwrap_or_else(|e| e.into_inner());
        let pending = self.known_tiles().saturating_sub(meta.len());
        let sources: Vec<Value> = if self.sources.is_empty() {
            vec![]
        } else {
            self.sources.iter().map(|(n, a)| json!({ "name": n, "attribution": a })).collect()
        };
        Ok(json!({
            "enabled": self.enabled(),
            "sources": sources,
            "margin_m": self.opts.margin_m,
            "water_level_override_m": self.opts.water_level,
            "tiles": {
                "ok": count(TileState::Ok),
                "nodata": count(TileState::Nodata),
                "failed": count(TileState::Failed),
                "stale": meta.iter().filter(|m| m.stale).count(),
                "pending": pending,
                "max": self.opts.max_tiles,
            },
            "cap_reached": stats.cap_hit,
            "last_errors": stats.last_error,
        }))
    }

    /// Attribution for a source name, whether or not it is configured now.
    pub fn attribution(&self, name: &str) -> String {
        self.sources
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, a)| a.clone())
            .unwrap_or_else(|| attribution_for(name).to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bathy_sources::fake::{Behavior, FakeSource};
    use crate::db::testutil::temp_db;
    use std::sync::atomic::Ordering;

    fn boxed(f: &Arc<FakeSource>) -> Box<dyn BathySource> {
        Box::new(f.clone())
    }

    const K: TileKey = TileKey { tx: 2000, ty: 1000 };

    #[test]
    fn first_source_success_is_stored() {
        let (_d, db) = temp_db();
        let a = Arc::new(FakeSource::new("a", Behavior::Flat(-5.0, 2)));
        let b = Arc::new(FakeSource::new("b", Behavior::Flat(-9.0, 2)));
        let t = process_tile(&db, &[boxed(&a), boxed(&b)], K, 100, |_, _| {}).unwrap();
        assert_eq!((t.state, t.source.as_deref()), (TileState::Ok, Some("a")));
        assert_eq!(b.calls.load(Ordering::SeqCst), 0);
        assert_eq!(db.bathy_get(K).unwrap().unwrap().elev, vec![-5.0; 4]);
    }

    #[test]
    fn falls_back_when_first_source_lacks_coverage_or_fails() {
        let (_d, db) = temp_db();
        let a = Arc::new(FakeSource::new("a", Behavior::NoCoverage));
        let b = Arc::new(FakeSource::new("b", Behavior::Flat(-9.0, 3)));
        let t = process_tile(&db, &[boxed(&a), boxed(&b)], K, 100, |_, _| {}).unwrap();
        assert_eq!((t.source.as_deref(), t.n, t.res_m), (Some("b"), 3, Some(50.0)));

        *a.behavior.lock().unwrap() = Behavior::Fail;
        let mut errs = vec![];
        let t = process_tile(&db, &[boxed(&a), boxed(&b)], TileKey { tx: 1, ty: 1 }, 100, |s, _| errs.push(s.to_string())).unwrap();
        assert_eq!(t.source.as_deref(), Some("b"));
        assert_eq!(errs, vec!["a"]);
    }

    #[test]
    fn all_nodata_is_cached_as_nodata() {
        let (_d, db) = temp_db();
        let a = Arc::new(FakeSource::new("a", Behavior::NoCoverage));
        let t = process_tile(&db, &[boxed(&a)], K, 100, |_, _| {}).unwrap();
        assert_eq!(t.state, TileState::Nodata);
        assert_eq!(db.bathy_get(K).unwrap().unwrap().state, TileState::Nodata);
    }

    #[test]
    fn failure_backs_off_then_recovers() {
        let (_d, db) = temp_db();
        let a = Arc::new(FakeSource::new("a", Behavior::Fail));
        let t = process_tile(&db, &[boxed(&a)], K, 1000, |_, _| {}).unwrap();
        assert_eq!((t.state, t.attempts, t.next_retry), (TileState::Failed, 1, Some(1000 + 300)));
        let t = process_tile(&db, &[boxed(&a)], K, 2000, |_, _| {}).unwrap();
        assert_eq!((t.attempts, t.next_retry), (2, Some(2000 + 600)));
        assert_eq!(backoff(30), BACKOFF_MAX_S);
        *a.behavior.lock().unwrap() = Behavior::Flat(-3.0, 2);
        let t = process_tile(&db, &[boxed(&a)], K, 3000, |_, _| {}).unwrap();
        assert_eq!((t.state, t.attempts, t.next_retry), (TileState::Ok, 0, None));
    }

    #[test]
    fn failed_refresh_keeps_old_grid() {
        let (_d, db) = temp_db();
        let a = Arc::new(FakeSource::new("a", Behavior::Flat(-3.0, 2)));
        process_tile(&db, &[boxed(&a)], K, 10, |_, _| {}).unwrap();
        db.bathy_mark_all_stale().unwrap();
        *a.behavior.lock().unwrap() = Behavior::Fail;
        let t = process_tile(&db, &[boxed(&a)], K, 20, |_, _| {}).unwrap();
        assert_eq!((t.state, t.stale, t.attempts), (TileState::Ok, true, 1));
        assert_eq!(db.bathy_get(K).unwrap().unwrap().elev, vec![-3.0; 4]);
    }

    fn wait_for(mut f: impl FnMut() -> bool) -> bool {
        for _ in 0..200 {
            if f() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        false
    }

    #[test]
    fn worker_fetches_around_sensors_and_dedups_nearby() {
        let (_d, db) = temp_db();
        let db = Arc::new(db);
        let a = Arc::new(FakeSource::new("a", Behavior::Flat(-7.0, 2)));
        let opts = BathyOptions { margin_m: 200.0, ..Default::default() };
        let bathy = Bathy::start(db.clone(), opts, vec![boxed(&a)]).unwrap();
        bathy.ensure_around(10.005, 20.005);
        let first = bathy.known_tiles();
        assert!(first >= 1);
        // a second sensor 50 m away needs no new tiles
        bathy.ensure_around(10.0054, 20.0052);
        assert_eq!(bathy.known_tiles(), first);
        assert!(wait_for(|| db.bathy_meta().unwrap().len() == first));
        assert_eq!(a.calls.load(Ordering::SeqCst), first);
        let st = bathy.status(&db).unwrap();
        assert_eq!(st["tiles"]["ok"], first);
        assert_eq!(st["enabled"], true);
    }

    #[tokio::test]
    async fn ingest_does_not_wait_for_a_slow_source() {
        use axum::body::Body;
        use axum::http::{Request, StatusCode};
        use tower::ServiceExt;
        let (_d, db) = temp_db();
        let db = Arc::new(db);
        let mut slow = FakeSource::new("slow", Behavior::Flat(-4.0, 2));
        slow.delay = Duration::from_secs(3);
        let slow = Arc::new(slow);
        let bathy = Bathy::start(db.clone(), BathyOptions::default(), vec![boxed(&slow)]).unwrap();
        let st = Arc::new(crate::app::AppState { db: db.clone(), token: "t".into(), bathy: bathy.clone() });
        let app = crate::app::router(st);
        let started = std::time::Instant::now();
        let body = r#"{"device":"d1","type":"temperature","lat":10.005,"lon":20.005,"depth":1,"mean":12,"when":1704240000}"#;
        let resp = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/ingest")
                    .header("x-ingest-token", "t")
                    .header("content-type", "application/json")
                    .body(Body::from(body))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        assert!(started.elapsed() < Duration::from_secs(1), "ingest waited {:?}", started.elapsed());
        assert_eq!(db.count_observations().unwrap(), 1);
        assert!(bathy.known_tiles() > 0, "tiles around the new sensor were enqueued");
    }

    #[test]
    fn tile_cap_stops_enqueuing_and_is_reported() {
        let (_d, db) = temp_db();
        let db = Arc::new(db);
        let a = Arc::new(FakeSource::new("a", Behavior::NoCoverage));
        let opts = BathyOptions { margin_m: 5000.0, max_tiles: 3, ..Default::default() };
        let bathy = Bathy::start(db.clone(), opts, vec![boxed(&a)]).unwrap();
        bathy.ensure_around(10.0, 20.0);
        assert_eq!(bathy.known_tiles(), 3);
        assert_eq!(bathy.status(&db).unwrap()["cap_reached"], true);
    }

    #[test]
    fn disabled_handle_does_nothing() {
        let (_d, db) = temp_db();
        let b = Bathy::disabled(BathyOptions::default());
        b.ensure_around(10.0, 20.0);
        assert_eq!(b.known_tiles(), 0);
        assert_eq!(b.refresh(&db).unwrap(), 0);
        assert_eq!(b.status(&db).unwrap()["enabled"], false);
        assert_eq!(Bathy::start(Arc::new(db), BathyOptions::default(), vec![]).unwrap().enabled(), false);
    }
}
