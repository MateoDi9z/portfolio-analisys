//! High-level market service: quotes cache, history, portfolio refresh.

use std::collections::{BTreeMap, HashMap};
use std::sync::Mutex;

use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::domain::catalog::{self, CatalogAsset};
use crate::domain::history::{
    compose_portfolio_history, normalize_bars_to_days, path_stats, synthetic_bars, PathStats,
    PortfolioHistory, PriceBar, SeriesPoint,
};
use crate::domain::greeks::{portfolio_greeks, report_for_asset, PortfolioGreeksReport};
use crate::domain::stats::{compute_analytics, PortfolioAnalytics};
use crate::domain::portfolio::Portfolio;
use crate::market::polygon::PolygonClient;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LiveQuote {
    pub ticker: String,
    pub symbol: String,
    pub price: f64,
    pub day_change_pct: Option<f64>,
    pub as_of: String,
    pub source: String,
    /// True when price came from seed/synthetic (no live API).
    pub is_stale_or_demo: bool,
}

pub type QuoteMap = HashMap<String, LiveQuote>;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TickerHistoryResult {
    pub ticker: String,
    pub symbol: String,
    pub bars: Vec<PriceBar>,
    pub points: Vec<SeriesPoint>,
    pub stats: PathStats,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PortfolioHistoryResult {
    pub history: PortfolioHistory,
    pub stats: PathStats,
    pub source: String,
    pub missing_tickers: Vec<String>,
    #[serde(default)]
    pub analytics: Option<PortfolioAnalytics>,
    /// Black–Scholes synthetic ATM greeks + equity delta.
    #[serde(default)]
    pub greeks: Option<PortfolioGreeksReport>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoadProgress {
    pub done: u32,
    pub total: u32,
    pub label: String,
    pub phase: String,
}

pub struct MarketService {
    api_key: Mutex<Option<String>>,
    /// Cache by polygon ticker.
    quotes: Mutex<QuoteMap>,
    /// Simple bar cache: key = "{ticker}|{days}"
    history_cache: Mutex<HashMap<String, (i64, Vec<PriceBar>)>>,
}

impl MarketService {
    pub fn new(api_key: Option<String>) -> Self {
        Self {
            api_key: Mutex::new(api_key.filter(|k| !k.trim().is_empty())),
            quotes: Mutex::new(HashMap::new()),
            history_cache: Mutex::new(HashMap::new()),
        }
    }

    pub fn set_api_key(&self, key: Option<String>) {
        let mut g = self.api_key.lock().unwrap();
        *g = key.filter(|k| !k.trim().is_empty());
    }

    pub fn api_key_set(&self) -> bool {
        self.api_key
            .lock()
            .ok()
            .and_then(|g| g.clone())
            .map(|k| !k.is_empty())
            .unwrap_or(false)
    }

    pub fn cached_quotes(&self) -> QuoteMap {
        self.quotes.lock().map(|g| g.clone()).unwrap_or_default()
    }

    fn client(&self) -> Result<PolygonClient, String> {
        let key = self
            .api_key
            .lock()
            .map_err(|_| "lock".to_string())?
            .clone()
            .ok_or_else(|| {
                "Falta POLYGON_API_KEY. Configurala en Ajustes o variable de entorno.".to_string()
            })?;
        PolygonClient::new(key)
    }

    fn seed_quote(asset: &CatalogAsset) -> LiveQuote {
        LiveQuote {
            ticker: asset.polygon_ticker.clone(),
            symbol: asset.symbol.clone(),
            price: asset.seed_price,
            day_change_pct: None,
            as_of: Utc::now().to_rfc3339(),
            source: "catalog_seed".into(),
            is_stale_or_demo: true,
        }
    }

    fn resolve_asset(ticker_or_symbol: &str) -> Option<CatalogAsset> {
        catalog::find_by_symbol(ticker_or_symbol).or_else(|| {
            // try polygon ticker match
            catalog::builtin_catalog()
                .into_iter()
                .find(|a| a.polygon_ticker.eq_ignore_ascii_case(ticker_or_symbol))
        })
    }

    /// Refresh quotes for a set of polygon tickers. Falls back to seed prices if no API key.
    pub async fn refresh_quotes(&self, tickers: &[String]) -> Result<QuoteMap, String> {
        let mut out = QuoteMap::new();
        if tickers.is_empty() {
            return Ok(out);
        }

        let client = match self.client() {
            Ok(c) => Some(c),
            Err(_) => None,
        };

        if let Some(client) = client {
            let results = client.quotes_many(tickers).await;
            for t in tickers {
                match results.get(t) {
                    Some(Ok(q)) => {
                        let symbol = Self::resolve_asset(t)
                            .map(|a| a.symbol)
                            .unwrap_or_else(|| t.clone());
                        out.insert(
                            t.clone(),
                            LiveQuote {
                                ticker: q.ticker.clone(),
                                symbol,
                                price: q.price,
                                day_change_pct: q.day_change_pct,
                                as_of: q.as_of.clone(),
                                source: q.source.clone(),
                                is_stale_or_demo: false,
                            },
                        );
                    }
                    Some(Err(e)) => {
                        // fallback seed
                        if let Some(asset) = Self::resolve_asset(t) {
                            let mut q = Self::seed_quote(&asset);
                            q.source = format!("seed_after_error:{e}");
                            out.insert(t.clone(), q);
                        }
                    }
                    None => {}
                }
            }
        } else {
            for t in tickers {
                if let Some(asset) = Self::resolve_asset(t) {
                    out.insert(t.clone(), Self::seed_quote(&asset));
                } else {
                    out.insert(
                        t.clone(),
                        LiveQuote {
                            ticker: t.clone(),
                            symbol: t.clone(),
                            price: 0.0,
                            day_change_pct: None,
                            as_of: Utc::now().to_rfc3339(),
                            source: "unknown_no_key".into(),
                            is_stale_or_demo: true,
                        },
                    );
                }
            }
        }

        if let Ok(mut cache) = self.quotes.lock() {
            for (k, v) in &out {
                cache.insert(k.clone(), v.clone());
            }
        }
        Ok(out)
    }

    pub async fn ticker_history(
        &self,
        ticker: &str,
        days: i64,
    ) -> Result<TickerHistoryResult, String> {
        let days = days.clamp(5, 3650);
        let asset = Self::resolve_asset(ticker);
        let symbol = asset
            .as_ref()
            .map(|a| a.symbol.clone())
            .unwrap_or_else(|| ticker.to_string());
        let poly = asset
            .as_ref()
            .map(|a| a.polygon_ticker.clone())
            .unwrap_or_else(|| ticker.to_string());

        let cache_key = format!("{poly}|{days}");
        if let Ok(cache) = self.history_cache.lock() {
            if let Some((ts, bars)) = cache.get(&cache_key) {
                // 5 min cache
                if Utc::now().timestamp() - ts < 300 && !bars.is_empty() {
                    return Ok(Self::history_result(&poly, &symbol, bars, "cache"));
                }
            }
        }

        let (bars, source) = match self.client() {
            Ok(client) => match client.daily_history(&poly, days).await {
                Ok(bars) if !bars.is_empty() => {
                    (normalize_bars_to_days(&bars), "polygon_aggs".to_string())
                }
                Ok(_) | Err(_) => {
                    let seed = asset.map(|a| a.seed_price).unwrap_or(100.0);
                    let seed_hash = poly.bytes().fold(0u64, |a, b| a.wrapping_mul(31).wrapping_add(b as u64));
                    (
                        synthetic_bars(seed, days as usize, seed_hash),
                        "synthetic_fallback".into(),
                    )
                }
            },
            Err(_) => {
                let seed = asset.map(|a| a.seed_price).unwrap_or(100.0);
                let seed_hash = poly.bytes().fold(0u64, |a, b| a.wrapping_mul(31).wrapping_add(b as u64));
                (
                    synthetic_bars(seed, days as usize, seed_hash),
                    "synthetic_no_key".into(),
                )
            }
        };

        if let Ok(mut cache) = self.history_cache.lock() {
            cache.insert(cache_key, (Utc::now().timestamp(), bars.clone()));
        }

        Ok(Self::history_result(&poly, &symbol, &bars, &source))
    }

    fn history_result(
        ticker: &str,
        symbol: &str,
        bars: &[PriceBar],
        source: &str,
    ) -> TickerHistoryResult {
        let bars = normalize_bars_to_days(bars);
        let points: Vec<SeriesPoint> = bars
            .iter()
            .map(|b| SeriesPoint {
                t: b.t,
                value: b.c,
            })
            .collect();
        let stats = path_stats(&points);
        TickerHistoryResult {
            ticker: ticker.to_string(),
            symbol: symbol.to_string(),
            bars,
            points,
            stats,
            source: source.to_string(),
        }
    }

    /// Portfolio historical value path; reports progress after each ticker fetch.
    pub async fn portfolio_history_with_progress<F>(
        &self,
        portfolio: &Portfolio,
        days: i64,
        mut on_progress: F,
    ) -> Result<PortfolioHistoryResult, String>
    where
        F: FnMut(LoadProgress),
    {
        let mut series: BTreeMap<String, Vec<PriceBar>> = BTreeMap::new();
        let mut holdings_qty: Vec<(String, f64)> = Vec::new();
        let mut missing = Vec::new();

        let total = portfolio.holdings.len().max(1) as u32;
        on_progress(LoadProgress {
            done: 0,
            total,
            label: "Iniciando…".into(),
            phase: "fetch".into(),
        });

        for (i, h) in portfolio.holdings.iter().enumerate() {
            let ticker = h.market_ticker().to_string();
            let display = h.symbol.clone();
            on_progress(LoadProgress {
                done: i as u32,
                total,
                label: format!("Histórico {display}…"),
                phase: "fetch".into(),
            });
            holdings_qty.push((ticker.clone(), h.quantity));
            match self.ticker_history(&ticker, days).await {
                Ok(hist) => {
                    series.insert(ticker, hist.bars);
                }
                Err(_) => missing.push(ticker),
            }
            on_progress(LoadProgress {
                done: (i + 1) as u32,
                total,
                label: format!("Listo {display}"),
                phase: "fetch".into(),
            });
        }

        on_progress(LoadProgress {
            done: total,
            total,
            label: "Componiendo portfolio + stats…".into(),
            phase: "compose".into(),
        });

        let history =
            compose_portfolio_history(&portfolio.id, portfolio.cash, &holdings_qty, &series);
        let stats = path_stats(&history.points);

        let leg_series: Vec<(String, Vec<SeriesPoint>)> = history
            .legs
            .iter()
            .map(|(k, v)| {
                let label = portfolio
                    .holdings
                    .iter()
                    .find(|h| h.market_ticker() == k)
                    .map(|h| h.symbol.clone())
                    .unwrap_or_else(|| k.clone());
                (label, v.clone())
            })
            .collect();
        let analytics = compute_analytics(&history.points, &leg_series);

        // Greeks: use last spot + hist daily vol from leg stats
        let greeks_assets: Vec<_> = portfolio
            .holdings
            .iter()
            .map(|h| {
                let sym = h.symbol.clone();
                let vol_daily = analytics
                    .legs
                    .iter()
                    .find(|l| l.label == sym)
                    .map(|l| l.volatility_daily)
                    .unwrap_or(0.015);
                let spot = history
                    .legs
                    .get(h.market_ticker())
                    .and_then(|p| p.last().map(|x| x.value))
                    .filter(|v| *v > 0.0)
                    .unwrap_or(h.price);
                report_for_asset(&sym, spot, h.quantity, vol_daily, 0.25, 0.045)
            })
            .collect();
        let greeks = portfolio_greeks(greeks_assets, 0.25, 0.045);

        let source = if self.api_key_set() {
            "polygon+compose".into()
        } else {
            "synthetic+compose".into()
        };

        on_progress(LoadProgress {
            done: total,
            total,
            label: "Completo".into(),
            phase: "done".into(),
        });

        Ok(PortfolioHistoryResult {
            history,
            stats,
            source,
            missing_tickers: missing,
            analytics: Some(analytics),
            greeks: Some(greeks),
        })
    }

    /// Apply latest quotes onto portfolio holdings (mutates prices).
    pub fn apply_quotes_to_portfolio(portfolio: &mut Portfolio, quotes: &QuoteMap) -> usize {
        let mut n = 0;
        for h in &mut portfolio.holdings {
            let key = h.market_ticker().to_string();
            if let Some(q) = quotes.get(&key) {
                if q.price.is_finite() && q.price > 0.0 {
                    h.price = q.price;
                    h.price_updated_at = Some(q.as_of.clone());
                    h.day_change_pct = q.day_change_pct;
                    n += 1;
                }
            }
        }
        n
    }
}

/// Unified search hit for the asset picker (catalog + Polygon).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssetSearchHit {
    pub symbol: String,
    pub name: String,
    pub polygon_ticker: String,
    pub market: String,
    pub asset_class: String,
    pub source: String,
    pub seed_price: Option<f64>,
    pub primary_exchange: Option<String>,
    pub currency: String,
}

impl MarketService {
    /// Search assets by free text: local catalog first, then Polygon if API key set.
    /// Exact tickers (e.g. `TTWO`, `GME`) always get a hit even if missing from catalog.
    pub async fn search_assets(&self, query: &str, limit: usize) -> Result<Vec<AssetSearchHit>, String> {
        let q = query.trim();
        if q.is_empty() {
            return Ok(vec![]);
        }
        let limit = limit.clamp(1, 40);
        let mut hits: Vec<AssetSearchHit> = Vec::new();
        let mut seen = std::collections::HashSet::new();

        // 1) Catalog (instant, works offline)
        for a in catalog::filter_catalog(None, Some(q)).into_iter().take(limit) {
            if seen.insert(a.polygon_ticker.clone()) {
                hits.push(AssetSearchHit {
                    symbol: a.symbol,
                    name: a.name,
                    polygon_ticker: a.polygon_ticker,
                    market: if a.category == crate::domain::catalog::CatalogCategory::Crypto {
                        "crypto".into()
                    } else {
                        "stocks".into()
                    },
                    asset_class: a.asset_class.as_str().to_string(),
                    source: "catalog".into(),
                    seed_price: Some(a.seed_price),
                    primary_exchange: Some(a.exchange_hint),
                    currency: a.currency,
                });
            }
        }

        // 2) Exact symbol shape (TTWO, GME, BRK.B…): resolve via Polygon details and/or manual
        if looks_like_ticker(q) {
            let sym = normalize_ticker(q);
            if let Ok(client) = self.client() {
                if let Ok(r) = client.ticker_details(&sym).await {
                    let poly = r.ticker.clone();
                    if seen.insert(poly.clone()) {
                        let (symbol, asset_class, market_label) =
                            map_polygon_search(&r.ticker, &r.market, &r.type_);
                        // Prefer exact match at front
                        hits.insert(
                            0,
                            AssetSearchHit {
                                symbol,
                                name: r.name,
                                polygon_ticker: poly,
                                market: market_label,
                                asset_class,
                                source: "polygon".into(),
                                seed_price: None,
                                primary_exchange: r.primary_exchange,
                                currency: r.currency_name.to_ascii_uppercase(),
                            },
                        );
                    }
                }
            }
            // Offline / not in catalog: still offer add-as-ticker so the user can always enter any symbol
            if !seen.contains(&sym) {
                seen.insert(sym.clone());
                hits.insert(
                    0,
                    AssetSearchHit {
                        symbol: sym.clone(),
                        name: format!("{sym} (ticker manual — editá precio si hace falta)"),
                        polygon_ticker: sym,
                        market: "stocks".into(),
                        asset_class: "equity".into(),
                        source: "manual".into(),
                        seed_price: Some(1.0),
                        primary_exchange: Some("US".into()),
                        currency: "USD".into(),
                    },
                );
            }
        }

        // 3) Polygon free-text search (broader universe by name)
        if let Ok(client) = self.client() {
            let markets = if q.to_ascii_lowercase().contains("btc")
                || q.to_ascii_lowercase().contains("eth")
                || q.to_ascii_lowercase().contains("crypto")
            {
                vec![Some("stocks"), Some("crypto")]
            } else {
                vec![Some("stocks"), None]
            };

            for market in markets {
                match client.search_tickers(q, market, 25).await {
                    Ok(rows) => {
                        for r in rows {
                            let poly = r.ticker.clone();
                            if !seen.insert(poly.clone()) {
                                continue;
                            }
                            let (symbol, asset_class, market_label) =
                                map_polygon_search(&r.ticker, &r.market, &r.type_);
                            hits.push(AssetSearchHit {
                                symbol,
                                name: r.name,
                                polygon_ticker: poly,
                                market: market_label,
                                asset_class,
                                source: "polygon".into(),
                                seed_price: None,
                                primary_exchange: r.primary_exchange,
                                currency: r.currency_name.to_ascii_uppercase(),
                            });
                            if hits.len() >= limit {
                                break;
                            }
                        }
                    }
                    Err(_) => continue,
                }
                if hits.len() >= limit {
                    break;
                }
            }
        }

        hits.truncate(limit);
        Ok(hits)
    }

    /// Resolve a quote for an arbitrary ticker (catalog seed if offline).
    pub async fn resolve_price(&self, polygon_ticker: &str, seed: Option<f64>) -> f64 {
        if let Ok(client) = self.client() {
            if let Ok(q) = client.quote(polygon_ticker).await {
                if q.price.is_finite() && q.price > 0.0 {
                    return q.price;
                }
            }
        }
        if let Some(a) = Self::resolve_asset(polygon_ticker) {
            return a.seed_price;
        }
        seed.unwrap_or(0.0)
    }
}

/// True for queries that look like a ticker symbol (AAPL, TTWO, BRK.B, GME).
fn looks_like_ticker(q: &str) -> bool {
    let q = q.trim();
    if q.len() < 1 || q.len() > 8 {
        return false;
    }
    // letters, digits, dot, hyphen, colon (crypto X:BTCUSD)
    q.chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == ':')
        && q.chars().any(|c| c.is_ascii_alphabetic())
        && !q.contains(' ')
}

