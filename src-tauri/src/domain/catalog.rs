//! Predefined tradable assets for the portfolio picker (Polygon-backed).

use serde::{Deserialize, Serialize};

use super::portfolio::AssetClass;

/// UI / filter category for the asset browser.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CatalogCategory {
    Stocks,
    Crypto,
    Rwa,
    Bonds,
    Commodities,
    Etfs,
}

impl CatalogCategory {
    pub fn as_str(self) -> &'static str {
        match self {
            CatalogCategory::Stocks => "stocks",
            CatalogCategory::Crypto => "crypto",
            CatalogCategory::Rwa => "rwa",
            CatalogCategory::Bonds => "bonds",
            CatalogCategory::Commodities => "commodities",
            CatalogCategory::Etfs => "etfs",
        }
    }

    pub fn label_es(self) -> &'static str {
        match self {
            CatalogCategory::Stocks => "Stocks US",
            CatalogCategory::Crypto => "Crypto",
            CatalogCategory::Rwa => "RWA",
            CatalogCategory::Bonds => "Bonos / FI",
            CatalogCategory::Commodities => "Commodities",
            CatalogCategory::Etfs => "ETFs índice",
        }
    }

    pub fn from_str_loose(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "stocks" | "stock" | "equity" | "equities" | "acciones" => Some(Self::Stocks),
            "crypto" | "cryptocurrency" => Some(Self::Crypto),
            "rwa" | "real_world" | "reit" => Some(Self::Rwa),
            "bonds" | "bond" | "bonos" | "fixed_income" => Some(Self::Bonds),
            "commodities" | "commodity" => Some(Self::Commodities),
            "etfs" | "etf" | "index" => Some(Self::Etfs),
            _ => None,
        }
    }

}

/// A catalog entry the user can add to a portfolio.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CatalogAsset {
    /// Stable id (usually same as display symbol).
    pub id: String,
    /// Display symbol (BTC, AAPL, VNQ…).
    pub symbol: String,
    pub name: String,
    pub category: CatalogCategory,
    pub asset_class: AssetClass,
    /// Ticker as used by Polygon.io (`X:BTCUSD` for crypto).
    pub polygon_ticker: String,
    pub currency: String,
    /// Optional default seed price when offline / no API key.
    pub seed_price: f64,
    pub exchange_hint: String,
}

