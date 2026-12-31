# Read API

Read endpoints are `GET`, return JSON (except the CSV export), need no token, and never change data. Base path `/api/v1`.
Errors look like `{"error":"..."}` with status 400 (bad input) or 500.

Common filters (where noted):

| Param | Meaning |
|---|---|
| `type` | Sensor type, case-insensitive. Calibrated values have their own type, `<sensor>_<quantity>` (e.g. `turbidity_ntu`; raw counts stay `turbidity`) |
| `device` | One device id, or several separated by commas (at most 100), e.g. `device=buoy-1,buoy-2` |
| `from`, `to` | Inclusive time range: unix seconds or RFC 3339 |
| `depth_min`, `depth_max` | Inclusive depth range, metres |
| `bbox` | `min_lon,min_lat,max_lon,max_lat` |

## `GET /sensors`
Filters: `type`, `bbox`. One entry per device and sensor type, at its latest position and reading.

```json
{"sensors":[{"device_id":"buoy-1","sensor_type":"temperature","lat":47.6,"lon":-122.3,"depth":2.5,
             "mean":12.3,"stddev":0.4,"n":30,"last_seen":1704289510,"depth_unknown":false,
             "make":null,"model":null,"good":null,"marginal":null,"name":"Bridge buoy","voltage":4.98,
             "elev_m":110.3,"position_estimated":false}]}
```

`good` and `marginal` are the rating ranges `[lowest, highest]` the device sent, or `null`. `name`,
`voltage`, `elev_m` and `position_estimated` belong to the whole device. Observations with no reported
depth have `depth` 0 and `depth_unknown: true`, and their CSV depth column is empty.

## `GET /observations`
Filters: `type`, `device`, `from`, `to`, `depth_min`, `depth_max`, `bbox`. Ordered by time.
Paging: `limit` (default 500, maximum 5000) and `cursor` (the previous response's `next_cursor`).

```json
{"observations":[{"id":1,"device_id":"buoy-1","sensor_type":"temperature","ts":1704289510,
                  "lat":47.6,"lon":-122.3,"depth":2.5,"mean":12.3,"stddev":0.4,"n":30,"bottom_depth":null}],
 "next_cursor":null}
```

`next_cursor` is `null` on the last page.

## `GET /aggregates`
Filters as for observations, plus `bucket` = `hour`, `day` (default) or `week` (weeks start Monday, UTC).
Each bucket pools its readings: the mean is weighted by sample count `n`, and the standard deviation
combines within-reading and between-reading spread. A reading without `n` counts as one sample.

```json
{"buckets":[{"bucket_start":1704240000,"mean":15.0,"stddev":5.79,"n":10,"readings":2}]}
```

`stddev` is `null` when the bucket holds a single sample.

Add `group=device` to keep a separate series for each device and depth. Each bucket then also carries
`device_id` and `depth`, and buckets are ordered by device, depth and time:

```json
{"buckets":[{"device_id":"buoy-1","depth":1.0,"bucket_start":1704286800,"mean":11.0,"stddev":1.41,"n":2,"readings":2}]}
```

## `GET /summary`
Filters as for observations. Returns one row per device, sensor type and depth: `readings` (stored rows),
`n` (total samples), `min`/`max` of the reading means, pooled `mean` and `stddev` (same formula as
`/aggregates`), and the first and last reading times.

```json
{"summary":[{"device_id":"buoy-1","sensor_type":"temperature","depth":2.0,"readings":3,"n":3,
             "min":10.0,"max":14.0,"mean":12.0,"stddev":2.0,"first_ts":1000,"last_ts":1002}]}
```

## `GET /export.csv`
Filters as for observations, plus optional `unit` (text copied into the `unit` column). Returns every
matching reading in time order as a UTF-8 CSV download (with a byte-order mark so spreadsheet programs
show characters such as `°C` correctly) and no paging. Columns:

```
device_id,sensor_type,unit,time_utc,lat,lon,depth_m,mean,stddev,n,bottom_depth_m
buoy-1,temperature,°C,2024-01-03T13:45:10Z,47.6,-122.3,2.5,12.3,0.4,30,
```

At most 200000 rows are returned. The `X-Truncated` response header is `true` when more rows matched.

## `GET /transect`
Required: `lat1`, `lon1`, `lat2`, `lon2` (the line). Optional: `buffer_m` (default 200, maximum 50000)
and the filters `type`, `device`, `from`, `to`, `depth_min`, `depth_max`.

Returns observations within `buffer_m` of the line segment, sorted by distance along it. `along_m` is the
distance from the start; `across_m` is the sideways offset (positive to the left of the direction of
travel). At most 20000 points are returned; `truncated` says if more matched.

```json
{"length_m":1111.9,"buffer_m":200,"truncated":false,
 "observations":[{"id":1,"device_id":"buoy-1","ts":1704289510,"depth":2.5,"mean":12.3,"stddev":0.4,
                  "along_m":556.0,"across_m":55.6, "...":"..."}]}
```

## Bathymetry

Cached water depth around sensors (see the README for how it is fetched). These endpoints read only
the cache. They never trigger a download, and they return an empty result where nothing is cached.
Every response includes:

- `reference`: the water level used to turn bed elevation into depth, as `{level_m, kind, n_sensors}`.
  `kind` is `override` (from `--bathy-water-level`), `sensors` (median over sensors that report a
  bottom depth) or `msl` (mean sea level, 0).
- `sources`: one entry per dataset used, with `name`, `dataset`, resolution `res_m` and the
  `attribution` to display.

Depths are in metres, positive downward. `null` means dry land or no data.

### `GET /bathymetry/grid`
Required: `bbox`. Optional: `max_cells` (default 16384, at most 65536). Larger requests are resampled
to fit. The response is a regular grid sampled at cell centres, with rows from north to south and
columns from west to east.

```json
{"bbox":[-121.11,45.63,-121.09,45.645],"nx":120,"ny":136,"covered":true,"max_depth":15.6,
 "depths":[14.5,14.6,null,"..."],"reference":{"level_m":62.9,"kind":"sensors","n_sensors":1},
 "sources":[{"name":"ncei","dataset":"ETOPO_2022_v1_15s_surface_elev","res_m":463.3,"attribution":"..."}]}
```

### `GET /bathymetry/profile`
Required: `lat1`, `lon1`, `lat2`, `lon2`. Optional: `samples` (default 200, 2–1000). The response holds
depths at evenly spaced distances along the line.

```json
{"length_m":674.0,"covered":true,
 "samples":[{"along_m":0.0,"depth":14.53,"source":"ncei"},{"along_m":134.8,"depth":15.31,"source":"ncei"}],
 "reference":{"...":"..."},"sources":["..."]}
```

### `GET /bathymetry/status`
Reports whether downloading is enabled, the configured sources, tile counts by state (`ok`, `nodata`,
`failed`, `stale`, `pending`, `max`), `cap_reached`, and the last error from each source.

### `POST /bathymetry/refresh`
Requires the `X-Ingest-Token` header, because it causes downloads and database writes. Returns 401
without it. Marks every cached tile for downloading again; the old data is served until the new data
replaces it.

```json
{"queued":4,"enabled":true}
```

## `GET /healthz`
(No `/api/v1` prefix.) `{"status":"ok","version":"0.1.0"}`.
