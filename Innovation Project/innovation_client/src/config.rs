//! Runtime configuration from command-line flags or environment variables.

use clap::Parser;
use std::path::PathBuf;

#[derive(Parser, Debug, Clone)]
#[command(name = "waterwatch", version, about = "Water-sensor data server for Notehub")]
pub struct Config {
    /// Address to listen on (default: all interfaces so Tailscale can reach it)
    #[arg(long, env = "WATERWATCH_LISTEN", default_value = "0.0.0.0")]
    pub listen: String,

    /// TCP port to listen on
    #[arg(long, env = "WATERWATCH_PORT", default_value_t = 8080)]
    pub port: u16,

    /// SQLite database file (created on first start)
    #[arg(long, env = "WATERWATCH_DB", default_value = "waterwatch.db")]
    pub db: PathBuf,

    /// Shared secret Notehub must send in the X-Ingest-Token header (required)
    #[arg(long, env = "WATERWATCH_INGEST_TOKEN", hide_env_values = true)]
    pub ingest_token: Option<String>,

    /// Bathymetry sources to try in order (ncei, gebco), or "off" to make no outbound requests
    #[arg(long, env = "WATERWATCH_BATHY_SOURCES", default_value = "ncei,gebco")]
    pub bathy_sources: String,

    /// Fetch bathymetry within this many metres of each sensor
    #[arg(long, env = "WATERWATCH_BATHY_MARGIN_M", default_value_t = 1000.0)]
    pub bathy_margin_m: f64,

    /// Water-surface elevation (metres, in the source datum) used to turn bed elevation into depth;
    /// default: estimated from sensors that report a bottom depth, else mean sea level
    #[arg(long, env = "WATERWATCH_BATHY_WATER_LEVEL", allow_negative_numbers = true)]
    pub bathy_water_level: Option<f64>,

    /// Maximum number of bathymetry tiles (about 1 km square each) to cache
    #[arg(long, env = "WATERWATCH_BATHY_MAX_TILES", default_value_t = 2000)]
    pub bathy_max_tiles: usize,
}

impl Config {
    /// Returns the ingest secret, or an explanatory error when it is missing/empty.
    pub fn require_token(&self) -> Result<String, String> {
        match self.ingest_token.as_deref().map(str::trim) {
            Some(t) if !t.is_empty() => Ok(t.to_string()),
            _ => Err("an ingest secret is required: set --ingest-token or WATERWATCH_INGEST_TOKEN"
                .to_string()),
        }
    }

    pub fn bathy_options(&self) -> crate::bathy_worker::BathyOptions {
        crate::bathy_worker::BathyOptions {
            margin_m: if self.bathy_margin_m.is_finite() { self.bathy_margin_m.clamp(0.0, 50_000.0) } else { 1000.0 },
            water_level: self.bathy_water_level.filter(|v| v.is_finite()),
            max_tiles: self.bathy_max_tiles,
        }
    }

    pub fn bind_addr(&self) -> String {
        if self.listen.contains(':') && !self.listen.starts_with('[') {
            format!("[{}]:{}", self.listen, self.port) // bare IPv6
        } else {
            format!("{}:{}", self.listen, self.port)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> Config {
        Config::try_parse_from(["waterwatch"]).unwrap()
    }

    #[test]
    fn bathymetry_defaults_overrides_and_off() {
        let c = base();
        assert_eq!(c.bathy_sources, "ncei,gebco");
        let o = c.bathy_options();
        assert_eq!((o.margin_m, o.water_level, o.max_tiles), (1000.0, None, 2000));
        let c = Config::try_parse_from([
            "waterwatch", "--bathy-sources", "gebco", "--bathy-margin-m", "250",
            "--bathy-water-level", "-1.5", "--bathy-max-tiles", "10",
        ])
        .unwrap();
        let o = c.bathy_options();
        assert_eq!((c.bathy_sources.as_str(), o.margin_m, o.water_level, o.max_tiles), ("gebco", 250.0, Some(-1.5), 10));
        let c = Config::try_parse_from(["waterwatch", "--bathy-sources", "off"]).unwrap();
        assert!(crate::bathy_sources::from_names(&c.bathy_sources).unwrap().is_empty());
    }

    #[test]
    fn defaults_apply() {
        let c = Config::try_parse_from(["waterwatch", "--ingest-token", "s"]).unwrap();
        assert_eq!(c.listen, "0.0.0.0");
        assert_eq!(c.port, 8080);
        assert_eq!(c.db, PathBuf::from("waterwatch.db"));
        assert_eq!(c.require_token().unwrap(), "s");
    }

    #[test]
    fn flags_override_defaults() {
        let c = Config::try_parse_from([
            "waterwatch", "--listen", "127.0.0.1", "--port", "9000", "--db", "x/y.db",
            "--ingest-token", "abc",
        ])
        .unwrap();
        assert_eq!(c.bind_addr(), "127.0.0.1:9000");
        assert_eq!(c.db, PathBuf::from("x/y.db"));
    }

    #[test]
    fn missing_or_blank_secret_is_an_error() {
        let c = Config { listen: "a".into(), ingest_token: None, ..base() };
        assert!(c.require_token().unwrap_err().contains("ingest secret is required"));
        let c = Config { ingest_token: Some("  ".into()), ..c };
        assert!(c.require_token().is_err());
    }

    #[test]
    fn ipv6_bind_addr_is_bracketed() {
        let c = Config { listen: "::1".into(), port: 80, ..base() };
        assert_eq!(c.bind_addr(), "[::1]:80");
    }
}
