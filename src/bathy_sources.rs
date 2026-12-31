//! Online bathymetry sources. Each returns bed elevations (metres, positive up) for one tile.
//! Network calls happen only on the bathymetry worker thread; tests use fixtures and fakes.

use crate::bathy::{grid_points, grid_size, TileKey, M_PER_DEG};
use anyhow::{anyhow, bail, Context, Result};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub enum Fetched {
    Grid { n: usize, elev: Vec<f32>, res_m: f64, dataset: Option<String> },
    NoCoverage,
}

pub trait BathySource: Send + Sync {
    fn name(&self) -> &str;
    fn attribution(&self) -> &str;
    fn fetch(&self, key: TileKey) -> Result<Fetched>;
}

pub const NCEI_URL: &str =
    "https://gis.ngdc.noaa.gov/arcgis/rest/services/DEM_mosaics/DEM_global_mosaic/ImageServer/getSamples";
pub const GEBCO_URL: &str = "https://api.opentopodata.org/v1/gebco2020";
pub const NCEI_ATTRIBUTION: &str = "Bathymetry: NOAA National Centers for Environmental Information (NCEI) DEM Global Mosaic";
pub const GEBCO_ATTRIBUTION: &str = "Bathymetry: GEBCO Compilation Group (2020) GEBCO 2020 Grid, via OpenTopoData";
const NCEI_BATCH: usize = 1000;
const GEBCO_BATCH: usize = 100;
const GEBCO_RES_M: f64 = 463.0; // 15 arc-seconds
const TIMEOUT: Duration = Duration::from_secs(20);
const MIN_INTERVAL: Duration = Duration::from_secs(1);

/// Attribution text for a source name (also used for tiles cached while a source is disabled).
pub fn attribution_for(name: &str) -> &'static str {
    match name {
        "ncei" => NCEI_ATTRIBUTION,
        "gebco" => GEBCO_ATTRIBUTION,
        _ => "",
    }
}

/// Builds sources from a comma list; `off` (or empty) yields none.
pub fn from_names(list: &str) -> Result<Vec<Box<dyn BathySource>>> {
    let mut v: Vec<Box<dyn BathySource>> = vec![];
    for name in list.split(',').map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty()) {
        match name.as_str() {
            "off" | "none" => return Ok(vec![]),
            "ncei" => v.push(Box::new(Ncei::new(NCEI_URL))),
            "gebco" => v.push(Box::new(Gebco::new(GEBCO_URL))),
            other => bail!("unknown bathymetry source {other:?} (expected ncei, gebco, or off)"),
        }
    }
    Ok(v)
}

/// Spaces requests to one service at least `MIN_INTERVAL` apart.
struct Throttle(Mutex<Option<Instant>>);

impl Throttle {
    fn new() -> Self {
        Throttle(Mutex::new(None))
    }
    fn wait(&self) {
        let mut last = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(t) = *last {
            let since = t.elapsed();
            if since < MIN_INTERVAL {
                std::thread::sleep(MIN_INTERVAL - since);
            }
        }
        *last = Some(Instant::now());
    }
}

/// Short error text without the request URL (which would repeat sensor coordinates in logs).
fn short_err(e: &ureq::Error) -> String {
    match e {
        ureq::Error::Status(code, _) => format!("HTTP status {code}"),
        ureq::Error::Transport(t) => match t.message() {
            Some(m) => format!("{}: {m}", t.kind()),
            None => t.kind().to_string(),
        },
    }
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout(TIMEOUT)
        .user_agent(concat!("waterwatch/", env!("CARGO_PKG_VERSION")))
        .try_proxy_from_env(true) // honour HTTPS_PROXY / ALL_PROXY on servers behind a proxy
        .build()
}

// ---------- NOAA NCEI DEM Global Mosaic (ArcGIS ImageServer getSamples) ----------

pub struct Ncei {
    url: String,
    agent: ureq::Agent,
    throttle: Throttle,
}

/// One parsed sample: elevation (NaN when missing), resolution in degrees, dataset label.
#[derive(Debug, Clone, PartialEq)]
pub struct NceiSample {
    pub elev: f32,
    pub res_deg: Option<f64>,
    pub dataset: Option<String>,
}

/// Parses a getSamples response into `count` samples ordered by `locationId`.
pub fn parse_ncei(body: &str, count: usize) -> Result<Vec<NceiSample>> {
    let v: Value = serde_json::from_str(body).context("NCEI response is not JSON")?;
    if let Some(e) = v.get("error") {
        bail!("NCEI error: {}", e.get("message").and_then(Value::as_str).unwrap_or("unknown"));
    }
    let samples = v.get("samples").and_then(Value::as_array).ok_or_else(|| anyhow!("NCEI response has no samples"))?;
    let mut out = vec![NceiSample { elev: f32::NAN, res_deg: None, dataset: None }; count];
    for s in samples {
        let Some(id) = s.get("locationId").and_then(Value::as_u64).map(|x| x as usize) else { continue };
        if id >= count {
            continue;
        }
        let elev = match s.get("value") {
            Some(Value::String(x)) => x.trim().parse::<f32>().unwrap_or(f32::NAN), // "NoData" -> NaN
            Some(Value::Number(x)) => x.as_f64().map(|f| f as f32).unwrap_or(f32::NAN),
            _ => f32::NAN,
        };
        let attrs = s.get("attributes");
        let get = |k: &str| attrs.and_then(|a| a.get(k)).and_then(Value::as_str).map(str::to_string);
        let name = get("DemName").or_else(|| get("Name"));
        let dataset = match (name, get("VerticalDatum")) {
            (Some(n), Some(d)) if !d.is_empty() => Some(format!("{n} ({d})")),
            (n, _) => n,
        };
        out[id] = NceiSample { elev, res_deg: s.get("resolution").and_then(Value::as_f64), dataset };
    }
    Ok(out)
}

