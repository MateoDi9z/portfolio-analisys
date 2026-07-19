use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use super::portfolio::{AssetClass, Portfolio};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HoldingWeight {
    pub holding_id: String,
    pub symbol: String,
    pub name: String,
    pub asset_class: AssetClass,
    pub market_value: f64,
    /// Weight as fraction of total portfolio value (0..1).
    pub weight: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClassWeight {
    pub asset_class: AssetClass,
    pub market_value: f64,
    /// Weight as fraction of total portfolio value (0..1).
    pub weight: f64,
}

/// Quantitative exposure summary for a portfolio.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExposureReport {
    pub portfolio_id: String,
    pub portfolio_name: String,
    pub total_value: f64,
    pub holdings_value: f64,
    pub cash: f64,
    /// Cash as fraction of total (residual).
    pub cash_weight: f64,
    pub holdings: Vec<HoldingWeight>,
    pub by_class: Vec<ClassWeight>,
    /// Herfindahl–Hirschman Index on holding weights (incl. cash as one bucket).
    pub hhi: f64,
    /// Sum of top-N holding weights (ex-cash), N default 3.
    pub top_n_concentration: f64,
    pub top_n: usize,
    /// Sum of all weights (holdings + cash); should be ~1.0.
    pub weight_total: f64,
}

/// Compute exposure metrics for a portfolio.
/// Weights reconcile to ~100% of total value, with cash as residual.
pub fn compute_exposure(portfolio: &Portfolio, top_n: usize) -> ExposureReport {
    let total = portfolio.total_value();
    let holdings_value = portfolio.holdings_value();
    let cash = portfolio.cash.max(0.0);

    let mut holdings: Vec<HoldingWeight> = portfolio
        .holdings
        .iter()
        .map(|h| {
            let mv = h.market_value();
            HoldingWeight {
                holding_id: h.id.clone(),
                symbol: h.symbol.clone(),
                name: h.name.clone(),
                asset_class: h.asset_class,
                market_value: mv,
                weight: if total > 0.0 { mv / total } else { 0.0 },
            }
        })
        .collect();

    // Sort by weight descending for concentration analysis.
    holdings.sort_by(|a, b| b.weight.partial_cmp(&a.weight).unwrap_or(std::cmp::Ordering::Equal));

    let cash_weight = if total > 0.0 { cash / total } else { 0.0 };

    let mut class_map: BTreeMap<AssetClass, f64> = BTreeMap::new();
    for h in &holdings {
        *class_map.entry(h.asset_class).or_insert(0.0) += h.market_value;
    }
    if cash > 0.0 {
        *class_map.entry(AssetClass::Cash).or_insert(0.0) += cash;
    }

    let mut by_class: Vec<ClassWeight> = class_map
        .into_iter()
        .map(|(asset_class, market_value)| ClassWeight {
            asset_class,
            market_value,
            weight: if total > 0.0 {
                market_value / total
            } else {
                0.0
            },
        })
        .collect();
    by_class.sort_by(|a, b| b.weight.partial_cmp(&a.weight).unwrap_or(std::cmp::Ordering::Equal));

    // HHI including cash residual as one position.
    let mut hhi = holdings.iter().map(|h| h.weight * h.weight).sum::<f64>();
    hhi += cash_weight * cash_weight;

    let n = top_n.max(1);
    let top_n_concentration: f64 = holdings.iter().take(n).map(|h| h.weight).sum();

    let weight_total: f64 = holdings.iter().map(|h| h.weight).sum::<f64>() + cash_weight;

    ExposureReport {
        portfolio_id: portfolio.id.clone(),
        portfolio_name: portfolio.name.clone(),
        total_value: total,
        holdings_value,
        cash,
        cash_weight,
        holdings,
        by_class,
        hhi,
        top_n_concentration,
        top_n: n,
        weight_total,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::portfolio::{AssetClass, Holding, Portfolio};

    fn mixed() -> Portfolio {
        Portfolio {
            id: "mix".into(),
            name: "Quant Mix".into(),
            description: String::new(),
            holdings: vec![
                Holding {
                    id: "eq".into(),
                    symbol: "SPY".into(),
                    name: "S&P 500".into(),
                    asset_class: AssetClass::Equity,
                    quantity: 50.0,
                    price: 400.0, // 20_000
                    currency: "USD".into(),
                    polygon_ticker: None,
                    price_updated_at: None,
                    day_change_pct: None,
                },
                Holding {
                    id: "cr".into(),
                    symbol: "ETH".into(),
                    name: "Ethereum".into(),
                    asset_class: AssetClass::Crypto,
                    quantity: 5.0,
                    price: 2_000.0, // 10_000
                    currency: "USD".into(),
                    polygon_ticker: None,
                    price_updated_at: None,
                    day_change_pct: None,
                },
                Holding {
                    id: "bd".into(),
                    symbol: "BND".into(),
                    name: "Bond ETF".into(),
                    asset_class: AssetClass::Bond,
                    quantity: 100.0,
                    price: 70.0, // 7_000
                    currency: "USD".into(),
                    polygon_ticker: None,
                    price_updated_at: None,
                    day_change_pct: None,
                },
            ],
            cash: 3_000.0,
            currency: "USD".into(),
            created_at: "0".into(),
            updated_at: "0".into(),
        }
    }

    #[test]
    fn weights_sum_to_one_with_cash_residual() {
        let report = compute_exposure(&mixed(), 3);
        // Total = 20000+10000+7000+3000 = 40000
        assert!((report.total_value - 40_000.0).abs() < 1e-6);
        assert!((report.weight_total - 1.0).abs() < 1e-9);
        assert!((report.cash_weight - 0.075).abs() < 1e-9);

        let spy = report
            .holdings
            .iter()
            .find(|h| h.symbol == "SPY")
            .expect("SPY");
        assert!((spy.weight - 0.5).abs() < 1e-9);
    }

    #[test]
    fn class_weights_and_hhi() {
        let report = compute_exposure(&mixed(), 2);
        let equity = report
            .by_class
            .iter()
            .find(|c| c.asset_class == AssetClass::Equity)
            .expect("equity class");
        assert!((equity.weight - 0.5).abs() < 1e-9);

        // HHI = 0.5^2 + 0.25^2 + 0.175^2 + 0.075^2
        let expected_hhi = 0.5_f64.powi(2)
            + 0.25_f64.powi(2)
            + 0.175_f64.powi(2)
            + 0.075_f64.powi(2);
        assert!((report.hhi - expected_hhi).abs() < 1e-9);

        // Top 2 holdings: SPY 50% + ETH 25% = 75%
        assert!((report.top_n_concentration - 0.75).abs() < 1e-9);
        assert_eq!(report.top_n, 2);
    }

    #[test]
    fn empty_portfolio_safe() {
        let p = Portfolio {
            id: "empty".into(),
            name: "Empty".into(),
            description: String::new(),
            holdings: vec![],
            cash: 0.0,
            currency: "USD".into(),
            created_at: "0".into(),
            updated_at: "0".into(),
        };
        let report = compute_exposure(&p, 3);
        assert_eq!(report.total_value, 0.0);
        assert_eq!(report.weight_total, 0.0);
        assert_eq!(report.hhi, 0.0);
    }
}
