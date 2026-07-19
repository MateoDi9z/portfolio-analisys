//! Polygon.io REST client (api.polygon.io) for stocks + crypto.

use std::collections::HashMap;

use chrono::{Duration, Utc};
use serde::Deserialize;

use crate::domain::history::PriceBar;

const BASE: &str = "https://api.polygon.io";

#[derive(Clone)]
pub struct PolygonClient {
    api_key: String,
    http: reqwest::Client,
}

#[derive(Debug, Clone)]
pub struct SnapshotQuote {
    pub ticker: String,
    pub price: f64,
    pub day_change_pct: Option<f64>,
    pub as_of: String,
    pub source: String,
}

impl PolygonClient {
    pub fn new(api_key: impl Into<String>) -> Result<Self, String> {
        let http = reqwest::Client::builder()
            .user_agent("quantfolio-portfolio-manager/0.1")
            .timeout(std::time::Duration::from_secs(20))
            .build()
            .map_err(|e| e.to_string())?;
        Ok(Self {
            api_key: api_key.into(),
            http,
        })
    }

    /// Fetch aggregate bars. `timespan`: minute | hour | day | week | month
    pub async fn aggregates(
        &self,
        ticker: &str,
        multiplier: u32,
        timespan: &str,
        from: &str,
        to: &str,
        limit: u32,
    ) -> Result<Vec<PriceBar>, String> {
        let encoded = urlencoding::encode(ticker);
        let url = format!(
            "{BASE}/v2/aggs/ticker/{encoded}/range/{multiplier}/{timespan}/{from}/{to}"
        );
        let resp = self
            .http
            .get(&url)
            .query(&[
                ("adjusted", "true"),
                ("sort", "asc"),
                ("limit", &limit.to_string()),
                ("apiKey", &self.api_key),
            ])
            .send()
            .await
            .map_err(|e| format!("polygon aggs network: {e}"))?;

        let status = resp.status();
        let body = resp
            .text()
            .await
            .map_err(|e| format!("polygon aggs body: {e}"))?;
        if !status.is_success() {
            return Err(format!("polygon aggs HTTP {status}: {body}"));
        }

        let parsed: AggsResponse =
            serde_json::from_str(&body).map_err(|e| format!("polygon aggs json: {e} — {body}"))?;
        if let Some(status) = parsed.status.as_deref() {
            if status == "ERROR" || status == "NOT_AUTHORIZED" {
                return Err(format!(
                    "polygon aggs status={status}: {}",
                    parsed.error_message.unwrap_or_default()
                ));
            }
        }
        let bars = parsed
            .results
            .unwrap_or_default()
            .into_iter()
            .filter_map(|r| {
                Some(PriceBar {
                    t: r.t?,
                    o: r.o.unwrap_or(0.0),
                    h: r.h.unwrap_or(0.0),
                    l: r.l.unwrap_or(0.0),
                    c: r.c?,
                    v: r.v.unwrap_or(0.0),
                })
            })
            .collect();
        Ok(bars)
    }

    /// Convenience: last N calendar days of daily bars.
    pub async fn daily_history(&self, ticker: &str, days: i64) -> Result<Vec<PriceBar>, String> {
        let to = Utc::now().date_naive();
        let from = to - Duration::days(days.max(1));
        self.aggregates(
            ticker,
            1,
            "day",
            &from.format("%Y-%m-%d").to_string(),
            &to.format("%Y-%m-%d").to_string(),
            50_000,
        )
        .await
    }

    /// Previous day close as a simple last price fallback.
    pub async fn previous_close(&self, ticker: &str) -> Result<SnapshotQuote, String> {
        let encoded = urlencoding::encode(ticker);
        let url = format!("{BASE}/v2/aggs/ticker/{encoded}/prev");
        let resp = self
            .http
            .get(&url)
            .query(&[("adjusted", "true"), ("apiKey", self.api_key.as_str())])
            .send()
            .await
            .map_err(|e| format!("polygon prev network: {e}"))?;
        let status = resp.status();
        let body = resp.text().await.map_err(|e| e.to_string())?;
        if !status.is_success() {
            return Err(format!("polygon prev HTTP {status}: {body}"));
        }
        let parsed: AggsResponse =
            serde_json::from_str(&body).map_err(|e| format!("polygon prev json: {e}"))?;
        let r = parsed
            .results
            .and_then(|v| v.into_iter().next())
            .ok_or_else(|| "polygon prev: empty results".to_string())?;
        let price = r.c.ok_or_else(|| "polygon prev: no close".to_string())?;
        Ok(SnapshotQuote {
            ticker: ticker.to_string(),
            price,
            day_change_pct: None,
            as_of: Utc::now().to_rfc3339(),
            source: "polygon_prev".into(),
        })
    }

