//! Tauri commands — thin wrappers over domain + storage + market.

use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::domain::catalog::{self, CatalogAsset};
use crate::domain::exposure::ExposureReport;
use crate::domain::portfolio::{new_id, now_iso, AssetClass, Holding, Portfolio, PortfolioStore};
use crate::domain::simulation::{SimulationParams, SimulationResult};
use crate::market::service::{
    AssetSearchHit, LoadProgress, MarketService, PortfolioHistoryResult, QuoteMap,
    TickerHistoryResult,
};
use crate::storage::{
    load_settings, load_store, save_settings as persist_settings, save_store, AppSettings,
};

pub struct AppState {
    pub store: Mutex<PortfolioStore>,
    pub data_dir: Mutex<Option<std::path::PathBuf>>,
    pub market: Arc<MarketService>,
    pub settings: Mutex<AppSettings>,
}

impl AppState {
    pub fn new() -> Self {
        let env_key = std::env::var("POLYGON_API_KEY").ok();
        Self {
            store: Mutex::new(PortfolioStore::new()),
            data_dir: Mutex::new(None),
            market: Arc::new(MarketService::new(env_key)),
            settings: Mutex::new(AppSettings::default()),
        }
    }
}

fn with_store_mut<F, T>(state: &AppState, f: F) -> Result<T, String>
where
    F: FnOnce(&mut PortfolioStore) -> Result<T, String>,
{
    let mut store = state
        .store
        .lock()
        .map_err(|_| "lock del store falló".to_string())?;
    let result = f(&mut store)?;
    if let Ok(dir_guard) = state.data_dir.lock() {
        if let Some(dir) = dir_guard.as_ref() {
            save_store(dir, &store)?;
        }
    }
    Ok(result)
}

fn with_store<F, T>(state: &AppState, f: F) -> Result<T, String>
where
    F: FnOnce(&PortfolioStore) -> Result<T, String>,
{
    let store = state
        .store
        .lock()
        .map_err(|_| "lock del store falló".to_string())?;
    f(&store)
}

/// Initialize data dir and load persisted store (called on setup).
pub fn init_from_app(app: &AppHandle, state: &AppState) -> Result<(), String> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("app_data_dir: {e}"))?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let loaded = load_store(&dir)?;
    let settings = load_settings(&dir)?;
    {
        let mut s = state.store.lock().map_err(|_| "lock".to_string())?;
        *s = loaded;
    }
    {
        let mut d = state.data_dir.lock().map_err(|_| "lock".to_string())?;
        *d = Some(dir);
    }
    {
        let mut st = state.settings.lock().map_err(|_| "lock".to_string())?;
        *st = settings.clone();
    }
    if !settings.polygon_api_key.is_empty() {
        state
            .market
            .set_api_key(Some(settings.polygon_api_key.clone()));
    }
    Ok(())
}

// ── DTOs ──────────────────────────────────────────────────────────────────────

#[derive(Debug, Deserialize)]
pub struct CreatePortfolioInput {
    pub name: String,
    pub description: Option<String>,
    pub currency: Option<String>,
    pub cash: Option<f64>,
}

