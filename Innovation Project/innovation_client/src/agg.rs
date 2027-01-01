//! Pooled statistics and time bucketing.

#[derive(Debug, Clone, Copy)]
pub struct Sample {
    pub mean: f64,
    pub stddev: Option<f64>,
    pub n: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pooled {
    pub mean: f64,
    /// Sample standard deviation of all underlying measurements; `None` when fewer than 2.
    pub stddev: Option<f64>,
    pub n: i64,
}

/// Combines per-reading (n, mean, stddev) into one mean and standard deviation using the
/// pooled formula: within-group sum of squares plus between-group sum of squares.
/// A missing sample count is treated as 1; a missing stddev contributes no within-group spread.
pub fn pool(samples: &[Sample]) -> Option<Pooled> {
    if samples.is_empty() {
        return None;
    }
    let total: f64 = samples.iter().map(|s| s.n.unwrap_or(1).max(1) as f64).sum();
    let mean = samples.iter().map(|s| s.n.unwrap_or(1).max(1) as f64 * s.mean).sum::<f64>() / total;
    let ss: f64 = samples
        .iter()
        .map(|s| {
            let n = s.n.unwrap_or(1).max(1) as f64;
            let sd = s.stddev.unwrap_or(0.0);
            (n - 1.0) * sd * sd + n * (s.mean - mean) * (s.mean - mean)
        })
        .sum();
    let stddev = if total > 1.0 { Some((ss / (total - 1.0)).sqrt()) } else { None };
    Some(Pooled { mean, stddev, n: total as i64 })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bucket {
    Hour,
    Day,
    Week,
}

impl Bucket {
    pub fn parse(s: &str) -> Option<Bucket> {
        match s {
            "hour" => Some(Bucket::Hour),
            "day" => Some(Bucket::Day),
            "week" => Some(Bucket::Week),
            _ => None,
        }
    }

    /// Start (unix seconds, UTC) of the bucket containing `ts`. Weeks start on Monday.
    pub fn start(self, ts: i64) -> i64 {
        match self {
            Bucket::Hour => ts - ts.rem_euclid(3600),
            Bucket::Day => ts - ts.rem_euclid(86_400),
            // The epoch was a Thursday; shift by 3 days so weeks begin on Monday.
            Bucket::Week => ts - (ts + 3 * 86_400).rem_euclid(604_800),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(mean: f64, sd: Option<f64>, n: Option<i64>) -> Sample {
        Sample { mean, stddev: sd, n }
    }

    #[test]
    fn pools_two_groups_with_known_answer() {
        // N=10, M=15, SS = 4*4 + 4*9 + 5*25 + 5*25 = 302 -> var = 302/9
        let p = pool(&[s(10.0, Some(2.0), Some(5)), s(20.0, Some(3.0), Some(5))]).unwrap();
        assert_eq!(p.n, 10);
        assert!((p.mean - 15.0).abs() < 1e-9);
        assert!((p.stddev.unwrap() - (302.0f64 / 9.0).sqrt()).abs() < 1e-9);
    }

    #[test]
    fn rows_without_count_are_single_samples() {
        // Two single readings 1 and 3: mean 2, sample sd sqrt(2)
        let p = pool(&[s(1.0, None, None), s(3.0, None, None)]).unwrap();
        assert_eq!(p.n, 2);
        assert!((p.mean - 2.0).abs() < 1e-9);
        assert!((p.stddev.unwrap() - 2f64.sqrt()).abs() < 1e-9);
    }

    #[test]
    fn single_reading_has_no_stddev_and_empty_is_none() {
        let p = pool(&[s(5.0, None, None)]).unwrap();
        assert_eq!(p.stddev, None);
        assert_eq!(p.mean, 5.0);
        assert!(pool(&[]).is_none());
    }

    #[test]
    fn buckets_align() {
        // 2024-01-03 (Wed) 13:45:10 UTC = 1704289510
        let ts = 1_704_289_510;
        assert_eq!(Bucket::Hour.start(ts), 1_704_286_800);
        assert_eq!(Bucket::Day.start(ts), 1_704_240_000);
        // Monday 2024-01-01 00:00 UTC
        assert_eq!(Bucket::Week.start(ts), 1_704_067_200);
        assert_eq!(Bucket::Week.start(1_704_067_200), 1_704_067_200);
        assert_eq!(Bucket::parse("week"), Some(Bucket::Week));
        assert_eq!(Bucket::parse("year"), None);
    }
}
