//! Historical series composition and portfolio path analytics (pure).

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// One OHLCV bar (Polygon-compatible fields).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PriceBar {
    /// Unix ms timestamp (bar open).
    pub t: i64,
    pub o: f64,
    pub h: f64,
    pub l: f64,
    pub c: f64,
    pub v: f64,
}

/// Bucket timestamp to UTC midnight (ms) so mixed sources share a day grid.
pub fn day_bucket_ms(t: i64) -> i64 {
    const DAY_MS: i64 = 86_400_000;
    if t >= 0 {
        (t / DAY_MS) * DAY_MS
    } else {
        // floor division for negatives
        ((t - (DAY_MS - 1)) / DAY_MS) * DAY_MS
    }
}

/// Normalize all bar timestamps to UTC day buckets (dedupe keeping last close of the day).
pub fn normalize_bars_to_days(bars: &[PriceBar]) -> Vec<PriceBar> {
    let mut by_day: BTreeMap<i64, PriceBar> = BTreeMap::new();
    for b in bars {
        let mut bb = b.clone();
        bb.t = day_bucket_ms(b.t);
        by_day.insert(bb.t, bb);
    }
    by_day.into_values().collect()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SeriesPoint {
    pub t: i64,
    pub value: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PortfolioHistory {
    pub portfolio_id: String,
    pub points: Vec<SeriesPoint>,
    /// Per-ticker series used (close), aligned loosely by timestamp.
    pub legs: BTreeMap<String, Vec<SeriesPoint>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PathStats {
    pub start_value: f64,
    pub end_value: f64,
    pub total_return: f64,
    pub max_drawdown: f64,
    pub volatility_daily: f64,
    pub sharpe_approx: f64,
    pub n_points: usize,
}

/// Build portfolio value path: for each calendar timestamp present in any leg,
/// use last-known close * quantity + cash. Missing legs forward-fill.
pub fn compose_portfolio_history(
    portfolio_id: &str,
    cash: f64,
    holdings: &[(String, f64)], // (ticker, qty)
    series: &BTreeMap<String, Vec<PriceBar>>,
) -> PortfolioHistory {
    // Day-normalize every leg so Polygon + synthetic share the same grid
    let series: BTreeMap<String, Vec<PriceBar>> = series
        .iter()
        .map(|(k, bars)| (k.clone(), normalize_bars_to_days(bars)))
        .collect();

    // Intersection window so the portfolio path doesn't start before all legs exist
    // (avoids "defasado" composition when one ticker has shorter history).
    let mut t_start = i64::MIN;
    let mut t_end = i64::MAX;
    let mut any = false;
    for bars in series.values() {
        if let (Some(f), Some(l)) = (bars.first(), bars.last()) {
            t_start = t_start.max(f.t);
            t_end = t_end.min(l.t);
            any = true;
        }
    }
    if !any || t_end < t_start {
        return PortfolioHistory {
            portfolio_id: portfolio_id.to_string(),
            points: vec![],
            legs: BTreeMap::new(),
        };
    }

    let mut all_ts: Vec<i64> = series
        .values()
        .flat_map(|bars| bars.iter().map(|b| b.t))
        .filter(|&t| t >= t_start && t <= t_end)
        .collect();
    all_ts.sort_unstable();
    all_ts.dedup();

    let mut last_close: BTreeMap<String, f64> = BTreeMap::new();
    let mut idx: BTreeMap<String, usize> = BTreeMap::new();
    for (k, bars) in &series {
        idx.insert(k.clone(), 0);
        // seed with last bar at or before t_start
        for b in bars {
            if b.t <= t_start {
                last_close.insert(k.clone(), b.c);
            }
        }
    }

    let mut points = Vec::with_capacity(all_ts.len());
    for &ts in &all_ts {
        for (ticker, bars) in &series {
            let i = idx.entry(ticker.clone()).or_insert(0);
            while *i < bars.len() && bars[*i].t <= ts {
                last_close.insert(ticker.clone(), bars[*i].c);
                *i += 1;
            }
        }
        let mut value = cash.max(0.0);
        for (ticker, qty) in holdings {
            if let Some(px) = last_close.get(ticker) {
                value += qty * px;
            }
        }
        points.push(SeriesPoint { t: ts, value });
    }

    let mut legs = BTreeMap::new();
    for (ticker, bars) in &series {
        legs.insert(
            ticker.clone(),
            bars.iter()
                .filter(|b| b.t >= t_start && b.t <= t_end)
                .map(|b| SeriesPoint {
                    t: b.t,
                    value: b.c,
                })
                .collect(),
        );
    }

    PortfolioHistory {
        portfolio_id: portfolio_id.to_string(),
        points,
        legs,
    }
}

/// Quant stats on a value path (simple daily-return approximation).
pub fn path_stats(points: &[SeriesPoint]) -> PathStats {
    if points.is_empty() {
        return PathStats {
            start_value: 0.0,
            end_value: 0.0,
            total_return: 0.0,
            max_drawdown: 0.0,
            volatility_daily: 0.0,
            sharpe_approx: 0.0,
            n_points: 0,
        };
    }
    let start = points.first().map(|p| p.value).unwrap_or(0.0);
    let end = points.last().map(|p| p.value).unwrap_or(0.0);
    let total_return = if start > 0.0 {
        (end / start) - 1.0
    } else {
        0.0
    };

    let mut peak = points[0].value;
    let mut max_dd = 0.0;
    for p in points {
        if p.value > peak {
            peak = p.value;
        }
        if peak > 0.0 {
            let dd = (peak - p.value) / peak;
            if dd > max_dd {
                max_dd = dd;
            }
        }
    }

    let mut rets = Vec::new();
    for w in points.windows(2) {
        let a = w[0].value;
        let b = w[1].value;
        if a > 0.0 {
            rets.push((b / a) - 1.0);
        }
    }
    let mean = if rets.is_empty() {
        0.0
    } else {
        rets.iter().sum::<f64>() / rets.len() as f64
    };
    let var = if rets.len() < 2 {
        0.0
    } else {
        rets.iter()
            .map(|r| {
                let d = r - mean;
                d * d
            })
            .sum::<f64>()
            / (rets.len() as f64 - 1.0)
    };
    let vol = var.sqrt();
    let sharpe = if vol > 1e-12 {
        // annualize roughly assuming daily bars
        (mean / vol) * (252.0_f64).sqrt()
    } else {
        0.0
    };

    PathStats {
        start_value: start,
        end_value: end,
        total_return,
        max_drawdown: max_dd,
        volatility_daily: vol,
        sharpe_approx: sharpe,
        n_points: points.len(),
    }
}

/// Deterministic synthetic series for offline/demo (seeded by ticker hash).
/// Bars are aligned to **UTC calendar days ending today** so mixed tickers share the same grid.
pub fn synthetic_bars(seed_price: f64, days: usize, seed: u64) -> Vec<PriceBar> {
    let mut state = if seed == 0 { 1 } else { seed };
    let mut price = seed_price.max(0.01);
    let mut bars = Vec::with_capacity(days);
    // End at today's UTC midnight so all synthetics share the same end date as each other.
    let now_secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(1_700_000_000);
    let end_day = now_secs / 86_400;
    let start_day = end_day - days as i64 + 1;
    for i in 0..days {
        // xorshift
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        let u = (state as f64) / (u64::MAX as f64);
        let shock = (u - 0.5) * 0.04; // ±2%
        let o = price;
        let c = (price * (1.0 + shock)).max(0.01);
        let h = o.max(c) * (1.0 + 0.005);
        let l = o.min(c) * (1.0 - 0.005);
        let day = start_day + i as i64;
        bars.push(PriceBar {
            t: day * 86_400 * 1000,
            o,
            h,
            l,
            c,
            v: 1_000_000.0 * (0.5 + u),
        });
        price = c;
    }
    bars
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compose_and_stats_mixed_book() {
        // Use real day-bucket ms so intersection + normalize work
        let d0 = day_bucket_ms(1_700_000_000_000);
        let d1 = d0 + 86_400_000;
        let mut series = BTreeMap::new();
        series.insert(
            "AAPL".into(),
            vec![
                PriceBar {
                    t: d0,
                    o: 100.0,
                    h: 101.0,
                    l: 99.0,
                    c: 100.0,
                    v: 1.0,
                },
                PriceBar {
                    t: d1,
                    o: 100.0,
                    h: 110.0,
                    l: 100.0,
                    c: 110.0,
                    v: 1.0,
                },
            ],
        );
        series.insert(
            "X:BTCUSD".into(),
            vec![
                PriceBar {
                    t: d0,
                    o: 50_000.0,
                    h: 51_000.0,
                    l: 49_000.0,
                    c: 50_000.0,
                    v: 1.0,
                },
                PriceBar {
                    t: d1,
                    o: 50_000.0,
                    h: 50_000.0,
                    l: 45_000.0,
                    c: 45_000.0,
                    v: 1.0,
                },
            ],
        );
        let holdings = vec![("AAPL".into(), 10.0), ("X:BTCUSD".into(), 0.1)];
        // t0: 10*100 + 0.1*50000 + 1000 cash = 7000
        // t1: 10*110 + 0.1*45000 + 1000 = 6600
        let hist = compose_portfolio_history("p1", 1_000.0, &holdings, &series);
        assert_eq!(hist.points.len(), 2);
        assert!((hist.points[0].value - 7_000.0).abs() < 1e-6);
        assert!((hist.points[1].value - 6_600.0).abs() < 1e-6);

        let st = path_stats(&hist.points);
        assert!((st.total_return - (6600.0 / 7000.0 - 1.0)).abs() < 1e-9);
        assert!(st.max_drawdown > 0.0);
    }

    #[test]
    fn compose_uses_intersection_when_legs_differ() {
        let d0 = day_bucket_ms(1_700_000_000_000);
        let d1 = d0 + 86_400_000;
        let d2 = d1 + 86_400_000;
        let mut series = BTreeMap::new();
        // Long history
        series.insert(
            "A".into(),
            vec![
                PriceBar { t: d0, o: 1.0, h: 1.0, l: 1.0, c: 10.0, v: 1.0 },
                PriceBar { t: d1, o: 1.0, h: 1.0, l: 1.0, c: 11.0, v: 1.0 },
                PriceBar { t: d2, o: 1.0, h: 1.0, l: 1.0, c: 12.0, v: 1.0 },
            ],
        );
        // Starts later
        series.insert(
            "B".into(),
            vec![
                PriceBar { t: d1, o: 1.0, h: 1.0, l: 1.0, c: 100.0, v: 1.0 },
                PriceBar { t: d2, o: 1.0, h: 1.0, l: 1.0, c: 110.0, v: 1.0 },
            ],
        );
        let holdings = vec![("A".into(), 1.0), ("B".into(), 1.0)];
        let hist = compose_portfolio_history("p", 0.0, &holdings, &series);
        // Intersection starts at d1
        assert_eq!(hist.points.first().map(|p| p.t), Some(d1));
        assert_eq!(hist.points.len(), 2);
        assert!((hist.points[0].value - 111.0).abs() < 1e-9); // 11+100
    }

    #[test]
    fn synthetic_is_deterministic() {
        let a = synthetic_bars(100.0, 30, 42);
        let b = synthetic_bars(100.0, 30, 42);
        assert_eq!(a, b);
        assert_eq!(a.len(), 30);
    }

    #[test]
    fn synthetic_tickers_share_end_date_grid() {
        let a = synthetic_bars(100.0, 10, 1);
        let b = synthetic_bars(50.0, 10, 99);
        assert_eq!(a.last().unwrap().t, b.last().unwrap().t);
        assert_eq!(a.first().unwrap().t, b.first().unwrap().t);
    }
}