fn normalize_ticker(q: &str) -> String {
    let t = q.trim().to_ascii_uppercase();
    // Keep crypto form if already prefixed
    t
}

fn map_polygon_search(ticker: &str, market: &str, type_: &str) -> (String, String, String) {
    let market_l = market.to_ascii_lowercase();
    if market_l.contains("crypto") || ticker.contains(':') {
        let sym = ticker
            .strip_prefix("X:")
            .unwrap_or(ticker)
            .trim_end_matches("USD")
            .to_string();
        return (sym, "crypto".into(), "crypto".into());
    }
    let class = match type_.to_ascii_lowercase().as_str() {
        "etf" | "ets" => "equity",
        "cs" | "adrc" | "adp" | "adr" => "equity",
        _ if market_l.contains("otc") => "equity",
        _ => "equity",
    };
    (ticker.to_ascii_uppercase(), class.into(), "stocks".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::portfolio::{AssetClass, Holding, Portfolio};

    #[tokio::test]
    async fn offline_quotes_use_seed() {
        let svc = MarketService::new(None);
        let q = svc
            .refresh_quotes(&["AAPL".into(), "X:BTCUSD".into()])
            .await
            .unwrap();
        assert!(q.get("AAPL").unwrap().is_stale_or_demo);
        assert!(q.get("AAPL").unwrap().price > 0.0);
        assert!(q.get("X:BTCUSD").unwrap().price > 0.0);
    }

    #[tokio::test]
    async fn search_exact_tickers_offline() {
        let svc = MarketService::new(None);
        let ttwo = svc.search_assets("TTWO", 10).await.unwrap();
        assert!(
            ttwo.iter().any(|h| h.symbol == "TTWO"),
            "TTWO missing: {:?}",
            ttwo.iter().map(|h| &h.symbol).collect::<Vec<_>>()
        );
        let gme = svc.search_assets("GME", 10).await.unwrap();
        assert!(gme.iter().any(|h| h.symbol == "GME"));
        // Arbitrary ticker not in catalog still appears as manual
        let zzzz = svc.search_assets("ZZZZ", 5).await.unwrap();
        assert!(zzzz.iter().any(|h| h.symbol == "ZZZZ" && h.source == "manual"));
    }

    #[tokio::test]
    async fn portfolio_history_offline() {
        let svc = MarketService::new(None);
        let p = Portfolio {
            id: "ph".into(),
            name: "T".into(),
            description: String::new(),
            holdings: vec![
                Holding {
                    id: "1".into(),
                    symbol: "AAPL".into(),
                    name: "Apple".into(),
                    asset_class: AssetClass::Equity,
                    quantity: 10.0,
                    price: 100.0,
                    currency: "USD".into(),
                    polygon_ticker: Some("AAPL".into()),
                    price_updated_at: None,
                    day_change_pct: None,
                },
                Holding {
                    id: "2".into(),
                    symbol: "BTC".into(),
                    name: "Bitcoin".into(),
                    asset_class: AssetClass::Crypto,
                    quantity: 0.1,
                    price: 50_000.0,
                    currency: "USD".into(),
                    polygon_ticker: Some("X:BTCUSD".into()),
                    price_updated_at: None,
                    day_change_pct: None,
                },
            ],
            cash: 500.0,
            currency: "USD".into(),
            created_at: "0".into(),
            updated_at: "0".into(),
        };
        let hist = svc
            .portfolio_history_with_progress(&p, 30, |_| {})
            .await
            .unwrap();
        assert!(hist.history.points.len() >= 20);
        assert!(hist.stats.n_points >= 20);
        assert!(hist.stats.end_value > 0.0);
        assert!(hist.analytics.is_some());
    }
}