/// Full built-in universe for the picker.
pub fn builtin_catalog() -> Vec<CatalogAsset> {
    let mut assets = Vec::new();

    // ── US Stocks ──────────────────────────────────────────────────────────
    for (sym, name, px) in [
        ("AAPL", "Apple Inc.", 190.0),
        ("MSFT", "Microsoft Corp.", 420.0),
        ("GOOGL", "Alphabet Inc. Class A", 165.0),
        ("AMZN", "Amazon.com Inc.", 185.0),
        ("NVDA", "NVIDIA Corp.", 110.0),
        ("META", "Meta Platforms Inc.", 500.0),
        ("TSLA", "Tesla Inc.", 250.0),
        ("JPM", "JPMorgan Chase & Co.", 200.0),
        ("V", "Visa Inc.", 280.0),
        ("JNJ", "Johnson & Johnson", 155.0),
        ("UNH", "UnitedHealth Group", 520.0),
        ("XOM", "Exxon Mobil Corp.", 110.0),
        ("PG", "Procter & Gamble", 165.0),
        ("HD", "Home Depot Inc.", 360.0),
        ("COST", "Costco Wholesale", 780.0),
        ("AVGO", "Broadcom Inc.", 160.0),
        ("AMD", "Advanced Micro Devices", 160.0),
        ("NFLX", "Netflix Inc.", 650.0),
        ("CRM", "Salesforce Inc.", 280.0),
        ("ORCL", "Oracle Corp.", 140.0),
        // Popular / LatAm / fintech often searched by name
        ("NU", "Nu Holdings Ltd. (Nubank)", 12.0),
        ("MELI", "MercadoLibre Inc.", 1800.0),
        ("SQ", "Block Inc.", 70.0),
        ("COIN", "Coinbase Global Inc.", 220.0),
        ("HOOD", "Robinhood Markets Inc.", 25.0),
        ("UBER", "Uber Technologies Inc.", 70.0),
        ("ABNB", "Airbnb Inc.", 140.0),
        ("SHOP", "Shopify Inc.", 80.0),
        ("BABA", "Alibaba Group Holding", 90.0),
        ("NIO", "NIO Inc.", 5.0),
        ("PLTR", "Palantir Technologies", 30.0),
        ("SOFI", "SoFi Technologies Inc.", 12.0),
        ("RIVN", "Rivian Automotive Inc.", 12.0),
        ("DIS", "The Walt Disney Company", 100.0),
        ("BA", "Boeing Co.", 180.0),
        ("NKE", "Nike Inc.", 90.0),
        ("SBUX", "Starbucks Corp.", 90.0),
        ("INTC", "Intel Corp.", 30.0),
        ("PFE", "Pfizer Inc.", 28.0),
        ("KO", "Coca-Cola Co.", 62.0),
        // Gaming / retail often searched
        ("TTWO", "Take-Two Interactive Software", 160.0),
        ("GME", "GameStop Corp.", 25.0),
        ("EA", "Electronic Arts Inc.", 140.0),
        ("RBLX", "Roblox Corp.", 45.0),
        ("U", "Unity Software Inc.", 20.0),
        ("AMC", "AMC Entertainment Holdings", 5.0),
        ("MSCI", "MSCI Inc.", 550.0),
        ("PYPL", "PayPal Holdings Inc.", 70.0),
        ("ADBE", "Adobe Inc.", 500.0),
        ("CSCO", "Cisco Systems Inc.", 50.0),
        ("IBM", "International Business Machines", 180.0),
        ("GE", "GE Aerospace", 170.0),
        ("F", "Ford Motor Co.", 12.0),
        ("GM", "General Motors Co.", 45.0),
    ] {
        assets.push(stock(sym, name, px));
    }

    // ── Index / sector ETFs ────────────────────────────────────────────────
    for (sym, name, px) in [
        ("SPY", "SPDR S&P 500 ETF", 520.0),
        ("QQQ", "Invesco QQQ Trust", 450.0),
        ("IWM", "iShares Russell 2000", 200.0),
        ("DIA", "SPDR Dow Jones Industrial", 390.0),
        ("VTI", "Vanguard Total Stock Market", 260.0),
        ("VOO", "Vanguard S&P 500 ETF", 480.0),
        ("EFA", "iShares MSCI EAFE", 80.0),
        ("EEM", "iShares MSCI Emerging Markets", 42.0),
        ("XLK", "Technology Select Sector SPDR", 210.0),
        ("XLF", "Financial Select Sector SPDR", 42.0),
    ] {
        assets.push(etf(sym, name, px));
    }

    // ── Crypto (Polygon global crypto tickers) ─────────────────────────────
    for (sym, poly, name, px) in [
        ("BTC", "X:BTCUSD", "Bitcoin", 65_000.0),
        ("ETH", "X:ETHUSD", "Ethereum", 3_200.0),
        ("SOL", "X:SOLUSD", "Solana", 150.0),
        ("XRP", "X:XRPUSD", "XRP", 0.60),
        ("ADA", "X:ADAUSD", "Cardano", 0.45),
        ("AVAX", "X:AVAXUSD", "Avalanche", 35.0),
        ("DOGE", "X:DOGEUSD", "Dogecoin", 0.15),
        ("DOT", "X:DOTUSD", "Polkadot", 7.0),
        ("LINK", "X:LINKUSD", "Chainlink", 14.0),
        ("MATIC", "X:MATICUSD", "Polygon (MATIC)", 0.70),
        ("LTC", "X:LTCUSD", "Litecoin", 85.0),
        ("BCH", "X:BCHUSD", "Bitcoin Cash", 400.0),
    ] {
        assets.push(crypto(sym, poly, name, px));
    }

    // ── RWA: REITs & real-asset proxies ────────────────────────────────────
    for (sym, name, px) in [
        ("VNQ", "Vanguard Real Estate ETF", 85.0),
        ("IYR", "iShares U.S. Real Estate ETF", 90.0),
        ("SCHH", "Schwab U.S. REIT ETF", 20.0),
        ("O", "Realty Income Corp.", 55.0),
        ("AMT", "American Tower Corp.", 195.0),
        ("PLD", "Prologis Inc.", 120.0),
        ("SPG", "Simon Property Group", 150.0),
        ("EQIX", "Equinix Inc.", 800.0),
    ] {
        assets.push(rwa(sym, name, px));
    }

    // ── Bonds / fixed income ───────────────────────────────────────────────
    for (sym, name, px) in [
        ("BND", "Vanguard Total Bond Market", 72.0),
        ("AGG", "iShares Core U.S. Aggregate Bond", 98.0),
        ("TLT", "iShares 20+ Year Treasury Bond", 92.0),
        ("IEF", "iShares 7-10 Year Treasury Bond", 95.0),
        ("SHY", "iShares 1-3 Year Treasury Bond", 82.0),
        ("LQD", "iShares iBoxx $ Inv Grade Corp Bond", 108.0),
        ("HYG", "iShares iBoxx $ High Yield Corp Bond", 77.0),
        ("TIP", "iShares TIPS Bond ETF", 107.0),
    ] {
        assets.push(bond(sym, name, px));
    }

    // ── Commodities ────────────────────────────────────────────────────────
    for (sym, name, px) in [
        ("GLD", "SPDR Gold Shares", 210.0),
        ("IAU", "iShares Gold Trust", 42.0),
        ("SLV", "iShares Silver Trust", 25.0),
        ("USO", "United States Oil Fund", 75.0),
        ("UNG", "United States Natural Gas Fund", 15.0),
        ("DBA", "Invesco DB Agriculture Fund", 25.0),
        ("PDBC", "Invesco Optimum Yield Diversified Commodity", 14.0),
        ("CPER", "United States Copper Index Fund", 28.0),
    ] {
        assets.push(commodity(sym, name, px));
    }

    assets
}

