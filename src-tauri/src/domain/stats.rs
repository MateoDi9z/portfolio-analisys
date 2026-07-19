//! Portfolio statistics: correlation, per-leg metrics, return distribution.

use serde::{Deserialize, Serialize};

use super::history::{path_stats, SeriesPoint};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CorrMatrix {
    pub labels: Vec<String>,
    /// Row-major n×n Pearson correlations of daily returns.
    pub matrix: Vec<Vec<f64>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LegStats {
    pub label: String,
    pub total_return: f64,
    pub volatility_daily: f64,
    pub sharpe_approx: f64,
    pub max_drawdown: f64,
    /// Correlation of daily returns vs portfolio path.
    pub corr_to_portfolio: f64,
    /// OLS beta of leg returns vs portfolio returns.
    pub beta_to_portfolio: f64,
    pub n_returns: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReturnBucket {
    /// Midpoint of the bucket (as fraction, e.g. -0.02 = -2%).
    pub mid: f64,
    pub count: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PortfolioAnalytics {
    pub correlation: CorrMatrix,
    pub legs: Vec<LegStats>,
    pub portfolio_return_hist: Vec<ReturnBucket>,
    /// Average pairwise correlation among holdings (ex-portfolio diagonal).
    pub avg_pairwise_corr: f64,
    /// Underwater equity curve (0 at peaks, negative drawdown fraction).
    #[serde(default)]
    pub drawdown_path: Vec<SeriesPoint>,
    /// Rolling annualized vol (√252 * rolling std of daily returns).
    #[serde(default)]
    pub rolling_vol: Vec<SeriesPoint>,
    /// Rolling 21d correlation of first leg vs portfolio (if available).
    #[serde(default)]
    pub rolling_corr_sample: Vec<SeriesPoint>,
}

/// Daily simple returns from a price/value path.
pub fn daily_returns(points: &[SeriesPoint]) -> Vec<f64> {
    points
        .windows(2)
        .filter_map(|w| {
            let a = w[0].value;
            let b = w[1].value;
            if a > 1e-12 && a.is_finite() && b.is_finite() {
                Some(b / a - 1.0)
            } else {
                None
            }
        })
        .collect()
}

/// Align two return series by shared length (min of both), trailing-aligned.
fn align_pair(a: &[f64], b: &[f64]) -> (Vec<f64>, Vec<f64>) {
    let n = a.len().min(b.len());
    if n == 0 {
        return (vec![], vec![]);
    }
    (
        a[a.len() - n..].to_vec(),
        b[b.len() - n..].to_vec(),
    )
}

pub fn pearson(a: &[f64], b: &[f64]) -> f64 {
    let n = a.len().min(b.len());
    if n < 3 {
        return 0.0;
    }
    let a = &a[..n];
    let b = &b[..n];
    let ma = a.iter().sum::<f64>() / n as f64;
    let mb = b.iter().sum::<f64>() / n as f64;
    let mut num = 0.0;
    let mut da = 0.0;
    let mut db = 0.0;
    for i in 0..n {
        let xa = a[i] - ma;
        let xb = b[i] - mb;
        num += xa * xb;
        da += xa * xa;
        db += xb * xb;
    }
    let den = (da * db).sqrt();
    if den < 1e-15 {
        0.0
    } else {
        (num / den).clamp(-1.0, 1.0)
    }
}

pub fn beta(y: &[f64], x: &[f64]) -> f64 {
    // beta of y on x
    let n = y.len().min(x.len());
    if n < 3 {
        return 0.0;
    }
    let y = &y[..n];
    let x = &x[..n];
    let mx = x.iter().sum::<f64>() / n as f64;
    let my = y.iter().sum::<f64>() / n as f64;
    let mut cov = 0.0;
    let mut varx = 0.0;
    for i in 0..n {
        let dx = x[i] - mx;
        cov += dx * (y[i] - my);
        varx += dx * dx;
    }
    if varx < 1e-15 {
        0.0
    } else {
        cov / varx
    }
}

/// Build correlation matrix from named aligned price paths.
pub fn correlation_matrix(series: &[(String, Vec<SeriesPoint>)]) -> CorrMatrix {
    let labels: Vec<String> = series.iter().map(|(l, _)| l.clone()).collect();
    let rets: Vec<Vec<f64>> = series.iter().map(|(_, p)| daily_returns(p)).collect();
    let n = labels.len();
    let mut matrix = vec![vec![0.0; n]; n];
    for i in 0..n {
        matrix[i][i] = 1.0;
        for j in (i + 1)..n {
            let (a, b) = align_pair(&rets[i], &rets[j]);
            let c = pearson(&a, &b);
            matrix[i][j] = c;
            matrix[j][i] = c;
        }
    }
    CorrMatrix { labels, matrix }
}

pub fn avg_pairwise_corr(matrix: &CorrMatrix) -> f64 {
    let n = matrix.labels.len();
    if n < 2 {
        return 0.0;
    }
    let mut s = 0.0;
    let mut c = 0usize;
    for i in 0..n {
        for j in (i + 1)..n {
            s += matrix.matrix[i][j];
            c += 1;
        }
    }
    if c == 0 {
        0.0
    } else {
        s / c as f64
    }
}

/// Histogram of daily returns into `bins` equal-width buckets over observed range.
pub fn return_histogram(returns: &[f64], bins: usize) -> Vec<ReturnBucket> {
    let bins = bins.clamp(4, 40);
    if returns.is_empty() {
        return vec![];
    }
    let mut lo = returns.iter().cloned().fold(f64::INFINITY, f64::min);
    let mut hi = returns.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    if !lo.is_finite() || !hi.is_finite() {
        return vec![];
    }
    if (hi - lo).abs() < 1e-12 {
        hi = lo + 1e-4;
        lo -= 1e-4;
    }
    let width = (hi - lo) / bins as f64;
    let mut counts = vec![0usize; bins];
    for &r in returns {
        let mut idx = ((r - lo) / width).floor() as isize;
        if idx < 0 {
            idx = 0;
        }
        if idx as usize >= bins {
            idx = (bins - 1) as isize;
        }
        counts[idx as usize] += 1;
    }
    counts
        .into_iter()
        .enumerate()
        .map(|(i, count)| ReturnBucket {
            mid: lo + (i as f64 + 0.5) * width,
            count,
        })
        .collect()
}

/// Underwater curve: (value/peak - 1) ≤ 0.
pub fn drawdown_series(points: &[SeriesPoint]) -> Vec<SeriesPoint> {
    let mut peak = f64::NEG_INFINITY;
    points
        .iter()
        .map(|p| {
            if p.value > peak {
                peak = p.value;
            }
            let dd = if peak > 1e-12 {
                p.value / peak - 1.0
            } else {
                0.0
            };
            SeriesPoint { t: p.t, value: dd }
        })
        .collect()
}

/// Rolling annualized volatility; `window` is in return-days.
/// Auto-shrinks the window if the series is short so the chart still draws.
/// Values are **annualized fraction** (0.20 = 20% vol).
pub fn rolling_vol_series(points: &[SeriesPoint], window: usize) -> Vec<SeriesPoint> {
    let rets = daily_returns(points);
    if rets.len() < 3 || points.len() < 4 {
        return vec![];
    }
    // Prefer requested window, but fall back so short histories still work
    let window = window
        .min(rets.len())
        .max(3)
        .min(rets.len());
    let mut out = Vec::with_capacity(rets.len().saturating_sub(window - 1));
    for i in (window - 1)..rets.len() {
        let slice = &rets[i + 1 - window..=i];
        let n = slice.len() as f64;
        let mean = slice.iter().sum::<f64>() / n;
        let var = if n > 1.0 {
            slice
                .iter()
                .map(|r| {
                    let d = r - mean;
                    d * d
                })
                .sum::<f64>()
                / (n - 1.0)
        } else {
            0.0
        };
        let ann = var.max(0.0).sqrt() * (252.0_f64).sqrt();
        // return index i ends at price point i+1
        let t = points.get(i + 1).map(|p| p.t).unwrap_or(points[points.len() - 1].t);
        out.push(SeriesPoint {
            t,
            value: ann,
        });
    }
    out
}

/// Rolling Pearson correlation of daily returns (window in return-days).
pub fn rolling_corr_series(
    a: &[SeriesPoint],
    b: &[SeriesPoint],
    window: usize,
) -> Vec<SeriesPoint> {
    let ra = daily_returns(a);
    let rb = daily_returns(b);
    let n = ra.len().min(rb.len());
    if n < 3 {
        return vec![];
    }
    let window = window.min(n).max(3).min(n);
    let ra = &ra[ra.len() - n..];
    let rb = &rb[rb.len() - n..];
    // Align timestamps with the shorter price path's trailing end
    let a_off = a.len().saturating_sub(n + 1);
    let mut out = Vec::with_capacity(n.saturating_sub(window - 1));
    for i in (window - 1)..n {
        let sa = &ra[i + 1 - window..=i];
        let sb = &rb[i + 1 - window..=i];
        let c = pearson(sa, sb);
        let t = a
            .get(a_off + i + 1)
            .map(|p| p.t)
            .or_else(|| b.get(b.len().saturating_sub(n) + i + 1).map(|p| p.t))
            .unwrap_or(0);
        out.push(SeriesPoint { t, value: c });
    }
    out
}

/// Full analytics pack from portfolio path + leg paths (already aligned ideally).
pub fn compute_analytics(
    portfolio: &[SeriesPoint],
    legs: &[(String, Vec<SeriesPoint>)],
) -> PortfolioAnalytics {
    let mut all: Vec<(String, Vec<SeriesPoint>)> = Vec::new();
    all.push(("Portfolio".into(), portfolio.to_vec()));
    for (l, p) in legs {
        all.push((l.clone(), p.clone()));
    }
    let correlation = correlation_matrix(&all);
    // avg pairwise among holdings only (skip portfolio at index 0)
    let mut hold_corr = correlation.clone();
    if hold_corr.labels.len() > 1 {
        hold_corr.labels = hold_corr.labels[1..].to_vec();
        hold_corr.matrix = hold_corr
            .matrix
            .into_iter()
            .skip(1)
            .map(|row| row.into_iter().skip(1).collect())
            .collect();
    }
    let avg_pairwise_corr = avg_pairwise_corr(&hold_corr);

    let pref = daily_returns(portfolio);
    let mut leg_stats = Vec::new();
    for (label, pts) in legs {
        let st = path_stats(pts);
        let r = daily_returns(pts);
        let (a, b) = align_pair(&r, &pref);
        leg_stats.push(LegStats {
            label: label.clone(),
            total_return: st.total_return,
            volatility_daily: st.volatility_daily,
            sharpe_approx: st.sharpe_approx,
            max_drawdown: st.max_drawdown,
            corr_to_portfolio: pearson(&a, &b),
            beta_to_portfolio: beta(&a, &b),
            n_returns: a.len(),
        });
    }

    let vol_window = 21.min(portfolio.len().saturating_sub(1).max(5));
    let rolling_vol = rolling_vol_series(portfolio, vol_window);
    let rolling_corr_sample = legs
        .first()
        .map(|(_, pts)| rolling_corr_series(pts, portfolio, vol_window.min(21).max(5)))
        .unwrap_or_default();

    PortfolioAnalytics {
        correlation,
        legs: leg_stats,
        portfolio_return_hist: return_histogram(&pref, 16),
        avg_pairwise_corr,
        drawdown_path: drawdown_series(portfolio),
        rolling_vol,
        rolling_corr_sample,
    }
}

#[cfg(test)]
mod rolling_tests {
    use super::*;

    fn path(n: usize) -> Vec<SeriesPoint> {
        let mut v = 100.0;
        (0..n)
            .map(|i| {
                v *= 1.0 + ((i as f64 * 0.37).sin() * 0.02);
                SeriesPoint {
                    t: i as i64 * 86_400_000,
                    value: v,
                }
            })
            .collect()
    }

    #[test]
    fn rolling_vol_nonempty_on_short_and_long() {
        let short = path(15);
        let long = path(90);
        let vs = rolling_vol_series(&short, 21);
        let vl = rolling_vol_series(&long, 21);
        assert!(!vs.is_empty(), "short series should still produce vol");
        assert!(!vl.is_empty());
        assert!(vl.iter().all(|p| p.value.is_finite() && p.value >= 0.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(vals: &[f64]) -> Vec<SeriesPoint> {
        vals.iter()
            .enumerate()
            .map(|(i, v)| SeriesPoint {
                t: i as i64 * 86_400_000,
                value: *v,
            })
            .collect()
    }

    #[test]
    fn perfect_correlation() {
        // Varying returns, but B is a positive scale of A → corr = 1
        let a = path(&[100.0, 110.0, 105.0, 120.0, 115.0, 130.0]);
        let b = path(&[200.0, 220.0, 210.0, 240.0, 230.0, 260.0]); // 2× A
        let m = correlation_matrix(&[("A".into(), a), ("B".into(), b)]);
        assert!(
            (m.matrix[0][1] - 1.0).abs() < 1e-6,
            "got {}",
            m.matrix[0][1]
        );
    }

    #[test]
    fn analytics_runs() {
        let pf = path(&[100.0, 101.0, 102.0, 100.0, 105.0, 108.0, 107.0, 110.0]);
        let a = path(&[10.0, 10.2, 10.1, 9.8, 10.5, 10.8, 10.7, 11.0]);
        let b = path(&[20.0, 19.5, 20.5, 21.0, 20.0, 19.0, 19.5, 20.2]);
        let an = compute_analytics(&pf, &[("A".into(), a), ("B".into(), b)]);
        assert_eq!(an.correlation.labels.len(), 3);
        assert_eq!(an.legs.len(), 2);
        assert!(!an.portfolio_return_hist.is_empty());
        assert!(an.legs[0].corr_to_portfolio.abs() <= 1.0);
    }
}