    /// Stock snapshot (US).
    pub async fn stock_snapshot(&self, ticker: &str) -> Result<SnapshotQuote, String> {
        let encoded = urlencoding::encode(ticker);
        let url = format!("{BASE}/v2/snapshot/locale/us/markets/stocks/tickers/{encoded}");
        let resp = self
            .http
            .get(&url)
            .query(&[("apiKey", self.api_key.as_str())])
            .send()
            .await
            .map_err(|e| format!("polygon stock snap network: {e}"))?;
        let status = resp.status();
        let body = resp.text().await.map_err(|e| e.to_string())?;
        if !status.is_success() {
            return Err(format!("polygon stock snap HTTP {status}: {body}"));
        }
        let parsed: StockSnapshotResponse =
            serde_json::from_str(&body).map_err(|e| format!("stock snap json: {e} — {body}"))?;
        let t = parsed
            .ticker
            .ok_or_else(|| "stock snap: missing ticker".to_string())?;
        let price = t
            .last_trade
            .as_ref()
            .and_then(|lt| lt.p)
            .or_else(|| t.day.as_ref().and_then(|d| d.c))
            .or_else(|| t.prev_day.as_ref().and_then(|d| d.c))
            .ok_or_else(|| "stock snap: no price field".to_string())?;
        let day_change_pct = t.todays_change_perc.or_else(|| {
            let day_c = t.day.as_ref().and_then(|d| d.c)?;
            let prev = t.prev_day.as_ref().and_then(|d| d.c)?;
            if prev.abs() > 1e-12 {
                Some((day_c / prev - 1.0) * 100.0)
            } else {
                None
            }
        });
        Ok(SnapshotQuote {
            ticker: ticker.to_string(),
            price,
            day_change_pct,
            as_of: Utc::now().to_rfc3339(),
            source: "polygon_stock_snapshot".into(),
        })
    }

    /// Crypto snapshot (global).
    pub async fn crypto_snapshot(&self, ticker: &str) -> Result<SnapshotQuote, String> {
        let encoded = urlencoding::encode(ticker);
        let url =
            format!("{BASE}/v2/snapshot/locale/global/markets/crypto/tickers/{encoded}");
        let resp = self
            .http
            .get(&url)
            .query(&[("apiKey", self.api_key.as_str())])
            .send()
            .await
            .map_err(|e| format!("polygon crypto snap network: {e}"))?;
        let status = resp.status();
        let body = resp.text().await.map_err(|e| e.to_string())?;
        if !status.is_success() {
            return Err(format!("polygon crypto snap HTTP {status}: {body}"));
        }
        let parsed: CryptoSnapshotResponse =
            serde_json::from_str(&body).map_err(|e| format!("crypto snap json: {e} — {body}"))?;
        let t = parsed
            .ticker
            .ok_or_else(|| "crypto snap: missing ticker".to_string())?;
        let price = t
            .last_trade
            .as_ref()
            .and_then(|lt| lt.p)
            .or_else(|| t.day.as_ref().and_then(|d| d.c))
            .or_else(|| t.prev_day.as_ref().and_then(|d| d.c))
            .ok_or_else(|| "crypto snap: no price".to_string())?;
        let day_change_pct = t.todays_change_perc;
        Ok(SnapshotQuote {
            ticker: ticker.to_string(),
            price,
            day_change_pct,
            as_of: Utc::now().to_rfc3339(),
            source: "polygon_crypto_snapshot".into(),
        })
    }

    /// Smart quote: crypto tickers (X: or contains :) use crypto path, else stock, with prev fallback.
    pub async fn quote(&self, ticker: &str) -> Result<SnapshotQuote, String> {
        let is_crypto = ticker.contains(':') || ticker.starts_with('X');
        let primary = if is_crypto {
            self.crypto_snapshot(ticker).await
        } else {
            self.stock_snapshot(ticker).await
        };
        match primary {
            Ok(q) => Ok(q),
            Err(e1) => match self.previous_close(ticker).await {
                Ok(q) => Ok(q),
                Err(e2) => Err(format!("quote failed for {ticker}: {e1} | fallback: {e2}")),
            },
        }
    }

    pub async fn quotes_many(&self, tickers: &[String]) -> HashMap<String, Result<SnapshotQuote, String>> {
        let mut out = HashMap::new();
        for t in tickers {
            // Sequential to stay kind to free-tier rate limits.
            out.insert(t.clone(), self.quote(t).await);
            tokio::time::sleep(std::time::Duration::from_millis(120)).await;
        }
        out
    }

