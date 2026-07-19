mod commands;
mod domain;
mod market;
mod storage;

use commands::AppState;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .manage(AppState::new())
        .setup(|app| {
            let state = app.state::<AppState>();
            if let Err(e) = commands::init_from_app(app.handle(), &state) {
                eprintln!("warning: could not init storage: {e}");
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_portfolios,
            commands::get_portfolio,
            commands::create_portfolio,
            commands::update_portfolio,
            commands::delete_portfolio,
            commands::upsert_holding,
            commands::remove_holding,
            commands::apply_allocation,
            commands::analyze_exposure,
            commands::simulate_portfolio,
            commands::export_portfolios_cmd,
            commands::import_portfolios_cmd,
            commands::seed_demo_if_empty,
            commands::list_catalog,
            commands::list_catalog_categories,
            commands::add_holding_from_catalog,
            commands::search_assets,
            commands::add_asset_to_portfolio,
            commands::get_ticker_history,
            commands::get_portfolio_history,
            commands::refresh_live_quotes,
            commands::get_cached_quotes,
            commands::get_app_settings,
            commands::save_app_settings,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

// Re-export domain for integration-style unit tests at crate root if needed.
#[cfg(test)]
mod integration_domain_tests {
    use crate::domain::exposure::compute_exposure;
    use crate::domain::migration::{export_to_json, import_from_json};
    use crate::domain::portfolio::{AssetClass, Holding, Portfolio};
    use crate::domain::simulation::{run_simulation, SimulationParams};

    fn fixture() -> Portfolio {
        Portfolio {
            id: "root-fix".into(),
            name: "Full Path Mix".into(),
            description: "equity+crypto+bond".into(),
            holdings: vec![
                Holding {
                    id: "e".into(),
                    symbol: "VOO".into(),
                    name: "Vanguard S&P".into(),
                    asset_class: AssetClass::Equity,
                    quantity: 20.0,
                    price: 400.0,
                    currency: "USD".into(),
                    polygon_ticker: None,
                    price_updated_at: None,
                    day_change_pct: None,
                },
                Holding {
                    id: "c".into(),
                    symbol: "BTC".into(),
                    name: "Bitcoin".into(),
                    asset_class: AssetClass::Crypto,
                    quantity: 0.2,
                    price: 50_000.0,
                    currency: "USD".into(),
                    polygon_ticker: None,
                    price_updated_at: None,
                    day_change_pct: None,
                },
                Holding {
                    id: "b".into(),
                    symbol: "AGG".into(),
                    name: "US Aggregate Bond".into(),
                    asset_class: AssetClass::Bond,
                    quantity: 50.0,
                    price: 100.0,
                    currency: "USD".into(),
                    polygon_ticker: None,
                    price_updated_at: None,
                    day_change_pct: None,
                },
            ],
            cash: 1_000.0,
            currency: "USD".into(),
            created_at: "0".into(),
            updated_at: "0".into(),
        }
    }

    #[test]
    fn end_to_end_domain_pipeline() {
        let p = fixture();
        // 8000 + 10000 + 5000 + 1000 = 24000
        assert!((p.total_value() - 24_000.0).abs() < 1e-9);

        let exp = compute_exposure(&p, 3);
        assert!((exp.weight_total - 1.0).abs() < 1e-9);
        assert!((exp.cash_weight - (1_000.0 / 24_000.0)).abs() < 1e-12);
        assert!(exp.top_n_concentration > 0.5);

        let json = export_to_json(std::slice::from_ref(&p), "2026-07-18T00:00:00Z").unwrap();
        let imported = import_from_json(&json).unwrap();
        assert_eq!(imported[0], p);

        let sim = run_simulation(
            &p,
            &SimulationParams {
                horizon_years: 2.0,
                expected_return: 0.06,
                volatility: 0.14,
                paths: 1_500,
                steps_per_year: 12,
                seed: 2026,
            },
        );
        assert!(sim.mean.is_finite() && sim.mean > 0.0);
        assert!(sim.p05 < sim.median && sim.median < sim.p95);
        assert_eq!(sim.seed, 2026);
        // Positive drift → deterministic end > initial
        assert!(sim.deterministic_end > sim.initial_value);
    }
}
