# Sending data from Notehub

WaterWatch accepts readings with `POST /api/v1/ingest`.

## Authentication

Start the server with a secret (`--ingest-token` or `WATERWATCH_INGEST_TOKEN`). Notehub must send it in
the `X-Ingest-Token` header. Requests without a matching token get `401`.

## Reaching the server from Notehub

Notehub runs in the cloud, so it cannot reach a tailnet-only address. Expose just the ingest path
(for example with Tailscale Funnel) or put a small relay in front; the token protects it either way.
Reads (the map and API) stay on the tailnet.

## Notehub route settings

- **Route type**: General HTTP/HTTPS Request/Response
- **URL**: `https://<your-public-host>/api/v1/ingest`
- **HTTP headers**: `X-Ingest-Token: <your secret>`, `Content-Type: application/json`
- **Notefile**: the file your firmware writes readings to (the water sensor writes `sensor_stats.qo`)
- **Transform**: **None** (recommended for the water sensor). It sends the native event envelope, which
  carries the Notecard's ID, name, time and position estimate. To send the flat form instead,
  use a JSONata transform such as:

```jsonata
{
  "device_id": device,
  "timestamp": when,
  "sn": sn,
  "lat": body.lat,
  "lon": body.lon,
  "depth": body.depth_m,
  "elev_m": body.elev_m,
  "sensor_type": body.sensor_type,
  "make": body.make,
  "model": body.model,
  "mean": body.mean,
  "std": body.std,
  "n": body.n,
  "voltage": body.voltage,
  "ntu_mean": body.ntu_mean,
  "ntu_std": body.ntu_std,
  "ntu_good": body.ntu_good,
  "ntu_marginal": body.ntu_marginal
}
```

(Keep the `ntu_*` lines for the turbidity sensor; they are ignored when absent. A flat reading has no
Notehub position estimate to fall back on, so it needs `lat` and `lon`.)

## Accepted fields

| Field | Required | Aliases | Notes |
|---|---|---|---|
| `device_id` | yes | `device` | Text. With a native envelope, the envelope `device` is used when the body has none. |
| `timestamp` | yes | `ts`, `time`, `when` | Unix seconds, unix milliseconds, or RFC 3339 text. A body time beats the envelope `when`. |
| `lat` | yes* | `latitude` | -90 to 90. *If both `lat` and `lon` are absent, the envelope's `best_lat`/`best_lon` estimate is used |
| `lon` | yes* | `lng`, `longitude` | -180 to 180 |
| `depth` | no | `depth_m` | Metres below the surface, 0 or more. Absent: stored as 0 and shown as "not reported" |
| `sensor_type` | yes | `type` | Text, stored lower-case (e.g. `temperature`, `turbidity`). `water_turbidity` is stored as `turbidity` |
| `mean` | yes | `value`, `avg` | Number |
| `std` | no | `stddev`, `std_dev`, `sd` | 0 or more |
| `n` | no | `count`, `samples` | Whole number, 1 or more; used to combine statistics |
| `bottom_depth` | no | `bottom` | Metres; improves the bottom profile in the cross-section |
| `<q>_mean` | no | | A calibrated value next to the raw `mean`, e.g. `ntu_mean` |
| `<q>_std` | no | | Its standard deviation, 0 or more, e.g. `ntu_std` |
| `good`, `marginal` | no | | Rating ranges `[lowest, highest]` for `mean` |
| `<q>_good`, `<q>_marginal` | no | | Rating ranges for `<q>_mean`, e.g. `ntu_good` |
| `make`, `model` | no | | Text, shown in the sensor package view |
| `sn` | no | `sensor_name` | Friendly name for the Notecard (also read from the envelope) |
| `voltage` | no | | Supply voltage, shown in the sensor package view |
| `elev_m` | no | | Height above sea level, shown in the sensor package view |

A missing or zero `when` (a Notecard that has not set its clock) falls back to the envelope `received`.

### Several values per reading

`mean`/`std` are the sensor's raw statistics. Each `<q>_mean` field (with optional `<q>_std`) is stored as
a separate measurement of type `<sensor_type>_<q>` with the same device, time, position, depth, `n` and
`bottom_depth`. For example, a turbidity Note with `mean` (ADC counts) and `ntu_mean`/`ntu_std` produces a
`turbidity` reading (raw) and a `turbidity_ntu` reading (calibrated), and the map, cross-section, analysis
and CSV export offer both. Other fields such as `ntu_cal` are kept only in the stored raw event.

For a native envelope the reading lives in `body`; the envelope is recognised when `device`, `when`, or
`event` is present next to a `body` object.

A reading is identified by (device, sensor type, depth, timestamp); calibrated values count as part of
their reading. Sending the same one again (such as a
Notehub retry) is accepted and ignored.

## Responses

Single reading: `200 {"status":"stored"}` or `200 {"status":"duplicate"}`; `400 {"error":"..."}` when
invalid (the message names the field); `401` for a bad token; `405` for non-POST.

Batch (a JSON array): each item is handled on its own.

```json
{"stored":3,"duplicates":0,"rejected":1,
 "results":[{"index":0,"status":"stored"},{"index":2,"status":"rejected","error":"field lon must be between -180 and 180"}]}
```

`200` when at least one item was stored or was a duplicate; `400` when every item was rejected.

## Try it

```bash
WATERWATCH_INGEST_TOKEN=s3cret ./waterwatch --port 8080 &
curl -X POST http://localhost:8080/api/v1/ingest \
  -H "X-Ingest-Token: s3cret" -H "Content-Type: application/json" \
  -d '{"device_id":"buoy-1","timestamp":"2024-01-03T13:45:10Z","lat":47.6,"lon":-122.3,
       "depth":2.5,"sensor_type":"temperature","mean":12.3,"std":0.4,"n":30}'
# {"status":"stored"}
```