fn stock(sym: &str, name: &str, seed: f64) -> CatalogAsset {
    CatalogAsset {
        id: sym.to_string(),
        symbol: sym.to_string(),
        name: name.to_string(),
        category: CatalogCategory::Stocks,
        asset_class: AssetClass::Equity,
        polygon_ticker: sym.to_string(),
        currency: "USD".into(),
        seed_price: seed,
        exchange_hint: "US".into(),
    }
}

fn etf(sym: &str, name: &str, seed: f64) -> CatalogAsset {
    CatalogAsset {
        id: sym.to_string(),
        symbol: sym.to_string(),
        name: name.to_string(),
        category: CatalogCategory::Etfs,
        asset_class: AssetClass::Equity,
        polygon_ticker: sym.to_string(),
        currency: "USD".into(),
        seed_price: seed,
        exchange_hint: "US".into(),
    }
}

fn crypto(sym: &str, poly: &str, name: &str, seed: f64) -> CatalogAsset {
    CatalogAsset {
        id: sym.to_string(),
        symbol: sym.to_string(),
        name: name.to_string(),
        category: CatalogCategory::Crypto,
        asset_class: AssetClass::Crypto,
        polygon_ticker: poly.to_string(),
        currency: "USD".into(),
        seed_price: seed,
        exchange_hint: "GLOBAL".into(),
    }
}

fn rwa(sym: &str, name: &str, seed: f64) -> CatalogAsset {
    CatalogAsset {
        id: sym.to_string(),
        symbol: sym.to_string(),
        name: name.to_string(),
        category: CatalogCategory::Rwa,
        asset_class: AssetClass::Rwa,
        polygon_ticker: sym.to_string(),
        currency: "USD".into(),
        seed_price: seed,
        exchange_hint: "US".into(),
    }
}

fn bond(sym: &str, name: &str, seed: f64) -> CatalogAsset {
    CatalogAsset {
        id: sym.to_string(),
        symbol: sym.to_string(),
        name: name.to_string(),
        category: CatalogCategory::Bonds,
        asset_class: AssetClass::Bond,
        polygon_ticker: sym.to_string(),
        currency: "USD".into(),
        seed_price: seed,
        exchange_hint: "US".into(),
    }
}

fn commodity(sym: &str, name: &str, seed: f64) -> CatalogAsset {
    CatalogAsset {
        id: sym.to_string(),
        symbol: sym.to_string(),
        name: name.to_string(),
        category: CatalogCategory::Commodities,
        asset_class: AssetClass::Commodity,
        polygon_ticker: sym.to_string(),
        currency: "USD".into(),
        seed_price: seed,
        exchange_hint: "US".into(),
    }
}

pub fn find_by_symbol(symbol: &str) -> Option<CatalogAsset> {
    let s = symbol.trim().to_ascii_uppercase();
    builtin_catalog().into_iter().find(|a| {
        a.symbol.eq_ignore_ascii_case(&s) || a.polygon_ticker.eq_ignore_ascii_case(symbol.trim())
    })
}

pub fn filter_catalog(category: Option<&str>, query: Option<&str>) -> Vec<CatalogAsset> {
    let cat = category.and_then(CatalogCategory::from_str_loose);
    let q = query
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());
    let mut list: Vec<(i32, CatalogAsset)> = builtin_catalog()
        .into_iter()
        .filter(|a| cat.map(|c| a.category == c).unwrap_or(true))
        .filter_map(|a| {
            let Some(qq) = q.as_ref() else {
                return Some((0, a));
            };
            let score = search_score(&a, qq)?;
            Some((score, a))
        })
        .collect();
    // Higher score first when searching
    if q.is_some() {
        list.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.symbol.cmp(&b.1.symbol)));
    } else {
        list.sort_by(|a, b| a.1.symbol.cmp(&b.1.symbol));
    }
    list.into_iter().map(|(_, a)| a).collect()
}

