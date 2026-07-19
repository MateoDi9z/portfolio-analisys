use serde::{Deserialize, Serialize};

/// Asset class for mixed multi-asset portfolios.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssetClass {
    /// Acciones / equities
    Equity,
    /// Cryptocurrencies
    Crypto,
    /// Fixed income
    Bond,
    /// Commodities / metals
    Commodity,
    /// Real-world assets (REITs, tokenized proxies, etc.)
    Rwa,
    /// Cash residual
    Cash,
    /// Catch-all for other instruments
    Other,
}

impl AssetClass {
    pub fn as_str(self) -> &'static str {
        match self {
            AssetClass::Equity => "equity",
            AssetClass::Crypto => "crypto",
            AssetClass::Bond => "bond",
            AssetClass::Commodity => "commodity",
            AssetClass::Rwa => "rwa",
            AssetClass::Cash => "cash",
            AssetClass::Other => "other",
        }
    }

    pub fn from_str_loose(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "equity" | "acciones" | "stock" | "stocks" => Some(AssetClass::Equity),
            "crypto" | "cryptocurrency" | "cryptocurrencies" => Some(AssetClass::Crypto),
            "bond" | "bonds" | "bonos" | "fixed_income" => Some(AssetClass::Bond),
            "commodity" | "commodities" => Some(AssetClass::Commodity),
            "rwa" | "real_world" | "real_world_asset" | "reit" | "reits" => Some(AssetClass::Rwa),
            "cash" | "efectivo" => Some(AssetClass::Cash),
            "other" | "otros" => Some(AssetClass::Other),
            _ => None,
        }
    }
}

/// A single position in a portfolio.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Holding {
    pub id: String,
    pub symbol: String,
    pub name: String,
    pub asset_class: AssetClass,
    /// Number of units (shares, coins, contracts).
    pub quantity: f64,
    /// Manual/last known unit price in portfolio currency.
    pub price: f64,
    pub currency: String,
    /// Polygon ticker (e.g. `AAPL` or `X:BTCUSD`). Defaults to symbol when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub polygon_ticker: Option<String>,
    /// Last market quote timestamp (ISO / unix ms display).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub price_updated_at: Option<String>,
    /// Day change percent from last snapshot, if known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub day_change_pct: Option<f64>,
}

impl Holding {
    pub fn market_ticker(&self) -> &str {
        self.polygon_ticker
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or(self.symbol.as_str())
    }

}

impl Holding {
    pub fn market_value(&self) -> f64 {
        self.quantity * self.price
    }
}

/// A named mixed portfolio with holdings and optional cash residual.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Portfolio {
    pub id: String,
    pub name: String,
    pub description: String,
    pub holdings: Vec<Holding>,
    /// Uninvested cash residual (same currency as portfolio).
    pub cash: f64,
    pub currency: String,
    pub created_at: String,
    pub updated_at: String,
}

impl Portfolio {
    /// Gross market value of all holdings (ex-cash).
    pub fn holdings_value(&self) -> f64 {
        self.holdings.iter().map(Holding::market_value).sum()
    }

    /// Total portfolio value including cash residual.
    pub fn total_value(&self) -> f64 {
        self.holdings_value() + self.cash.max(0.0)
    }

    pub fn find_holding_mut(&mut self, holding_id: &str) -> Option<&mut Holding> {
        self.holdings.iter_mut().find(|h| h.id == holding_id)
    }

    pub fn remove_holding(&mut self, holding_id: &str) -> bool {
        let before = self.holdings.len();
        self.holdings.retain(|h| h.id != holding_id);
        self.holdings.len() < before
    }
}

/// On-disk / in-memory collection of portfolios.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PortfolioStore {
    pub portfolios: Vec<Portfolio>,
}

impl PortfolioStore {
    pub fn new() -> Self {
        Self {
            portfolios: Vec::new(),
        }
    }