impl Ncei {
    pub fn new(url: &str) -> Self {
        Ncei { url: url.to_string(), agent: agent(), throttle: Throttle::new() }
    }

    fn sample(&self, pts: &[(f64, f64)]) -> Result<Vec<NceiSample>> {
        let mut out = Vec::with_capacity(pts.len());
        for chunk in pts.chunks(NCEI_BATCH) {
            let coords: Vec<[f64; 2]> = chunk.iter().map(|(lat, lon)| [*lon, *lat]).collect();
            let geometry = serde_json::json!({ "points": coords, "spatialReference": { "wkid": 4326 } }).to_string();
            self.throttle.wait();
            let body = self
                .agent
                .post(&self.url)
                .send_form(&[
                    ("geometry", geometry.as_str()),
                    ("geometryType", "esriGeometryMultipoint"),
                    ("returnFirstValueOnly", "true"),
                    ("outFields", "Name,DemName,VerticalDatum"),
                    ("f", "json"),
                ])
                .map_err(|e| anyhow!("NCEI request failed: {}", short_err(&e)))?
                .into_string()?;
            out.extend(parse_ncei(&body, chunk.len())?);
        }
        Ok(out)
    }
}

/// Most frequent non-empty label.
fn majority(labels: impl Iterator<Item = Option<String>>) -> Option<String> {
    let mut m: HashMap<String, usize> = HashMap::new();
    for l in labels.flatten() {
        *m.entry(l).or_default() += 1;
    }
    m.into_iter().max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(&a.0))).map(|(k, _)| k)
}

impl BathySource for Ncei {
    fn name(&self) -> &str {
        "ncei"
    }
    fn attribution(&self) -> &str {
        NCEI_ATTRIBUTION
    }
    fn fetch(&self, key: TileKey) -> Result<Fetched> {
        // Probe a 3x3 grid to learn the finest resolution available in this tile, then sample at it.
        let probe = self.sample(&grid_points(key, 3))?;
        let res_deg = probe.iter().filter(|s| s.elev.is_finite()).filter_map(|s| s.res_deg).fold(f64::INFINITY, f64::min);
        if !res_deg.is_finite() {
            return Ok(Fetched::NoCoverage);
        }
        let res_m = res_deg * M_PER_DEG;
        let n = grid_size(res_m);
        let samples = if n == 3 { probe } else { self.sample(&grid_points(key, n))? };
        if samples.iter().all(|s| !s.elev.is_finite()) {
            return Ok(Fetched::NoCoverage);
        }
        let dataset = majority(samples.iter().map(|s| s.dataset.clone()));
        Ok(Fetched::Grid { n, elev: samples.into_iter().map(|s| s.elev).collect(), res_m, dataset })
    }
}

// ---------- GEBCO 2020 via OpenTopoData ----------

pub struct Gebco {
    url: String,
    agent: ureq::Agent,
    throttle: Throttle,
}

/// Parses an OpenTopoData response into elevations (NaN for null).
pub fn parse_gebco(body: &str, count: usize) -> Result<Vec<f32>> {
    let v: Value = serde_json::from_str(body).context("GEBCO response is not JSON")?;
    if v.get("status").and_then(Value::as_str) != Some("OK") {
        bail!("GEBCO error: {}", v.get("error").and_then(Value::as_str).unwrap_or("unknown"));
    }
    let r = v.get("results").and_then(Value::as_array).ok_or_else(|| anyhow!("GEBCO response has no results"))?;
    if r.len() != count {
        bail!("GEBCO returned {} results for {count} points", r.len());
    }
    Ok(r.iter()
        .map(|x| x.get("elevation").and_then(Value::as_f64).map(|f| f as f32).unwrap_or(f32::NAN))
        .collect())
}

impl Gebco {
    pub fn new(url: &str) -> Self {
        Gebco { url: url.to_string(), agent: agent(), throttle: Throttle::new() }
    }
}

