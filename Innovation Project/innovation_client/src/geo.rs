//! Local equirectangular projection onto a transect line (accurate for kilometre-scale lines).

use std::f64::consts::PI;

pub const EARTH_RADIUS_M: f64 = 6_371_008.8;
const M_PER_DEG: f64 = EARTH_RADIUS_M * PI / 180.0;

#[derive(Debug, Clone, Copy)]
pub struct Transect {
    lat0: f64,
    lon0: f64,
    lx: f64,
    ly: f64,
    pub length_m: f64,
    cos_lat0: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Located {
    /// Distance along the line from its start, metres (may be <0 or >length outside the ends).
    pub along_m: f64,
    /// Signed perpendicular offset, metres; positive is to the left of the direction of travel.
    pub across_m: f64,
    /// Distance to the nearest point of the segment, metres.
    pub distance_m: f64,
}

fn wrap_lon(d: f64) -> f64 {
    let mut d = d % 360.0;
    if d > 180.0 {
        d -= 360.0;
    } else if d < -180.0 {
        d += 360.0;
    }
    d
}

impl Transect {
    /// `None` when both ends are the same point.
    pub fn new(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> Option<Transect> {
        let cos_lat0 = lat1.to_radians().cos();
        let lx = wrap_lon(lon2 - lon1) * cos_lat0 * M_PER_DEG;
        let ly = (lat2 - lat1) * M_PER_DEG;
        let length_m = lx.hypot(ly);
        if length_m < 1e-6 {
            return None;
        }
        Some(Transect { lat0: lat1, lon0: lon1, lx, ly, length_m, cos_lat0 })
    }

    pub fn locate(&self, lat: f64, lon: f64) -> Located {
        let px = wrap_lon(lon - self.lon0) * self.cos_lat0 * M_PER_DEG;
        let py = (lat - self.lat0) * M_PER_DEG;
        let along = (px * self.lx + py * self.ly) / self.length_m;
        let across = (self.lx * py - self.ly * px) / self.length_m;
        let distance = if along < 0.0 {
            px.hypot(py)
        } else if along > self.length_m {
            (px - self.lx).hypot(py - self.ly)
        } else {
            across.abs()
        };
        Located { along_m: along, across_m: across, distance_m: distance }
    }

    /// Bounding box `[min_lon, min_lat, max_lon, max_lat]` of the segment grown by `buffer_m`.
    pub fn bbox(&self, lat2: f64, lon2: f64, buffer_m: f64) -> [f64; 4] {
        let dlat = buffer_m / M_PER_DEG;
        let dlon = buffer_m / (M_PER_DEG * self.cos_lat0.abs().max(0.01));
        [
            self.lon0.min(lon2) - dlon,
            self.lat0.min(lat2) - dlat,
            self.lon0.max(lon2) + dlon,
            self.lat0.max(lat2) + dlat,
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locates_points_relative_to_an_eastward_line() {
        // 0.01 deg of longitude at the equator is ~1112 m
        let t = Transect::new(0.0, 0.0, 0.0, 0.01).unwrap();
        assert!((t.length_m - 1111.95).abs() < 1.0);
        // 0.005 deg east (~556 m along), 0.0005 deg north (~55.6 m left)
        let l = t.locate(0.0005, 0.005);
        assert!((l.along_m - 555.97).abs() < 1.0);
        assert!((l.across_m - 55.6).abs() < 0.5);
        assert!((l.distance_m - 55.6).abs() < 0.5);
        // Same offset to the south is on the right (negative)
        assert!(t.locate(-0.0005, 0.005).across_m < 0.0);
    }

    #[test]
    fn distance_beyond_an_end_uses_the_endpoint() {
        let t = Transect::new(0.0, 0.0, 0.0, 0.01).unwrap();
        // ~111 m west of the start, on the line's extension
        let l = t.locate(0.0, -0.001);
        assert!(l.along_m < 0.0);
        assert!((l.distance_m - 111.2).abs() < 0.5);
    }

    #[test]
    fn zero_length_line_is_rejected() {
        assert!(Transect::new(10.0, 20.0, 10.0, 20.0).is_none());
    }

    #[test]
    fn bbox_grows_by_buffer() {
        let t = Transect::new(0.0, 0.0, 0.0, 0.01).unwrap();
        let b = t.bbox(0.0, 0.01, 1000.0);
        assert!(b[0] < -0.0089 && b[0] > -0.0091);
        assert!(b[3] > 0.0089 && b[3] < 0.0091);
    }
}