    pub fn get(&self, id: &str) -> Option<&Portfolio> {
        self.portfolios.iter().find(|p| p.id == id)
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut Portfolio> {
        self.portfolios.iter_mut().find(|p| p.id == id)
    }

    pub fn upsert(&mut self, portfolio: Portfolio) {
        if let Some(existing) = self.get_mut(&portfolio.id) {
            *existing = portfolio;
        } else {
            self.portfolios.push(portfolio);
        }
    }

    pub fn delete(&mut self, id: &str) -> bool {
        let before = self.portfolios.len();
        self.portfolios.retain(|p| p.id != id);
        self.portfolios.len() < before
    }
}

/// Monotonic counter so rapid successive calls never collide even if the clock
/// resolution is coarser than the call rate (macOS SystemTime often stalls).
static ID_COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// Generate a unique id: `{prefix}_{nanos:x}_{counter:x}_{tid:x}`.
/// The atomic counter guarantees uniqueness within a process even for tight loops.
pub fn new_id(prefix: &str) -> String {
    use std::sync::atomic::Ordering;
    use std::time::{SystemTime, UNIX_EPOCH};
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let n = ID_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tid = std::thread::current().id();
    // Debug format of ThreadId is "ThreadId(N)" — include as extra entropy.
    format!("{prefix}_{nanos:x}_{n:x}_{tid:?}")
        .replace("ThreadId(", "")
        .replace(')', "")
}

pub fn now_iso() -> String {
    chrono::Utc::now().to_rfc3339()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_portfolio() -> Portfolio {
        Portfolio {
            id: "p1".into(),
            name: "Core Mix".into(),
            description: "Mixed book".into(),
            holdings: vec![
                Holding {
                    id: "h1".into(),
                    symbol: "AAPL".into(),
                    name: "Apple".into(),
                    asset_class: AssetClass::Equity,
                    quantity: 10.0,
                    price: 180.0,
                    currency: "USD".into(),
                    polygon_ticker: None,
                    price_updated_at: None,
                    day_change_pct: None,
                },
                Holding {
                    id: "h2".into(),
                    symbol: "BTC".into(),
                    name: "Bitcoin".into(),
                    asset_class: AssetClass::Crypto,
                    quantity: 0.5,
                    price: 60_000.0,
                    currency: "USD".into(),
                    polygon_ticker: None,
                    price_updated_at: None,
                    day_change_pct: None,
                },
                Holding {
                    id: "h3".into(),
                    symbol: "TLT".into(),
                    name: "Treasury Bond ETF".into(),
                    asset_class: AssetClass::Bond,
                    quantity: 20.0,
                    price: 90.0,
                    currency: "USD".into(),
                    polygon_ticker: None,
                    price_updated_at: None,
                    day_change_pct: None,
                },
            ],
            cash: 500.0,
            currency: "USD".into(),
            created_at: "0".into(),
            updated_at: "0".into(),
        }
    }

    #[test]
    fn mixed_portfolio_values_correctly() {
        let p = sample_portfolio();
        // 10*180 + 0.5*60000 + 20*90 = 1800 + 30000 + 1800 = 33600 holdings
        assert!((p.holdings_value() - 33_600.0).abs() < 1e-9);
        assert!((p.total_value() - 34_100.0).abs() < 1e-9);
    }

    #[test]
    fn store_crud() {
        let mut store = PortfolioStore::new();
        let p = sample_portfolio();
        store.upsert(p.clone());
        assert_eq!(store.portfolios.len(), 1);
        assert!(store.get("p1").is_some());
        store.delete("p1");
        assert!(store.get("p1").is_none());
    }

    #[test]
    fn asset_class_labels() {
        assert_eq!(AssetClass::Equity.as_str(), "equity");
        assert_eq!(AssetClass::from_str_loose("crypto"), Some(AssetClass::Crypto));
    }

    #[test]
    fn new_id_unique_in_tight_loop() {
        let mut ids = std::collections::HashSet::new();
        for _ in 0..10_000 {
            assert!(ids.insert(new_id("h")), "duplicate id in tight loop");
        }
        assert_eq!(ids.len(), 10_000);
    }

    #[test]
    fn new_id_unique_across_batches_of_six() {
        // Reproduces the seed_demo pattern: 6 holdings per batch, many batches.
        for _ in 0..200 {
            let batch: Vec<String> = (0..6).map(|_| new_id("h")).collect();
            let set: std::collections::HashSet<_> = batch.iter().cloned().collect();
            assert_eq!(
                set.len(),
                6,
                "collided within a 6-id batch: {batch:?}"
            );
        }
    }

    #[test]
    fn remove_holding_removes_only_matching_id() {
        let mut p = sample_portfolio();
        // Force unique ids (sample already has h1/h2/h3)
        assert_eq!(p.holdings.len(), 3);
        let target = p.holdings[1].id.clone();
        assert!(p.remove_holding(&target));
        assert_eq!(p.holdings.len(), 2);
        assert!(p.holdings.iter().all(|h| h.id != target));
        // Remaining symbols still present
        assert!(p.holdings.iter().any(|h| h.symbol == "AAPL"));
        assert!(p.holdings.iter().any(|h| h.symbol == "TLT"));
    }
}
