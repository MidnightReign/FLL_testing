//! Read-only JSON API under `/api/v1`.

use crate::agg::Bucket;
use crate::app::AppState;
use crate::db::ObsFilter;
use axum::extract::{Query, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;

pub const DEFAULT_PAGE: usize = 500;
pub const MAX_PAGE: usize = 5000;
pub const MAX_TRANSECT_POINTS: usize = 20_000;
pub const MAX_TRANSECT_BUFFER_M: f64 = 50_000.0;
pub const MAX_DEVICES: usize = 100;
#[cfg(not(test))]
pub const MAX_EXPORT_ROWS: usize = 200_000;
#[cfg(test)]
pub const MAX_EXPORT_ROWS: usize = 20;

pub struct ApiError(StatusCode, String);

impl ApiError {
    pub fn bad(msg: impl Into<String>) -> Self {
        ApiError(StatusCode::BAD_REQUEST, msg.into())
    }
    pub(crate) fn internal(e: impl std::fmt::Display) -> Self {
        ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string())
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(json!({ "error": self.1 }))).into_response()
    }
}

#[derive(Deserialize, Default)]
pub struct Params {
    from: Option<String>,
    to: Option<String>,
    #[serde(rename = "type")]
    sensor_type: Option<String>,
    device: Option<String>,
    depth_min: Option<f64>,
    depth_max: Option<f64>,
    /// `min_lon,min_lat,max_lon,max_lat`
    bbox: Option<String>,
    limit: Option<usize>,
    cursor: Option<String>,
    bucket: Option<String>,
    lat1: Option<f64>,
    lon1: Option<f64>,
    lat2: Option<f64>,
    lon2: Option<f64>,
    buffer_m: Option<f64>,
    /// `device` grouping for aggregates.
    group: Option<String>,
    /// Unit label echoed into CSV exports.
    unit: Option<String>,
}

/// Comma-separated device list; blank items are ignored.
fn parse_devices(s: Option<&str>) -> Result<Vec<String>, ApiError> {
    let v: Vec<String> = s
        .unwrap_or("")
        .split(',')
        .map(str::trim)
        .filter(|d| !d.is_empty())
        .map(String::from)
        .collect();
    if v.len() > MAX_DEVICES {
        return Err(ApiError::bad(format!("at most {MAX_DEVICES} devices may be requested at once")));
    }
    Ok(v)
}

/// Unix seconds, or an RFC 3339 timestamp.
fn parse_time(name: &str, s: &str) -> Result<i64, ApiError> {
    if let Ok(x) = s.trim().parse::<i64>() {
        return Ok(x);
    }
    chrono::DateTime::parse_from_rfc3339(s.trim())
        .map(|d| d.timestamp())
        .map_err(|_| ApiError::bad(format!("{name} must be unix seconds or an RFC 3339 timestamp")))
}

pub(crate) fn parse_bbox(s: &str) -> Result<[f64; 4], ApiError> {
    let v: Result<Vec<f64>, _> = s.split(',').map(|p| p.trim().parse::<f64>()).collect();
    match v {
        Ok(v) if v.len() == 4 && v.iter().all(|x| x.is_finite()) => {
            if v[0] > v[2] || v[1] > v[3] {
                return Err(ApiError::bad("bbox must be min_lon,min_lat,max_lon,max_lat with min <= max"));
            }
            Ok([v[0], v[1], v[2], v[3]])
        }
        _ => Err(ApiError::bad("bbox must be four numbers: min_lon,min_lat,max_lon,max_lat")),
    }
}

impl Params {
    fn filter(&self) -> Result<ObsFilter, ApiError> {
        Ok(ObsFilter {
            from: self.from.as_deref().map(|s| parse_time("from", s)).transpose()?,
            to: self.to.as_deref().map(|s| parse_time("to", s)).transpose()?,
            sensor_type: self.sensor_type.as_ref().map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty()),
            devices: parse_devices(self.device.as_deref())?,
            depth_min: self.depth_min,
            depth_max: self.depth_max,
            bbox: self.bbox.as_deref().map(parse_bbox).transpose()?,
        })
    }
}

pub(crate) async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> anyhow::Result<T> + Send + 'static,
) -> Result<T, ApiError> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(ApiError::internal)?
        .map_err(|e| ApiError::internal(format!("{e:#}")))
}

