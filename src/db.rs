//! SQLite storage: sensors, observations, migrations, and read queries.

use crate::agg::{pool, Bucket, Sample};
use crate::geo::Transect;
use anyhow::{bail, Context, Result};
use rusqlite::types::Value;
use rusqlite::{params, params_from_iter, Connection, OpenFlags, Row};
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

const M1: &str = "
CREATE TABLE sensors(
    device_id   TEXT NOT NULL,
    sensor_type TEXT NOT NULL,
    lat REAL NOT NULL, lon REAL NOT NULL, depth REAL NOT NULL,
    mean REAL NOT NULL, stddev REAL, n INTEGER,
    last_seen INTEGER NOT NULL,
    PRIMARY KEY (device_id, sensor_type)
);
CREATE TABLE observations(
    id INTEGER PRIMARY KEY,
    device_id   TEXT NOT NULL,
    sensor_type TEXT NOT NULL,
    ts INTEGER NOT NULL,
    lat REAL NOT NULL, lon REAL NOT NULL, depth REAL NOT NULL,
    mean REAL NOT NULL, stddev REAL, n INTEGER,
    raw TEXT,
    UNIQUE (device_id, sensor_type, depth, ts)
);
CREATE INDEX idx_obs_ts ON observations(ts);
CREATE INDEX idx_obs_type_ts ON observations(sensor_type, ts);
CREATE INDEX idx_obs_pos ON observations(lat, lon);
";
const M2: &str = "ALTER TABLE observations ADD COLUMN bottom_depth REAL;";
/// Bathymetry tile cache (see `bathy`): one row per fixed 0.01-degree tile.
const M3: &str = "
CREATE TABLE bathy_tiles(
    tx INTEGER NOT NULL, ty INTEGER NOT NULL,
    state TEXT NOT NULL,            -- ok | nodata | failed
    source TEXT, dataset TEXT, res_m REAL,
    n INTEGER, data BLOB,           -- n x n little-endian f32 bed elevations, NaN = no data
    fetched_at INTEGER,
    attempts INTEGER NOT NULL DEFAULT 0,
    next_retry INTEGER,
    last_error TEXT,
    stale INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (tx, ty)
);
";

/// What the field devices report besides the numbers: rating limits, make and model, a friendly
/// name and supply voltage. Also renames the device's `water_turbidity` to `turbidity`.
const M4: &str = "
ALTER TABLE observations ADD COLUMN depth_unknown INTEGER NOT NULL DEFAULT 0;
ALTER TABLE sensors ADD COLUMN depth_unknown INTEGER NOT NULL DEFAULT 0;
ALTER TABLE sensors ADD COLUMN make TEXT;
ALTER TABLE sensors ADD COLUMN model TEXT;
ALTER TABLE sensors ADD COLUMN good_lo REAL;
ALTER TABLE sensors ADD COLUMN good_hi REAL;
ALTER TABLE sensors ADD COLUMN marginal_lo REAL;
ALTER TABLE sensors ADD COLUMN marginal_hi REAL;
CREATE TABLE devices(
    device_id TEXT PRIMARY KEY,
    name TEXT, voltage REAL, elev_m REAL,
    position_estimated INTEGER NOT NULL DEFAULT 0,
    last_seen INTEGER NOT NULL
);
UPDATE OR IGNORE observations SET sensor_type = substr(sensor_type, 7) WHERE sensor_type GLOB 'water_turbidity*';
UPDATE OR IGNORE sensors SET sensor_type = substr(sensor_type, 7) WHERE sensor_type GLOB 'water_turbidity*';
DELETE FROM sensors WHERE sensor_type GLOB 'water_turbidity*';
";

/// Ordered schema migrations; `PRAGMA user_version` records how many have been applied.
pub const MIGRATIONS: &[&str] = &[M1, M2, M3, M4];

const READERS: usize = 4;

/// Applies any migrations not yet applied. Refuses databases from a newer version.
pub fn migrate(conn: &mut Connection, migrations: &[&str]) -> Result<()> {
    let current: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
    if current as usize > migrations.len() {
        bail!(
            "database schema version {current} is newer than this program supports ({})",
            migrations.len()
        );
    }
    for (i, sql) in migrations.iter().enumerate().skip(current as usize) {
        let tx = conn.transaction()?;
        tx.execute_batch(sql).with_context(|| format!("migration {}", i + 1))?;
        tx.pragma_update(None, "user_version", (i + 1) as i64)?;
        tx.commit()?;
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq)]
pub struct NewObservation {
    pub device_id: String,
    pub sensor_type: String,
    pub ts: i64,
    pub lat: f64,
    pub lon: f64,
    pub depth: f64,
    pub mean: f64,
    pub stddev: Option<f64>,
    pub n: Option<i64>,
    pub bottom_depth: Option<f64>,
    pub raw: String,
    pub meta: ObsMeta,
}

