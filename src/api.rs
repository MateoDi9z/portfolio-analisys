//! Thin Tauri invoke wrappers shared by UI views.

use serde::{de::DeserializeOwned, Deserialize, Serialize};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = ["window", "__TAURI__", "core"], catch)]
    async fn invoke(cmd: &str, args: JsValue) -> Result<JsValue, JsValue>;
}

fn err_to_string(e: JsValue) -> String {
    if let Some(s) = e.as_string() {
        return s;
    }
    format!("{e:?}")
}

pub async fn invoke_cmd<T: DeserializeOwned>(
    cmd: &str,
    args: impl Serialize,
) -> Result<T, String> {
    let args = serde_wasm_bindgen::to_value(&args).map_err(|e| e.to_string())?;
    let value = invoke(cmd, args).await.map_err(err_to_string)?;
    serde_wasm_bindgen::from_value(value).map_err(|e| e.to_string())
}

pub async fn invoke_string(cmd: &str, args: impl Serialize) -> Result<String, String> {
    let args = serde_wasm_bindgen::to_value(&args).map_err(|e| e.to_string())?;
    let value = invoke(cmd, args).await.map_err(err_to_string)?;
    value
        .as_string()
        .ok_or_else(|| "respuesta no es string".into())
}

// ── Shared DTOs (mirror backend) ─────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssetClass {
    Equity,
    Crypto,
    Bond,
    Commodity,
    Rwa,
    Cash,
    Other,
}

impl AssetClass {
    pub fn as_api(&self) -> &'static str {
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