/// Aliases / common names → helps “nu bank”, “nubank”, “google”, etc.
fn query_aliases(q: &str) -> Vec<String> {
    let q = q.trim().to_ascii_lowercase();
    let mut out = vec![q.clone()];
    // normalize spaces
    let compact = q.replace(' ', "");
    if compact != q {
        out.push(compact.clone());
    }
    let extras: &[(&str, &[&str])] = &[
        ("nu", &["nubank", "nu bank", "nu holdings"]),
        ("nubank", &["nu", "nu bank", "nu holdings"]),
        ("nu bank", &["nu", "nubank", "nu holdings"]),
        ("google", &["googl", "alphabet"]),
        ("alphabet", &["googl", "google"]),
        ("facebook", &["meta"]),
        ("meta", &["facebook"]),
        ("amazon", &["amzn"]),
        ("tesla", &["tsla"]),
        ("nvidia", &["nvda"]),
        ("microsoft", &["msft"]),
        ("apple", &["aapl"]),
        ("bitcoin", &["btc", "x:btcusd"]),
        ("ethereum", &["eth", "x:ethusd"]),
        ("mercado libre", &["meli", "mercadolibre"]),
        ("mercadolibre", &["meli"]),
        ("coinbase", &["coin"]),
        ("robinhood", &["hood"]),
    ];
    for (key, aliases) in extras {
        if q == *key || compact == key.replace(' ', "") {
            for a in *aliases {
                out.push((*a).to_string());
            }
        }
        // also if query contains key
        if q.contains(key) {
            for a in *aliases {
                out.push((*a).to_string());
            }
            out.push((*key).to_string());
        }
    }
    out.sort();
    out.dedup();
    out
}

/// Ranking: exact symbol > alias hit > prefix > substring in name.
fn search_score(a: &CatalogAsset, q: &str) -> Option<i32> {
    let terms = query_aliases(q);
    let sym = a.symbol.to_ascii_lowercase();
    let name = a.name.to_ascii_lowercase();
    let poly = a.polygon_ticker.to_ascii_lowercase();
    let mut best: Option<i32> = None;
    for t in &terms {
        let score = if sym == *t || poly == *t {
            1000
        } else if sym.starts_with(t) || poly.starts_with(t) {
            800
        } else if name.starts_with(t) {
            700
        } else if name.contains(t) || sym.contains(t) || poly.contains(t) {
            500
        } else {
            continue;
        };
        best = Some(best.map_or(score, |b| b.max(score)));
    }
    best
}

#[cfg(test)]
mod search_tests {
    use super::*;

    #[test]
    fn finds_nubank_by_common_names() {
        for q in ["nu", "nubank", "nu bank", "Nu Bank"] {
            let hits = filter_catalog(None, Some(q));
            assert!(
                hits.iter().any(|a| a.symbol == "NU"),
                "expected NU for query {q:?}, got {:?}",
                hits.iter().map(|a| &a.symbol).collect::<Vec<_>>()
            );
        }
    }

    #[test]
    fn finds_ttwo_and_gme() {
        for q in ["TTWO", "ttwo", "GME", "gme", "take-two", "gamestop"] {
            let hits = filter_catalog(None, Some(q));
            let ok = hits.iter().any(|a| a.symbol == "TTWO" || a.symbol == "GME")
                || (q.eq_ignore_ascii_case("ttwo") && hits.iter().any(|a| a.symbol == "TTWO"))
                || (q.eq_ignore_ascii_case("gme") && hits.iter().any(|a| a.symbol == "GME"))
                || (q.contains("take") && hits.iter().any(|a| a.symbol == "TTWO"))
                || (q.contains("game") && hits.iter().any(|a| a.symbol == "GME"));
            assert!(
                ok,
                "expected TTWO/GME for {q:?}, got {:?}",
                hits.iter().map(|a| &a.symbol).collect::<Vec<_>>()
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_covers_major_classes() {
        let all = builtin_catalog();
        assert!(all.len() >= 50);
        assert!(all.iter().any(|a| a.category == CatalogCategory::Stocks));
        assert!(all.iter().any(|a| a.category == CatalogCategory::Crypto));
        assert!(all.iter().any(|a| a.category == CatalogCategory::Rwa));
        assert!(all.iter().any(|a| a.category == CatalogCategory::Bonds));
        assert!(all.iter().any(|a| a.category == CatalogCategory::Commodities));
        let btc = find_by_symbol("BTC").expect("btc");
        assert_eq!(btc.polygon_ticker, "X:BTCUSD");
    }

    #[test]
    fn filter_by_category_and_query() {
        let crypto = filter_catalog(Some("crypto"), None);
        assert!(crypto.iter().all(|a| a.category == CatalogCategory::Crypto));
        let apple = filter_catalog(None, Some("apple"));
        assert!(apple.iter().any(|a| a.symbol == "AAPL"));
    }
}