/// Optional facts about the sensor and its box that arrive with a reading.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ObsMeta {
    /// No depth was reported; `depth` is stored as 0.
    pub depth_unknown: bool,
    /// The position is Notehub's tower / WiFi estimate, not the device's own.
    pub position_estimated: bool,
    pub make: Option<String>,
    pub model: Option<String>,
    /// Rating limits `[lowest, highest]`, in the same unit as `mean`.
    pub good: Option<[f64; 2]>,
    pub marginal: Option<[f64; 2]>,
    pub name: Option<String>,
    pub voltage: Option<f64>,
    pub elev_m: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InsertOutcome {
    Inserted,
    Duplicate,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Observation {
    pub id: i64,
    pub device_id: String,
    pub sensor_type: String,
    pub ts: i64,
    pub lat: f64,
    pub lon: f64,
    pub depth: f64,
    pub mean: f64,
    pub stddev: Option<f64>,
    pub n: Option<i64>,
    pub bottom_depth: Option<f64>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub depth_unknown: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Sensor {
    pub device_id: String,
    pub sensor_type: String,
    pub lat: f64,
    pub lon: f64,
    pub depth: f64,
    pub mean: f64,
    pub stddev: Option<f64>,
    pub n: Option<i64>,
    pub last_seen: i64,
    pub depth_unknown: bool,
    pub make: Option<String>,
    pub model: Option<String>,
    pub good: Option<[f64; 2]>,
    pub marginal: Option<[f64; 2]>,
    /// The device-wide facts below are shared by every sensor on the same Notecard.
    pub name: Option<String>,
    pub voltage: Option<f64>,
    pub elev_m: Option<f64>,
    pub position_estimated: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct AggBucket {
    /// Present only when grouped by device.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub depth: Option<f64>,
    pub bucket_start: i64,
    pub mean: f64,
    pub stddev: Option<f64>,
    pub n: i64,
    pub readings: usize,
}

/// Per (device, type, depth) statistics over a filtered range.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SummaryRow {
    pub device_id: String,
    pub sensor_type: String,
    pub depth: f64,
    /// Number of stored readings (rows).
    pub readings: i64,
    /// Total underlying samples (sum of n, missing n counted as 1).
    pub n: i64,
    pub min: f64,
    pub max: f64,
    pub mean: f64,
    pub stddev: Option<f64>,
    pub first_ts: i64,
    pub last_ts: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct TransectPoint {
    #[serde(flatten)]
    pub obs: Observation,
    pub along_m: f64,
    pub across_m: f64,
}

/// Filters shared by observation, aggregate and transect queries.
#[derive(Debug, Clone, Default)]
pub struct ObsFilter {
    pub from: Option<i64>,
    pub to: Option<i64>,
    pub sensor_type: Option<String>,
    /// Empty = any device.
    pub devices: Vec<String>,
    pub depth_min: Option<f64>,
    pub depth_max: Option<f64>,
    /// `[min_lon, min_lat, max_lon, max_lat]`
    pub bbox: Option<[f64; 4]>,
}

impl ObsFilter {
    fn sql(&self) -> (String, Vec<Value>) {
        let mut c: Vec<&str> = vec!["1=1"];
        let mut p: Vec<Value> = vec![];
        if let Some(v) = self.from {
            c.push("ts >= ?");
            p.push(Value::Integer(v));
        }
        if let Some(v) = self.to {
            c.push("ts <= ?");
            p.push(Value::Integer(v));
        }
        if let Some(v) = &self.sensor_type {
            c.push("sensor_type = ?");
            p.push(Value::Text(v.clone()));
        }
        let dev_clause;
        if !self.devices.is_empty() {
            dev_clause = format!("device_id IN ({})", vec!["?"; self.devices.len()].join(","));
            c.push(&dev_clause);
            p.extend(self.devices.iter().map(|d| Value::Text(d.clone())));
        }
        if let Some(v) = self.depth_min {
            c.push("depth >= ?");
            p.push(Value::Real(v));
        }
        if let Some(v) = self.depth_max {
            c.push("depth <= ?");
            p.push(Value::Real(v));
        }
        if let Some(b) = self.bbox {
            c.push("lon >= ? AND lat >= ? AND lon <= ? AND lat <= ?");
            p.extend(b.iter().map(|v| Value::Real(*v)));
        }
        (c.join(" AND "), p)
    }
}

const OBS_COLS: &str =
    "id, device_id, sensor_type, ts, lat, lon, depth, mean, stddev, n, bottom_depth, depth_unknown";

fn pair(r: &Row, i: usize) -> rusqlite::Result<Option<[f64; 2]>> {
    Ok(match (r.get::<_, Option<f64>>(i)?, r.get::<_, Option<f64>>(i + 1)?) {
        (Some(lo), Some(hi)) => Some([lo, hi]),
        _ => None,
    })
}

fn row_obs(r: &Row) -> rusqlite::Result<Observation> {
    Ok(Observation {
        id: r.get(0)?,
        device_id: r.get(1)?,
        sensor_type: r.get(2)?,
        ts: r.get(3)?,
        lat: r.get(4)?,
        lon: r.get(5)?,
        depth: r.get(6)?,
        mean: r.get(7)?,
        stddev: r.get(8)?,
        n: r.get(9)?,
        bottom_depth: r.get(10)?,
        depth_unknown: r.get(11)?,
    })
}

/// One writer connection plus a few read-only connections so reads proceed during writes (WAL).
pub struct Db {
    writer: Mutex<Connection>,
    readers: Vec<Mutex<Connection>>,
    next: AtomicUsize,
}

impl Db {
    pub fn open(path: &Path) -> Result<Db> {
        if let Some(dir) = path.parent() {
            if !dir.as_os_str().is_empty() {
                std::fs::create_dir_all(dir)
                    .with_context(|| format!("creating data directory {}", dir.display()))?;
            }
        }
        let mut writer = Connection::open(path)
            .with_context(|| format!("opening database {}", path.display()))?;
        writer.pragma_update(None, "journal_mode", "WAL")?;
        writer.pragma_update(None, "synchronous", "FULL")?;
        writer.busy_timeout(std::time::Duration::from_secs(5))?;
        migrate(&mut writer, MIGRATIONS)?;

        let mut readers = Vec::with_capacity(READERS);
        for _ in 0..READERS {
            let c = Connection::open_with_flags(
                path,
                OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
            )?;
            c.busy_timeout(std::time::Duration::from_secs(5))?;
            readers.push(Mutex::new(c));
        }
        Ok(Db { writer: Mutex::new(writer), readers, next: AtomicUsize::new(0) })
    }

    pub(crate) fn write<T>(&self, f: impl FnOnce(&mut Connection) -> Result<T>) -> Result<T> {
        let mut conn = self.writer.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut conn)
    }

    pub(crate) fn read<T>(&self, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        let i = self.next.fetch_add(1, Ordering::Relaxed) % self.readers.len();
        let conn = self.readers[i].lock().unwrap_or_else(|e| e.into_inner());
        f(&conn)
    }

    /// Stores one observation and updates its sensor, atomically. Duplicates are ignored.
    pub fn insert_observation(&self, o: &NewObservation) -> Result<InsertOutcome> {
        self.insert_observations(std::slice::from_ref(o))
    }

    /// Stores the observations derived from one reading (e.g. raw and calibrated values) and updates
    /// their sensors in one transaction. `Inserted` when any row was new, `Duplicate` when none was.
    pub fn insert_observations(&self, obs: &[NewObservation]) -> Result<InsertOutcome> {
        let mut conn = self.writer.lock().unwrap_or_else(|e| e.into_inner());
        let tx = conn.transaction()?;
        let mut any = false;
        for o in obs {
            any |= Self::insert_one(&tx, o)?;
        }
        tx.commit()?;
        Ok(if any { InsertOutcome::Inserted } else { InsertOutcome::Duplicate })
    }

    fn insert_one(tx: &rusqlite::Transaction, o: &NewObservation) -> Result<bool> {
        let changed = tx.execute(
            "INSERT OR IGNORE INTO observations
             (device_id, sensor_type, ts, lat, lon, depth, mean, stddev, n, bottom_depth, raw, depth_unknown)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
            params![
                o.device_id, o.sensor_type, o.ts, o.lat, o.lon, o.depth, o.mean, o.stddev, o.n,
                o.bottom_depth, o.raw, o.meta.depth_unknown
            ],
        )?;
        if changed == 0 {
            return Ok(false);
        }
        // Only a reading at least as new as the current one moves the sensor (out-of-order safe).
        tx.execute(
            "INSERT INTO sensors (device_id, sensor_type, lat, lon, depth, mean, stddev, n, last_seen,
                depth_unknown, make, model, good_lo, good_hi, marginal_lo, marginal_hi)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16)
             ON CONFLICT(device_id, sensor_type) DO UPDATE SET
                lat=excluded.lat, lon=excluded.lon, depth=excluded.depth, mean=excluded.mean,
                stddev=excluded.stddev, n=excluded.n, last_seen=excluded.last_seen,
                depth_unknown=excluded.depth_unknown, make=excluded.make, model=excluded.model,
                good_lo=excluded.good_lo, good_hi=excluded.good_hi,
                marginal_lo=excluded.marginal_lo, marginal_hi=excluded.marginal_hi
             WHERE excluded.last_seen >= sensors.last_seen",
            params![
                o.device_id, o.sensor_type, o.lat, o.lon, o.depth, o.mean, o.stddev, o.n, o.ts,
                o.meta.depth_unknown, o.meta.make, o.meta.model,
                o.meta.good.map(|r| r[0]), o.meta.good.map(|r| r[1]),
                o.meta.marginal.map(|r| r[0]), o.meta.marginal.map(|r| r[1]),
            ],
        )?;
        // A reading without a name or voltage keeps the ones already known.
        tx.execute(
            "INSERT INTO devices (device_id, name, voltage, elev_m, position_estimated, last_seen)
             VALUES (?1,?2,?3,?4,?5,?6)
             ON CONFLICT(device_id) DO UPDATE SET
                name=COALESCE(excluded.name, devices.name),
                voltage=COALESCE(excluded.voltage, devices.voltage),
                elev_m=COALESCE(excluded.elev_m, devices.elev_m),
                position_estimated=excluded.position_estimated, last_seen=excluded.last_seen
             WHERE excluded.last_seen >= devices.last_seen",
            params![
                o.device_id, o.meta.name, o.meta.voltage, o.meta.elev_m, o.meta.position_estimated, o.ts
            ],
        )?;
        Ok(true)
    }

    pub fn list_sensors(&self, sensor_type: Option<&str>, bbox: Option<[f64; 4]>) -> Result<Vec<Sensor>> {
        self.read(|conn| {
            let mut sql = String::from(
                "SELECT device_id, sensor_type, lat, lon, depth, mean, stddev, n, s.last_seen,
                        depth_unknown, make, model, good_lo, good_hi, marginal_lo, marginal_hi,
                        name, voltage, elev_m, COALESCE(position_estimated, 0)
                 FROM sensors s LEFT JOIN
                      (SELECT device_id AS d, name, voltage, elev_m, position_estimated FROM devices)
                      ON d = s.device_id
                 WHERE 1=1",
            );
            let mut p: Vec<Value> = vec![];
            if let Some(t) = sensor_type {
                sql.push_str(" AND sensor_type = ?");
                p.push(Value::Text(t.to_string()));
            }
            if let Some(b) = bbox {
                sql.push_str(" AND lon >= ? AND lat >= ? AND lon <= ? AND lat <= ?");
                p.extend(b.iter().map(|v| Value::Real(*v)));
            }
            sql.push_str(" ORDER BY device_id, sensor_type");
            let mut st = conn.prepare(&sql)?;
            let rows = st.query_map(params_from_iter(p), |r| {
                Ok(Sensor {
                    device_id: r.get(0)?,
                    sensor_type: r.get(1)?,
                    lat: r.get(2)?,
                    lon: r.get(3)?,
                    depth: r.get(4)?,
                    mean: r.get(5)?,
                    stddev: r.get(6)?,
                    n: r.get(7)?,
                    last_seen: r.get(8)?,
                    depth_unknown: r.get(9)?,
                    make: r.get(10)?,
                    model: r.get(11)?,
                    good: pair(r, 12)?,
                    marginal: pair(r, 14)?,
                    name: r.get(16)?,
                    voltage: r.get(17)?,
                    elev_m: r.get(18)?,
                    position_estimated: r.get(19)?,
                })
            })?;
            Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
        })
    }

    /// Observations ordered by (ts, id); `after` is the (ts, id) of the last row already seen.
    pub fn observations(
        &self,
        f: &ObsFilter,
        after: Option<(i64, i64)>,
        limit: usize,
    ) -> Result<Vec<Observation>> {
        self.read(|conn| {
            let (mut where_sql, mut p) = f.sql();
            if let Some((ts, id)) = after {
                where_sql.push_str(" AND (ts > ? OR (ts = ? AND id > ?))");
                p.extend([Value::Integer(ts), Value::Integer(ts), Value::Integer(id)]);
            }
            p.push(Value::Integer(limit as i64));
            let sql = format!(
                "SELECT {OBS_COLS} FROM observations WHERE {where_sql} ORDER BY ts, id LIMIT ?"
            );
            let mut st = conn.prepare(&sql)?;
            let rows = st.query_map(params_from_iter(p), row_obs)?;
            Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
        })
    }

    /// Pooled time buckets. With `by_device`, buckets are kept separate per (device, depth) and
    /// ordered by device, depth, then time.
    pub fn aggregates(&self, f: &ObsFilter, bucket: Bucket, by_device: bool) -> Result<Vec<AggBucket>> {
        self.read(|conn| {
            let (where_sql, p) = f.sql();
            let sql = format!(
                "SELECT ts, mean, stddev, n, device_id, depth FROM observations WHERE {where_sql} ORDER BY ts"
            );
            let mut st = conn.prepare(&sql)?;
            let rows = st.query_map(params_from_iter(p), |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    Sample { mean: r.get(1)?, stddev: r.get(2)?, n: r.get(3)? },
                    r.get::<_, String>(4)?,
                    r.get::<_, f64>(5)?,
                ))
            })?;
            // key: (device, depth bits, bucket start); depth bits keep exact-depth identity and order
            // correctly for the non-negative depths stored here.
            let mut groups: BTreeMap<(String, u64, i64), Vec<Sample>> = BTreeMap::new();
            for row in rows {
                let (ts, s, dev, depth) = row?;
                let key = if by_device {
                    (dev, depth.to_bits(), bucket.start(ts))
                } else {
                    (String::new(), 0, bucket.start(ts))
                };
                groups.entry(key).or_default().push(s);
            }
            Ok(groups
                .into_iter()
                .filter_map(|((dev, depth, start), samples)| {
                    pool(&samples).map(|p| AggBucket {
                        device_id: by_device.then(|| dev.clone()),
                        depth: by_device.then(|| f64::from_bits(depth)),
                        bucket_start: start,
                        mean: p.mean,
                        stddev: p.stddev,
                        n: p.n,
                        readings: samples.len(),
                    })
                })
                .collect())
        })
    }

    /// Per (device, type, depth) count/min/max and exact pooled mean/stddev (same formula as
    /// `agg::pool`), computed from sums in one SQL pass.
    pub fn summary(&self, f: &ObsFilter) -> Result<Vec<SummaryRow>> {
        self.read(|conn| {
            let (where_sql, p) = f.sql();
            let sql = format!(
                "SELECT device_id, sensor_type, depth, COUNT(*), MIN(mean), MAX(mean), MIN(ts), MAX(ts),
                        SUM(k), SUM(k*mean), SUM((k-1)*COALESCE(stddev,0)*COALESCE(stddev,0) + k*mean*mean)
                 FROM (SELECT *, MAX(COALESCE(n,1),1) AS k FROM observations WHERE {where_sql})
                 GROUP BY device_id, sensor_type, depth
                 ORDER BY device_id, sensor_type, depth"
            );
            let mut st = conn.prepare(&sql)?;
            let rows = st.query_map(params_from_iter(p), |r| {
                let total: f64 = r.get::<_, i64>(8)? as f64;
                let sum: f64 = r.get(9)?;
                let sumsq: f64 = r.get(10)?;
                let mean = sum / total;
                // Σ[(k-1)sd² + k·m²] − N·M² = within + between sums of squares
                let ss = (sumsq - total * mean * mean).max(0.0);
                Ok(SummaryRow {
                    device_id: r.get(0)?,
                    sensor_type: r.get(1)?,
                    depth: r.get(2)?,
                    readings: r.get(3)?,
                    min: r.get(4)?,
                    max: r.get(5)?,
                    first_ts: r.get(6)?,
                    last_ts: r.get(7)?,
                    n: total as i64,
                    mean,
                    stddev: (total > 1.0).then(|| (ss / (total - 1.0)).sqrt()),
                })
            })?;
            Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
        })
    }

    /// Observations within `buffer_m` of the segment, with distance along/across the line.
    /// Returns the points (sorted by along-distance) and whether the result was truncated.
    #[allow(clippy::too_many_arguments)]
    pub fn transect(
        &self,
        f: &ObsFilter,
        line: (f64, f64, f64, f64),
        buffer_m: f64,
        max_points: usize,
    ) -> Result<(Transect, Vec<TransectPoint>, bool)> {
        let (lat1, lon1, lat2, lon2) = line;
        let t = Transect::new(lat1, lon1, lat2, lon2)
            .context("transect start and end must be different points")?;
        let mut filter = f.clone();
        filter.bbox = Some(t.bbox(lat2, lon2, buffer_m));
        let candidates = self.read(|conn| {
            let (where_sql, p) = filter.sql();
            let sql = format!("SELECT {OBS_COLS} FROM observations WHERE {where_sql} ORDER BY ts, id");
            let mut st = conn.prepare(&sql)?;
            let rows = st.query_map(params_from_iter(p), row_obs)?;
            Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
        })?;
        let mut pts: Vec<TransectPoint> = candidates
            .into_iter()
            .filter_map(|o| {
                let l = t.locate(o.lat, o.lon);
                (l.distance_m <= buffer_m).then_some(TransectPoint {
                    obs: o,
                    along_m: l.along_m,
                    across_m: l.across_m,
                })
            })
            .collect();
        let truncated = pts.len() > max_points;
        pts.truncate(max_points);
        pts.sort_by(|a, b| a.along_m.total_cmp(&b.along_m));
        Ok((t, pts, truncated))
    }

    pub fn count_observations(&self) -> Result<i64> {
        self.read(|c| Ok(c.query_row("SELECT COUNT(*) FROM observations", [], |r| r.get(0))?))
    }
}