pub async fn sensors(State(st): State<Arc<AppState>>, Query(q): Query<Params>) -> Result<Response, ApiError> {
    let f = q.filter()?;
    let db = st.db.clone();
    let sensors = blocking(move || db.list_sensors(f.sensor_type.as_deref(), f.bbox)).await?;
    Ok(Json(json!({ "sensors": sensors })).into_response())
}

pub async fn observations(State(st): State<Arc<AppState>>, Query(q): Query<Params>) -> Result<Response, ApiError> {
    let f = q.filter()?;
    let limit = q.limit.unwrap_or(DEFAULT_PAGE).clamp(1, MAX_PAGE);
    let after = match q.cursor.as_deref() {
        None => None,
        Some(c) => {
            let (ts, id) = c.split_once(':').ok_or_else(|| ApiError::bad("invalid cursor"))?;
            Some((
                ts.parse::<i64>().map_err(|_| ApiError::bad("invalid cursor"))?,
                id.parse::<i64>().map_err(|_| ApiError::bad("invalid cursor"))?,
            ))
        }
    };
    let db = st.db.clone();
    let mut rows = blocking(move || db.observations(&f, after, limit + 1)).await?;
    let next = if rows.len() > limit {
        rows.truncate(limit);
        rows.last().map(|o| format!("{}:{}", o.ts, o.id))
    } else {
        None
    };
    Ok(Json(json!({ "observations": rows, "next_cursor": next })).into_response())
}

pub async fn aggregates(State(st): State<Arc<AppState>>, Query(q): Query<Params>) -> Result<Response, ApiError> {
    let f = q.filter()?;
    let bucket = match q.bucket.as_deref() {
        None => Bucket::Day,
        Some(b) => Bucket::parse(b).ok_or_else(|| ApiError::bad("bucket must be hour, day, or week"))?,
    };
    let by_device = match q.group.as_deref().map(str::trim) {
        None | Some("") => false,
        Some("device") => true,
        Some(_) => return Err(ApiError::bad("group must be device")),
    };
    let db = st.db.clone();
    let buckets = blocking(move || db.aggregates(&f, bucket, by_device)).await?;
    Ok(Json(json!({ "buckets": buckets })).into_response())
}

pub async fn summary(State(st): State<Arc<AppState>>, Query(q): Query<Params>) -> Result<Response, ApiError> {
    let f = q.filter()?;
    let db = st.db.clone();
    let rows = blocking(move || db.summary(&f)).await?;
    Ok(Json(json!({ "summary": rows })).into_response())
}

fn csv_field(out: &mut String, s: &str) {
    if s.contains([',', '"', '\n', '\r']) {
        out.push('"');
        out.push_str(&s.replace('"', "\"\""));
        out.push('"');
    } else {
        out.push_str(s);
    }
}

fn iso_utc(ts: i64) -> String {
    chrono::DateTime::from_timestamp(ts, 0)
        .map(|d| d.format("%Y-%m-%dT%H:%M:%SZ").to_string())
        .unwrap_or_else(|| ts.to_string())
}

/// Builds the CSV text (with UTF-8 BOM) for observations.
pub fn observations_csv(rows: &[crate::db::Observation], unit: &str) -> String {
    let mut out = String::with_capacity(64 + rows.len() * 96);
    out.push('\u{feff}');
    out.push_str("device_id,sensor_type,unit,time_utc,lat,lon,depth_m,mean,stddev,n,bottom_depth_m\r\n");
    let opt = |v: Option<f64>| v.map(|x| x.to_string()).unwrap_or_default();
    for o in rows {
        csv_field(&mut out, &o.device_id);
        out.push(',');
        csv_field(&mut out, &o.sensor_type);
        out.push(',');
        csv_field(&mut out, unit);
        out.push_str(&format!(
            ",{},{},{},{},{},{},{},{}\r\n",
            iso_utc(o.ts),
            o.lat,
            o.lon,
            if o.depth_unknown { String::new() } else { o.depth.to_string() },
            o.mean,
            opt(o.stddev),
            o.n.map(|n| n.to_string()).unwrap_or_default(),
            opt(o.bottom_depth),
        ));
    }
    out
}

