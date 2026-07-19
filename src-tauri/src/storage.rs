//! Local JSON persistence for the portfolio store and app settings.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::domain::portfolio::PortfolioStore;

const STORE_FILENAME: &str = "portfolios.json";
const SETTINGS_FILENAME: &str = "settings.json";

pub fn store_path(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join(STORE_FILENAME)
}

pub fn settings_path(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join(SETTINGS_FILENAME)
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AppSettings {
    #[serde(default)]
    pub polygon_api_key: String,
    /// Live quote poll interval in seconds (REST polling).
    #[serde(default = "default_poll_secs")]
    pub poll_interval_secs: u64,
}

fn default_poll_secs() -> u64 {
    30
}

pub fn load_settings(app_data_dir: &Path) -> Result<AppSettings, String> {
    let path = settings_path(app_data_dir);
    if !path.exists() {
        // Env fallback
        let mut s = AppSettings::default();
        if let Ok(k) = std::env::var("POLYGON_API_KEY") {
            s.polygon_api_key = k;
        }
        return Ok(s);
    }
    let raw = fs::read_to_string(&path).map_err(|e| format!("settings read: {e}"))?;
    let mut s: AppSettings =
        serde_json::from_str(&raw).map_err(|e| format!("settings json: {e}"))?;
    if s.polygon_api_key.is_empty() {
        if let Ok(k) = std::env::var("POLYGON_API_KEY") {
            s.polygon_api_key = k;
        }
    }
    if s.poll_interval_secs == 0 {
        s.poll_interval_secs = default_poll_secs();
    }
    Ok(s)
}

pub fn save_settings(app_data_dir: &Path, settings: &AppSettings) -> Result<(), String> {
    fs::create_dir_all(app_data_dir).map_err(|e| e.to_string())?;
    let path = settings_path(app_data_dir);
    let tmp = path.with_extension("json.tmp");
    let raw = serde_json::to_string_pretty(settings).map_err(|e| e.to_string())?;
    fs::write(&tmp, raw).map_err(|e| e.to_string())?;
    fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
    Ok(())
}

/// Load store from disk. Missing file → empty store.
pub fn load_store(app_data_dir: &Path) -> Result<PortfolioStore, String> {
    let path = store_path(app_data_dir);
    if !path.exists() {
        return Ok(PortfolioStore::new());
    }
    let raw = fs::read_to_string(&path).map_err(|e| format!("lectura fallida: {e}"))?;
    serde_json::from_str(&raw).map_err(|e| format!("JSON inválido en store: {e}"))
}

/// Atomically-ish write store (write temp then rename).
pub fn save_store(app_data_dir: &Path, store: &PortfolioStore) -> Result<(), String> {
    fs::create_dir_all(app_data_dir).map_err(|e| format!("no se pudo crear app data: {e}"))?;
    let path = store_path(app_data_dir);
    let tmp = path.with_extension("json.tmp");
    let raw =
        serde_json::to_string_pretty(store).map_err(|e| format!("serialización fallida: {e}"))?;
    fs::write(&tmp, raw).map_err(|e| format!("escritura fallida: {e}"))?;
    fs::rename(&tmp, &path).map_err(|e| format!("rename fallido: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::portfolio::{AssetClass, Holding, Portfolio};
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir() -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("pm-store-test-{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn persist_round_trip() {
        let dir = temp_dir();
        let mut store = PortfolioStore::new();
        store.upsert(Portfolio {
            id: "persist-1".into(),
            name: "Local".into(),
            description: "disk".into(),
            holdings: vec![Holding {
                id: "h1".into(),
                symbol: "AAPL".into(),
                name: "Apple".into(),
                asset_class: AssetClass::Equity,
                quantity: 1.0,
                price: 100.0,
                currency: "USD".into(),
                    polygon_ticker: None,
                    price_updated_at: None,
                    day_change_pct: None,
            }],
            cash: 10.0,
            currency: "USD".into(),
            created_at: "1".into(),
            updated_at: "1".into(),
        });
        save_store(&dir, &store).expect("save");
        let loaded = load_store(&dir).expect("load");
        assert_eq!(loaded.portfolios.len(), 1);
        assert_eq!(loaded.portfolios[0].name, "Local");
        assert!((loaded.portfolios[0].total_value() - 110.0).abs() < 1e-9);
        let _ = fs::remove_dir_all(&dir);
    }
}
