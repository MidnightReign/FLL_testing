//! `POST /api/v1/ingest`: authenticate, normalize, validate, store.

use crate::app::AppState;
use crate::db::{InsertOutcome, NewObservation, ObsMeta};
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Map, Value};
use std::sync::Arc;

pub const TOKEN_HEADER: &str = "x-ingest-token";

/// Constant-time comparison so response timing does not leak the secret.
pub fn tokens_match(a: &[u8], b: &[u8]) -> bool {
    let mut diff = a.len() ^ b.len();
    for i in 0..a.len().max(b.len()) {
        diff |= (*a.get(i).unwrap_or(&0) ^ *b.get(i).unwrap_or(&0)) as usize;
    }
    diff == 0
}

fn field<'a>(body: &'a Map<String, Value>, names: &[&str]) -> Option<&'a Value> {
    names.iter().find_map(|n| body.get(*n)).filter(|v| !v.is_null())
}

fn number(v: &Value, name: &str) -> Result<f64, String> {
    v.as_f64()
        .filter(|x| x.is_finite())
        .ok_or_else(|| format!("field {name} must be a number"))
}

fn parse_time(v: &Value) -> Result<i64, String> {
    let bad = || "field timestamp must be unix seconds, unix milliseconds, or an RFC 3339 string".to_string();
    match v {
        Value::Number(n) => {
            let x = n.as_f64().ok_or_else(bad)?;
            if !x.is_finite() || x <= 0.0 {
                return Err(bad());
            }
            Ok(if x > 1e11 { (x / 1000.0).floor() as i64 } else { x.floor() as i64 })
        }
        Value::String(s) => {
            if let Ok(x) = s.trim().parse::<f64>() {
                return parse_time(&json!(x));
            }
            chrono::DateTime::parse_from_rfc3339(s.trim()).map(|d| d.timestamp()).map_err(|_| bad())
        }
        _ => Err(bad()),
    }
}

fn non_negative(v: &Value, name: &str) -> Result<f64, String> {
    let x = number(v, name)?;
    if x < 0.0 {
        return Err(format!("field {name} must not be negative"));
    }
    Ok(x)
}

/// An optional rating range, `[lowest, highest]`.
fn range(body: &Map<String, Value>, name: &str) -> Result<Option<[f64; 2]>, String> {
    let Some(v) = body.get(name).filter(|v| !v.is_null()) else { return Ok(None) };
    let bad = || format!("field {name} must be [lowest, highest]");
    match v.as_array().map(Vec::as_slice) {
        Some([lo, hi]) => {
            let (lo, hi) = (lo.as_f64().ok_or_else(bad)?, hi.as_f64().ok_or_else(bad)?);
            if lo.is_finite() && hi.is_finite() && lo <= hi { Ok(Some([lo, hi])) } else { Err(bad()) }
        }
        _ => Err(bad()),
    }
}

/// Optional text; blank or non-text values count as absent.
fn text(v: Option<&Value>) -> Option<String> {
    v.and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string)
}

/// Calibrated quantities carried next to the raw statistics: every `<q>_mean` field (with optional
/// `<q>_std`) names one, e.g. `ntu_mean`/`ntu_std` from a turbidity sensor. Returns `(q, mean, std)`
/// sorted by name; `q` is lower-cased.
fn calibrated(body: &Map<String, Value>) -> Result<Vec<(String, f64, Option<f64>)>, String> {
    let mut out = Vec::new();
    for (key, v) in body {
        let Some(q) = key.strip_suffix("_mean") else { continue };
        if q.is_empty() || v.is_null() {
            continue;
        }
        if !q.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return Err(format!("field {key}: calibrated quantity names may use only letters, digits and _"));
        }
        let mean = number(v, key)?;
        let std_key = format!("{q}_std");
        let std = match body.get(&std_key).filter(|v| !v.is_null()) {
            Some(v) => Some(non_negative(v, &std_key)?),
            None => None,
        };
        out.push((q.to_lowercase(), mean, std));
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(out)
}