#[derive(Debug, Deserialize)]
pub struct UpdatePortfolioInput {
    pub id: String,
    pub name: Option<String>,
    pub description: Option<String>,
    pub cash: Option<f64>,
    pub currency: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpsertHoldingInput {
    pub portfolio_id: String,
    pub holding_id: Option<String>,
    pub symbol: String,
    pub name: String,
    pub asset_class: String,
    pub quantity: f64,
    pub price: f64,
    pub currency: Option<String>,
    pub polygon_ticker: Option<String>,
}

/// One slice of the allocation pie (weight in 0..1).
#[derive(Debug, Clone, Deserialize)]
pub struct AllocationSlice {
    pub holding_id: String,
    pub weight: f64,
}

/// Apply a full allocation: cash_weight + Σ holding weights ≈ 1.
/// Quantities are recomputed as weight × total / price so the book stays self-consistent.
/// If `target_total` is set (> 0), that USD notion is used instead of the current portfolio value
/// (lets the user design a book starting from e.g. $10_000).
#[derive(Debug, Deserialize)]
pub struct ApplyAllocationInput {
    pub portfolio_id: String,
    pub cash_weight: f64,
    pub holdings: Vec<AllocationSlice>,
    #[serde(default)]
    pub target_total: Option<f64>,
}

#[derive(Debug, Deserialize)]
pub struct AddFromCatalogInput {
    pub portfolio_id: String,
    pub catalog_id: String,
    pub quantity: f64,
}

#[derive(Debug, Deserialize)]
pub struct SearchAssetsInput {
    pub query: String,
    pub limit: Option<usize>,
}

#[derive(Debug, Deserialize)]
pub struct AddAssetInput {
    pub portfolio_id: String,
    pub symbol: String,
    pub name: String,
    pub polygon_ticker: String,
    pub asset_class: Option<String>,
    pub quantity: f64,
    pub price: Option<f64>,
    pub currency: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CatalogQuery {
    pub category: Option<String>,
    pub query: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct HistoryInput {
    pub ticker: String,
    pub days: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct PortfolioHistoryInput {
    pub portfolio_id: String,
    pub days: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct RefreshQuotesInput {
    pub portfolio_id: Option<String>,
    pub category: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SettingsDto {
    pub polygon_api_key: String,
    pub poll_interval_secs: u64,
    pub api_key_configured: bool,
}

#[derive(Debug, Deserialize)]
pub struct SaveSettingsInput {
    pub polygon_api_key: Option<String>,
    pub poll_interval_secs: Option<u64>,
}

#[derive(Debug, Deserialize)]
pub struct RemoveHoldingInput {
    pub portfolio_id: String,
    pub holding_id: String,
}

#[derive(Debug, Deserialize)]
pub struct PortfolioIdInput {
    pub id: String,
}

#[derive(Debug, Deserialize)]
pub struct AnalyzeInput {
    pub portfolio_id: String,
    pub top_n: Option<usize>,
}

#[derive(Debug, Deserialize)]
pub struct SimulateInput {
    pub portfolio_id: String,
    pub horizon_years: Option<f64>,
    pub expected_return: Option<f64>,
    pub volatility: Option<f64>,
    pub paths: Option<usize>,
    pub steps_per_year: Option<usize>,
    pub seed: Option<u64>,
}

#[derive(Debug, Deserialize)]
pub struct ExportInput {
    /// If set, export only this portfolio; else all.
    pub portfolio_id: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ImportInput {
    pub json: String,
    pub overwrite: Option<bool>,
}

#[derive(Debug, Serialize)]
pub struct ImportResult {
    pub imported_count: usize,
    pub portfolios: Vec<Portfolio>,
}

// ── Commands ──────────────────────────────────────────────────────────────────

#[tauri::command]
pub fn list_portfolios(state: State<'_, AppState>) -> Result<Vec<Portfolio>, String> {
    with_store(&state, |s| Ok(service::list(s)))
}

#[tauri::command]
pub fn get_portfolio(
    state: State<'_, AppState>,
    input: PortfolioIdInput,
) -> Result<Portfolio, String> {
    with_store(&state, |s| {
        s.get(&input.id)
            .cloned()
            .ok_or_else(|| format!("portfolio no encontrado: {}", input.id))
    })
}

#[tauri::command]
pub fn create_portfolio(
    state: State<'_, AppState>,
    input: CreatePortfolioInput,
) -> Result<Portfolio, String> {
    with_store_mut(&state, |s| service::create(s, input))
}

#[tauri::command]
pub fn update_portfolio(
    state: State<'_, AppState>,
    input: UpdatePortfolioInput,
) -> Result<Portfolio, String> {
    with_store_mut(&state, |s| {
        let p = s
            .get_mut(&input.id)
            .ok_or_else(|| format!("portfolio no encontrado: {}", input.id))?;
        if let Some(name) = input.name {
            let name = name.trim().to_string();
            if name.is_empty() {
                return Err("el nombre no puede estar vacío".into());
            }
            p.name = name;
        }
        if let Some(d) = input.description {
            p.description = d;
        }
        if let Some(c) = input.cash {
            p.cash = c.max(0.0);
        }
        if let Some(cur) = input.currency {
            p.currency = cur.to_ascii_uppercase();
        }
        p.updated_at = now_iso();
        Ok(p.clone())
    })
}

#[tauri::command]
pub fn delete_portfolio(
    state: State<'_, AppState>,
    input: PortfolioIdInput,
) -> Result<bool, String> {
    with_store_mut(&state, |s| Ok(service::delete(s, &input.id)))
}

#[tauri::command]
pub fn upsert_holding(
    state: State<'_, AppState>,
    input: UpsertHoldingInput,
) -> Result<Portfolio, String> {
    with_store_mut(&state, |s| service::upsert_holding(s, input))
}

#[tauri::command]
pub fn remove_holding(
    state: State<'_, AppState>,
    input: RemoveHoldingInput,
) -> Result<Portfolio, String> {
    with_store_mut(&state, |s| {
        let p = s
            .get_mut(&input.portfolio_id)
            .ok_or_else(|| format!("portfolio no encontrado: {}", input.portfolio_id))?;
        if !p.remove_holding(&input.holding_id) {
            return Err(format!("holding no encontrado: {}", input.holding_id));
        }
        p.updated_at = now_iso();
        Ok(p.clone())
    })
}

#[tauri::command]
pub fn apply_allocation(
    state: State<'_, AppState>,
    input: ApplyAllocationInput,
) -> Result<Portfolio, String> {
    with_store_mut(&state, |s| service::apply_allocation(s, input))
}

#[tauri::command]
pub fn analyze_exposure(
    state: State<'_, AppState>,
    input: AnalyzeInput,
) -> Result<ExposureReport, String> {
    with_store(&state, |s| service::analyze(s, &input.portfolio_id, input.top_n.unwrap_or(3)))
}

#[tauri::command]
pub fn simulate_portfolio(
    state: State<'_, AppState>,
    input: SimulateInput,
) -> Result<SimulationResult, String> {
    with_store(&state, |s| service::simulate(s, &input))
}

#[tauri::command]
pub fn export_portfolios_cmd(
    state: State<'_, AppState>,
    input: ExportInput,
) -> Result<String, String> {
    with_store(&state, |s| {
        service::export_json(s, input.portfolio_id.as_deref())
    })
}

#[tauri::command]
pub fn import_portfolios_cmd(
    state: State<'_, AppState>,
    input: ImportInput,
) -> Result<ImportResult, String> {
    let overwrite = input.overwrite.unwrap_or(true);
    with_store_mut(&state, |s| service::import_json(s, &input.json, overwrite))
}

/// Seed a demo mixed portfolio if the store is empty (helpful first-run UX).
#[tauri::command]
pub fn seed_demo_if_empty(state: State<'_, AppState>) -> Result<Vec<Portfolio>, String> {
    with_store_mut(&state, |s| Ok(service::seed_demo_if_empty(s)))
}

// ── Catalog + Market ─────────────────────────────────────────────────────────

#[tauri::command]
pub fn list_catalog(input: CatalogQuery) -> Result<Vec<CatalogAsset>, String> {
    Ok(catalog::filter_catalog(
        input.category.as_deref(),
        input.query.as_deref(),
    ))
}

#[tauri::command]
pub fn list_catalog_categories() -> Result<Vec<serde_json::Value>, String> {
    use crate::domain::catalog::CatalogCategory;
    let cats = [
        CatalogCategory::Stocks,
        CatalogCategory::Crypto,
        CatalogCategory::Rwa,
        CatalogCategory::Bonds,
        CatalogCategory::Commodities,
        CatalogCategory::Etfs,
    ];
    Ok(cats
        .into_iter()
        .map(|c| {
            serde_json::json!({
                "id": c.as_str(),
                "label": c.label_es(),
            })
        })
        .collect())
}

#[tauri::command]
pub fn add_holding_from_catalog(
    state: State<'_, AppState>,
    input: AddFromCatalogInput,
) -> Result<Portfolio, String> {
    with_store_mut(&state, |s| {
        service::add_from_catalog(s, &input.portfolio_id, &input.catalog_id, input.quantity)
    })
}

/// Free-text asset search (catalog + Polygon). Try “nu bank”, “meli”, “AAPL”…
#[tauri::command]
pub async fn search_assets(
    state: State<'_, AppState>,
    input: SearchAssetsInput,
) -> Result<Vec<AssetSearchHit>, String> {
    state
        .market
        .search_assets(&input.query, input.limit.unwrap_or(20))
        .await
}

/// Add any searched asset (catalog or Polygon result) to a portfolio.
#[tauri::command]
pub async fn add_asset_to_portfolio(
    state: State<'_, AppState>,
    input: AddAssetInput,
) -> Result<Portfolio, String> {
    if !input.quantity.is_finite() || input.quantity <= 0.0 {
        return Err("quantity debe ser > 0".into());
    }
    let poly = input.polygon_ticker.trim().to_string();
    if poly.is_empty() {
        return Err("polygon_ticker requerido".into());
    }
    let symbol = if input.symbol.trim().is_empty() {
        poly.clone()
    } else {
        input.symbol.trim().to_ascii_uppercase()
    };
    let name = if input.name.trim().is_empty() {
        symbol.clone()
    } else {
        input.name.trim().to_string()
    };
    let asset_class = input
        .asset_class
        .as_deref()
        .and_then(AssetClass::from_str_loose)
        .unwrap_or(AssetClass::Equity);
    let currency = input
        .currency
        .unwrap_or_else(|| "USD".into())
        .to_ascii_uppercase();

    let price = if let Some(p) = input.price.filter(|p| p.is_finite() && *p > 0.0) {
        p
    } else {
        state
            .market
            .resolve_price(&poly, None)
            .await
            .max(0.0)
    };
    // If still zero, try catalog seed
    let price = if price > 0.0 {
        price
    } else {
        catalog::find_by_symbol(&symbol)
            .map(|a| a.seed_price)
            .unwrap_or(1.0)
    };

    with_store_mut(&state, |s| {
        service::add_asset(
            s,
            &input.portfolio_id,
            &symbol,
            &name,
            asset_class,
            &poly,
            input.quantity,
            price,
            &currency,
        )
    })
}

#[tauri::command]
pub async fn get_ticker_history(
    state: State<'_, AppState>,
    input: HistoryInput,
) -> Result<TickerHistoryResult, String> {
    let days = input.days.unwrap_or(90);
    state.market.ticker_history(&input.ticker, days).await
}

#[tauri::command]
pub async fn get_portfolio_history(
    app: AppHandle,
    state: State<'_, AppState>,
    input: PortfolioHistoryInput,
) -> Result<PortfolioHistoryResult, String> {
    let days = input.days.unwrap_or(90);
    let portfolio = {
        let store = state
            .store
            .lock()
            .map_err(|_| "lock del store falló".to_string())?;
        store
            .get(&input.portfolio_id)
            .cloned()
            .ok_or_else(|| format!("portfolio no encontrado: {}", input.portfolio_id))?
    };
    let app2 = app.clone();
    state
        .market
        .portfolio_history_with_progress(&portfolio, days, move |p: LoadProgress| {
            let _ = app2.emit("chart-load-progress", &p);
        })
        .await
}

#[tauri::command]
pub async fn refresh_live_quotes(
    state: State<'_, AppState>,
    input: RefreshQuotesInput,
) -> Result<QuoteMap, String> {
    let mut tickers: Vec<String> = Vec::new();

    if let Some(pid) = input.portfolio_id.as_ref() {
        let store = state
            .store
            .lock()
            .map_err(|_| "lock del store falló".to_string())?;
        if let Some(p) = store.get(pid) {
            for h in &p.holdings {
                tickers.push(h.market_ticker().to_string());
            }
        }
    }

    if let Some(cat) = input.category.as_ref() {
        for a in catalog::filter_catalog(Some(cat), None) {
            tickers.push(a.polygon_ticker);
        }
        tickers.truncate(40);
    }

    if tickers.is_empty() && input.portfolio_id.is_none() && input.category.is_none() {
        // default: all portfolio holdings across store
        let store = state
            .store
            .lock()
            .map_err(|_| "lock del store falló".to_string())?;
        for p in &store.portfolios {
            for h in &p.holdings {
                tickers.push(h.market_ticker().to_string());
            }
        }
    }

    tickers.sort();
    tickers.dedup();
    let quotes = state.market.refresh_quotes(&tickers).await?;

    // Apply to store + persist
    {
        let mut store = state
            .store
            .lock()
            .map_err(|_| "lock del store falló".to_string())?;
        for p in &mut store.portfolios {
            MarketService::apply_quotes_to_portfolio(p, &quotes);
            p.updated_at = now_iso();
        }
        if let Ok(dir_guard) = state.data_dir.lock() {
            if let Some(dir) = dir_guard.as_ref() {
                save_store(dir, &store)?;
            }
        }
    }

    Ok(quotes)
}

#[tauri::command]
pub fn get_cached_quotes(state: State<'_, AppState>) -> Result<QuoteMap, String> {
    Ok(state.market.cached_quotes())
}

#[tauri::command]
pub fn get_app_settings(state: State<'_, AppState>) -> Result<SettingsDto, String> {
    let s = state
        .settings
        .lock()
        .map_err(|_| "lock".to_string())?
        .clone();
    let key = s.polygon_api_key;
    let configured = !key.is_empty() || state.market.api_key_set();
    // Never echo full key to UI — mask except last 4
    let masked = if key.is_empty() {
        String::new()
    } else if key.len() <= 4 {
        "****".into()
    } else {
        format!("****{}", &key[key.len() - 4..])
    };
    Ok(SettingsDto {
        polygon_api_key: masked,
        poll_interval_secs: s.poll_interval_secs,
        api_key_configured: configured,
    })
}

#[tauri::command]
pub fn save_app_settings(
    state: State<'_, AppState>,
    input: SaveSettingsInput,
) -> Result<SettingsDto, String> {
    let mut s = state
        .settings
        .lock()
        .map_err(|_| "lock".to_string())?
        .clone();
    if let Some(k) = input.polygon_api_key {
        let k = k.trim().to_string();
        // Ignore masked placeholder re-saves
        if !k.is_empty() && !k.starts_with("****") {
            s.polygon_api_key = k;
        }
    }
    if let Some(secs) = input.poll_interval_secs {
        s.poll_interval_secs = secs.clamp(10, 600);
    }
    state.market.set_api_key(if s.polygon_api_key.is_empty() {
        None
    } else {
        Some(s.polygon_api_key.clone())
    });
    if let Ok(dir_guard) = state.data_dir.lock() {
        if let Some(dir) = dir_guard.as_ref() {
            persist_settings(dir, &s)?;
        }
    }
    {
        let mut st = state.settings.lock().map_err(|_| "lock".to_string())?;
        *st = s.clone();
    }
    // Build DTO without re-entering command
    let key = s.polygon_api_key;
    let configured = !key.is_empty();
    let masked = if key.is_empty() {
        String::new()
    } else if key.len() <= 4 {
        "****".into()
    } else {
        format!("****{}", &key[key.len() - 4..])
    };
    Ok(SettingsDto {
        polygon_api_key: masked,
        poll_interval_secs: s.poll_interval_secs,
        api_key_configured: configured,
    })
}

/// Pure service-layer operations used by commands (testable without WebView).
pub mod service {
    use super::*;
    use crate::domain::exposure::compute_exposure;
    use crate::domain::migration::{export_to_json, import_from_json, import_portfolios};
    use crate::domain::simulation::run_simulation;

    pub fn list(store: &PortfolioStore) -> Vec<Portfolio> {
        store.portfolios.clone()
    }

    pub fn create(
        store: &mut PortfolioStore,
        input: CreatePortfolioInput,
    ) -> Result<Portfolio, String> {
        let name = input.name.trim().to_string();
        if name.is_empty() {
            return Err("el nombre no puede estar vacío".into());
        }
        let now = now_iso();
        let portfolio = Portfolio {
            id: new_id("p"),
            name,
            description: input.description.unwrap_or_default(),
            holdings: vec![],
            cash: input.cash.unwrap_or(0.0).max(0.0),
            currency: input
                .currency
                .unwrap_or_else(|| "USD".into())
                .to_ascii_uppercase(),
            created_at: now.clone(),
            updated_at: now,
        };
        store.upsert(portfolio.clone());
        Ok(portfolio)
    }

    pub fn delete(store: &mut PortfolioStore, id: &str) -> bool {
        store.delete(id)
    }

    /// Apply weights (cash + holdings) that sum to ~1.0; recompute qty from
    /// weight × total_value / price so the portfolio stays valuation-consistent.
    pub fn apply_allocation(
        store: &mut PortfolioStore,
        input: ApplyAllocationInput,
    ) -> Result<Portfolio, String> {
        let p = store
            .get_mut(&input.portfolio_id)
            .ok_or_else(|| format!("portfolio no encontrado: {}", input.portfolio_id))?;

        if input.holdings.is_empty() && input.cash_weight <= 0.0 {
            return Err("asignación vacía".into());
        }

        // Normalize weights to sum 1 (tolerate small float drift)
        let mut cash_w = input.cash_weight.max(0.0);
        let mut slices: Vec<(String, f64)> = input
            .holdings
            .iter()
            .map(|s| (s.holding_id.clone(), s.weight.max(0.0)))
            .collect();
        let sum: f64 = cash_w + slices.iter().map(|(_, w)| *w).sum::<f64>();
        if sum < 1e-12 {
            return Err("la suma de pesos debe ser > 0".into());
        }
        cash_w /= sum;
        for (_, w) in &mut slices {
            *w /= sum;
        }

        let current = p.total_value().max(0.0);
        let total = match input.target_total {
            Some(t) if t.is_finite() && t > 1e-9 => t,
            _ if current > 1e-9 => current,
            _ => 1.0,
        };

        p.cash = cash_w * total;
        for (hid, w) in &slices {
            let Some(h) = p.find_holding_mut(hid) else {
                return Err(format!("holding no encontrado: {hid}"));
            };
            let px = if h.price.is_finite() && h.price > 0.0 {
                h.price
            } else {
                1.0
            };
            h.quantity = (*w * total) / px;
        }
        // Zero out holdings not mentioned? Keep as-is only those listed — require full list
        // If some holdings missing from slices, set their weight to 0
        let listed: std::collections::HashSet<_> =
            slices.iter().map(|(id, _)| id.clone()).collect();
        for h in &mut p.holdings {
            if !listed.contains(&h.id) {
                h.quantity = 0.0;
            }
        }
        p.updated_at = now_iso();
        Ok(p.clone())
    }

    pub fn upsert_holding(
        store: &mut PortfolioStore,
        input: UpsertHoldingInput,
    ) -> Result<Portfolio, String> {
        let asset_class = AssetClass::from_str_loose(&input.asset_class)
            .ok_or_else(|| format!("asset_class inválido: {}", input.asset_class))?;
        if input.symbol.trim().is_empty() {
            return Err("symbol requerido".into());
        }
        if !input.quantity.is_finite() || input.quantity < 0.0 {
            return Err("quantity inválida".into());
        }
        if !input.price.is_finite() || input.price < 0.0 {
            return Err("price inválido".into());
        }

        let p = store
            .get_mut(&input.portfolio_id)
            .ok_or_else(|| format!("portfolio no encontrado: {}", input.portfolio_id))?;

        let currency = input
            .currency
            .clone()
            .unwrap_or_else(|| p.currency.clone());

        let poly = input
            .polygon_ticker
            .clone()
            .or_else(|| {
                catalog::find_by_symbol(&input.symbol).map(|a| a.polygon_ticker)
            });

        if let Some(hid) = input.holding_id.as_ref() {
            if let Some(h) = p.find_holding_mut(hid) {
                h.symbol = input.symbol.trim().to_ascii_uppercase();
                h.name = input.name.trim().to_string();
                h.asset_class = asset_class;
                h.quantity = input.quantity;
                h.price = input.price;
                h.currency = currency;
                if poly.is_some() {
                    h.polygon_ticker = poly;
                }
                p.updated_at = now_iso();
                return Ok(p.clone());
            }
        }

        p.holdings.push(Holding {
            id: new_id("h"),
            symbol: input.symbol.trim().to_ascii_uppercase(),
            name: input.name.trim().to_string(),
            asset_class,
            quantity: input.quantity,
            price: input.price,
            currency,
            polygon_ticker: poly,
            price_updated_at: None,
            day_change_pct: None,
        });
        p.updated_at = now_iso();
        Ok(p.clone())
    }

    pub fn add_from_catalog(
        store: &mut PortfolioStore,
        portfolio_id: &str,
        catalog_id: &str,
        quantity: f64,
    ) -> Result<Portfolio, String> {
        if !quantity.is_finite() || quantity <= 0.0 {
            return Err("quantity debe ser > 0".into());
        }
        let asset = catalog::find_by_symbol(catalog_id)
            .or_else(|| {
                catalog::builtin_catalog()
                    .into_iter()
                    .find(|a| a.id.eq_ignore_ascii_case(catalog_id))
            })
            .ok_or_else(|| format!("activo de catálogo no encontrado: {catalog_id}"))?;

        add_asset(
            store,
            portfolio_id,
            &asset.symbol,
            &asset.name,
            asset.asset_class,
            &asset.polygon_ticker,
            quantity,
            asset.seed_price,
            &asset.currency,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn add_asset(
        store: &mut PortfolioStore,
        portfolio_id: &str,
        symbol: &str,
        name: &str,
        asset_class: AssetClass,
        polygon_ticker: &str,
        quantity: f64,
        price: f64,
        currency: &str,
    ) -> Result<Portfolio, String> {
        if !quantity.is_finite() || quantity <= 0.0 {
            return Err("quantity debe ser > 0".into());
        }
        let p = store
            .get_mut(portfolio_id)
            .ok_or_else(|| format!("portfolio no encontrado: {portfolio_id}"))?;

        // Merge quantity if same polygon ticker already held
        if let Some(existing) = p
            .holdings
            .iter_mut()
            .find(|h| h.market_ticker() == polygon_ticker)
        {
            existing.quantity += quantity;
            if price > 0.0 {
                existing.price = price;
            }
            existing.name = name.to_string();
            p.updated_at = now_iso();
            return Ok(p.clone());
        }

        p.holdings.push(Holding {
            id: new_id("h"),
            symbol: symbol.to_ascii_uppercase(),
            name: name.to_string(),
            asset_class,
            quantity,
            price: price.max(0.0),
            currency: currency.to_ascii_uppercase(),
            polygon_ticker: Some(polygon_ticker.to_string()),
            price_updated_at: None,
            day_change_pct: None,
        });
        p.updated_at = now_iso();
        Ok(p.clone())
    }

    pub fn analyze(
        store: &PortfolioStore,
        portfolio_id: &str,
        top_n: usize,
    ) -> Result<ExposureReport, String> {
        let p = store
            .get(portfolio_id)
            .ok_or_else(|| format!("portfolio no encontrado: {portfolio_id}"))?;
        Ok(compute_exposure(p, top_n))
    }

    pub fn simulate(
        store: &PortfolioStore,
        input: &SimulateInput,
    ) -> Result<SimulationResult, String> {
        let p = store
            .get(&input.portfolio_id)
            .ok_or_else(|| format!("portfolio no encontrado: {}", input.portfolio_id))?;
        let defaults = SimulationParams::default();
        let params = SimulationParams {
            horizon_years: input.horizon_years.unwrap_or(defaults.horizon_years),
            expected_return: input.expected_return.unwrap_or(defaults.expected_return),
            volatility: input.volatility.unwrap_or(defaults.volatility),
            paths: input.paths.unwrap_or(defaults.paths),
            steps_per_year: input.steps_per_year.unwrap_or(defaults.steps_per_year),
            seed: input.seed.unwrap_or(defaults.seed),
        };
        Ok(run_simulation(p, &params))
    }

    pub fn export_json(
        store: &PortfolioStore,
        portfolio_id: Option<&str>,
    ) -> Result<String, String> {
        let list: Vec<Portfolio> = if let Some(id) = portfolio_id {
            let p = store
                .get(id)
                .ok_or_else(|| format!("portfolio no encontrado: {id}"))?
                .clone();
            vec![p]
        } else {
            store.portfolios.clone()
        };
        export_to_json(&list, &now_iso())
    }

    pub fn import_json(
        store: &mut PortfolioStore,
        json: &str,
        overwrite: bool,
    ) -> Result<ImportResult, String> {
        let portfolios = import_from_json(json)?;
        let count = import_portfolios(store, portfolios, overwrite);
        Ok(ImportResult {
            imported_count: count,
            portfolios: store.portfolios.clone(),
        })
    }

    /// Build the first-run demo portfolio (6 mixed holdings with unique ids).
    pub fn seed_demo_if_empty(store: &mut PortfolioStore) -> Vec<Portfolio> {
        if !store.portfolios.is_empty() {
            return store.portfolios.clone();
        }
        let now = now_iso();
        let specs: [(&str, &str, AssetClass, f64, f64); 6] = [
            ("AAPL", "Apple Inc.", AssetClass::Equity, 15.0, 190.0),
            ("MSFT", "Microsoft", AssetClass::Equity, 8.0, 420.0),
            ("BTC", "Bitcoin", AssetClass::Crypto, 0.25, 65_000.0),
            ("ETH", "Ethereum", AssetClass::Crypto, 2.0, 3_200.0),
            ("BND", "Vanguard Total Bond", AssetClass::Bond, 40.0, 72.0),
            ("GLD", "SPDR Gold Shares", AssetClass::Commodity, 5.0, 210.0),
        ];
        let holdings: Vec<Holding> = specs
            .into_iter()
            .map(|(symbol, name, asset_class, quantity, price)| {
                let poly = catalog::find_by_symbol(symbol).map(|a| a.polygon_ticker);
                Holding {
                    id: new_id("h"),
                    symbol: symbol.into(),
                    name: name.into(),
                    asset_class,
                    quantity,
                    price,
                    currency: "USD".into(),
                    polygon_ticker: poly,
                    price_updated_at: None,
                    day_change_pct: None,
                }
            })
            .collect();
        let demo = Portfolio {
            id: new_id("p"),
            name: "Demo Quant Mix".into(),
            description: "Portfolio de ejemplo: acciones, crypto y bonos".into(),
            holdings,
            cash: 1_500.0,
            currency: "USD".into(),
            created_at: now.clone(),
            updated_at: now,
        };
        store.upsert(demo);
        store.portfolios.clone()
    }
}

/// Integration-style tests exercising the service layer (same path as Tauri commands).
#[cfg(test)]
mod command_logic_tests {
    use super::service;
    use super::{
        AllocationSlice, ApplyAllocationInput, CreatePortfolioInput, SimulateInput,
        UpsertHoldingInput,
    };
    use crate::domain::portfolio::PortfolioStore;
    use crate::storage::{load_store, save_store};
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn apply_allocation_rescales_qty_and_cash_to_weights() {
        let mut store = PortfolioStore::new();
        let p = service::create(
            &mut store,
            CreatePortfolioInput {
                name: "Alloc".into(),
                description: None,
                currency: Some("USD".into()),
                cash: Some(1_000.0),
            },
        )
        .expect("create");
        let p = service::upsert_holding(
            &mut store,
            UpsertHoldingInput {
                portfolio_id: p.id.clone(),
                holding_id: None,
                symbol: "AAA".into(),
                name: "A".into(),
                asset_class: "equity".into(),
                quantity: 10.0,
                price: 100.0, // 1000
                currency: None,
                polygon_ticker: None,
            },
        )
        .expect("aaa");
        let p = service::upsert_holding(
            &mut store,
            UpsertHoldingInput {
                portfolio_id: p.id.clone(),
                holding_id: None,
                symbol: "BBB".into(),
                name: "B".into(),
                asset_class: "equity".into(),
                quantity: 20.0,
                price: 50.0, // 1000
                currency: None,
                polygon_ticker: None,
            },
        )
        .expect("bbb");
        // total = 1000 cash + 1000 + 1000 = 3000
        assert!((p.total_value() - 3_000.0).abs() < 1e-6);
        let a_id = p.holdings.iter().find(|h| h.symbol == "AAA").unwrap().id.clone();
        let b_id = p.holdings.iter().find(|h| h.symbol == "BBB").unwrap().id.clone();

        let updated = service::apply_allocation(
            &mut store,
            ApplyAllocationInput {
                portfolio_id: p.id.clone(),
                cash_weight: 0.10,
                holdings: vec![
                    AllocationSlice {
                        holding_id: a_id.clone(),
                        weight: 0.60,
                    },
                    AllocationSlice {
                        holding_id: b_id.clone(),
                        weight: 0.30,
                    },
                ],
                target_total: None,
            },
        )
        .expect("alloc");

        assert!((updated.cash - 300.0).abs() < 1e-6);
        let a = updated.holdings.iter().find(|h| h.id == a_id).unwrap();
        let b = updated.holdings.iter().find(|h| h.id == b_id).unwrap();
        // 60% of 3000 = 1800 → qty 18 @ 100; 30% = 900 → qty 18 @ 50
        assert!((a.quantity - 18.0).abs() < 1e-6);
        assert!((b.quantity - 18.0).abs() < 1e-6);
        assert!((updated.total_value() - 3_000.0).abs() < 1e-6);
        let wa = a.market_value() / updated.total_value();
        let wb = b.market_value() / updated.total_value();
        let wc = updated.cash / updated.total_value();
        assert!((wa - 0.60).abs() < 1e-9);
        assert!((wb - 0.30).abs() < 1e-9);
        assert!((wc - 0.10).abs() < 1e-9);

        // Rescale notion to $10k while keeping weights
        let scaled = service::apply_allocation(
            &mut store,
            ApplyAllocationInput {
                portfolio_id: p.id.clone(),
                cash_weight: 0.10,
                holdings: vec![
                    AllocationSlice {
                        holding_id: a_id.clone(),
                        weight: 0.60,
                    },
                    AllocationSlice {
                        holding_id: b_id.clone(),
                        weight: 0.30,
                    },
                ],
                target_total: Some(10_000.0),
            },
        )
        .expect("scale");
        assert!((scaled.total_value() - 10_000.0).abs() < 1e-6);
        assert!((scaled.cash - 1_000.0).abs() < 1e-6);
        let a = scaled.holdings.iter().find(|h| h.id == a_id).unwrap();
        assert!((a.market_value() - 6_000.0).abs() < 1e-6);
    }

    #[test]
    fn full_command_path_crud_analyze_simulate_migrate_persist() {
        let mut store = PortfolioStore::new();

        let p = service::create(
            &mut store,
            CreatePortfolioInput {
                name: "Live Mix".into(),
                description: Some("equity+crypto+bond".into()),
                currency: Some("USD".into()),
                cash: Some(1_000.0),
            },
        )
        .expect("create");
        assert!(!p.id.is_empty());

        service::upsert_holding(
            &mut store,
            UpsertHoldingInput {
                portfolio_id: p.id.clone(),
                holding_id: None,
                symbol: "AAPL".into(),
                name: "Apple".into(),
                asset_class: "equity".into(),
                quantity: 10.0,
                price: 200.0,
                currency: None,
                polygon_ticker: None,
            },
        )
        .expect("equity");
        service::upsert_holding(
            &mut store,
            UpsertHoldingInput {
                portfolio_id: p.id.clone(),
                holding_id: None,
                symbol: "BTC".into(),
                name: "Bitcoin".into(),
                asset_class: "crypto".into(),
                quantity: 0.5,
                price: 40_000.0,
                currency: None,
                polygon_ticker: None,
            },
        )
        .expect("crypto");
        service::upsert_holding(
            &mut store,
            UpsertHoldingInput {
                portfolio_id: p.id.clone(),
                holding_id: None,
                symbol: "BND".into(),
                name: "Bond ETF".into(),
                asset_class: "bond".into(),
                quantity: 50.0,
                price: 80.0,
                currency: None,
                polygon_ticker: None,
            },
        )
        .expect("bond");

        let listed = service::list(&store);
        assert_eq!(listed.len(), 1);
        // 2000 + 20000 + 4000 + 1000 = 27000
        assert!((listed[0].total_value() - 27_000.0).abs() < 1e-6);

        let exp = service::analyze(&store, &p.id, 3).expect("analyze");
        assert!((exp.weight_total - 1.0).abs() < 1e-9);
        assert!((exp.total_value - 27_000.0).abs() < 1e-6);
        assert!(exp.hhi > 0.0);
        // BTC is largest weight ~ 20000/27000
        assert!(exp.top_n_concentration > 0.7);

        let sim = service::simulate(
            &store,
            &SimulateInput {
                portfolio_id: p.id.clone(),
                horizon_years: Some(1.0),
                expected_return: Some(0.08),
                volatility: Some(0.16),
                paths: Some(1_200),
                steps_per_year: Some(12),
                seed: Some(4242),
            },
        )
        .expect("sim");
        assert!(sim.mean.is_finite() && sim.mean > sim.initial_value * 0.5);
        assert!(sim.p05 < sim.p95);
        assert_eq!(sim.seed, 4242);

        let json = service::export_json(&store, Some(&p.id)).expect("export");
        assert!(json.contains("portfolio-manager-export"));
        assert!(json.contains("AAPL"));

        let mut other = PortfolioStore::new();
        let imported = service::import_json(&mut other, &json, true).expect("import");
        assert_eq!(imported.imported_count, 1);
        assert_eq!(imported.portfolios[0].holdings.len(), 3);
        assert!((imported.portfolios[0].total_value() - 27_000.0).abs() < 1e-6);

        // Persistence path
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("pm-cmd-persist-{nanos}"));
        std::fs::create_dir_all(&dir).unwrap();
        save_store(&dir, &store).expect("save");
        let loaded = load_store(&dir).expect("load");
        assert_eq!(loaded.portfolios.len(), 1);
        assert_eq!(loaded.portfolios[0].name, "Live Mix");
        let _ = std::fs::remove_dir_all(&dir);

        assert!(service::delete(&mut store, &p.id));
        assert!(service::list(&store).is_empty());
    }

    #[test]
    fn seed_demo_holding_ids_unique_and_single_delete() {
        // 200 seed batches must never produce duplicate holding ids (macOS clock stall case).
        for batch in 0..200 {
            let mut store = PortfolioStore::new();
            let list = service::seed_demo_if_empty(&mut store);
            assert_eq!(list.len(), 1, "batch {batch}");
            let p = &list[0];
            assert_eq!(p.holdings.len(), 6, "batch {batch}");
            let mut ids = std::collections::HashSet::new();
            for h in &p.holdings {
                assert!(
                    ids.insert(h.id.clone()),
                    "duplicate holding id {} in seed batch {batch}: {:?}",
                    h.id,
                    p.holdings.iter().map(|x| &x.id).collect::<Vec<_>>()
                );
            }
            assert_eq!(ids.len(), 6);

            // Second call is a no-op (store non-empty).
            let again = service::seed_demo_if_empty(&mut store);
            assert_eq!(again.len(), 1);
            assert_eq!(again[0].holdings.len(), 6);

            // Deleting one holding by id removes exactly that position.
            let victim = p.holdings[2].id.clone();
            let victim_symbol = p.holdings[2].symbol.clone();
            let portfolio_id = p.id.clone();
            let updated = store.get_mut(&portfolio_id).unwrap();
            assert!(updated.remove_holding(&victim));
            assert_eq!(updated.holdings.len(), 5);
            assert!(updated.holdings.iter().all(|h| h.id != victim));
            assert!(updated.holdings.iter().all(|h| h.symbol != victim_symbol));
            // Other symbols remain
            assert!(updated.holdings.iter().any(|h| h.symbol == "AAPL"));
            assert!(updated.holdings.iter().any(|h| h.symbol == "GLD"));
        }
    }

    #[test]
    fn multi_upsert_holding_ids_unique_and_single_delete() {
        let mut store = PortfolioStore::new();
        let p = service::create(
            &mut store,
            CreatePortfolioInput {
                name: "Many Holdings".into(),
                description: None,
                currency: Some("USD".into()),
                cash: Some(0.0),
            },
        )
        .unwrap();

        let specs = [
            ("EQ1", "equity"),
            ("EQ2", "equity"),
            ("CR1", "crypto"),
            ("CR2", "crypto"),
            ("BD1", "bond"),
            ("CM1", "commodity"),
            ("OT1", "other"),
            ("EQ3", "equity"),
        ];
        for (sym, class) in specs {
            service::upsert_holding(
                &mut store,
                UpsertHoldingInput {
                    portfolio_id: p.id.clone(),
                    holding_id: None,
                    symbol: sym.into(),
                    name: sym.into(),
                    asset_class: class.into(),
                    quantity: 1.0,
                    price: 10.0,
                    currency: None,
                polygon_ticker: None,
            },
            )
            .unwrap();
        }

        let (remove_id, remove_sym, first_id, first_sym, first_name) = {
            let got = store.get(&p.id).unwrap();
            assert_eq!(got.holdings.len(), 8);
            let mut ids = std::collections::HashSet::new();
            for h in &got.holdings {
                assert!(ids.insert(h.id.clone()), "dup id {}", h.id);
            }
            (
                got.holdings[3].id.clone(),
                got.holdings[3].symbol.clone(),
                got.holdings[0].id.clone(),
                got.holdings[0].symbol.clone(),
                got.holdings[0].name.clone(),
            )
        };

        service::upsert_holding(
            &mut store,
            // touch another holding first to prove store still multi-id
            UpsertHoldingInput {
                portfolio_id: p.id.clone(),
                holding_id: Some(first_id),
                symbol: first_sym,
                name: first_name,
                asset_class: "equity".into(),
                quantity: 2.0,
                price: 11.0,
                currency: None,
                polygon_ticker: None,
            },
        )
        .unwrap();

        // remove via domain path used by command
        let updated = store.get_mut(&p.id).unwrap();
        assert!(updated.remove_holding(&remove_id));
        assert_eq!(updated.holdings.len(), 7);
        assert!(updated.holdings.iter().all(|h| h.id != remove_id));
        assert!(updated.holdings.iter().all(|h| h.symbol != remove_sym));
        assert_eq!(
            updated
                .holdings
                .iter()
                .map(|h| h.id.as_str())
                .collect::<std::collections::HashSet<_>>()
                .len(),
            7
        );
    }
}
