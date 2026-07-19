# Quantfolio — Local Quant Portfolio Manager

macOS desktop app for **local** multi-asset portfolio management and quantitative analysis.

Stack: **Tauri 2 (Rust)** + **Leptos CSR** + Rust/UI-inspired design tokens.

## Features

- **Mixed portfolios** — equities, crypto, RWA, bonds, commodities, cash residual
- **Asset catalog** — predefined universe (US stocks, crypto, REITs/RWA, bonds, commodities, ETFs)
- **Polygon.io market data** — live quotes (REST snapshots), daily aggregates / history, portfolio value path
- **Charts** — per-ticker series + portfolio Σ(qty×close)+cash with return / max DD / vol / Sharpe
- **CRUD + local persistence** — JSON store under the app data directory
- **Exposure analysis** — asset-class weights, top-N concentration, HHI, weights ≈ 100%
- **Migration** — export/import portable JSON (`portfolio-manager-export` v1)
- **Forward simulation** — seeded Monte Carlo GBM (mean, median, percentiles, path)

Without an API key the app uses **catalog seed prices** and **synthetic history** so charts still work offline.

### Polygon API key

1. Create a key at [polygon.io](https://polygon.io/) (free tier is enough for development).
2. App → **Ajustes**, paste the key, or export `POLYGON_API_KEY` before `cargo tauri dev`.

## Develop

```bash
# Frontend only (Trunk)
env -u NO_COLOR trunk serve

# Full desktop app
cargo tauri dev
```

## Test

```bash
cargo test --manifest-path src-tauri/Cargo.toml
```

## Build

```bash
cargo tauri build
# → target/release/portfolio-manager
# → target/release/bundle/macos/portfolio-manager.app
```

## Architecture

```
src/                  Leptos UI (CSR WASM)
src-tauri/src/
  domain/             Pure portfolio, exposure, migration, simulation
  commands.rs         Tauri commands + service layer
  storage.rs          Local JSON persistence
```

Identifier: `com.dzmateozd.portfolio-manager`