/// Normalizes either a native Notehub event (`{device, when, body:{..}}`) or a flat reading.
///
/// The first observation holds the raw statistics (`mean`/`std`) under `sensor_type`. Each calibrated
/// quantity `<q>` (fields `<q>_mean`, `<q>_std`) adds one more observation of type `<sensor_type>_<q>`,
/// sharing the reading's time, position, depth, `n` and `bottom_depth`.
///
/// The field devices do not always know everything. A missing depth is stored as 0 and marked
/// unknown, a missing position falls back to Notehub's `best_lat`/`best_lon` estimate, and a missing
/// or zero `when` falls back to `received`. `water_turbidity` is stored as `turbidity`.
pub fn normalize(item: &Value) -> Result<Vec<NewObservation>, String> {
    let obj = item.as_object().ok_or("reading must be a JSON object")?;
    let envelope = obj.contains_key("device") || obj.contains_key("when") || obj.contains_key("event");
    let (body, env) = match obj.get("body").and_then(Value::as_object) {
        Some(b) if envelope => (b, Some(obj)),
        _ => (obj, None),
    };

    let device_v = field(body, &["device_id", "device"])
        .or_else(|| env.and_then(|e| field(e, &["device"])))
        .ok_or("missing required field: device_id")?;
    let device_id = device_v
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or("field device_id must be a non-empty string")?
        .to_string();

    // A Notecard that has not set its clock yet sends no `when`, or 0.
    let unset = |v: &&Value| v.as_f64() != Some(0.0);
    let ts_v = field(body, &["ts", "time", "timestamp", "when"])
        .filter(unset)
        .or_else(|| env.and_then(|e| field(e, &["when"]).filter(unset).or_else(|| field(e, &["received"]))))
        .ok_or("missing required field: timestamp")?;
    let ts = parse_time(ts_v)?;

    let req = |names: &[&str], label: &str| -> Result<f64, String> {
        let v = field(body, names).ok_or_else(|| format!("missing required field: {label}"))?;
        number(v, label)
    };
    let estimate = env.and_then(|e| Some((field(e, &["best_lat"])?, field(e, &["best_lon"])?)));
    let own_position = field(body, &["lat", "latitude"]).is_some() || field(body, &["lon", "lng", "longitude"]).is_some();
    let (lat, lon, position_estimated) = match estimate {
        Some((la, lo)) if !own_position => (number(la, "best_lat")?, number(lo, "best_lon")?, true),
        _ => (req(&["lat", "latitude"], "lat")?, req(&["lon", "lng", "longitude"], "lon")?, false),
    };
    let depth_v = field(body, &["depth", "depth_m"]);
    let depth = match depth_v {
        Some(v) => number(v, "depth")?,
        None => 0.0,
    };
    let mean = req(&["mean", "value", "avg"], "mean")?;
    let mut sensor_type = field(body, &["sensor_type", "type"])
        .ok_or("missing required field: sensor_type")?
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or("field sensor_type must be a non-empty string")?
        .to_lowercase();
    if sensor_type == "water_turbidity" {
        sensor_type = "turbidity".into();
    }

    if !(-90.0..=90.0).contains(&lat) {
        return Err("field lat must be between -90 and 90".into());
    }
    if !(-180.0..=180.0).contains(&lon) {
        return Err("field lon must be between -180 and 180".into());
    }
    if depth < 0.0 {
        return Err("field depth must not be negative (metres below the surface)".into());
    }

    let stddev = match field(body, &["std", "stddev", "std_dev", "sd"]) {
        Some(v) => Some(non_negative(v, "std")?),
        None => None,
    };
    let n = match field(body, &["n", "count", "samples"]) {
        Some(v) => {
            let x = number(v, "n")?;
            if x < 1.0 || x.fract() != 0.0 {
                return Err("field n must be a whole number of at least 1".into());
            }
            Some(x as i64)
        }
        None => None,
    };
    let bottom_depth = match field(body, &["bottom_depth", "bottom"]) {
        Some(v) => Some(non_negative(v, "bottom_depth")?),
        None => None,
    };
    let extra = calibrated(body)?;
    let meta = ObsMeta {
        depth_unknown: depth_v.is_none(),
        position_estimated,
        make: text(body.get("make")),
        model: text(body.get("model")),
        good: range(body, "good")?,
        marginal: range(body, "marginal")?,
        name: text(field(body, &["sensor_name", "sn"]).or_else(|| env.and_then(|e| field(e, &["sn"])))),
        voltage: body.get("voltage").and_then(Value::as_f64),
        elev_m: body.get("elev_m").and_then(Value::as_f64),
    };

    let base = NewObservation {
        device_id,
        sensor_type,
        ts,
        lat,
        lon,
        depth,
        mean,
        stddev,
        n,
        bottom_depth,
        raw: item.to_string(),
        meta,
    };
    let mut out = Vec::with_capacity(1 + extra.len());
    for (q, mean, stddev) in extra {
        // Each calibrated value has its own limits, such as `ntu_good`.
        let meta = ObsMeta {
            good: range(body, &format!("{q}_good"))?,
            marginal: range(body, &format!("{q}_marginal"))?,
            ..base.meta.clone()
        };
        out.push(NewObservation { sensor_type: format!("{}_{q}", base.sensor_type), mean, stddev, meta, ..base.clone() });
    }
    out.insert(0, base);
    Ok(out)
}