pub async fn export_csv(State(st): State<Arc<AppState>>, Query(q): Query<Params>) -> Result<Response, ApiError> {
    let f = q.filter()?;
    let unit = q.unit.clone().unwrap_or_default();
    let name = match &f.sensor_type {
        Some(t) => format!("waterwatch-{}.csv", t.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').collect::<String>()),
        None => "waterwatch.csv".to_string(),
    };
    let db = st.db.clone();
    let (body, truncated) = blocking(move || {
        let mut rows = db.observations(&f, None, MAX_EXPORT_ROWS + 1)?;
        let truncated = rows.len() > MAX_EXPORT_ROWS;
        rows.truncate(MAX_EXPORT_ROWS);
        Ok((observations_csv(&rows, &unit), truncated))
    })
    .await?;
    let mut resp = body.into_response();
    let h = resp.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static("text/csv; charset=utf-8"));
    if let Ok(v) = HeaderValue::from_str(&format!("attachment; filename=\"{name}\"")) {
        h.insert(header::CONTENT_DISPOSITION, v);
    }
    h.insert("x-truncated", HeaderValue::from_static(if truncated { "true" } else { "false" }));
    h.insert("access-control-expose-headers", HeaderValue::from_static("x-truncated"));
    Ok(resp)
}

pub async fn transect(State(st): State<Arc<AppState>>, Query(q): Query<Params>) -> Result<Response, ApiError> {
    let f = q.filter()?;
    let (Some(lat1), Some(lon1), Some(lat2), Some(lon2)) = (q.lat1, q.lon1, q.lat2, q.lon2) else {
        return Err(ApiError::bad("lat1, lon1, lat2 and lon2 are required"));
    };
    for (name, v, lim) in [("lat1", lat1, 90.0), ("lat2", lat2, 90.0), ("lon1", lon1, 180.0), ("lon2", lon2, 180.0)] {
        if !(v.abs() <= lim) {
            return Err(ApiError::bad(format!("{name} is out of range")));
        }
    }
    let buffer = q.buffer_m.unwrap_or(200.0);
    if !(buffer > 0.0 && buffer <= MAX_TRANSECT_BUFFER_M) {
        return Err(ApiError::bad(format!("buffer_m must be greater than 0 and at most {MAX_TRANSECT_BUFFER_M}")));
    }
    if crate::geo::Transect::new(lat1, lon1, lat2, lon2).is_none() {
        return Err(ApiError::bad("transect start and end must be different points"));
    }
    let db = st.db.clone();
    let (t, points, truncated) =
        blocking(move || db.transect(&f, (lat1, lon1, lat2, lon2), buffer, MAX_TRANSECT_POINTS)).await?;
    Ok(Json(json!({
        "length_m": t.length_m,
        "buffer_m": buffer,
        "truncated": truncated,
        "observations": points,
    }))
    .into_response())
}

#[cfg(test)]
mod tests {
    use crate::app::{router, test_state};
    use crate::db::testutil::obs;
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use http_body_util::BodyExt;
    use serde_json::Value;
    use tower::ServiceExt;

    async fn get(app: &axum::Router, uri: &str) -> (StatusCode, Value) {
        let resp = app
            .clone()
            .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
            .await
            .unwrap();
        let s = resp.status();
        let b = resp.into_body().collect().await.unwrap().to_bytes();
        (s, serde_json::from_slice(&b).unwrap_or(Value::Null))
    }

    fn seeded() -> (tempfile::TempDir, axum::Router) {
        let (dir, st) = test_state("secret");
        let day = 1_704_240_000;
        for i in 0..12 {
            st.db.insert_observation(&obs("a", "temperature", day + i * 60, 10.0, 20.0, 1.0 + i as f64, 10.0 + i as f64)).unwrap();
        }
        st.db.insert_observation(&obs("b", "turbidity", day + 5, 10.5, 20.5, 2.0, 3.0)).unwrap();
        (dir, router(st))
    }