    /// Exact ticker lookup: `GET /v3/reference/tickers/{ticker}`.
    pub async fn ticker_details(&self, ticker: &str) -> Result<TickerSearchHit, String> {
        let encoded = urlencoding::encode(ticker.trim());
        let url = format!("{BASE}/v3/reference/tickers/{encoded}");
        let resp = self
            .http
            .get(&url)
            .query(&[("apiKey", self.api_key.as_str())])
            .send()
            .await
            .map_err(|e| format!("polygon ticker details network: {e}"))?;
        let status = resp.status();
        let body = resp.text().await.map_err(|e| e.to_string())?;
        if !status.is_success() {
            return Err(format!("polygon ticker details HTTP {status}: {body}"));
        }
        let parsed: TickerDetailsResponse =
            serde_json::from_str(&body).map_err(|e| format!("polygon ticker details json: {e}"))?;
        let r = parsed
            .results
            .ok_or_else(|| format!("ticker no encontrado: {ticker}"))?;
        let t = r
            .ticker
            .clone()
            .unwrap_or_else(|| ticker.trim().to_ascii_uppercase());
        Ok(TickerSearchHit {
            ticker: t.clone(),
            name: r.name.unwrap_or_else(|| t.clone()),
            market: r.market.unwrap_or_else(|| "stocks".into()),
            primary_exchange: r.primary_exchange,
            currency_name: r.currency_name.unwrap_or_else(|| "usd".into()),
            type_: r.type_.unwrap_or_default(),
        })
    }

    /// Search tickers by name/symbol via Polygon reference API.
    /// Example: search="nu bank" → NU (Nu Holdings).
    pub async fn search_tickers(
        &self,
        query: &str,
        market: Option<&str>,
        limit: u32,
    ) -> Result<Vec<TickerSearchHit>, String> {
        let q = query.trim();
        if q.is_empty() {
            return Ok(vec![]);
        }
        let limit = limit.clamp(1, 50).to_string();
        let mut req = self
            .http
            .get(format!("{BASE}/v3/reference/tickers"))
            .query(&[
                ("search", q),
                ("active", "true"),
                ("order", "asc"),
                ("sort", "ticker"),
                ("limit", limit.as_str()),
                ("apiKey", self.api_key.as_str()),
            ]);
        if let Some(m) = market {
            req = req.query(&[("market", m)]);
        }
        let resp = req
            .send()
            .await
            .map_err(|e| format!("polygon search network: {e}"))?;
        let status = resp.status();
        let body = resp.text().await.map_err(|e| e.to_string())?;
        if !status.is_success() {
            return Err(format!("polygon search HTTP {status}: {body}"));
        }
        let parsed: TickerSearchResponse =
            serde_json::from_str(&body).map_err(|e| format!("polygon search json: {e}"))?;
        Ok(parsed
            .results
            .unwrap_or_default()
            .into_iter()
            .filter_map(|r| {
                let ticker = r.ticker?;
                Some(TickerSearchHit {
                    ticker: ticker.clone(),
                    name: r.name.unwrap_or_else(|| ticker.clone()),
                    market: r.market.unwrap_or_else(|| "stocks".into()),
                    primary_exchange: r.primary_exchange,
                    currency_name: r.currency_name.unwrap_or_else(|| "usd".into()),
                    type_: r.type_.unwrap_or_default(),
                })
            })
            .collect())
    }
}

#[derive(Debug, Clone)]
pub struct TickerSearchHit {
    pub ticker: String,
    pub name: String,
    pub market: String,
    pub primary_exchange: Option<String>,
    pub currency_name: String,
    pub type_: String,
}

// ── Wire types ───────────────────────────────────────────────────────────────

#[derive(Debug, Deserialize)]
struct AggsResponse {
    status: Option<String>,
    #[serde(default, rename = "error")]
    error_message: Option<String>,
    results: Option<Vec<AggBar>>,
}

#[derive(Debug, Deserialize)]
struct AggBar {
    t: Option<i64>,
    o: Option<f64>,
    h: Option<f64>,
    l: Option<f64>,
    c: Option<f64>,
    v: Option<f64>,
}

#[derive(Debug, Deserialize)]
struct StockSnapshotResponse {
    ticker: Option<SnapTicker>,
}

#[derive(Debug, Deserialize)]
struct CryptoSnapshotResponse {
    ticker: Option<SnapTicker>,
}

#[derive(Debug, Deserialize)]
struct SnapTicker {
    #[serde(default)]
    last_trade: Option<LastTrade>,
    #[serde(default)]
    day: Option<DayBar>,
    #[serde(default)]
    prev_day: Option<DayBar>,
    #[serde(default)]
    todays_change_perc: Option<f64>,
}

#[derive(Debug, Deserialize)]
struct LastTrade {
    p: Option<f64>,
}

#[derive(Debug, Deserialize)]
struct DayBar {
    c: Option<f64>,
}

#[derive(Debug, Deserialize)]
struct TickerSearchResponse {
    results: Option<Vec<TickerSearchRow>>,
}

#[derive(Debug, Deserialize)]
struct TickerDetailsResponse {
    results: Option<TickerSearchRow>,
}

#[derive(Debug, Deserialize)]
struct TickerSearchRow {
    ticker: Option<String>,
    name: Option<String>,
    market: Option<String>,
    primary_exchange: Option<String>,
    currency_name: Option<String>,
    #[serde(rename = "type")]
    type_: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_constructs() {
        let c = PolygonClient::new("test_key").unwrap();
        assert_eq!(c.api_key, "test_key");
    }
}
