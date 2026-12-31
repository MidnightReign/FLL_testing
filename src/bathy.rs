//! Bathymetry cache: fixed geographic tiles of bed elevation stored in SQLite, sampling,
//! and conversion of elevation to water depth against a reference water level.
//!
//! Tiles are 0.01° × 0.01°, keyed by `(floor(lon·100), floor(lat·100))`. Each holds an n×n grid of
//! bed elevations (metres, positive up, in the source's vertical datum) sampled at evenly spaced
//! points that include the tile edges: point (i, j) is at `lon0 + i·d, lat0 + j·d`, `d = 0.01/(n−1)`,
//! row j = 0 at the south edge. `NaN` marks missing data.

use crate::db::Db;
use crate::geo::EARTH_RADIUS_M;
use anyhow::Result;
use rusqlite::{params, OptionalExtension};
use serde::Serialize;
use std::collections::HashMap;

pub const TILE_DEG: f64 = 0.01;
pub const MAX_GRID: usize = 64;
pub const M_PER_DEG: f64 = EARTH_RADIUS_M * std::f64::consts::PI / 180.0;
/// Approximate north–south size of a tile in metres.
pub const TILE_M: f64 = TILE_DEG * M_PER_DEG;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
pub struct TileKey {
    pub tx: i32,
    pub ty: i32,
}

impl TileKey {
    pub fn of(lat: f64, lon: f64) -> TileKey {
        TileKey { tx: (lon * 100.0).floor() as i32, ty: (lat * 100.0).floor() as i32 }
    }

    /// `[min_lon, min_lat, max_lon, max_lat]`
    pub fn bbox(self) -> [f64; 4] {
        let x = self.tx as f64 / 100.0;
        let y = self.ty as f64 / 100.0;
        [x, y, (self.tx + 1) as f64 / 100.0, (self.ty + 1) as f64 / 100.0]
    }
}

/// Metres per degree of longitude at a latitude (never below 1% of the equatorial value).
pub fn m_per_deg_lon(lat: f64) -> f64 {
    M_PER_DEG * lat.to_radians().cos().max(0.01)
}

/// Every tile touching the box within `margin_m` of a point.
pub fn tiles_around(lat: f64, lon: f64, margin_m: f64) -> Vec<TileKey> {
    let dlat = margin_m.max(0.0) / M_PER_DEG;
    let dlon = margin_m.max(0.0) / m_per_deg_lon(lat);
    tiles_in_bbox([lon - dlon, (lat - dlat).max(-90.0), lon + dlon, (lat + dlat).min(89.999_999)])
}

/// Tiles intersecting a bbox.
pub fn tiles_in_bbox(b: [f64; 4]) -> Vec<TileKey> {
    let lo = TileKey::of(b[1], b[0]);
    let hi = TileKey::of(b[3], b[2]);
    let mut v = Vec::with_capacity(((hi.tx - lo.tx + 1) * (hi.ty - lo.ty + 1)).max(0) as usize);
    for ty in lo.ty..=hi.ty {
        for tx in lo.tx..=hi.tx {
            v.push(TileKey { tx, ty });
        }
    }
    v
}

/// Samples per side for a source of the given resolution: enough to capture its detail, 2..=64.
pub fn grid_size(res_m: f64) -> usize {
    if !(res_m > 0.0) {
        return MAX_GRID;
    }
    ((TILE_M / res_m).ceil() as usize + 1).clamp(2, MAX_GRID)
}

/// Sample locations `(lat, lon)` of an n×n tile grid, row-major from the south-west corner.
pub fn grid_points(key: TileKey, n: usize) -> Vec<(f64, f64)> {
    let [x0, y0, ..] = key.bbox();
    let d = TILE_DEG / (n.max(2) - 1) as f64;
    let mut v = Vec::with_capacity(n * n);
    for j in 0..n {
        for i in 0..n {
            v.push((y0 + j as f64 * d, x0 + i as f64 * d));
        }
    }
    v
}

pub fn encode(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}