    #[tokio::test]
    async fn sensors_endpoint_is_anonymous_and_filters() {
        let (_d, app) = seeded();
        let (s, v) = get(&app, "/api/v1/sensors").await;
        assert_eq!(s, StatusCode::OK);
        assert_eq!(v["sensors"].as_array().unwrap().len(), 2);
        let (_, v) = get(&app, "/api/v1/sensors?type=Turbidity").await;
        assert_eq!(v["sensors"][0]["device_id"], "b");
        let (_, v) = get(&app, "/api/v1/sensors?bbox=20.4,10.4,20.6,10.6").await;
        assert_eq!(v["sensors"].as_array().unwrap().len(), 1);
        assert_eq!(get(&app, "/api/v1/sensors?bbox=1,2,3").await.0, StatusCode::BAD_REQUEST);
        assert_eq!(get(&app, "/api/v1/sensors?bbox=5,0,1,1").await.0, StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn observations_filter_order_cap_and_cursor() {
        let (_d, app) = seeded();
        let day = 1_704_240_000i64;
        let (s, v) = get(&app, &format!("/api/v1/observations?from={}&to={}&type=temperature", day + 120, day + 300)).await;
        assert_eq!(s, StatusCode::OK);
        let rows = v["observations"].as_array().unwrap();
        assert_eq!(rows.len(), 4);
        assert!(rows.windows(2).all(|w| w[0]["ts"].as_i64() <= w[1]["ts"].as_i64()));
        assert!(v["next_cursor"].is_null());

        // RFC 3339 times accepted
        let (s, _) = get(&app, "/api/v1/observations?from=2024-01-03T00:00:00Z").await;
        assert_eq!(s, StatusCode::OK);
        assert_eq!(get(&app, "/api/v1/observations?from=soon").await.0, StatusCode::BAD_REQUEST);

        // page through everything 5 at a time
        let mut total = 0;
        let mut cursor: Option<String> = None;
        loop {
            let uri = match &cursor {
                Some(c) => format!("/api/v1/observations?limit=5&cursor={c}"),
                None => "/api/v1/observations?limit=5".to_string(),
            };
            let (_, v) = get(&app, &uri).await;
            let n = v["observations"].as_array().unwrap().len();
            assert!(n <= 5);
            total += n;
            match v["next_cursor"].as_str() {
                Some(c) => cursor = Some(c.to_string()),
                None => break,
            }
        }
        assert_eq!(total, 13);
        assert_eq!(get(&app, "/api/v1/observations?cursor=garbage").await.0, StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn aggregates_endpoint() {
        let (_d, app) = seeded();
        let (s, v) = get(&app, "/api/v1/aggregates?type=temperature&bucket=hour").await;
        assert_eq!(s, StatusCode::OK);
        let b = v["buckets"].as_array().unwrap();
        assert_eq!(b.len(), 1);
        assert_eq!(b[0]["readings"], 12);
        assert!((b[0]["mean"].as_f64().unwrap() - 15.5).abs() < 1e-9);
        assert_eq!(get(&app, "/api/v1/aggregates?bucket=year").await.0, StatusCode::BAD_REQUEST);
        assert_eq!(get(&app, "/api/v1/aggregates").await.0, StatusCode::OK); // default day
    }

    #[tokio::test]
    async fn transect_endpoint_validates_and_projects() {
        let (_d, app) = seeded();
        // a line passing through sensor "a" at (10, 20)
        let uri = "/api/v1/transect?lat1=10&lon1=19.99&lat2=10&lon2=20.01&buffer_m=100&type=temperature";
        let (s, v) = get(&app, uri).await;
        assert_eq!(s, StatusCode::OK);
        assert_eq!(v["observations"].as_array().unwrap().len(), 12);
        let along = v["observations"][0]["along_m"].as_f64().unwrap();
        assert!((along - 0.01 * 111_194.9 * 10f64.to_radians().cos()).abs() < 5.0);
        assert!(v["observations"][0]["depth"].is_number());
        assert_eq!(get(&app, "/api/v1/transect?lat1=10&lon1=20").await.0, StatusCode::BAD_REQUEST);
        assert_eq!(get(&app, "/api/v1/transect?lat1=1&lon1=1&lat2=1&lon2=1").await.0, StatusCode::BAD_REQUEST);
        assert_eq!(get(&app, "/api/v1/transect?lat1=1&lon1=1&lat2=2&lon2=2&buffer_m=0").await.0, StatusCode::BAD_REQUEST);
        assert_eq!(get(&app, "/api/v1/transect?lat1=99&lon1=1&lat2=2&lon2=2").await.0, StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn observations_accept_several_devices_and_cap_the_list() {
        let (_d, app) = seeded();
        let (s, v) = get(&app, "/api/v1/observations?device=a,b").await;
        assert_eq!(s, StatusCode::OK);
        assert_eq!(v["observations"].as_array().unwrap().len(), 13);
        let (_, v) = get(&app, "/api/v1/observations?device=b").await;
        assert_eq!(v["observations"].as_array().unwrap().len(), 1);
        let (_, v) = get(&app, "/api/v1/observations?device=%20b%20,,").await;
        assert_eq!(v["observations"].as_array().unwrap().len(), 1);
        let many: Vec<String> = (0..=super::MAX_DEVICES).map(|i| format!("d{i}")).collect();
        let (s, v) = get(&app, &format!("/api/v1/observations?device={}", many.join(","))).await;
        assert_eq!(s, StatusCode::BAD_REQUEST);
        assert!(v["error"].as_str().unwrap().contains("devices"));
    }

    #[tokio::test]
    async fn aggregates_group_by_device() {
        let (_d, app) = seeded();
        let (s, v) = get(&app, "/api/v1/aggregates?bucket=day&group=device").await;
        assert_eq!(s, StatusCode::OK);
        let b = v["buckets"].as_array().unwrap();
        // device a reports at 12 distinct depths, b at one
        assert_eq!(b.len(), 13);
        assert!(b.iter().all(|x| x["device_id"].is_string() && x["depth"].is_number()));
        assert_eq!(get(&app, "/api/v1/aggregates?group=type").await.0, StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn summary_endpoint() {
        let (_d, app) = seeded();
        let (s, v) = get(&app, "/api/v1/summary?device=b").await;
        assert_eq!(s, StatusCode::OK);
        let r = &v["summary"][0];
        assert_eq!(r["device_id"], "b");
        assert_eq!(r["readings"], 1);
        assert_eq!(r["min"], 3.0);
        assert_eq!(r["max"], 3.0);
        assert_eq!(v["summary"].as_array().unwrap().len(), 1);
    }

    async fn get_raw(app: &axum::Router, uri: &str) -> (StatusCode, axum::http::HeaderMap, String) {
        let resp = app
            .clone()
            .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
            .await
            .unwrap();
        let (parts, body) = resp.into_parts();
        let b = body.collect().await.unwrap().to_bytes();
        (parts.status, parts.headers, String::from_utf8(b.to_vec()).unwrap())
    }

    #[tokio::test]
    async fn csv_export_content_order_quoting_and_truncation() {
        let (_d, st) = test_state("secret");
        st.db.insert_observation(&obs("x,1", "temperature", 2000, 1.0, 2.0, 3.0, 4.5)).unwrap();
        st.db.insert_observation(&obs("b", "temperature", 1000, 1.0, 2.0, 3.0, 9.0)).unwrap();
        st.db.insert_observation(&obs("c", "temperature", 1500, 1.0, 2.0, 3.0, 9.0)).unwrap();
        let app = router(st.clone());
        let (s, h, body) = get_raw(&app, "/api/v1/export.csv?type=temperature&device=x,1,b&unit=%C2%B0C").await;
        assert_eq!(s, StatusCode::OK);
        assert!(h["content-type"].to_str().unwrap().starts_with("text/csv"));
        assert!(h["content-disposition"].to_str().unwrap().starts_with("attachment"));
        assert_eq!(h["x-truncated"], "false");
        assert!(body.starts_with('\u{feff}'));
        let lines: Vec<&str> = body.trim_start_matches('\u{feff}').trim_end().split("\r\n").collect();
        assert_eq!(lines[0], "device_id,sensor_type,unit,time_utc,lat,lon,depth_m,mean,stddev,n,bottom_depth_m");
        // device "x,1" was split by the list parser into "x" and "1", so only "b" matches
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[1], "b,temperature,°C,1970-01-01T00:16:40Z,1,2,3,9,0.1,10,");

        // all rows: time order, and a comma in a device id is quoted
        let (_, _, body) = get_raw(&app, "/api/v1/export.csv").await;
        let lines: Vec<&str> = body.trim_start_matches('\u{feff}').trim_end().split("\r\n").collect();
        assert_eq!(lines.len(), 4);
        assert!(lines[1].starts_with("b,") && lines[2].starts_with("c,"));
        assert!(lines[3].starts_with("\"x,1\",temperature,,1970-01-01T00:33:20Z"));

        // truncation at the (test-sized) cap
        for i in 0..super::MAX_EXPORT_ROWS as i64 {
            st.db.insert_observation(&obs("d", "temperature", 5000 + i, 1.0, 2.0, 3.0, 1.0)).unwrap();
        }
        let (_, h, body) = get_raw(&app, "/api/v1/export.csv").await;
        assert_eq!(h["x-truncated"], "true");
        assert_eq!(body.trim_end().split("\r\n").count(), super::MAX_EXPORT_ROWS + 1);
    }

    #[tokio::test]
    async fn unknown_api_path_is_json_404() {
        let (_d, app) = seeded();
        assert_eq!(get(&app, "/api/v1/nope").await.0, StatusCode::NOT_FOUND);
    }
}