#[cfg(test)]
pub(crate) mod testutil {
    use super::*;

    pub fn temp_db() -> (tempfile::TempDir, Db) {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("t.db")).unwrap();
        (dir, db)
    }

    pub fn obs(device: &str, ty: &str, ts: i64, lat: f64, lon: f64, depth: f64, mean: f64) -> NewObservation {
        NewObservation {
            device_id: device.into(),
            sensor_type: ty.into(),
            ts,
            lat,
            lon,
            depth,
            mean,
            stddev: Some(0.1),
            n: Some(10),
            bottom_depth: None,
            raw: "{}".into(),
            meta: ObsMeta::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::testutil::*;
    use super::*;

    #[test]
    fn fresh_path_creates_a_working_database() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join("new.db");
        let db = Db::open(&path).unwrap();
        assert!(path.exists());
        assert_eq!(db.count_observations().unwrap(), 0);
        let v: i64 = db.writer.lock().unwrap().pragma_query_value(None, "user_version", |r| r.get(0)).unwrap();
        assert_eq!(v as usize, MIGRATIONS.len());
        let mode: String = db.writer.lock().unwrap().pragma_query_value(None, "journal_mode", |r| r.get(0)).unwrap();
        assert_eq!(mode, "wal");
    }

    #[test]
    fn migrating_an_older_database_keeps_rows() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("old.db");
        {
            let mut c = Connection::open(&path).unwrap();
            migrate(&mut c, &MIGRATIONS[..1]).unwrap(); // version 1 schema
            c.execute(
                "INSERT INTO observations (device_id,sensor_type,ts,lat,lon,depth,mean) VALUES ('d','temp',100,1,2,3,4.5)",
                [],
            )
            .unwrap();
        }
        let db = Db::open(&path).unwrap();
        let rows = db.observations(&ObsFilter::default(), None, 10).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].mean, 4.5);
        assert_eq!(rows[0].bottom_depth, None); // column added by migration 2
    }

    #[test]
    fn older_water_turbidity_rows_are_renamed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("old.db");
        {
            let mut c = Connection::open(&path).unwrap();
            migrate(&mut c, &MIGRATIONS[..3]).unwrap();
            c.execute_batch(
                "INSERT INTO observations (device_id,sensor_type,ts,lat,lon,depth,mean)
                 VALUES ('d','water_turbidity_ntu',100,1,2,3,4.5);
                 INSERT INTO sensors (device_id,sensor_type,lat,lon,depth,mean,last_seen)
                 VALUES ('d','water_turbidity_ntu',1,2,3,4.5,100);",
            )
            .unwrap();
        }
        let db = Db::open(&path).unwrap();
        assert_eq!(db.observations(&ObsFilter::default(), None, 10).unwrap()[0].sensor_type, "turbidity_ntu");
        assert_eq!(db.list_sensors(None, None).unwrap()[0].sensor_type, "turbidity_ntu");
    }

    #[test]
    fn database_from_a_newer_version_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("new.db");
        Connection::open(&path)
            .unwrap()
            .pragma_update(None, "user_version", 99i64)
            .unwrap();
        assert!(Db::open(&path).is_err());
    }

    #[test]
    fn duplicates_are_ignored() {
        let (_d, db) = temp_db();
        let o = obs("d1", "temp", 1000, 10.0, 20.0, 2.0, 15.0);
        assert_eq!(db.insert_observation(&o).unwrap(), InsertOutcome::Inserted);
        assert_eq!(db.insert_observation(&o).unwrap(), InsertOutcome::Duplicate);
        assert_eq!(db.count_observations().unwrap(), 1);
    }

    #[test]
    fn new_sensor_is_created_and_profiler_keeps_each_depth() {
        let (_d, db) = temp_db();
        assert!(db.list_sensors(None, None).unwrap().is_empty());
        for (i, depth) in [1.0, 3.0, 5.0].iter().enumerate() {
            db.insert_observation(&obs("d1", "temp", 1000 + i as i64, 10.0, 20.0, *depth, 15.0)).unwrap();
        }
        let sensors = db.list_sensors(None, None).unwrap();
        assert_eq!(sensors.len(), 1);
        let all = db.observations(&ObsFilter::default(), None, 10).unwrap();
        let mut depths: Vec<f64> = all.iter().map(|o| o.depth).collect();
        depths.sort_by(f64::total_cmp);
        assert_eq!(depths, vec![1.0, 3.0, 5.0]);
    }

    #[test]
    fn moving_sensor_updates_latest_but_keeps_history() {
        let (_d, db) = temp_db();
        db.insert_observation(&obs("d1", "temp", 1000, 10.0, 20.0, 2.0, 15.0)).unwrap();
        db.insert_observation(&obs("d1", "temp", 2000, 11.0, 21.0, 2.0, 16.0)).unwrap();
        // An older reading arriving late must not move the sensor back.
        db.insert_observation(&obs("d1", "temp", 500, 9.0, 19.0, 2.0, 14.0)).unwrap();
        let s = &db.list_sensors(None, None).unwrap()[0];
        assert_eq!((s.lat, s.lon, s.last_seen), (11.0, 21.0, 2000));
        let all = db.observations(&ObsFilter::default(), None, 10).unwrap();
        assert_eq!(all.len(), 3);
        assert_eq!((all[0].lat, all[0].lon), (9.0, 19.0)); // original positions kept
    }

    #[test]
    fn data_survives_close_and_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("p.db");
        {
            let db = Db::open(&path).unwrap();
            for i in 0..5 {
                db.insert_observation(&obs("d1", "temp", 1000 + i, 10.0, 20.0, 2.0, 15.0)).unwrap();
            }
        }
        let db = Db::open(&path).unwrap();
        assert_eq!(db.count_observations().unwrap(), 5);
        assert_eq!(db.list_sensors(None, None).unwrap().len(), 1);
    }

    #[test]
    fn sensor_filters_by_type_and_bbox() {
        let (_d, db) = temp_db();
        db.insert_observation(&obs("a", "temp", 1, 10.0, 20.0, 1.0, 1.0)).unwrap();
        db.insert_observation(&obs("b", "turbidity", 1, 10.5, 20.5, 1.0, 1.0)).unwrap();
        db.insert_observation(&obs("c", "temp", 1, 50.0, 60.0, 1.0, 1.0)).unwrap();
        assert_eq!(db.list_sensors(Some("temp"), None).unwrap().len(), 2);
        let inside = db.list_sensors(None, Some([19.0, 9.0, 21.0, 11.0])).unwrap();
        let ids: Vec<_> = inside.iter().map(|s| s.device_id.as_str()).collect();
        assert_eq!(ids, vec!["a", "b"]);
    }

    #[test]
    fn observation_filters_ordering_and_paging() {
        let (_d, db) = temp_db();
        for i in 0..10 {
            db.insert_observation(&obs("d1", "temp", 1000 + i, 10.0, 20.0, 1.0 + i as f64, i as f64)).unwrap();
        }
        db.insert_observation(&obs("d2", "ph", 1005, 10.0, 20.0, 1.0, 7.0)).unwrap();

        let f = ObsFilter { from: Some(1003), to: Some(1006), ..Default::default() };
        let r = db.observations(&f, None, 100).unwrap();
        assert!(r.iter().all(|o| (1003..=1006).contains(&o.ts)));
        assert!(r.windows(2).all(|w| w[0].ts <= w[1].ts));
        assert_eq!(r.len(), 5); // 4 temp + 1 ph

        let f = ObsFilter { sensor_type: Some("ph".into()), ..Default::default() };
        assert_eq!(db.observations(&f, None, 100).unwrap().len(), 1);
        let f = ObsFilter { depth_min: Some(5.0), depth_max: Some(7.0), devices: vec!["d1".into()], ..Default::default() };
        assert_eq!(db.observations(&f, None, 100).unwrap().len(), 3);

        // paging walks every row exactly once
        let mut seen = vec![];
        let mut after = None;
        loop {
            let page = db.observations(&ObsFilter::default(), after, 4).unwrap();
            if page.is_empty() { break; }
            let last = page.last().unwrap();
            after = Some((last.ts, last.id));
            seen.extend(page.iter().map(|o| o.id));
        }
        assert_eq!(seen.len(), 11);
        let mut dedup = seen.clone();
        dedup.sort();
        dedup.dedup();
        assert_eq!(dedup.len(), 11);
    }

    #[test]
    fn aggregates_pool_by_day() {
        let (_d, db) = temp_db();
        let day = 1_704_240_000; // 2024-01-03 00:00 UTC
        let mut a = obs("d1", "temp", day + 100, 1.0, 1.0, 1.0, 10.0);
        a.stddev = Some(2.0);
        a.n = Some(5);
        let mut b = obs("d1", "temp", day + 200, 1.0, 1.0, 2.0, 20.0);
        b.stddev = Some(3.0);
        b.n = Some(5);
        let c = obs("d1", "temp", day + 86_400 + 5, 1.0, 1.0, 1.0, 7.0);
        for o in [&a, &b, &c] {
            db.insert_observation(o).unwrap();
        }
        let r = db.aggregates(&ObsFilter::default(), Bucket::Day, false).unwrap();
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].bucket_start, day);
        assert_eq!(r[0].n, 10);
        assert_eq!(r[0].readings, 2);
        assert!((r[0].mean - 15.0).abs() < 1e-9);
        assert!((r[0].stddev.unwrap() - (302.0f64 / 9.0).sqrt()).abs() < 1e-9);
        assert_eq!(r[1].bucket_start, day + 86_400);
    }

    #[test]
    fn transect_selects_points_within_buffer_with_distances() {
        let (_d, db) = temp_db();
        // line: (0,0) -> (0,0.01), ~1112 m east
        db.insert_observation(&obs("near", "temp", 1, 0.0005, 0.005, 2.0, 1.0)).unwrap(); // ~56 m off
        db.insert_observation(&obs("far", "temp", 2, 0.0050, 0.005, 2.0, 1.0)).unwrap(); // ~556 m off
        db.insert_observation(&obs("beyond", "temp", 3, 0.0, 0.02, 2.0, 1.0)).unwrap(); // past end
        let (t, pts, trunc) = db
            .transect(&ObsFilter::default(), (0.0, 0.0, 0.0, 0.01), 200.0, 100)
            .unwrap();
        assert!(!trunc);
        assert!((t.length_m - 1111.95).abs() < 1.0);
        assert_eq!(pts.len(), 1);
        assert_eq!(pts[0].obs.device_id, "near");
        assert!((pts[0].along_m - 556.0).abs() < 1.0);
        assert!((pts[0].across_m - 55.6).abs() < 0.5);
        // a wider buffer includes the farther one
        let (_, pts, _) = db.transect(&ObsFilter::default(), (0.0, 0.0, 0.0, 0.01), 700.0, 100).unwrap();
        assert_eq!(pts.len(), 2);
        // zero-length line is an error
        assert!(db.transect(&ObsFilter::default(), (1.0, 1.0, 1.0, 1.0), 10.0, 10).is_err());
    }

    #[test]
    fn device_filter_accepts_several_devices() {
        let (_d, db) = temp_db();
        for (i, dev) in ["a", "b", "c"].iter().enumerate() {
            db.insert_observation(&obs(dev, "temp", 100 + i as i64, 1.0, 1.0, 1.0, 1.0)).unwrap();
        }
        let f = ObsFilter { devices: vec!["a".into(), "c".into()], ..Default::default() };
        let ids: Vec<_> = db.observations(&f, None, 10).unwrap().into_iter().map(|o| o.device_id).collect();
        assert_eq!(ids, vec!["a", "c"]);
        let f = ObsFilter { devices: vec!["b".into()], ..Default::default() };
        assert_eq!(db.observations(&f, None, 10).unwrap().len(), 1);
    }

    #[test]
    fn aggregates_group_by_device_and_depth() {
        let (_d, db) = temp_db();
        let h = 1_704_240_000;
        // device a at 1 m and 3 m, device b at 1 m; same hour
        for (dev, depth, mean) in [("a", 1.0, 10.0), ("a", 1.0, 12.0), ("a", 3.0, 5.0), ("b", 1.0, 20.0)] {
            let mut o = obs(dev, "temp", h + (mean as i64), 1.0, 1.0, depth, mean);
            o.n = None;
            o.stddev = None;
            db.insert_observation(&o).unwrap();
        }
        let f = ObsFilter { devices: vec!["a".into(), "b".into()], ..Default::default() };
        let r = db.aggregates(&f, Bucket::Hour, true).unwrap();
        assert_eq!(r.len(), 3);
        assert_eq!((r[0].device_id.as_deref(), r[0].depth), (Some("a"), Some(1.0)));
        assert!((r[0].mean - 11.0).abs() < 1e-9);
        assert_eq!(r[0].readings, 2);
        assert_eq!((r[1].device_id.as_deref(), r[1].depth, r[1].mean), (Some("a"), Some(3.0), 5.0));
        assert_eq!((r[2].device_id.as_deref(), r[2].mean), (Some("b"), 20.0));
        // ungrouped pools everything
        let all = db.aggregates(&f, Bucket::Hour, false).unwrap();
        assert_eq!(all.len(), 1);
        assert!(all[0].device_id.is_none());
        assert!((all[0].mean - 47.0 / 4.0).abs() < 1e-9);
    }

    #[test]
    fn summary_reports_count_min_max_mean() {
        let (_d, db) = temp_db();
        for (i, m) in [10.0, 12.0, 14.0].iter().enumerate() {
            let mut o = obs("d1", "temp", 1000 + i as i64, 1.0, 1.0, 2.0, *m);
            o.n = None;
            o.stddev = None;
            db.insert_observation(&o).unwrap();
        }
        db.insert_observation(&obs("d1", "temp", 1000, 1.0, 1.0, 5.0, 3.0)).unwrap();
        let s = db.summary(&ObsFilter::default()).unwrap();
        assert_eq!(s.len(), 2);
        let r = &s[0];
        assert_eq!((r.depth, r.readings, r.min, r.max, r.first_ts, r.last_ts), (2.0, 3, 10.0, 14.0, 1000, 1002));
        assert!((r.mean - 12.0).abs() < 1e-9);
        assert!((r.stddev.unwrap() - 2.0).abs() < 1e-9);
        assert_eq!(s[1].depth, 5.0);
    }

    #[test]
    fn summary_matches_pool_on_the_same_rows() {
        let (_d, db) = temp_db();
        // deterministic pseudo-random rows with mixed n / stddev presence
        let mut x: u64 = 42;
        let mut rnd = || {
            x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (x >> 33) as f64 / (1u64 << 31) as f64
        };
        let mut samples = vec![];
        for i in 0..60 {
            let mut o = obs("d", "temp", i, 1.0, 1.0, 1.0, 5.0 + 10.0 * rnd());
            o.n = if i % 3 == 0 { None } else { Some(1 + (rnd() * 20.0) as i64) };
            o.stddev = if i % 4 == 0 { None } else { Some(rnd() * 2.0) };
            samples.push(Sample { mean: o.mean, stddev: o.stddev, n: o.n });
            db.insert_observation(&o).unwrap();
        }
        let p = pool(&samples).unwrap();
        let s = &db.summary(&ObsFilter::default()).unwrap()[0];
        assert_eq!(s.n, p.n);
        assert!((s.mean - p.mean).abs() < 1e-9);
        assert!((s.stddev.unwrap() - p.stddev.unwrap()).abs() < 1e-9);
    }

    #[test]
    fn reads_succeed_while_writes_continue() {
        let dir = tempfile::tempdir().unwrap();
        let db = std::sync::Arc::new(Db::open(&dir.path().join("c.db")).unwrap());
        let w = db.clone();
        let writer = std::thread::spawn(move || {
            for i in 0..200 {
                w.insert_observation(&obs("d", "temp", i, 1.0, 1.0, 1.0, 1.0)).unwrap();
            }
        });
        for _ in 0..50 {
            let n = db.observations(&ObsFilter::default(), None, 1000).unwrap().len();
            assert!(n <= 200);
        }
        writer.join().unwrap();
        assert_eq!(db.count_observations().unwrap(), 200);
    }
}
