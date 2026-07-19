use serde::{Deserialize, Serialize};

use super::portfolio::{Portfolio, PortfolioStore};

pub const EXPORT_FORMAT: &str = "portfolio-manager-export";
pub const EXPORT_VERSION: u32 = 1;

/// Portable JSON bundle for portfolio migration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExportBundle {
    pub format: String,
    pub version: u32,
    pub exported_at: String,
    pub portfolios: Vec<Portfolio>,
}

/// Serialize one or more portfolios into a portable export bundle.
pub fn export_portfolios(portfolios: &[Portfolio], exported_at: &str) -> ExportBundle {
    ExportBundle {
        format: EXPORT_FORMAT.to_string(),
        version: EXPORT_VERSION,
        exported_at: exported_at.to_string(),
        portfolios: portfolios.to_vec(),
    }
}

/// Encode bundle as pretty JSON string.
pub fn export_to_json(portfolios: &[Portfolio], exported_at: &str) -> Result<String, String> {
    let bundle = export_portfolios(portfolios, exported_at);
    serde_json::to_string_pretty(&bundle).map_err(|e| e.to_string())
}

/// Parse and validate an import JSON payload.
pub fn import_from_json(json: &str) -> Result<Vec<Portfolio>, String> {
    // Accept either full ExportBundle or a bare array of portfolios for flexibility.
    if let Ok(bundle) = serde_json::from_str::<ExportBundle>(json) {
        if bundle.format != EXPORT_FORMAT {
            return Err(format!(
                "formato desconocido: esperado '{}', recibido '{}'",
                EXPORT_FORMAT, bundle.format
            ));
        }
        if bundle.version == 0 || bundle.version > EXPORT_VERSION {
            return Err(format!(
                "versión no soportada: {} (máx {})",
                bundle.version, EXPORT_VERSION
            ));
        }
        return Ok(bundle.portfolios);
    }

    if let Ok(list) = serde_json::from_str::<Vec<Portfolio>>(json) {
        return Ok(list);
    }

    if let Ok(single) = serde_json::from_str::<Portfolio>(json) {
        return Ok(vec![single]);
    }

    Err("JSON inválido: se esperaba un export bundle, lista o portfolio".into())
}

/// Import portfolios into a store. If `replace_ids` is false, generate new ids on collision.
pub fn import_portfolios(
    store: &mut PortfolioStore,
    portfolios: Vec<Portfolio>,
    overwrite: bool,
) -> usize {
    let mut count = 0;
    for mut p in portfolios {
        if store.get(&p.id).is_some() {
            if overwrite {
                store.upsert(p);
                count += 1;
            } else {
                // Assign a new id to avoid clobbering.
                p.id = super::portfolio::new_id("p");
                store.upsert(p);
                count += 1;
            }
        } else {
            store.upsert(p);
            count += 1;
        }
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::portfolio::{AssetClass, Holding, Portfolio, PortfolioStore};

    fn fixture() -> Portfolio {
        Portfolio {
            id: "mig-1".into(),
            name: "Migrated".into(),
            description: "from export".into(),
            holdings: vec![
                Holding {
                    id: "h-eq".into(),
                    symbol: "MSFT".into(),
                    name: "Microsoft".into(),
                    asset_class: AssetClass::Equity,
                    quantity: 5.0,
                    price: 400.0,
                    currency: "USD".into(),
                    polygon_ticker: None,
                    price_updated_at: None,
                    day_change_pct: None,
                },
                Holding {
                    id: "h-cr".into(),
                    symbol: "SOL".into(),
                    name: "Solana".into(),
                    asset_class: AssetClass::Crypto,
                    quantity: 20.0,
                    price: 150.0,
                    currency: "USD".into(),
                    polygon_ticker: None,
                    price_updated_at: None,
                    day_change_pct: None,
                },
                Holding {
                    id: "h-ot".into(),
                    symbol: "GLD".into(),
                    name: "Gold ETF".into(),
                    asset_class: AssetClass::Commodity,
                    quantity: 10.0,
                    price: 180.0,
                    currency: "USD".into(),
                    polygon_ticker: None,
                    price_updated_at: None,
                    day_change_pct: None,
                },
            ],
            cash: 250.0,
            currency: "USD".into(),
            created_at: "100".into(),
            updated_at: "100".into(),
        }
    }

    #[test]
    fn round_trip_export_import_equality() {
        let original = fixture();
        let json = export_to_json(std::slice::from_ref(&original), "2026-01-01T00:00:00Z")
            .expect("export");
        let imported = import_from_json(&json).expect("import");
        assert_eq!(imported.len(), 1);
        assert_eq!(imported[0], original);

        let mut store = PortfolioStore::new();
        let n = import_portfolios(&mut store, imported, true);
        assert_eq!(n, 1);
        let got = store.get("mig-1").expect("stored");
        assert_eq!(got, &original);
        assert!((got.total_value() - (5.0 * 400.0 + 20.0 * 150.0 + 10.0 * 180.0 + 250.0)).abs() < 1e-9);
    }

    #[test]
    fn rejects_bad_format() {
        let bad = r#"{"format":"other","version":1,"exported_at":"x","portfolios":[]}"#;
        assert!(import_from_json(bad).is_err());
    }

    #[test]
    fn accepts_bare_array() {
        let p = fixture();
        let json = serde_json::to_string(&vec![&p]).unwrap();
        let imported = import_from_json(&json).unwrap();
        assert_eq!(imported[0].id, "mig-1");
    }
}