pub fn decode(b: &[u8]) -> Vec<f32> {
    b.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum TileState {
    Ok,
    Nodata,
    Failed,
}

impl TileState {
    pub fn as_str(self) -> &'static str {
        match self {
            TileState::Ok => "ok",
            TileState::Nodata => "nodata",
            TileState::Failed => "failed",
        }
    }
    fn parse(s: &str) -> TileState {
        match s {
            "ok" => TileState::Ok,
            "nodata" => TileState::Nodata,
            _ => TileState::Failed,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tile {
    pub key: TileKey,
    pub state: TileState,
    pub source: Option<String>,
    pub dataset: Option<String>,
    pub res_m: Option<f64>,
    pub n: usize,
    pub elev: Vec<f32>,
    pub fetched_at: Option<i64>,
    pub attempts: i64,
    pub next_retry: Option<i64>,
    pub last_error: Option<String>,
    pub stale: bool,
}

impl Tile {
    pub fn empty(key: TileKey, state: TileState) -> Tile {
        Tile {
            key,
            state,
            source: None,
            dataset: None,
            res_m: None,
            n: 0,
            elev: vec![],
            fetched_at: None,
            attempts: 0,
            next_retry: None,
            last_error: None,
            stale: false,
        }
    }

    /// Bilinear bed elevation at a point inside the tile; NaN corners are skipped and the
    /// remaining weights renormalized. `None` when no usable corner remains.
    pub fn sample(&self, lat: f64, lon: f64) -> Option<f64> {
        if self.state != TileState::Ok || self.n < 2 || self.elev.len() != self.n * self.n {
            return None;
        }
        let [x0, y0, ..] = self.key.bbox();
        let m = (self.n - 1) as f64;
        let fx = ((lon - x0) / TILE_DEG * m).clamp(0.0, m);
        let fy = ((lat - y0) / TILE_DEG * m).clamp(0.0, m);
        let i = (fx.floor() as usize).min(self.n - 2);
        let j = (fy.floor() as usize).min(self.n - 2);
        let (tx, ty) = (fx - i as f64, fy - j as f64);
        let mut acc = 0.0;
        let mut wsum = 0.0;
        for (di, dj, w) in [(0, 0, (1.0 - tx) * (1.0 - ty)), (1, 0, tx * (1.0 - ty)), (0, 1, (1.0 - tx) * ty), (1, 1, tx * ty)] {
            let v = self.elev[(j + dj) * self.n + i + di] as f64;
            if v.is_finite() && w > 0.0 {
                acc += w * v;
                wsum += w;
            }
        }
        if wsum <= 1e-12 {
            return None;
        }
        Some(acc / wsum)
    }
}

/// A set of loaded tiles that can be sampled anywhere they cover.
#[derive(Default)]
pub struct Mosaic {
    pub tiles: HashMap<TileKey, Tile>,
}

impl Mosaic {
    pub fn elevation(&self, lat: f64, lon: f64) -> Option<(f64, &Tile)> {
        let t = self.tiles.get(&TileKey::of(lat, lon))?;
        t.sample(lat, lon).map(|v| (v, t))
    }

    /// Distinct sources among usable tiles: (source, dataset, finest resolution).
    pub fn sources(&self) -> Vec<(String, Option<String>, Option<f64>)> {
        let mut m: HashMap<(String, Option<String>), Option<f64>> = HashMap::new();
        for t in self.tiles.values().filter(|t| t.state == TileState::Ok) {
            let k = (t.source.clone().unwrap_or_default(), t.dataset.clone());
            let e = m.entry(k).or_insert(t.res_m);
            if let (Some(a), Some(b)) = (*e, t.res_m) {
                *e = Some(a.min(b));
            }
        }
        let mut v: Vec<_> = m.into_iter().map(|((s, d), r)| (s, d, r)).collect();
        v.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
        v
    }
}

// ---------- reference water level ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum RefKind {
    Override,
    Sensors,
    Msl,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Reference {
    pub level_m: f64,
    pub kind: RefKind,
    pub n_sensors: usize,
}

/// Override, else median of (bed elevation + reported bottom depth) at sensors, else 0 (MSL).
pub fn resolve_reference(override_m: Option<f64>, calibration: &[(f64, f64)]) -> Reference {
    if let Some(level_m) = override_m {
        return Reference { level_m, kind: RefKind::Override, n_sensors: 0 };
    }
    let mut v: Vec<f64> = calibration
        .iter()
        .map(|(elev, bottom)| elev + bottom)
        .filter(|x| x.is_finite())
        .collect();
    if v.is_empty() {
        return Reference { level_m: 0.0, kind: RefKind::Msl, n_sensors: 0 };
    }
    v.sort_by(f64::total_cmp);
    let m = v.len() / 2;
    let level_m = if v.len() % 2 == 1 { v[m] } else { (v[m - 1] + v[m]) / 2.0 };
    Reference { level_m, kind: RefKind::Sensors, n_sensors: v.len() }
}

/// Water depth (positive down) below `level`; `None` for dry or missing cells.
pub fn depth_below(level: f64, elev: f64) -> Option<f64> {
    let d = level - elev;
    (elev.is_finite() && d > 0.0).then_some(d)
}

// ---------- storage ----------

const TILE_COLS: &str =
    "tx, ty, state, source, dataset, res_m, n, data, fetched_at, attempts, next_retry, last_error, stale";

fn row_tile(r: &rusqlite::Row) -> rusqlite::Result<Tile> {
    let data: Option<Vec<u8>> = r.get(7)?;
    Ok(Tile {
        key: TileKey { tx: r.get(0)?, ty: r.get(1)? },
        state: TileState::parse(&r.get::<_, String>(2)?),
        source: r.get(3)?,
        dataset: r.get(4)?,
        res_m: r.get(5)?,
        n: r.get::<_, Option<i64>>(6)?.unwrap_or(0) as usize,
        elev: data.map(|b| decode(&b)).unwrap_or_default(),
        fetched_at: r.get(8)?,
        attempts: r.get(9)?,
        next_retry: r.get(10)?,
        last_error: r.get(11)?,
        stale: r.get::<_, i64>(12)? != 0,
    })
}

/// Tile metadata without the grid, for bookkeeping.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TileMeta {
    pub key: TileKey,
    pub state: TileState,
    pub next_retry: Option<i64>,
    pub stale: bool,
}

impl Db {
    pub fn bathy_put(&self, t: &Tile) -> Result<()> {
        self.write(|c| {
            c.execute(
                &format!(
                    "INSERT OR REPLACE INTO bathy_tiles ({TILE_COLS}) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)"
                ),
                params![
                    t.key.tx,
                    t.key.ty,
                    t.state.as_str(),
                    t.source,
                    t.dataset,
                    t.res_m,
                    (t.n > 0).then_some(t.n as i64),
                    (!t.elev.is_empty()).then(|| encode(&t.elev)),
                    t.fetched_at,
                    t.attempts,
                    t.next_retry,
                    t.last_error,
                    t.stale as i64,
                ],
            )?;
            Ok(())
        })
    }

    pub fn bathy_get(&self, key: TileKey) -> Result<Option<Tile>> {
        self.read(|c| {
            Ok(c.query_row(
                &format!("SELECT {TILE_COLS} FROM bathy_tiles WHERE tx=?1 AND ty=?2"),
                params![key.tx, key.ty],
                row_tile,
            )
            .optional()?)
        })
    }

    /// Cached tiles intersecting a bbox.
    pub fn bathy_in_bbox(&self, b: [f64; 4]) -> Result<Mosaic> {
        let lo = TileKey::of(b[1], b[0]);
        let hi = TileKey::of(b[3], b[2]);
        self.read(|c| {
            let mut st = c.prepare(&format!(
                "SELECT {TILE_COLS} FROM bathy_tiles WHERE tx BETWEEN ?1 AND ?2 AND ty BETWEEN ?3 AND ?4"
            ))?;
            let rows = st.query_map(params![lo.tx, hi.tx, lo.ty, hi.ty], row_tile)?;
            let mut m = Mosaic::default();
            for t in rows {
                let t = t?;
                m.tiles.insert(t.key, t);
            }
            Ok(m)
        })
    }

    pub fn bathy_meta(&self) -> Result<Vec<TileMeta>> {
        self.read(|c| {
            let mut st = c.prepare("SELECT tx, ty, state, next_retry, stale FROM bathy_tiles")?;
            let rows = st.query_map([], |r| {
                Ok(TileMeta {
                    key: TileKey { tx: r.get(0)?, ty: r.get(1)? },
                    state: TileState::parse(&r.get::<_, String>(2)?),
                    next_retry: r.get(3)?,
                    stale: r.get::<_, i64>(4)? != 0,
                })
            })?;
            Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
        })
    }

    /// Marks every tile for refetching; old data stays readable. Returns the count.
    pub fn bathy_mark_all_stale(&self) -> Result<usize> {
        self.write(|c| Ok(c.execute("UPDATE bathy_tiles SET stale=1, attempts=0, next_retry=NULL", [])?))
    }

    /// Latest reported bottom depth per device inside a bbox: `(lat, lon, bottom_depth)`.
    pub fn latest_bottom_depths(&self, b: [f64; 4]) -> Result<Vec<(f64, f64, f64)>> {
        self.read(|c| {
            let mut st = c.prepare(
                "SELECT o.lat, o.lon, o.bottom_depth FROM observations o
                 JOIN (SELECT device_id, MAX(ts) AS ts FROM observations
                       WHERE bottom_depth IS NOT NULL AND lon >= ?1 AND lat >= ?2 AND lon <= ?3 AND lat <= ?4
                       GROUP BY device_id) l ON o.device_id = l.device_id AND o.ts = l.ts
                 WHERE o.bottom_depth IS NOT NULL
                 GROUP BY o.device_id",
            )?;
            let rows = st.query_map(params![b[0], b[1], b[2], b[3]], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
            Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
        })
    }
}

/// Grows a bbox by `margin_m` on every side.
pub fn expand_bbox(b: [f64; 4], margin_m: f64) -> [f64; 4] {
    let lat = (b[1] + b[3]) / 2.0;
    let dlat = margin_m / M_PER_DEG;
    let dlon = margin_m / m_per_deg_lon(lat);
    [b[0] - dlon, (b[1] - dlat).max(-90.0), b[2] + dlon, (b[3] + dlat).min(90.0)]
}

/// Reference level for an area: uses sensors' reported bottom depths sampled against the mosaic.
pub fn reference_for(db: &Db, mosaic: &Mosaic, bbox: [f64; 4], override_m: Option<f64>) -> Result<Reference> {
    if override_m.is_some() {
        return Ok(resolve_reference(override_m, &[]));
    }
    let calib: Vec<(f64, f64)> = db
        .latest_bottom_depths(bbox)?
        .into_iter()
        .filter_map(|(lat, lon, bottom)| mosaic.elevation(lat, lon).map(|(e, _)| (e, bottom)))
        .collect();
    Ok(resolve_reference(None, &calib))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::testutil::{obs, temp_db};

    #[test]
    fn tile_keys_floor_toward_negative_infinity() {
        assert_eq!(TileKey::of(45.638, -121.1003), TileKey { tx: -12111, ty: 4563 });
        assert_eq!(TileKey::of(-0.001, -0.001), TileKey { tx: -1, ty: -1 });
        assert_eq!(TileKey::of(0.0, 0.0), TileKey { tx: 0, ty: 0 });
        let b = TileKey { tx: -1, ty: -1 }.bbox();
        assert_eq!(b, [-0.01, -0.01, 0.0, 0.0]);
    }

    #[test]
    fn margin_covers_neighbouring_tiles() {
        // a point in the middle of a tile with a tiny margin needs only that tile
        assert_eq!(tiles_around(10.005, 20.005, 10.0), vec![TileKey::of(10.005, 20.005)]);
        // 1 km around a point near a corner touches 4+ tiles, all within reach
        let v = tiles_around(10.0001, 20.0001, 1000.0);
        assert!(v.contains(&TileKey::of(9.995, 19.995)));
        assert!(v.contains(&TileKey::of(10.005, 20.005)));
        assert!(v.len() >= 4 && v.len() <= 9, "{}", v.len());
    }

    #[test]
    fn grid_size_follows_resolution() {
        assert_eq!(grid_size(463.0), 4); // ~15" global grid
        assert_eq!(grid_size(10.0), MAX_GRID);
        assert_eq!(grid_size(5000.0), 2);
        assert_eq!(grid_size(0.0), MAX_GRID);
        let p = grid_points(TileKey { tx: 0, ty: 0 }, 3);
        assert_eq!(p.len(), 9);
        assert_eq!(p[0], (0.0, 0.0));
        assert!((p[8].0 - 0.01).abs() < 1e-12 && (p[8].1 - 0.01).abs() < 1e-12);
    }

    #[test]
    fn blob_round_trip_keeps_nan() {
        let v = vec![1.5f32, f32::NAN, -200.25];
        let back = decode(&encode(&v));
        assert_eq!(back[0], 1.5);
        assert!(back[1].is_nan());
        assert_eq!(back[2], -200.25);
    }

    fn tile(key: TileKey, n: usize, f: impl Fn(f64, f64) -> f32) -> Tile {
        let mut t = Tile::empty(key, TileState::Ok);
        t.n = n;
        t.elev = grid_points(key, n).into_iter().map(|(la, lo)| f(la, lo)).collect();
        t.source = Some("fake".into());
        t.res_m = Some(100.0);
        t
    }

    #[test]
    fn bilinear_sampling_and_nan_skipping() {
        let k = TileKey { tx: 0, ty: 0 };
        // elevation = 1000 * lon (linear) is reproduced exactly
        let t = tile(k, 3, |_, lon| (lon * 1000.0) as f32);
        assert!((t.sample(0.003, 0.0025).unwrap() - 2.5).abs() < 1e-4);
        // a NaN corner is skipped
        let mut t2 = tile(k, 2, |_, _| -10.0);
        t2.elev[0] = f32::NAN;
        assert!((t2.sample(0.002, 0.002).unwrap() + 10.0).abs() < 1e-6);
        let mut t3 = tile(k, 2, |_, _| f32::NAN);
        assert_eq!(t3.sample(0.005, 0.005), None);
        t3.state = TileState::Nodata;
        assert_eq!(t3.sample(0.005, 0.005), None);
    }

    #[test]
    fn reference_kinds_and_depth() {
        let r = resolve_reference(Some(48.0), &[(1.0, 2.0)]);
        assert_eq!((r.kind, r.level_m), (RefKind::Override, 48.0));
        let r = resolve_reference(None, &[(40.0, 8.0), (35.0, 12.0), (30.0, 20.0)]);
        assert_eq!((r.kind, r.level_m, r.n_sensors), (RefKind::Sensors, 48.0, 3));
        let r = resolve_reference(None, &[(40.0, 8.0), (30.0, 20.0)]);
        assert_eq!(r.level_m, 49.0);
        let r = resolve_reference(None, &[]);
        assert_eq!((r.kind, r.level_m), (RefKind::Msl, 0.0));
        assert_eq!(depth_below(0.0, -12.5), Some(12.5));
        assert_eq!(depth_below(0.0, 0.0), None); // dry at the reference level
        assert_eq!(depth_below(0.0, 3.0), None);
        assert_eq!(depth_below(0.0, f64::NAN), None);
    }

    #[test]
    fn storage_round_trip_and_calibration() {
        let (_d, db) = temp_db();
        let k = TileKey::of(10.005, 20.005);
        db.bathy_put(&tile(k, 2, |_, _| 30.0)).unwrap();
        let mut failed = Tile::empty(TileKey { tx: k.tx + 1, ty: k.ty }, TileState::Failed);
        failed.attempts = 2;
        failed.next_retry = Some(99);
        db.bathy_put(&failed).unwrap();
        let back = db.bathy_get(k).unwrap().unwrap();
        assert_eq!(back.n, 2);
        assert_eq!(back.elev, vec![30.0; 4]);
        assert_eq!(db.bathy_get(failed.key).unwrap().unwrap().next_retry, Some(99));
        assert_eq!(db.bathy_meta().unwrap().len(), 2);

        let m = db.bathy_in_bbox(k.bbox()).unwrap();
        // tiles touching the box edge are included; only the ok one is usable
        assert!(m.tiles.contains_key(&k));
        assert_eq!(m.sources().len(), 1);
        // a sensor reporting 12 m bottom over bed elevation 30 implies water level 42
        let mut o = obs("s", "temperature", 100, 10.005, 20.005, 1.0, 5.0);
        o.bottom_depth = Some(12.0);
        db.insert_observation(&o).unwrap();
        let r = reference_for(&db, &m, k.bbox(), None).unwrap();
        assert_eq!((r.kind, r.level_m, r.n_sensors), (RefKind::Sensors, 42.0, 1));
        assert_eq!(db.bathy_mark_all_stale().unwrap(), 2);
        assert!(db.bathy_get(k).unwrap().unwrap().stale);
    }
}