impl BathySource for Gebco {
    fn name(&self) -> &str {
        "gebco"
    }
    fn attribution(&self) -> &str {
        GEBCO_ATTRIBUTION
    }
    fn fetch(&self, key: TileKey) -> Result<Fetched> {
        let n = grid_size(GEBCO_RES_M);
        let pts = grid_points(key, n);
        let mut elev = Vec::with_capacity(pts.len());
        for chunk in pts.chunks(GEBCO_BATCH) {
            let locs: Vec<String> = chunk.iter().map(|(lat, lon)| format!("{lat:.6},{lon:.6}")).collect();
            self.throttle.wait();
            let body = match self.agent.get(&self.url).query("locations", &locs.join("|")).call() {
                Ok(r) => r.into_string()?,
                // OpenTopoData reports bad requests with a JSON body and 400
                Err(ureq::Error::Status(_, r)) => r.into_string()?,
                Err(e) => bail!("GEBCO request failed: {}", short_err(&e)),
            };
            elev.extend(parse_gebco(&body, chunk.len())?);
        }
        if elev.iter().all(|e| !e.is_finite()) {
            return Ok(Fetched::NoCoverage);
        }
        Ok(Fetched::Grid { n, elev, res_m: GEBCO_RES_M, dataset: Some("GEBCO 2020".into()) })
    }
}

#[cfg(test)]
pub mod fake {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    pub enum Behavior {
        /// Constant elevation everywhere, on an n×n grid.
        Flat(f32, usize),
        NoCoverage,
        Fail,
    }

    /// Scriptable source: `behavior` can be swapped at runtime; `calls` counts fetches.
    pub struct FakeSource {
        pub name: String,
        pub behavior: Mutex<Behavior>,
        pub delay: Duration,
        pub calls: AtomicUsize,
    }

    impl FakeSource {
        pub fn new(name: &str, b: Behavior) -> Self {
            FakeSource { name: name.into(), behavior: Mutex::new(b), delay: Duration::ZERO, calls: AtomicUsize::new(0) }
        }
    }

    impl BathySource for FakeSource {
        fn name(&self) -> &str {
            &self.name
        }
        fn attribution(&self) -> &str {
            "Fake data"
        }
        fn fetch(&self, _key: TileKey) -> Result<Fetched> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            std::thread::sleep(self.delay);
            match &*self.behavior.lock().unwrap() {
                Behavior::Flat(v, n) => Ok(Fetched::Grid { n: *n, elev: vec![*v; n * n], res_m: 50.0, dataset: Some("fake".into()) }),
                Behavior::NoCoverage => Ok(Fetched::NoCoverage),
                Behavior::Fail => bail!("unreachable"),
            }
        }
    }

    impl BathySource for std::sync::Arc<FakeSource> {
        fn name(&self) -> &str {
            (**self).name()
        }
        fn attribution(&self) -> &str {
            (**self).attribution()
        }
        fn fetch(&self, key: TileKey) -> Result<Fetched> {
            (**self).fetch(key)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ncei_fixture_by_location_id() {
        let body = include_str!("../tests/fixtures/bathy/ncei_getsamples.json");
        let s = parse_ncei(body, 3).unwrap();
        // returned out of order; placed by locationId
        assert!((s[0].elev - 47.78).abs() < 0.01);
        assert!((s[1].elev - 50.41).abs() < 0.01);
        assert!((s[2].elev + 198.24).abs() < 0.01);
        assert_eq!(s[2].dataset.as_deref(), Some("Astoria V2 (MHW)"));
        assert_eq!(s[0].dataset.as_deref(), Some("ETOPO_2022_v1_15s_surface_elev"));
        assert!((s[0].res_deg.unwrap() - 15.0 / 3600.0).abs() < 1e-9);
    }

    #[test]
    fn ncei_nodata_and_errors() {
        let body = r#"{"samples":[{"locationId":0,"value":"NoData","resolution":0.1}]}"#;
        let s = parse_ncei(body, 2).unwrap();
        assert!(s[0].elev.is_nan() && s[1].elev.is_nan());
        assert!(parse_ncei(r#"{"error":{"code":400,"message":"bad geometry"}}"#, 1).unwrap_err().to_string().contains("bad geometry"));
        assert!(parse_ncei("<html>", 1).is_err());
    }

    #[test]
    fn parses_gebco_fixture() {
        let body = include_str!("../tests/fixtures/bathy/gebco2020.json");
        assert_eq!(parse_gebco(body, 3).unwrap(), vec![48.0, -188.0, 52.0]);
        assert!(parse_gebco(body, 2).is_err());
        assert!(parse_gebco(r#"{"status":"INVALID_REQUEST","error":"Latitude must be between -90 and 90"}"#, 1)
            .unwrap_err()
            .to_string()
            .contains("Latitude"));
        let nulls = r#"{"status":"OK","results":[{"elevation":null}]}"#;
        assert!(parse_gebco(nulls, 1).unwrap()[0].is_nan());
    }

    #[test]
    fn source_list_parsing() {
        assert_eq!(from_names("ncei,gebco").unwrap().len(), 2);
        assert_eq!(from_names(" GEBCO ").unwrap()[0].name(), "gebco");
        assert!(from_names("off").unwrap().is_empty());
        assert!(from_names("").unwrap().is_empty());
        assert!(from_names("ncei,mystery").is_err());
        assert_eq!(attribution_for("ncei"), NCEI_ATTRIBUTION);
    }
}
