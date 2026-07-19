use serde::{Deserialize, Serialize};

use super::portfolio::Portfolio;

/// Parameters for a forward portfolio projection / Monte Carlo simulation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SimulationParams {
    /// Investment horizon in years (e.g. 1.0 = one year).
    pub horizon_years: f64,
    /// Annualized expected return (e.g. 0.08 = 8%).
    pub expected_return: f64,
    /// Annualized volatility (e.g. 0.15 = 15%).
    pub volatility: f64,
    /// Number of Monte Carlo paths.
    pub paths: usize,
    /// Steps per year for the discrete path (monthly ≈ 12).
    pub steps_per_year: usize,
    /// RNG seed for reproducibility.
    pub seed: u64,
}

impl Default for SimulationParams {
    fn default() -> Self {
        Self {
            horizon_years: 1.0,
            expected_return: 0.08,
            volatility: 0.15,
            paths: 1_000,
            steps_per_year: 12,
            seed: 42,
        }
    }
}

/// Summary statistics of simulated terminal portfolio values.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SimulationResult {
    pub portfolio_id: String,
    pub initial_value: f64,
    pub horizon_years: f64,
    pub paths: usize,
    pub seed: u64,
    pub mean: f64,
    pub median: f64,
    pub std_dev: f64,
    pub p05: f64,
    pub p25: f64,
    pub p75: f64,
    pub p95: f64,
    /// Deterministic GBM drift path (no noise): S0 * exp(mu * T).
    pub deterministic_end: f64,
    /// Sample of mean path (equal-weighted average of paths at each step), length = steps+1.
    pub mean_path: Vec<f64>,
}

/// Simple xorshift64* PRNG — no external rand crate required for determinism.
struct XorShift64 {
    state: u64,
}

impl XorShift64 {
    fn new(seed: u64) -> Self {
        // Avoid zero state.
        Self {
            state: if seed == 0 { 0x9e37_79b9_7f4a_7c15 } else { seed },
        }
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.state = x;
        x
    }

    /// Standard normal via Box–Muller.
    fn next_std_normal(&mut self) -> f64 {
        // (0,1) uniforms from high bits.
        let u1 = ((self.next_u64() >> 11) as f64) * (1.0 / ((1u64 << 53) as f64));
        let u2 = ((self.next_u64() >> 11) as f64) * (1.0 / ((1u64 << 53) as f64));
        let u1 = u1.clamp(1e-15, 1.0 - 1e-15);
        (-2.0 * u1.ln()).sqrt() * (2.0 * std::f64::consts::PI * u2).cos()
    }
}

fn percentile_sorted(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let n = sorted.len();
    let rank = (p.clamp(0.0, 1.0)) * (n as f64 - 1.0);
    let lo = rank.floor() as usize;
    let hi = rank.ceil() as usize;
    if lo == hi {
        sorted[lo]
    } else {
        let w = rank - lo as f64;
        sorted[lo] * (1.0 - w) + sorted[hi] * w
    }
}

