//! Black–Scholes Greeks for quant analysis.
//!
//! For equities we also report **cash-equity greeks** (Δ=1, Γ=Θ=ν=ρ=0 per share)
//! and **synthetic ATM European option greeks** using historical vol — useful for
//! risk intuition even without live options chains.

use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BsInputs {
    /// Spot
    pub s: f64,
    /// Strike
    pub k: f64,
    /// Time to expiry in years
    pub t: f64,
    /// Risk-free rate (continuous)
    pub r: f64,
    /// Dividend yield (continuous)
    pub q: f64,
    /// Annualized volatility
    pub sigma: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Greeks {
    pub price: f64,
    pub delta: f64,
    pub gamma: f64,
    /// Theta per calendar day (price units / day)
    pub theta: f64,
    /// Vega per 1% vol move (price units)
    pub vega: f64,
    /// Rho per 1% rate move
    pub rho: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OptionKind {
    Call,
    Put,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AssetGreeksReport {
    pub symbol: String,
    pub spot: f64,
    pub quantity: f64,
    pub hist_vol_annual: f64,
    /// Cash equity (stock) position greeks
    pub equity: Greeks,
    /// Synthetic ATM call (T years)
    pub atm_call: Greeks,
    /// Synthetic ATM put
    pub atm_put: Greeks,
    /// Portfolio contribution: qty * equity.delta * S ≈ market value
    pub equity_delta_notional: f64,
    /// qty * call.vega (1% vol)
    pub call_vega_notional: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PortfolioGreeksReport {
    pub horizon_years: f64,
    pub risk_free: f64,
    pub assets: Vec<AssetGreeksReport>,
    pub total_equity_delta_notional: f64,
    pub total_call_delta_notional: f64,
    pub total_call_vega: f64,
    pub total_call_gamma: f64,
    pub total_call_theta_daily: f64,
    pub notes: String,
}

fn norm_pdf(x: f64) -> f64 {
    (-0.5 * x * x).exp() / (2.0 * PI).sqrt()
}

/// Abramowitz–Stegun approximation for Φ(x)
fn norm_cdf(x: f64) -> f64 {
    if x.is_nan() {
        return f64::NAN;
    }
    let ax = x.abs();
    let t = 1.0 / (1.0 + 0.2316419 * ax);
    let d = norm_pdf(ax);
    let p = d
        * t
        * (0.319381530
            + t * (-0.356563782
                + t * (1.781477937 + t * (-1.821255978 + t * 1.330274429))));
    if x >= 0.0 {
        1.0 - p
    } else {
        p
    }
}

fn d1d2(inp: &BsInputs) -> Option<(f64, f64)> {
    if inp.s <= 0.0 || inp.k <= 0.0 || inp.t <= 0.0 || inp.sigma <= 0.0 {
        return None;
    }
    let vol_sqrt_t = inp.sigma * inp.t.sqrt();
    if vol_sqrt_t < 1e-12 {
        return None;
    }
    let d1 = ((inp.s / inp.k).ln() + (inp.r - inp.q + 0.5 * inp.sigma * inp.sigma) * inp.t)
        / vol_sqrt_t;
    let d2 = d1 - vol_sqrt_t;
    Some((d1, d2))
}

/// Black–Scholes–Merton European option price + greeks.
pub fn black_scholes(inp: &BsInputs, kind: OptionKind) -> Greeks {
    let Some((d1, d2)) = d1d2(inp) else {
        // Degenerate: deep ITM/OTM stock limits
        return match kind {
            OptionKind::Call => Greeks {
                price: (inp.s * (-inp.q * inp.t).exp() - inp.k * (-inp.r * inp.t).exp()).max(0.0),
                delta: if inp.s > inp.k { (-inp.q * inp.t).exp() } else { 0.0 },
                gamma: 0.0,
                theta: 0.0,
                vega: 0.0,
                rho: 0.0,
            },
            OptionKind::Put => Greeks {
                price: (inp.k * (-inp.r * inp.t).exp() - inp.s * (-inp.q * inp.t).exp()).max(0.0),
                delta: if inp.s < inp.k { -(-inp.q * inp.t).exp() } else { 0.0 },
                gamma: 0.0,
                theta: 0.0,
                vega: 0.0,
                rho: 0.0,
            },
        };
    };

    let disc_r = (-inp.r * inp.t).exp();
    let disc_q = (-inp.q * inp.t).exp();
    let nd1 = norm_cdf(d1);
    let nd2 = norm_cdf(d2);
    let nmd1 = norm_cdf(-d1);
    let nmd2 = norm_cdf(-d2);
    let pdf = norm_pdf(d1);
    let sqrt_t = inp.t.sqrt();

    let gamma = disc_q * pdf / (inp.s * inp.sigma * sqrt_t);
    let vega = inp.s * disc_q * pdf * sqrt_t / 100.0; // per 1% vol

    match kind {
        OptionKind::Call => {
            let price = inp.s * disc_q * nd1 - inp.k * disc_r * nd2;
            let delta = disc_q * nd1;
            let theta = (-(inp.s * disc_q * pdf * inp.sigma) / (2.0 * sqrt_t)
                - inp.r * inp.k * disc_r * nd2
                + inp.q * inp.s * disc_q * nd1)
                / 365.25;
            let rho = inp.k * inp.t * disc_r * nd2 / 100.0;
            Greeks {
                price,
                delta,
                gamma,
                theta,
                vega,
                rho,
            }
        }
        OptionKind::Put => {
            let price = inp.k * disc_r * nmd2 - inp.s * disc_q * nmd1;
            let delta = -disc_q * nmd1;
            let theta = (-(inp.s * disc_q * pdf * inp.sigma) / (2.0 * sqrt_t)
                + inp.r * inp.k * disc_r * nmd2
                - inp.q * inp.s * disc_q * nmd1)
                / 365.25;
            let rho = -inp.k * inp.t * disc_r * nmd2 / 100.0;
            Greeks {
                price,
                delta,
                gamma,
                theta,
                vega,
                rho,
            }
        }
    }
}

/// Stock-as-underlying greeks (1 share).
pub fn equity_greeks() -> Greeks {
    Greeks {
        price: 0.0,
        delta: 1.0,
        gamma: 0.0,
        theta: 0.0,
        vega: 0.0,
        rho: 0.0,
    }
}

/// Annualized vol from daily returns (√252).
pub fn annualized_vol_from_daily(daily_vol: f64) -> f64 {
    daily_vol * (252.0_f64).sqrt()
}

pub fn report_for_asset(
    symbol: &str,
    spot: f64,
    quantity: f64,
    hist_vol_daily: f64,
    horizon_years: f64,
    r: f64,
) -> AssetGreeksReport {
    let sigma = annualized_vol_from_daily(hist_vol_daily).max(0.05).min(3.0);
    let s = spot.max(1e-6);
    let inp = BsInputs {
        s,
        k: s, // ATM
        t: horizon_years.max(1.0 / 365.0),
        r,
        q: 0.0,
        sigma,
    };
    let equity = equity_greeks();
    let atm_call = black_scholes(&inp, OptionKind::Call);
    let atm_put = black_scholes(&inp, OptionKind::Put);
    AssetGreeksReport {
        symbol: symbol.to_string(),
        spot: s,
        quantity,
        hist_vol_annual: sigma,
        equity_delta_notional: quantity * equity.delta * s,
        call_vega_notional: quantity * atm_call.vega,
        equity,
        atm_call,
        atm_put,
    }
}

pub fn portfolio_greeks(
    assets: Vec<AssetGreeksReport>,
    horizon_years: f64,
    r: f64,
) -> PortfolioGreeksReport {
    let total_equity_delta_notional = assets.iter().map(|a| a.equity_delta_notional).sum();
    let total_call_delta_notional = assets
        .iter()
        .map(|a| a.quantity * a.atm_call.delta * a.spot)
        .sum();
    let total_call_vega = assets.iter().map(|a| a.quantity * a.atm_call.vega).sum();
    let total_call_gamma = assets.iter().map(|a| a.quantity * a.atm_call.gamma).sum();
    let total_call_theta_daily = assets.iter().map(|a| a.quantity * a.atm_call.theta).sum();
    PortfolioGreeksReport {
        horizon_years,
        risk_free: r,
        assets,
        total_equity_delta_notional,
        total_call_delta_notional,
        total_call_vega,
        total_call_gamma,
        total_call_theta_daily,
        notes: "Equity Δ=1/share. ATM call/put greeks: Black–Scholes con σ histórica (√252), K=S, q=0. Vega por 1% de vol; Θ por día calendario. No es cadena de opciones live.".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn call_put_parity_atmish() {
        let inp = BsInputs {
            s: 100.0,
            k: 100.0,
            t: 1.0,
            r: 0.05,
            q: 0.0,
            sigma: 0.2,
        };
        let c = black_scholes(&inp, OptionKind::Call);
        let p = black_scholes(&inp, OptionKind::Put);
        // C - P ≈ S e^{-qT} - K e^{-rT}
        let lhs = c.price - p.price;
        let rhs = inp.s - inp.k * (-inp.r * inp.t).exp();
        assert!((lhs - rhs).abs() < 1e-3, "parity {lhs} vs {rhs}");
        assert!(c.delta > 0.4 && c.delta < 0.7);
        assert!(c.gamma > 0.0);
        assert!(c.vega > 0.0);
        assert!(p.delta < 0.0);
    }

    #[test]
    fn equity_delta_one() {
        assert!((equity_greeks().delta - 1.0).abs() < 1e-12);
    }

    #[test]
    fn report_scales_with_qty() {
        let a = report_for_asset("AAPL", 100.0, 10.0, 0.01, 0.25, 0.04);
        let b = report_for_asset("AAPL", 100.0, 20.0, 0.01, 0.25, 0.04);
        assert!((b.equity_delta_notional - 2.0 * a.equity_delta_notional).abs() < 1e-6);
    }

}