    pub fn label(&self) -> &'static str {
        match self {
            AssetClass::Equity => "Acciones",
            AssetClass::Crypto => "Crypto",
            AssetClass::Bond => "Bonos",
            AssetClass::Commodity => "Commodities",
            AssetClass::Rwa => "RWA",
            AssetClass::Cash => "Efectivo",
            AssetClass::Other => "Otros",
        }
    }

    pub fn badge_class(&self) -> &'static str {
        match self {
            AssetClass::Equity => "badge badge-equity",
            AssetClass::Crypto => "badge badge-crypto",
            AssetClass::Bond => "badge badge-bond",
            AssetClass::Commodity => "badge badge-commodity",
            AssetClass::Rwa => "badge badge-rwa",
            AssetClass::Cash => "badge badge-cash",
            AssetClass::Other => "badge badge-other",
        }
    }

    pub fn bar_class(&self) -> &'static str {
        match self {
            AssetClass::Equity => "bar-fill equity",
            AssetClass::Crypto => "bar-fill crypto",
            AssetClass::Bond => "bar-fill bond",
            AssetClass::Commodity => "bar-fill commodity",
            AssetClass::Rwa => "bar-fill rwa",
            AssetClass::Cash => "bar-fill cash",
            AssetClass::Other => "bar-fill other",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
    pub fn label(&self) -> &'static str {
        match self {
            CatalogCategory::Stocks => "Stocks US",
            CatalogCategory::Crypto => "Crypto",
            CatalogCategory::Rwa => "RWA",
            CatalogCategory::Bonds => "Bonos / FI",
            CatalogCategory::Commodities => "Commodities",
            CatalogCategory::Etfs => "ETFs índice",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CatalogAsset {
    pub id: String,
    pub symbol: String,
    pub name: String,
    pub category: CatalogCategory,
    pub asset_class: AssetClass,
    pub polygon_ticker: String,
    pub currency: String,
    pub seed_price: f64,
    pub exchange_hint: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Holding {
    pub id: String,
    pub symbol: String,
    pub name: String,
    pub asset_class: AssetClass,
    pub quantity: f64,
    pub price: f64,
    pub currency: String,
    #[serde(default)]
    pub polygon_ticker: Option<String>,
    #[serde(default)]
    pub price_updated_at: Option<String>,
    #[serde(default)]
    pub day_change_pct: Option<f64>,
}

impl Holding {
    pub fn market_value(&self) -> f64 {
        self.quantity * self.price
    }

    pub fn market_ticker(&self) -> &str {
        self.polygon_ticker
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or(self.symbol.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Portfolio {
    pub id: String,
    pub name: String,
    pub description: String,
    pub holdings: Vec<Holding>,
    pub cash: f64,
    pub currency: String,
    pub created_at: String,
    pub updated_at: String,
}

impl Portfolio {
    pub fn total_value(&self) -> f64 {
        self.holdings.iter().map(Holding::market_value).sum::<f64>() + self.cash.max(0.0)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HoldingWeight {
    pub holding_id: String,
    pub symbol: String,
    pub name: String,
    pub asset_class: AssetClass,
    pub market_value: f64,
    pub weight: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClassWeight {
    pub asset_class: AssetClass,
    pub market_value: f64,
    pub weight: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExposureReport {
    pub portfolio_id: String,
    pub portfolio_name: String,
    pub total_value: f64,
    pub holdings_value: f64,
    pub cash: f64,
    pub cash_weight: f64,
    pub holdings: Vec<HoldingWeight>,
    pub by_class: Vec<ClassWeight>,
    pub hhi: f64,
    pub top_n_concentration: f64,
    pub top_n: usize,
    pub weight_total: f64,
}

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
    pub deterministic_end: f64,
    pub mean_path: Vec<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImportResult {
    pub imported_count: usize,
    pub portfolios: Vec<Portfolio>,
}

// ── Command helpers ──────────────────────────────────────────────────────────

#[derive(Serialize)]
struct Empty {}

#[derive(Serialize)]
struct IdArg<'a> {
    id: &'a str,
}

#[derive(Serialize)]
struct CreateArgs<'a> {
    name: &'a str,
    description: Option<&'a str>,
    currency: Option<&'a str>,
    cash: Option<f64>,
}

#[derive(Serialize)]
struct UpdateArgs<'a> {
    id: &'a str,
    name: Option<&'a str>,
    description: Option<&'a str>,
    cash: Option<f64>,
    currency: Option<&'a str>,
}

#[derive(Serialize)]
struct HoldingArgs<'a> {
    portfolio_id: &'a str,
    holding_id: Option<&'a str>,
    symbol: &'a str,
    name: &'a str,
    asset_class: &'a str,
    quantity: f64,
    price: f64,
    currency: Option<&'a str>,
    polygon_ticker: Option<&'a str>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SeriesPoint {
    pub t: i64,
    pub value: f64,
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



#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PortfolioHistoryInner {
    pub portfolio_id: String,
    pub points: Vec<SeriesPoint>,
    /// Per-ticker close series (polygon ticker → points).
    #[serde(default)]
    pub legs: std::collections::HashMap<String, Vec<SeriesPoint>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PortfolioHistoryResult {
    pub history: PortfolioHistoryInner,
    pub stats: PathStats,
    pub source: String,
    pub missing_tickers: Vec<String>,
    #[serde(default)]
    pub analytics: Option<PortfolioAnalytics>,
    #[serde(default)]
    pub greeks: Option<PortfolioGreeksReport>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Greeks {
    pub price: f64,
    pub delta: f64,
    pub gamma: f64,
    pub theta: f64,
    pub vega: f64,
    pub rho: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AssetGreeksReport {
    pub symbol: String,
    pub spot: f64,
    pub quantity: f64,
    pub hist_vol_annual: f64,
    pub equity: Greeks,
    pub atm_call: Greeks,
    pub atm_put: Greeks,
    pub equity_delta_notional: f64,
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CorrMatrix {
    pub labels: Vec<String>,
    pub matrix: Vec<Vec<f64>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LegStats {
    pub label: String,
    pub total_return: f64,
    pub volatility_daily: f64,
    pub sharpe_approx: f64,
    pub max_drawdown: f64,
    pub corr_to_portfolio: f64,
    pub beta_to_portfolio: f64,
    pub n_returns: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReturnBucket {
    pub mid: f64,
    pub count: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PortfolioAnalytics {
    pub correlation: CorrMatrix,
    pub legs: Vec<LegStats>,
    pub portfolio_return_hist: Vec<ReturnBucket>,
    pub avg_pairwise_corr: f64,
    #[serde(default)]
    pub drawdown_path: Vec<SeriesPoint>,
    #[serde(default)]
    pub rolling_vol: Vec<SeriesPoint>,
    #[serde(default)]
    pub rolling_corr_sample: Vec<SeriesPoint>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LoadProgress {
    pub done: u32,
    pub total: u32,
    pub label: String,
    pub phase: String,
}

impl LoadProgress {
    pub fn pct(&self) -> f64 {
        if self.total == 0 {
            0.0
        } else {
            (self.done as f64 / self.total as f64 * 100.0).clamp(0.0, 100.0)
        }
    }
}

/// Listen to backend chart load progress (`chart-load-progress` Tauri event).
/// Returns an unlisten function.
pub async fn listen_chart_progress(
    on_progress: impl Fn(LoadProgress) + 'static,
) -> Result<js_sys::Function, String> {
    use wasm_bindgen::closure::Closure;
    use wasm_bindgen::JsCast;

    let window = leptos::web_sys::window().ok_or_else(|| "no window".to_string())?;
    let tauri = js_sys::Reflect::get(&window, &"__TAURI__".into())
        .map_err(|_| "no __TAURI__".to_string())?;
    if tauri.is_undefined() || tauri.is_null() {
        return Err("Tauri no disponible".into());
    }
    let event = js_sys::Reflect::get(&tauri, &"event".into())
        .map_err(|_| "no event API".to_string())?;
    let listen = js_sys::Reflect::get(&event, &"listen".into())
        .map_err(|_| "no listen".to_string())?
        .dyn_into::<js_sys::Function>()
        .map_err(|_| "listen no es función".to_string())?;

    let cb = Closure::wrap(Box::new(move |ev: JsValue| {
        // Event shape: { event, payload, id }
        if let Ok(payload) = js_sys::Reflect::get(&ev, &"payload".into()) {
            if let Ok(p) = serde_wasm_bindgen::from_value::<LoadProgress>(payload) {
                on_progress(p);
            }
        }
    }) as Box<dyn FnMut(JsValue)>);

    let promise = listen
        .call2(
            &event,
            &JsValue::from_str("chart-load-progress"),
            cb.as_ref().unchecked_ref(),
        )
        .map_err(|e| format!("listen call: {e:?}"))?;

    // Keep closure alive for the lifetime of the listener
    cb.forget();

    let fut = wasm_bindgen_futures::JsFuture::from(js_sys::Promise::from(promise));
    let unlisten = fut
        .await
        .map_err(|e| format!("listen await: {e:?}"))?
        .dyn_into::<js_sys::Function>()
        .map_err(|_| "unlisten no es función".to_string())?;
    Ok(unlisten)
}

pub fn corr_color(c: f64) -> String {
    // -1 red, 0 neutral, +1 teal
    let c = c.clamp(-1.0, 1.0);
    if c >= 0.0 {
        let a = 0.15 + c * 0.75;
        format!("rgba(45, 212, 191, {a:.2})")
    } else {
        let a = 0.15 + (-c) * 0.75;
        format!("rgba(248, 113, 113, {a:.2})")
    }
}

/// One named series for multi-line charts.
#[derive(Debug, Clone)]
pub struct ChartSeries {
    pub label: String,
    pub color: String,
    pub points: Vec<SeriesPoint>,
    /// Emphasize portfolio line (thicker stroke).
    pub emphasis: bool,
}

/// Palette for multi-series charts (distinct, dark-UI friendly).
pub const CHART_COLORS: &[&str] = &[
    "#2dd4bf", // teal — portfolio
    "#60a5fa", // blue
    "#fbbf24", // amber
    "#f472b6", // pink
    "#a78bfa", // violet
    "#34d399", // green
    "#fb923c", // orange
    "#e879f9", // fuchsia
    "#38bdf8", // sky
    "#f87171", // red
    "#c084fc", // purple
    "#4ade80", // lime
];

/// Rebase series so first point = 100 (indexed performance).
pub fn rebase_to_100(points: &[SeriesPoint]) -> Vec<SeriesPoint> {
    let base = points
        .first()
        .map(|p| p.value)
        .filter(|v| v.abs() > 1e-12)
        .unwrap_or(1.0);
    points
        .iter()
        .map(|p| SeriesPoint {
            t: p.t,
            value: (p.value / base) * 100.0,
        })
        .collect()
}

/// Align multiple series to the **common time window** (intersection):
/// - start = max(first timestamp of each non-empty series)
/// - end   = min(last timestamp of each non-empty series)
/// Forward-fill each series onto the union of timestamps inside that window.
/// Then optionally rebase each series so the first aligned point = 100.
///
/// This fixes “defasado” charts when legs have different history start dates
/// (e.g. catalog synthetic vs Polygon live, or newly added tickers).
pub fn align_series_common_window(
    series: &[(String, Vec<SeriesPoint>)],
    indexed: bool,
) -> Vec<(String, Vec<SeriesPoint>)> {
    let non_empty: Vec<_> = series
        .iter()
        .filter(|(_, pts)| !pts.is_empty())
        .collect();
    if non_empty.is_empty() {
        return Vec::new();
    }

    let t_start = non_empty
        .iter()
        .filter_map(|(_, pts)| pts.first().map(|p| p.t))
        .max()
        .unwrap_or(0);
    let t_end = non_empty
        .iter()
        .filter_map(|(_, pts)| pts.last().map(|p| p.t))
        .min()
        .unwrap_or(t_start);
    if t_end < t_start {
        return Vec::new();
    }

    // Shared grid: all timestamps in [t_start, t_end] that appear in any series
    let mut grid: Vec<i64> = non_empty
        .iter()
        .flat_map(|(_, pts)| pts.iter().map(|p| p.t))
        .filter(|&t| t >= t_start && t <= t_end)
        .collect();
    grid.sort_unstable();
    grid.dedup();
    if grid.is_empty() {
        return Vec::new();
    }

    let mut out = Vec::with_capacity(non_empty.len());
    for (label, pts) in non_empty {
        let mut aligned = forward_fill_on_grid(pts, &grid);
        if indexed {
            aligned = rebase_to_100(&aligned);
        }
        out.push((label.clone(), aligned));
    }
    out
}

/// Forward-fill `points` onto each timestamp in `grid` (requires points sorted by t).
fn forward_fill_on_grid(points: &[SeriesPoint], grid: &[i64]) -> Vec<SeriesPoint> {
    if points.is_empty() || grid.is_empty() {
        return Vec::new();
    }
    let mut i = 0;
    let mut out = Vec::with_capacity(grid.len());
    let mut has_value = false;
    let mut last_val = 0.0_f64;
    for &t in grid {
        while i < points.len() && points[i].t <= t {
            last_val = points[i].value;
            has_value = true;
            i += 1;
        }
        if has_value {
            out.push(SeriesPoint {
                t,
                value: last_val,
            });
        }
    }
    out
}

// ── Allocation helpers (qty ↔ USD ↔ %) ───────────────────────────────────────

pub fn qty_from_usd(usd: f64, price: f64) -> Option<f64> {
    if price.is_finite() && price > 0.0 && usd.is_finite() && usd >= 0.0 {
        Some(usd / price)
    } else {
        None
    }
}

pub fn qty_from_weight_pct(pct: f64, total_value: f64, price: f64) -> Option<f64> {
    if price.is_finite() && price > 0.0 && total_value.is_finite() && total_value > 0.0 && pct.is_finite() {
        let usd = (pct / 100.0).clamp(0.0, 100.0) * total_value;
        Some(usd / price)
    } else {
        None
    }
}

pub fn weight_pct(market_value: f64, total_value: f64) -> f64 {
    if total_value > 0.0 && market_value.is_finite() {
        (market_value / total_value) * 100.0
    } else {
        0.0
    }
}

#[derive(Debug, Clone)]
pub struct MultiChartLayout {
    pub width: f64,
    pub height: f64,
    pub pad_left: f64,
    pub pad_right: f64,
    pub pad_top: f64,
    pub pad_bottom: f64,
    pub min_v: f64,
    pub max_v: f64,
    pub min_t: i64,
    pub max_t: i64,
}

impl MultiChartLayout {
    pub fn from_series(series: &[ChartSeries], width: f64, height: f64) -> Self {
        let mut min_v = f64::INFINITY;
        let mut max_v = f64::NEG_INFINITY;
        let mut min_t = i64::MAX;
        let mut max_t = i64::MIN;
        for s in series {
            for p in &s.points {
                min_v = min_v.min(p.value);
                max_v = max_v.max(p.value);
                min_t = min_t.min(p.t);
                max_t = max_t.max(p.t);
            }
        }
        if !min_v.is_finite() {
            min_v = 0.0;
            max_v = 100.0;
        }
        if min_t == i64::MAX {
            min_t = 0;
            max_t = 1;
        }
        // padding on value range
        let span = (max_v - min_v).max(1e-6);
        min_v -= span * 0.05;
        max_v += span * 0.08;
        Self {
            width,
            height,
            pad_left: 52.0,
            pad_right: 88.0,
            pad_top: 16.0,
            pad_bottom: 36.0,
            min_v,
            max_v,
            min_t,
            max_t,
        }
    }

    pub fn map_x(&self, t: i64) -> f64 {
        let span = (self.max_t - self.min_t).max(1) as f64;
        let inner = self.width - self.pad_left - self.pad_right;
        self.pad_left + ((t - self.min_t) as f64 / span) * inner
    }

    pub fn map_y(&self, v: f64) -> f64 {
        let span = (self.max_v - self.min_v).max(1e-9);
        let inner = self.height - self.pad_top - self.pad_bottom;
        self.pad_top + (1.0 - (v - self.min_v) / span) * inner
    }

    pub fn polyline(&self, points: &[SeriesPoint]) -> String {
        points
            .iter()
            .map(|p| {
                let x = self.map_x(p.t);
                let y = self.map_y(p.value);
                format!("{x:.2},{y:.2}")
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// Y ticks (about 5).
    pub fn y_ticks(&self) -> Vec<f64> {
        let n = 5;
        (0..=n)
            .map(|i| self.min_v + (self.max_v - self.min_v) * (i as f64 / n as f64))
            .collect()
    }

    /// X ticks: start, mid, end timestamps.
    pub fn x_ticks(&self) -> Vec<i64> {
        if self.max_t <= self.min_t {
            return vec![self.min_t];
        }
        let mid = self.min_t + (self.max_t - self.min_t) / 2;
        vec![self.min_t, mid, self.max_t]
    }
}

pub fn format_chart_date(ms: i64) -> String {
    // Approximate calendar date from unix ms without chrono in WASM.
    let secs = ms / 1000;
    let days = secs / 86400;
    // 1970-01-01 + days using civil algorithm
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as i64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    let y = y + if m <= 2 { 1 } else { 0 };
    format!("{:04}-{:02}-{:02}", y, m, d)
}

/// Display label for a polygon ticker key using portfolio holdings when possible.
pub fn pretty_ticker_label(ticker: &str, portfolio: Option<&Portfolio>) -> String {
    if let Some(p) = portfolio {
        if let Some(h) = p.holdings.iter().find(|h| h.market_ticker() == ticker || h.symbol == ticker) {
            return format!("{} · {}", h.symbol, h.name);
        }
    }
    // Strip X: prefix for crypto display
    if let Some(rest) = ticker.strip_prefix("X:") {
        let base = rest.trim_end_matches("USD");
        return format!("{base} · Crypto");
    }
    ticker.to_string()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LiveQuote {
    pub ticker: String,
    pub symbol: String,
    pub price: f64,
    pub day_change_pct: Option<f64>,
    pub as_of: String,
    pub source: String,
    pub is_stale_or_demo: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SettingsDto {
    pub polygon_api_key: String,
    pub poll_interval_secs: u64,
    pub api_key_configured: bool,
}



#[derive(Serialize)]
struct RemoveHoldingArgs<'a> {
    portfolio_id: &'a str,
    holding_id: &'a str,
}

#[derive(Serialize)]
struct AnalyzeArgs<'a> {
    portfolio_id: &'a str,
    top_n: Option<usize>,
}

#[derive(Serialize)]
struct SimArgs<'a> {
    portfolio_id: &'a str,
    horizon_years: Option<f64>,
    expected_return: Option<f64>,
    volatility: Option<f64>,
    paths: Option<usize>,
    steps_per_year: Option<usize>,
    seed: Option<u64>,
}

#[derive(Serialize)]
struct ExportArgs {
    portfolio_id: Option<String>,
}

#[derive(Serialize)]
struct ImportArgs<'a> {
    json: &'a str,
    overwrite: Option<bool>,
}

/// Tauri commands receive a single object; nested fields match the Rust struct fields
/// when using `#[derive(Deserialize)]` on a single arg — but Tauri 2 maps named params.
/// We pass an object whose keys match the command parameter names.

#[derive(Serialize)]
struct CmdWrap<T: Serialize> {
    input: T,
}

pub async fn list_portfolios() -> Result<Vec<Portfolio>, String> {
    invoke_cmd("list_portfolios", Empty {}).await
}

pub async fn seed_demo_if_empty() -> Result<Vec<Portfolio>, String> {
    invoke_cmd("seed_demo_if_empty", Empty {}).await
}

pub async fn create_portfolio(
    name: &str,
    description: &str,
    cash: f64,
) -> Result<Portfolio, String> {
    invoke_cmd(
        "create_portfolio",
        CmdWrap {
            input: CreateArgs {
                name,
                description: Some(description),
                currency: Some("USD"),
                cash: Some(cash),
            },
        },
    )
    .await
}

pub async fn update_portfolio(
    id: &str,
    name: Option<&str>,
    description: Option<&str>,
    cash: Option<f64>,
) -> Result<Portfolio, String> {
    invoke_cmd(
        "update_portfolio",
        CmdWrap {
            input: UpdateArgs {
                id,
                name,
                description,
                cash,
                currency: None,
            },
        },
    )
    .await
}

pub async fn delete_portfolio(id: &str) -> Result<bool, String> {
    invoke_cmd("delete_portfolio", CmdWrap { input: IdArg { id } }).await
}

pub async fn upsert_holding(
    portfolio_id: &str,
    holding_id: Option<&str>,
    symbol: &str,
    name: &str,
    asset_class: &str,
    quantity: f64,
    price: f64,
    polygon_ticker: Option<&str>,
) -> Result<Portfolio, String> {
    invoke_cmd(
        "upsert_holding",
        CmdWrap {
            input: HoldingArgs {
                portfolio_id,
                holding_id,
                symbol,
                name,
                asset_class,
                quantity,
                price,
                currency: None,
                polygon_ticker,
            },
        },
    )
    .await
}

#[derive(Debug, Clone, Serialize)]
pub struct AllocationSlice {
    pub holding_id: String,
    pub weight: f64,
}

/// Persist full allocation (cash + holdings weights summing to 1).
/// Optional `target_total` rescales the book to that USD notion (keeps prices, adjusts qty/cash).
pub async fn apply_allocation(
    portfolio_id: &str,
    cash_weight: f64,
    holdings: Vec<AllocationSlice>,
    target_total: Option<f64>,
) -> Result<Portfolio, String> {
    #[derive(Serialize)]
    struct Args<'a> {
        portfolio_id: &'a str,
        cash_weight: f64,
        holdings: Vec<AllocationSlice>,
        target_total: Option<f64>,
    }
    invoke_cmd(
        "apply_allocation",
        CmdWrap {
            input: Args {
                portfolio_id,
                cash_weight,
                holdings,
                target_total,
            },
        },
    )
    .await
}

/// When index `changed` is set to `new_w` (0..1), redistribute **unlocked** others so Σ = 1.
/// Locked slots keep their weight; `locked` is parallel to `weights` (missing → unlocked).
pub fn rebalance_weights(weights: &mut [f64], changed: usize, new_w: f64, locked: &[bool]) {
    if weights.is_empty() || changed >= weights.len() {
        return;
    }
    let is_locked = |i: usize| locked.get(i).copied().unwrap_or(false);
    // Locked rows cannot be dragged
    if is_locked(changed) {
        return;
    }

    let locked_sum: f64 = weights
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != changed && is_locked(*i))
        .map(|(_, w)| *w)
        .sum();

    let max_for_changed = (1.0 - locked_sum).max(0.0);
    let new_w = new_w.clamp(0.0, max_for_changed);

    let free: Vec<usize> = (0..weights.len())
        .filter(|&i| i != changed && !is_locked(i))
        .collect();
    let old_free: f64 = free.iter().map(|&i| weights[i].max(0.0)).sum();

    weights[changed] = new_w;
    let remaining = (1.0 - new_w - locked_sum).max(0.0);

    if free.is_empty() {
        // Only this free slot: it must absorb the residual
        weights[changed] = max_for_changed;
    } else if old_free > 1e-12 {
        for &i in &free {
            weights[i] = (weights[i].max(0.0) / old_free) * remaining;
        }
    } else {
        let each = remaining / free.len() as f64;
        for &i in &free {
            weights[i] = each;
        }
    }

    // Kill float drift while preserving locked absolute weights
    let locked_now: f64 = weights
        .iter()
        .enumerate()
        .filter(|(i, _)| is_locked(*i))
        .map(|(_, w)| *w)
        .sum();
    let free_now: f64 = weights
        .iter()
        .enumerate()
        .filter(|(i, _)| !is_locked(*i))
        .map(|(_, w)| *w)
        .sum();
    let free_target = (1.0 - locked_now).max(0.0);
    if free_now > 1e-12 && (free_now - free_target).abs() > 1e-12 {
        let scale = free_target / free_now;
        for (i, w) in weights.iter_mut().enumerate() {
            if !is_locked(i) {
                *w *= scale;
            }
        }
    }
}

#[cfg(test)]
mod rebalance_tests {
    use super::rebalance_weights;

    fn sum(w: &[f64]) -> f64 {
        w.iter().sum()
    }

    #[test]
    fn always_sums_to_one() {
        let mut w = vec![0.4, 0.3, 0.2, 0.1];
        let locks = [false; 4];
        rebalance_weights(&mut w, 0, 0.5, &locks);
        assert!((sum(&w) - 1.0).abs() < 1e-9);
        assert!((w[0] - 0.5).abs() < 1e-9);
        // Others keep relative proportions: 0.3:0.2:0.1 over remaining 0.5
        assert!((w[1] - 0.3 / 0.6 * 0.5).abs() < 1e-9);
        assert!((w[2] - 0.2 / 0.6 * 0.5).abs() < 1e-9);
        assert!((w[3] - 0.1 / 0.6 * 0.5).abs() < 1e-9);
    }

    #[test]
    fn clamp_to_full_and_zero_others() {
        let mut w = vec![0.25, 0.25, 0.5];
        let locks = [false; 3];
        rebalance_weights(&mut w, 2, 1.0, &locks);
        assert!((sum(&w) - 1.0).abs() < 1e-9);
        assert!((w[2] - 1.0).abs() < 1e-9);
        assert!(w[0].abs() < 1e-9);
        assert!(w[1].abs() < 1e-9);
    }

    #[test]
    fn from_all_zero_others_splits_evenly() {
        let mut w = vec![1.0, 0.0, 0.0];
        let locks = [false; 3];
        rebalance_weights(&mut w, 0, 0.4, &locks);
        assert!((sum(&w) - 1.0).abs() < 1e-9);
        assert!((w[0] - 0.4).abs() < 1e-9);
        assert!((w[1] - 0.3).abs() < 1e-9);
        assert!((w[2] - 0.3).abs() < 1e-9);
    }

    #[test]
    fn locked_weights_stay_put() {
        // Lock index 1 at 0.30; move index 0 from 0.40 → 0.50
        // Free others: only index 2 (was 0.30) absorbs residual 0.20
        let mut w = vec![0.40, 0.30, 0.30];
        let locks = [false, true, false];
        rebalance_weights(&mut w, 0, 0.50, &locks);
        assert!((sum(&w) - 1.0).abs() < 1e-9);
        assert!((w[0] - 0.50).abs() < 1e-9);
        assert!((w[1] - 0.30).abs() < 1e-9, "locked must not move");
        assert!((w[2] - 0.20).abs() < 1e-9);
    }

    #[test]
    fn cannot_exceed_room_left_by_locks() {
        let mut w = vec![0.20, 0.50, 0.30];
        let locks = [false, true, true]; // locked sum 0.80
        rebalance_weights(&mut w, 0, 0.90, &locks); // request more than room (0.20)
        assert!((sum(&w) - 1.0).abs() < 1e-9);
        assert!((w[0] - 0.20).abs() < 1e-9);
        assert!((w[1] - 0.50).abs() < 1e-9);
        assert!((w[2] - 0.30).abs() < 1e-9);
    }

    #[test]
    fn locked_row_is_immutable() {
        let mut w = vec![0.40, 0.30, 0.30];
        let locks = [true, false, false];
        rebalance_weights(&mut w, 0, 0.10, &locks);
        assert!((w[0] - 0.40).abs() < 1e-9);
        assert!((w[1] - 0.30).abs() < 1e-9);
        assert!((w[2] - 0.30).abs() < 1e-9);
    }
}

pub async fn list_catalog(
    category: Option<&str>,
    query: Option<&str>,
) -> Result<Vec<CatalogAsset>, String> {
    #[derive(Serialize)]
    struct Args<'a> {
        category: Option<&'a str>,
        query: Option<&'a str>,
    }
    invoke_cmd(
        "list_catalog",
        CmdWrap {
            input: Args { category, query },
        },
    )
    .await
}

pub async fn add_holding_from_catalog(
    portfolio_id: &str,
    catalog_id: &str,
    quantity: f64,
) -> Result<Portfolio, String> {
    #[derive(Serialize)]
    struct Args<'a> {
        portfolio_id: &'a str,
        catalog_id: &'a str,
        quantity: f64,
    }
    invoke_cmd(
        "add_holding_from_catalog",
        CmdWrap {
            input: Args {
                portfolio_id,
                catalog_id,
                quantity,
            },
        },
    )
    .await
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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

pub async fn search_assets(query: &str, limit: usize) -> Result<Vec<AssetSearchHit>, String> {
    #[derive(Serialize)]
    struct Args<'a> {
        query: &'a str,
        limit: Option<usize>,
    }
    invoke_cmd(
        "search_assets",
        CmdWrap {
            input: Args {
                query,
                limit: Some(limit),
            },
        },
    )
    .await
}

pub async fn add_asset_to_portfolio(
    portfolio_id: &str,
    hit: &AssetSearchHit,
    quantity: f64,
) -> Result<Portfolio, String> {
    #[derive(Serialize)]
    struct Args<'a> {
        portfolio_id: &'a str,
        symbol: &'a str,
        name: &'a str,
        polygon_ticker: &'a str,
        asset_class: Option<&'a str>,
        quantity: f64,
        price: Option<f64>,
        currency: Option<&'a str>,
    }
    invoke_cmd(
        "add_asset_to_portfolio",
        CmdWrap {
            input: Args {
                portfolio_id,
                symbol: &hit.symbol,
                name: &hit.name,
                polygon_ticker: &hit.polygon_ticker,
                asset_class: Some(&hit.asset_class),
                quantity,
                price: hit.seed_price,
                currency: Some(&hit.currency),
            },
        },
    )
    .await
}

pub async fn get_portfolio_history(
    portfolio_id: &str,
    days: i64,
) -> Result<PortfolioHistoryResult, String> {
    #[derive(Serialize)]
    struct Args<'a> {
        portfolio_id: &'a str,
        days: Option<i64>,
    }
    invoke_cmd(
        "get_portfolio_history",
        CmdWrap {
            input: Args {
                portfolio_id,
                days: Some(days),
            },
        },
    )
    .await
}

pub async fn refresh_live_quotes(
    portfolio_id: Option<&str>,
    category: Option<&str>,
) -> Result<std::collections::HashMap<String, LiveQuote>, String> {
    #[derive(Serialize)]
    struct Args<'a> {
        portfolio_id: Option<&'a str>,
        category: Option<&'a str>,
    }
    invoke_cmd(
        "refresh_live_quotes",
        CmdWrap {
            input: Args {
                portfolio_id,
                category,
            },
        },
    )
    .await
}

pub async fn get_app_settings() -> Result<SettingsDto, String> {
    invoke_cmd("get_app_settings", Empty {}).await
}

pub async fn save_app_settings(
    polygon_api_key: Option<&str>,
    poll_interval_secs: Option<u64>,
) -> Result<SettingsDto, String> {
    #[derive(Serialize)]
    struct Args<'a> {
        polygon_api_key: Option<&'a str>,
        poll_interval_secs: Option<u64>,
    }
    invoke_cmd(
        "save_app_settings",
        CmdWrap {
            input: Args {
                polygon_api_key,
                poll_interval_secs,
            },
        },
    )
    .await
}



pub async fn remove_holding(portfolio_id: &str, holding_id: &str) -> Result<Portfolio, String> {
    invoke_cmd(
        "remove_holding",
        CmdWrap {
            input: RemoveHoldingArgs {
                portfolio_id,
                holding_id,
            },
        },
    )
    .await
}

pub async fn analyze_exposure(portfolio_id: &str, top_n: usize) -> Result<ExposureReport, String> {
    invoke_cmd(
        "analyze_exposure",
        CmdWrap {
            input: AnalyzeArgs {
                portfolio_id,
                top_n: Some(top_n),
            },
        },
    )
    .await
}

pub async fn simulate_portfolio(
    portfolio_id: &str,
    horizon_years: f64,
    expected_return: f64,
    volatility: f64,
    paths: usize,
    seed: u64,
) -> Result<SimulationResult, String> {
    invoke_cmd(
        "simulate_portfolio",
        CmdWrap {
            input: SimArgs {
                portfolio_id,
                horizon_years: Some(horizon_years),
                expected_return: Some(expected_return),
                volatility: Some(volatility),
                paths: Some(paths),
                steps_per_year: Some(12),
                seed: Some(seed),
            },
        },
    )
    .await
}

pub async fn export_portfolios(portfolio_id: Option<String>) -> Result<String, String> {
    invoke_string(
        "export_portfolios_cmd",
        CmdWrap {
            input: ExportArgs { portfolio_id },
        },
    )
    .await
}

pub async fn import_portfolios(json: &str, overwrite: bool) -> Result<ImportResult, String> {
    invoke_cmd(
        "import_portfolios_cmd",
        CmdWrap {
            input: ImportArgs {
                json,
                overwrite: Some(overwrite),
            },
        },
    )
    .await
}

pub fn format_money(v: f64, currency: &str) -> String {
    let abs = v.abs();
    let formatted = if abs >= 1_000_000.0 {
        format!("{:.2}M", v / 1_000_000.0)
    } else if abs >= 10_000.0 {
        format!("{:.2}", v)
    } else {
        format!("{:.2}", v)
    };
    format!("{currency} {formatted}")
}

pub fn format_pct(weight: f64) -> String {
    format!("{:.1}%", weight * 100.0)
}

pub fn format_num(v: f64) -> String {
    format!("{:.2}", v)
}