fn error(status: StatusCode, msg: impl Into<String>) -> Response {
    (status, Json(json!({ "error": msg.into() }))).into_response()
}

pub async fn ingest(State(st): State<Arc<AppState>>, headers: HeaderMap, body: Bytes) -> Response {
    let supplied = headers.get(TOKEN_HEADER).map(|v| v.as_bytes()).unwrap_or(b"");
    if !tokens_match(supplied, st.token.as_bytes()) {
        return error(StatusCode::UNAUTHORIZED, "missing or invalid ingest token");
    }
    let payload: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => return error(StatusCode::BAD_REQUEST, format!("body is not valid JSON: {e}")),
    };

    let (items, is_batch) = match payload {
        Value::Array(a) => (a, true),
        other => (vec![other], false),
    };
    if items.is_empty() {
        return error(StatusCode::BAD_REQUEST, "batch is empty");
    }

    let db = st.db.clone();
    let bathy = st.bathy.clone();
    let results = tokio::task::spawn_blocking(move || {
        items
            .iter()
            .map(|item| match normalize(item) {
                Err(e) => Err(e),
                Ok(obs) => {
                    let r = db.insert_observations(&obs).map_err(|e| format!("storage error: {e:#}"));
                    if matches!(r, Ok(InsertOutcome::Inserted)) {
                        bathy.ensure_around(obs[0].lat, obs[0].lon); // enqueue only; never waits on the network
                    }
                    r
                }
            })
            .collect::<Vec<Result<InsertOutcome, String>>>()
    })
    .await;
    let results = match results {
        Ok(r) => r,
        Err(_) => return error(StatusCode::INTERNAL_SERVER_ERROR, "ingest task failed"),
    };

    if !is_batch {
        return match &results[0] {
            Ok(InsertOutcome::Inserted) => (StatusCode::OK, Json(json!({"status": "stored"}))).into_response(),
            Ok(InsertOutcome::Duplicate) => (StatusCode::OK, Json(json!({"status": "duplicate"}))).into_response(),
            Err(e) if e.starts_with("storage error") => error(StatusCode::INTERNAL_SERVER_ERROR, e.clone()),
            Err(e) => error(StatusCode::BAD_REQUEST, e.clone()),
        };
    }

    let (mut stored, mut duplicates, mut rejected) = (0, 0, 0);
    let mut storage_failed = false;
    let detail: Vec<Value> = results
        .iter()
        .enumerate()
        .map(|(i, r)| match r {
            Ok(InsertOutcome::Inserted) => {
                stored += 1;
                json!({"index": i, "status": "stored"})
            }
            Ok(InsertOutcome::Duplicate) => {
                duplicates += 1;
                json!({"index": i, "status": "duplicate"})
            }
            Err(e) => {
                rejected += 1;
                storage_failed |= e.starts_with("storage error");
                json!({"index": i, "status": "rejected", "error": e})
            }
        })
        .collect();
    let status = if storage_failed {
        StatusCode::INTERNAL_SERVER_ERROR
    } else if stored + duplicates == 0 {
        StatusCode::BAD_REQUEST
    } else {
        StatusCode::OK
    };
    (
        status,
        Json(json!({"stored": stored, "duplicates": duplicates, "rejected": rejected, "results": detail})),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{router, test_state};
    use axum::body::Body;
    use axum::http::Request;
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    fn flat() -> Value {
        json!({"device_id":"buoy-1","timestamp":1704289510,"lat":47.6,"lon":-122.3,"depth":2.5,
               "sensor_type":"Temperature","mean":12.3,"std":0.4,"n":30})
    }

    #[test]
    fn normalizes_flat_reading() {
        let all = normalize(&flat()).unwrap();
        assert_eq!(all.len(), 1, "no calibrated fields => one observation");
        let o = &all[0];
        assert_eq!(o.device_id, "buoy-1");
        assert_eq!(o.sensor_type, "temperature"); // lower-cased
        assert_eq!((o.ts, o.lat, o.lon, o.depth, o.mean), (1704289510, 47.6, -122.3, 2.5, 12.3));
        assert_eq!((o.stddev, o.n), (Some(0.4), Some(30)));
    }

    #[test]
    fn normalizes_native_notehub_envelope() {
        let ev = json!({"event":"e-1","device":"dev:abc","when":1704289510,"file":"data.qo",
            "body":{"lat":1.0,"lon":2.0,"depth":3.0,"type":"turbidity","mean":4.0}});
        let o = &normalize(&ev).unwrap()[0];
        assert_eq!(o.device_id, "dev:abc");
        assert_eq!(o.ts, 1704289510);
        assert_eq!((o.lat, o.lon, o.depth, o.mean), (1.0, 2.0, 3.0, 4.0));
        assert_eq!(o.stddev, None);
    }

    #[test]
    fn body_timestamp_overrides_envelope_time() {
        let ev = json!({"device":"d","when":1704289510,
            "body":{"ts":"2024-01-01T00:00:00Z","lat":1,"lon":2,"depth":3,"type":"t","mean":4}});
        assert_eq!(normalize(&ev).unwrap()[0].ts, 1_704_067_200);
        let ms = json!({"device_id":"d","timestamp":1704067200000i64,"lat":1,"lon":2,"depth":3,"type":"t","mean":4});
        assert_eq!(normalize(&ms).unwrap()[0].ts, 1_704_067_200);
    }

    fn turbidity_note() -> Value {
        // Shape sent by the device firmware: raw ADC statistics plus calibrated NTU statistics.
        json!({"event":"e-2","device":"dev:turb","when":1704289510,"file":"sensor_stats.qo",
            "body":{"sensor_type":"turbidity","make":"Seeed","model":"101020752","n":20,
                    "mean":2875.5,"std":12.25,"ntu_mean":110.0,"ntu_std":10.0,"ntu_cal":"file",
                    "lat":1.0,"lon":2.0,"elev_m":60.0,"depth_m":1.5,"batch":7}})
    }

    #[test]
    fn calibrated_fields_become_their_own_measurement() {
        let all = normalize(&turbidity_note()).unwrap();
        assert_eq!(all.len(), 2);
        let (raw, ntu) = (&all[0], &all[1]);
        assert_eq!((raw.sensor_type.as_str(), raw.mean, raw.stddev), ("turbidity", 2875.5, Some(12.25)));
        assert_eq!((ntu.sensor_type.as_str(), ntu.mean, ntu.stddev), ("turbidity_ntu", 110.0, Some(10.0)));
        for o in &all {
            assert_eq!((o.device_id.as_str(), o.ts, o.depth, o.n), ("dev:turb", 1704289510, 1.5, Some(20)));
        }
    }

    #[test]
    fn calibrated_std_is_optional_and_validated() {
        let mut v = flat();
        v["ntu_mean"] = json!(4.0);
        let all = normalize(&v).unwrap();
        assert_eq!((all[1].sensor_type.as_str(), all[1].stddev), ("temperature_ntu", None));
        v["ntu_std"] = json!(-1.0);
        assert!(normalize(&v).unwrap_err().contains("ntu_std"));
        v["ntu_std"] = json!(1.0);
        v["ntu_mean"] = json!("cloudy");
        assert!(normalize(&v).unwrap_err().contains("ntu_mean"));
        v["ntu_mean"] = Value::Null; // a null calibrated value is skipped, like other optional fields
        assert_eq!(normalize(&v).unwrap().len(), 1);
    }

    #[test]
    fn rejects_each_invalid_case_naming_the_field() {
        let cases: Vec<(&str, Box<dyn Fn(&mut Value)>, &str)> = vec![
            ("lat missing", Box::new(|v| { v.as_object_mut().unwrap().remove("lat"); }), "lat"),
            ("lon missing", Box::new(|v| { v.as_object_mut().unwrap().remove("lon"); }), "lon"),
            ("type missing", Box::new(|v| { v.as_object_mut().unwrap().remove("sensor_type"); }), "sensor_type"),
            ("mean missing", Box::new(|v| { v.as_object_mut().unwrap().remove("mean"); }), "mean"),
            ("time missing", Box::new(|v| { v.as_object_mut().unwrap().remove("timestamp"); }), "timestamp"),
            ("device missing", Box::new(|v| { v.as_object_mut().unwrap().remove("device_id"); }), "device_id"),
            ("lat range", Box::new(|v| v["lat"] = json!(123.0)), "lat"),
            ("lon range", Box::new(|v| v["lon"] = json!(200.0)), "lon"),
            ("lat string", Box::new(|v| v["lat"] = json!("north")), "lat"),
            ("mean string", Box::new(|v| v["mean"] = json!("warm")), "mean"),
            ("negative std", Box::new(|v| v["std"] = json!(-1.0)), "std"),
            ("negative depth", Box::new(|v| v["depth"] = json!(-2.0)), "depth"),
            ("n zero", Box::new(|v| v["n"] = json!(0)), "n"),
            ("bad time", Box::new(|v| v["timestamp"] = json!("yesterday")), "timestamp"),
        ];
        for (name, mutate, field) in cases {
            let mut v = flat();
            mutate(&mut v);
            let err = normalize(&v).expect_err(name);
            assert!(err.contains(field), "{name}: {err}");
        }
        assert!(normalize(&json!([1])).is_err());
    }

    /// What the board sends with a real GPS before it has a fix, as Notehub forwards it.
    fn device_note() -> Value {
        json!({"event":"e-3","device":"dev:8649","sn":"Bridge buoy","when":1704289510,"file":"sensor_stats.qo",
            "best_lat":41.3,"best_lon":-123.5,
            "body":{"sensor_type":"water_turbidity","make":"Seeed Studio","model":"101020752","batch":1,"n":10,
                    "mean":33528.0,"std":12.0,"ntu_mean":7.5,"ntu_std":0.5,"ntu_cal":"file",
                    "ntu_good":[0,10],"ntu_marginal":[0.0,50.0],"voltage":4.98}})
    }

    #[test]
    fn device_message_without_depth_or_gps_is_accepted() {
        let all = normalize(&device_note()).unwrap();
        let (raw, ntu) = (&all[0], &all[1]);
        assert_eq!((raw.sensor_type.as_str(), ntu.sensor_type.as_str()), ("turbidity", "turbidity_ntu"));
        assert_eq!((ntu.lat, ntu.lon, ntu.depth), (41.3, -123.5, 0.0));
        assert!(ntu.meta.depth_unknown && ntu.meta.position_estimated);
        assert_eq!((ntu.meta.good, ntu.meta.marginal), (Some([0.0, 10.0]), Some([0.0, 50.0])));
        assert_eq!((raw.meta.good, raw.meta.marginal), (None, None), "NTU limits do not rate raw counts");
        assert_eq!(ntu.meta.name.as_deref(), Some("Bridge buoy"));
        assert_eq!(ntu.meta.voltage, Some(4.98));
        assert_eq!(ntu.meta.model.as_deref(), Some("101020752"));
    }

    #[test]
    fn unset_notecard_clock_uses_the_received_time() {
        let mut ev = device_note();
        ev["when"] = json!(0);
        ev["received"] = json!(1704289999.25);
        assert_eq!(normalize(&ev).unwrap()[0].ts, 1704289999);
    }

    #[test]
    fn bad_limits_and_half_a_position_are_rejected() {
        let mut ev = device_note();
        ev["body"]["ntu_good"] = json!([10, 0]);
        assert!(normalize(&ev).unwrap_err().contains("ntu_good"));
        let mut ev = device_note();
        ev["body"]["lat"] = json!(1.0);
        assert!(normalize(&ev).unwrap_err().contains("lon"));
    }

    #[tokio::test]
    async fn sensors_report_device_facts_and_keep_the_name() {
        let (_dir, st) = test_state("secret");
        let app = router(st.clone());
        post(&app, Some("secret"), &device_note().to_string()).await;
        let mut later = device_note();
        later["when"] = json!(1704289810);
        later.as_object_mut().unwrap().remove("sn");
        later["body"].as_object_mut().unwrap().remove("voltage");
        post(&app, Some("secret"), &later.to_string()).await;
        let sensors = st.db.list_sensors(Some("turbidity_ntu"), None).unwrap();
        let s = &sensors[0];
        assert_eq!((s.name.as_deref(), s.voltage, s.last_seen), (Some("Bridge buoy"), Some(4.98), 1704289810));
        assert_eq!(s.good, Some([0.0, 10.0]));
        assert!(s.depth_unknown && s.position_estimated);
    }

    #[test]
    fn constant_time_compare_behaves() {
        assert!(tokens_match(b"abc", b"abc"));
        assert!(!tokens_match(b"abc", b"abd"));
        assert!(!tokens_match(b"abc", b"abcd"));
        assert!(!tokens_match(b"", b"abc"));
    }

    async fn post(app: &axum::Router, token: Option<&str>, body: &str) -> (StatusCode, Value) {
        let mut req = Request::builder().method("POST").uri("/api/v1/ingest").header("content-type", "application/json");
        if let Some(t) = token {
            req = req.header(TOKEN_HEADER, t);
        }
        let resp = app.clone().oneshot(req.body(Body::from(body.to_string())).unwrap()).await.unwrap();
        let status = resp.status();
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
    }

    #[tokio::test]
    async fn handler_accepts_valid_and_dedups_retries() {
        let (_dir, st) = test_state("secret");
        let app = router(st.clone());
        let body = flat().to_string();
        let (s, v) = post(&app, Some("secret"), &body).await;
        assert_eq!((s, v["status"].as_str()), (StatusCode::OK, Some("stored")));
        let (s, v) = post(&app, Some("secret"), &body).await;
        assert_eq!((s, v["status"].as_str()), (StatusCode::OK, Some("duplicate")));
        assert_eq!(st.db.count_observations().unwrap(), 1);
    }

    #[tokio::test]
    async fn handler_stores_raw_and_calibrated_values_and_dedups_both() {
        let (_dir, st) = test_state("secret");
        let app = router(st.clone());
        let body = turbidity_note().to_string();
        let (s, v) = post(&app, Some("secret"), &body).await;
        assert_eq!((s, v["status"].as_str()), (StatusCode::OK, Some("stored")));
        let (s, v) = post(&app, Some("secret"), &body).await;
        assert_eq!((s, v["status"].as_str()), (StatusCode::OK, Some("duplicate")));
        assert_eq!(st.db.count_observations().unwrap(), 2);
        let mut types: Vec<String> =
            st.db.list_sensors(None, None).unwrap().into_iter().map(|s| s.sensor_type).collect();
        types.sort();
        assert_eq!(types, ["turbidity", "turbidity_ntu"]);
    }

    #[tokio::test]
    async fn handler_rejects_bad_auth_method_and_payload() {
        let (_dir, st) = test_state("secret");
        let app = router(st.clone());
        let body = flat().to_string();
        assert_eq!(post(&app, None, &body).await.0, StatusCode::UNAUTHORIZED);
        assert_eq!(post(&app, Some("wrong"), &body).await.0, StatusCode::UNAUTHORIZED);

        let (s, v) = post(&app, Some("secret"), &json!({"device_id":"d"}).to_string()).await;
        assert_eq!(s, StatusCode::BAD_REQUEST);
        assert!(v["error"].as_str().unwrap().contains("timestamp") || v["error"].as_str().unwrap().contains("missing"));
        let mut bad = flat();
        bad["lat"] = json!(123.0);
        assert_eq!(post(&app, Some("secret"), &bad.to_string()).await.0, StatusCode::BAD_REQUEST);
        assert_eq!(post(&app, Some("secret"), "not json").await.0, StatusCode::BAD_REQUEST);
        assert_eq!(st.db.count_observations().unwrap(), 0);

        let resp = app
            .clone()
            .oneshot(Request::builder().method("GET").uri("/api/v1/ingest").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::METHOD_NOT_ALLOWED);
    }

    #[tokio::test]
    async fn partially_invalid_batch_stores_valid_items() {
        let (_dir, st) = test_state("secret");
        let app = router(st.clone());
        let mut items: Vec<Value> = (0..3)
            .map(|i| {
                let mut v = flat();
                v["timestamp"] = json!(1704289510 + i);
                v
            })
            .collect();
        let mut bad = flat();
        bad["lon"] = json!(500);
        items.insert(2, bad);
        let (s, v) = post(&app, Some("secret"), &Value::Array(items).to_string()).await;
        assert_eq!(s, StatusCode::OK);
        assert_eq!((v["stored"].as_i64(), v["rejected"].as_i64()), (Some(3), Some(1)));
        assert_eq!(v["results"][2]["status"], "rejected");
        assert!(v["results"][2]["error"].as_str().unwrap().contains("lon"));
        assert_eq!(st.db.count_observations().unwrap(), 3);

        // all invalid => 400; empty => 400
        let (s, _) = post(&app, Some("secret"), &json!([{"x":1}]).to_string()).await;
        assert_eq!(s, StatusCode::BAD_REQUEST);
        assert_eq!(post(&app, Some("secret"), "[]").await.0, StatusCode::BAD_REQUEST);
    }
}