/// Run a geometric Brownian motion Monte Carlo on portfolio total value.
/// Pure function: no I/O; seeded RNG for reproducible tests.
pub fn run_simulation(portfolio: &Portfolio, params: &SimulationParams) -> SimulationResult {
    let s0 = portfolio.total_value().max(0.0);
    let paths = params.paths.max(1);
    let steps_per_year = params.steps_per_year.max(1);
    let horizon = params.horizon_years.max(0.0);
    let total_steps = ((horizon * steps_per_year as f64).round() as usize).max(if horizon > 0.0 {
        1
    } else {
        0
    });
    let dt = if total_steps == 0 {
        0.0
    } else {
        horizon / total_steps as f64
    };

    let mu = params.expected_return;
    let sigma = params.volatility.max(0.0);

    let mut rng = XorShift64::new(params.seed);
    let mut terminals = Vec::with_capacity(paths);
    let mut path_sums = vec![0.0_f64; total_steps + 1];

    for _ in 0..paths {
        let mut s = s0;
        path_sums[0] += s;
        for step in 0..total_steps {
            let z = rng.next_std_normal();
            // Exact GBM step: S * exp((mu - 0.5 sigma^2) dt + sigma sqrt(dt) Z)
            let drift = (mu - 0.5 * sigma * sigma) * dt;
            let shock = sigma * dt.sqrt() * z;
            s *= (drift + shock).exp();
            path_sums[step + 1] += s;
        }
        terminals.push(s);
    }

    terminals.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));

    let mean = terminals.iter().sum::<f64>() / paths as f64;
    let variance = terminals
        .iter()
        .map(|v| {
            let d = v - mean;
            d * d
        })
        .sum::<f64>()
        / paths as f64;
    let std_dev = variance.sqrt();

    let mean_path: Vec<f64> = path_sums.iter().map(|sum| sum / paths as f64).collect();

    let deterministic_end = if horizon == 0.0 {
        s0
    } else {
        s0 * (mu * horizon).exp()
    };

    SimulationResult {
        portfolio_id: portfolio.id.clone(),
        initial_value: s0,
        horizon_years: horizon,
        paths,
        seed: params.seed,
        mean,
        median: percentile_sorted(&terminals, 0.50),
        std_dev,
        p05: percentile_sorted(&terminals, 0.05),
        p25: percentile_sorted(&terminals, 0.25),
        p75: percentile_sorted(&terminals, 0.75),
        p95: percentile_sorted(&terminals, 0.95),
        deterministic_end,
        mean_path,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::portfolio::{AssetClass, Holding, Portfolio};

    fn book() -> Portfolio {
        Portfolio {
            id: "sim-p".into(),
            name: "Sim Book".into(),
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
                    polygon_ticker: None,
                    price_updated_at: None,
                    day_change_pct: None,
                },
                Holding {
                    id: "2".into(),
                    symbol: "BTC".into(),
                    name: "Bitcoin".into(),
                    asset_class: AssetClass::Crypto,
                    quantity: 1.0,
                    price: 1_000.0,
                    currency: "USD".into(),
                    polygon_ticker: None,
                    price_updated_at: None,
                    day_change_pct: None,
                },
                Holding {
                    id: "3".into(),
                    symbol: "BND".into(),
                    name: "Bonds".into(),
                    asset_class: AssetClass::Bond,
                    quantity: 50.0,
                    price: 20.0,
                    currency: "USD".into(),
                    polygon_ticker: None,
                    price_updated_at: None,
                    day_change_pct: None,
                },
            ],
            cash: 0.0,
            currency: "USD".into(),
            created_at: "0".into(),
            updated_at: "0".into(),
        }
    }

    #[test]
    fn simulation_stats_finite_and_sane() {
        let p = book();
        // Initial = 1000 + 1000 + 1000 = 3000
        assert!((p.total_value() - 3_000.0).abs() < 1e-9);

        let params = SimulationParams {
            horizon_years: 1.0,
            expected_return: 0.10,
            volatility: 0.20,
            paths: 2_000,
            steps_per_year: 12,
            seed: 7,
        };
        let r = run_simulation(&p, &params);

        assert!(r.mean.is_finite());
        assert!(r.median.is_finite());
        assert!(r.std_dev.is_finite() && r.std_dev > 0.0);
        assert!(r.p05.is_finite() && r.p95.is_finite());
        assert!(r.p05 <= r.p25 && r.p25 <= r.median && r.median <= r.p75 && r.p75 <= r.p95);

        // With positive drift, mean should be above initial on average (GBM E[S]=S0 e^{mu T}).
        let expected_mean = 3_000.0 * (0.10_f64).exp();
        assert!((r.deterministic_end - expected_mean).abs() < 1e-6);
        // Monte Carlo mean within ~15% of analytical (generous for 2k paths).
        assert!((r.mean - expected_mean).abs() / expected_mean < 0.15);
        // Directionally: positive return → mean > initial.
        assert!(r.mean > r.initial_value);
    }

    #[test]
    fn seeded_simulation_is_deterministic() {
        let p = book();
        let params = SimulationParams {
            horizon_years: 0.5,
            expected_return: 0.05,
            volatility: 0.12,
            paths: 500,
            steps_per_year: 12,
            seed: 12345,
        };
        let a = run_simulation(&p, &params);
        let b = run_simulation(&p, &params);
        assert_eq!(a.mean, b.mean);
        assert_eq!(a.p05, b.p05);
        assert_eq!(a.p95, b.p95);
        assert_eq!(a.mean_path, b.mean_path);
    }

    #[test]
    fn zero_horizon_returns_initial() {
        let p = book();
        let params = SimulationParams {
            horizon_years: 0.0,
            expected_return: 0.2,
            volatility: 0.3,
            paths: 100,
            steps_per_year: 12,
            seed: 1,
        };
        let r = run_simulation(&p, &params);
        assert!((r.mean - 3_000.0).abs() < 1e-9);
        assert!((r.deterministic_end - 3_000.0).abs() < 1e-9);
    }
}
