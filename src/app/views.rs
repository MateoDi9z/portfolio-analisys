use crate::api::{
    self, format_money, format_num, format_pct, AssetClass, ExposureReport, Portfolio,
    SimulationResult,
};
use leptos::task::spawn_local;
use leptos::{ev::SubmitEvent, prelude::*};
use std::collections::HashSet;

// ── Portfolios ───────────────────────────────────────────────────────────────

#[component]
pub fn PortfoliosPage(
    portfolios: ReadSignal<Vec<Portfolio>>,
    set_portfolios: WriteSignal<Vec<Portfolio>>,
    selected_id: ReadSignal<Option<String>>,
    set_selected_id: WriteSignal<Option<String>>,
    set_status: WriteSignal<Option<(bool, String)>>,
    on_refresh: Callback<()>,
) -> impl IntoView {
    let (new_name, set_new_name) = signal(String::from("Nuevo portfolio"));
    let (new_cash, set_new_cash) = signal(String::from("10000"));
    let (new_desc, set_new_desc) = signal(String::new());

    // Quick asset search (Nu bank, MELI, AAPL…)
    let (search_q, set_search_q) = signal(String::new());
    let (search_hits, set_search_hits) = signal(Vec::<api::AssetSearchHit>::new());
    let (search_busy, set_search_busy) = signal(false);
    let (add_amount, set_add_amount) = signal(String::from("1"));
    // How to interpret amount when *adding* a new asset
    let (alloc_mode, set_alloc_mode) = signal(String::from("usd"));
    let (show_add_asset, set_show_add_asset) = signal(false);
    let (show_new_pf, set_show_new_pf) = signal(false);
    // Working allocation: (id, weight 0..1). id="__cash__" for cash residual.
    let (weights, set_weights) = signal(Vec::<(String, f64)>::new());
    // Locked holding ids keep their weight when others rebalance
    let (locked, set_locked) = signal(HashSet::<String>::new());
    // Edit unit for sliders / numeric fields: "pct" | "usd"
    let (edit_unit, set_edit_unit) = signal(String::from("usd"));
    // Target book size in USD (can differ from current market value until save)
    let (target_total, set_target_total) = signal(0.0_f64);
    let (target_total_str, set_target_total_str) = signal(String::from("0"));
    let (alloc_dirty, set_alloc_dirty) = signal(false);
    let (alloc_saving, set_alloc_saving) = signal(false);

    // Debounced-ish search: runs when query changes
    Effect::new(move |_| {
        let q = search_q.get();
        if q.trim().len() < 1 {
            set_search_hits.set(Vec::new());
            return;
        }
        set_search_busy.set(true);
        spawn_local(async move {
            // tiny yield so rapid typing coalesces a bit
            match api::search_assets(&q, 15).await {
                Ok(hits) => set_search_hits.set(hits),
                Err(e) => {
                    set_search_hits.set(Vec::new());
                    set_status.set(Some((false, e)));
                }
            }
            set_search_busy.set(false);
        });
    });

    let selected = move || {
        let id = selected_id.get()?;
        portfolios.get().into_iter().find(|p| p.id == id)
    };

    // Rebuild sliders when selected portfolio data changes (and not dirty, or id changed)
    let (weights_pf_id, set_weights_pf_id) = signal(String::new());
    Effect::new(move |_| {
        let Some(p) = selected() else {
            set_weights.set(Vec::new());
            set_weights_pf_id.set(String::new());
            set_locked.set(HashSet::new());
            set_target_total.set(0.0);
            set_target_total_str.set("0".into());
            set_alloc_dirty.set(false);
            return;
        };
        let id_changed = weights_pf_id.get_untracked() != p.id;
        // Refresh from server state when portfolio switches or after external save/refresh
        if id_changed || !alloc_dirty.get_untracked() {
            let total = p.total_value().max(0.0);
            let total_n = total.max(1e-9);
            let mut w: Vec<(String, f64)> = p
                .holdings
                .iter()
                .map(|h| (h.id.clone(), (h.market_value() / total_n).max(0.0)))
                .collect();
            w.push(("__cash__".into(), (p.cash.max(0.0) / total_n).max(0.0)));
            // normalize
            let s: f64 = w.iter().map(|(_, x)| *x).sum();
            if s > 1e-12 {
                for (_, x) in &mut w {
                    *x /= s;
                }
            }
            set_weights.set(w);
            // Keep capital notion in sync when not dirty
            let notion = if total > 1e-9 { total } else { 10_000.0 };
            set_target_total.set(notion);
            set_target_total_str.set(format!("{notion:.2}"));
            set_weights_pf_id.set(p.id.clone());
            if id_changed {
                set_locked.set(HashSet::new());
                set_alloc_dirty.set(false);
            } else {
                // Drop locks for holdings that no longer exist
                set_locked.update(|lk| {
                    let ids: HashSet<_> = p.holdings.iter().map(|h| h.id.clone()).collect();
                    lk.retain(|id| id == "__cash__" || ids.contains(id));
                });
            }
        }
    });

    let lock_flags = move |w: &[(String, f64)]| -> Vec<bool> {
        let lk = locked.get_untracked();
        w.iter().map(|(id, _)| lk.contains(id)).collect()
    };

    let save_allocation = move || {
        let Some(p) = selected() else {
            set_status.set(Some((false, "Seleccioná un portfolio".into())));
            return;
        };
        let w = weights.get();
        if w.is_empty() {
            return;
        }
        let cash_weight = w
            .iter()
            .find(|(id, _)| id == "__cash__")
            .map(|(_, x)| *x)
            .unwrap_or(0.0);
        let holdings: Vec<api::AllocationSlice> = w
            .into_iter()
            .filter(|(id, _)| id != "__cash__")
            .map(|(holding_id, weight)| api::AllocationSlice { holding_id, weight })
            .collect();
        let pid = p.id.clone();
        let target = {
            let t = target_total.get();
            if t.is_finite() && t > 0.0 {
                Some(t)
            } else {
                None
            }
        };
        set_alloc_saving.set(true);
        spawn_local(async move {
            match api::apply_allocation(&pid, cash_weight, holdings, target).await {
                Ok(updated) => {
                    set_portfolios.update(|list| {
                        if let Some(slot) = list.iter_mut().find(|x| x.id == updated.id) {
                            *slot = updated;
                        }
                    });
                    set_alloc_dirty.set(false);
                    set_status.set(Some((true, "Asignación guardada".into())));
                }
                Err(e) => set_status.set(Some((false, e))),
            }
            set_alloc_saving.set(false);
        });
    };

    // `raw` is percent (0..100) when unit=pct, or USD when unit=usd.
    let on_weight_input = move |index: usize, raw: f64| {
        let unit = edit_unit.get_untracked();
        let total = target_total.get_untracked().max(1e-9);
        let new_w = if unit == "usd" {
            (raw / total).clamp(0.0, 1.0)
        } else {
            (raw / 100.0).clamp(0.0, 1.0)
        };
        set_weights.update(|w| {
            if index >= w.len() {
                return;
            }
            let locks = lock_flags(w);
            let mut vals: Vec<f64> = w.iter().map(|(_, x)| *x).collect();
            api::rebalance_weights(&mut vals, index, new_w, &locks);
            for (i, (_, x)) in w.iter_mut().enumerate() {
                *x = vals[i];
            }
        });
        set_alloc_dirty.set(true);
    };

    let toggle_lock = move |id: String| {
        set_locked.update(|lk| {
            if lk.contains(&id) {
                lk.remove(&id);
            } else {
                lk.insert(id);
            }
        });
    };

    let set_target_from_str = move |s: String| {
        set_target_total_str.set(s.clone());
        if let Ok(v) = s.trim().replace(',', "").parse::<f64>() {
            if v.is_finite() && v >= 0.0 {
                set_target_total.set(v);
                set_alloc_dirty.set(true);
            }
        }
    };

    let create = move |ev: SubmitEvent| {
        ev.prevent_default();
        let name = new_name.get();
        let desc = new_desc.get();
        let cash: f64 = new_cash.get().parse().unwrap_or(0.0);
        spawn_local(async move {
            match api::create_portfolio(&name, &desc, cash).await {
                Ok(p) => {
                    set_selected_id.set(Some(p.id.clone()));
                    set_status.set(Some((true, format!("Portfolio «{}» creado", p.name))));
                    set_show_new_pf.set(false);
                    set_new_name.set("Nuevo portfolio".into());
                    set_new_cash.set("10000".into());
                    set_new_desc.set(String::new());
                    on_refresh.run(());
                }
                Err(e) => set_status.set(Some((false, e))),
            }
        });
    };

    // Auto-select first portfolio if none selected
    Effect::new(move |_| {
        let list = portfolios.get();
        if selected_id.get().is_none() {
            if let Some(first) = list.first() {
                set_selected_id.set(Some(first.id.clone()));
            }
        }
    });

    let refresh_prices = move |_| {
        let pid = selected_id.get();
        spawn_local(async move {
            match api::refresh_live_quotes(pid.as_deref(), None).await {
                Ok(_) => {
                    on_refresh.run(());
                    set_status.set(Some((true, "Precios actualizados (Polygon / seed)".into())));
                }
                Err(e) => set_status.set(Some((false, e))),
            }
        });
    };

    view! {
        <header class="page-header">
            <div>
                <h1 class="page-title">"Portfolios"</h1>
                <p class="page-desc">"Tabs por portfolio · editá holdings · agregá activos al final de la lista"</p>
            </div>
            <div class="toolbar">
                <button class="btn btn-secondary" on:click=move |_| on_refresh.run(())>
                    "↻ Actualizar"
                </button>
                <button class="btn btn-primary" on:click=refresh_prices>
                    "◉ Precios live"
                </button>
            </div>
        </header>

        <div class="page-body pf-workspace">
            // ── Portfolio tabs ──
            <div class="pf-tabs" role="tablist">
                <For
                    each=move || portfolios.get()
                    key=|p| p.id.clone()
                    children=move |p| {
                        let id = p.id.clone();
                        let id_sel = p.id.clone();
                        let name = p.name.clone();
                        let total = p.total_value();
                        let cur = p.currency.clone();
                        view! {
                            <button
                                type="button"
                                role="tab"
                                class=move || {
                                    if selected_id.get().as_ref() == Some(&id) {
                                        "pf-tab active"
                                    } else {
                                        "pf-tab"
                                    }
                                }
                                on:click=move |_| {
                                    set_selected_id.set(Some(id_sel.clone()));
                                    set_show_add_asset.set(false);
                                    set_show_new_pf.set(false);
                                }
                            >
                                <span class="pf-tab-name">{name}</span>
                                <span class="pf-tab-meta mono">{format_money(total, &cur)}</span>
                            </button>
                        }
                    }
                />
                <button
                    type="button"
                    class="pf-tab pf-tab-add"
                    title="Nuevo portfolio"
                    on:click=move |_| {
                        set_show_new_pf.update(|v| *v = !*v);
                        set_show_add_asset.set(false);
                    }
                >
                    <span class="pf-tab-plus">"+"</span>
                    <span class="pf-tab-add-label">"Nuevo"</span>
                </button>
            </div>

            // ── New portfolio inline panel ──
            <Show when=move || show_new_pf.get()>
                <div class="card pf-new-panel">
                    <div class="card-content">
                        <form class="pf-new-form" on:submit=create>
                            <div class="field">
                                <label class="label">"Nombre"</label>
                                <input class="input" prop:value=move || new_name.get()
                                    on:input=move |ev| set_new_name.set(event_target_value(&ev))
                                    placeholder="Mi portfolio" />
                            </div>
                            <div class="field">
                                <label class="label">"Capital inicial (USD)"</label>
                                <input class="input" type="number" step="any" min="0" prop:value=move || new_cash.get()
                                    on:input=move |ev| set_new_cash.set(event_target_value(&ev)) />
                            </div>
                            <div class="field pf-new-grow">
                                <label class="label">"Descripción"</label>
                                <input class="input" prop:value=move || new_desc.get()
                                    on:input=move |ev| set_new_desc.set(event_target_value(&ev))
                                    placeholder="Opcional" />
                            </div>
                            <div class="pf-new-actions">
                                <button class="btn btn-primary" type="submit">"Crear"</button>
                                <button class="btn btn-ghost" type="button"
                                    on:click=move |_| set_show_new_pf.set(false)>"Cancelar"</button>
                            </div>
                        </form>
                    </div>
                </div>
            </Show>

            // ── Active portfolio panel ──
            <Show
                when=move || selected().is_some()
                fallback=|| view! {
                    <div class="card pf-empty">
                        <div class="card-content empty-state">
                            <h3>"Sin portfolio"</h3>
                            <p>"Tocá " <strong>"+"</strong> " para crear el primero."</p>
                        </div>
                    </div>
                }
            >
                {move || selected().map(move |p| {
                    let pid = p.id.clone();
                    let pid_del = p.id.clone();
                    let currency = p.currency.clone();
                    let pname = p.name.clone();
                    let total = p.total_value();
                    let n_hold = p.holdings.len();
                    let pdesc = p.description.clone();
                    view! {
                        <div class="card pf-panel">
                            <div class="pf-panel-head">
                                <div class="pf-panel-title">
                                    <h2 class="card-title">{pname}</h2>
                                    <p class="card-desc">
                                        {if pdesc.is_empty() {
                                            format!("{n_hold} activos · capital en USD · bloqueá tramos · siempre 100%")
                                        } else {
                                            format!("{pdesc} · {n_hold} activos")
                                        }}
                                    </p>
                                </div>
                                <div class="pf-panel-metrics">
                                    <div class="pf-pill">
                                        <span class="pf-pill-lbl">"Mercado actual"</span>
                                        <span class="pf-pill-val mono">{format_money(total, &currency)}</span>
                                    </div>
                                    <div class="pf-pill">
                                        <span class="pf-pill-lbl">"Suma"</span>
                                        <span class="pf-pill-val mono" class:alloc-ok=move || {
                                            let s: f64 = weights.get().iter().map(|(_,w)| *w).sum();
                                            (s - 1.0).abs() < 0.002
                                        }>
                                            {move || {
                                                let s: f64 = weights.get().iter().map(|(_,w)| *w).sum::<f64>() * 100.0;
                                                format!("{s:.1}%")
                                            }}
                                        </span>
                                    </div>
                                    <button
                                        class="btn btn-primary btn-sm"
                                        disabled=move || alloc_saving.get() || !alloc_dirty.get()
                                        on:click=move |_| save_allocation()
                                    >
                                        {move || if alloc_saving.get() {
                                            "Guardando…"
                                        } else if alloc_dirty.get() {
                                            "💾 Guardar"
                                        } else {
                                            "✓ Guardado"
                                        }}
                                    </button>
                                    <button class="btn btn-destructive btn-sm" on:click=move |_| {
                                        let del_id = pid_del.clone();
                                        spawn_local(async move {
                                            match api::delete_portfolio(&del_id).await {
                                                Ok(_) => {
                                                    set_status.set(Some((true, "Portfolio eliminado".into())));
                                                    set_selected_id.update(|s| {
                                                        if s.as_ref() == Some(&del_id) { *s = None; }
                                                    });
                                                    on_refresh.run(());
                                                }
                                                Err(e) => set_status.set(Some((false, e))),
                                            }
                                        });
                                    }>"Eliminar"</button>
                                </div>
                            </div>

                            <div class="card-content pf-panel-body">
                                <div class="alloc-toolbar">
                                    <div class="alloc-capital">
                                        <label class="alloc-capital-lbl" for="alloc-target">"Capital (USD)"</label>
                                        <div class="alloc-capital-row">
                                            <span class="alloc-capital-prefix">"$"</span>
                                            <input
                                                id="alloc-target"
                                                class="input alloc-capital-input mono"
                                                type="number"
                                                min="0"
                                                step="100"
                                                prop:value=move || target_total_str.get()
                                                on:input=move |ev| set_target_from_str(event_target_value(&ev))
                                                on:change=move |_| save_allocation()
                                            />
                                        </div>
                                    </div>
                                    <div class="pf-seg" role="group" aria-label="Unidad de edición">
                                        <button
                                            type="button"
                                            class=move || if edit_unit.get() == "usd" { "pf-seg-btn active" } else { "pf-seg-btn" }
                                            on:click=move |_| set_edit_unit.set("usd".into())
                                        >"USD"</button>
                                        <button
                                            type="button"
                                            class=move || if edit_unit.get() == "pct" { "pf-seg-btn active" } else { "pf-seg-btn" }
                                            on:click=move |_| set_edit_unit.set("pct".into())
                                        >"%"</button>
                                    </div>
                                    <p class="muted alloc-toolbar-hint">
                                        {move || if edit_unit.get() == "usd" {
                                            "Asigná montos en dólares sobre el capital. 🔒 bloquea un tramo."
                                        } else {
                                            "Asigná porcentajes. 🔒 bloquea un tramo para que no se mueva al rebalancear."
                                        }}
                                    </p>
                                </div>

                                <div class="alloc-stack">
                                    <For
                                        each=move || weights.get()
                                        key=|(id, _)| id.clone()
                                        children=move |(id, weight)| {
                                            let pf = selected();
                                            let total_v = target_total.get().max(0.0);
                                            let is_cash = id == "__cash__";
                                            let is_locked = locked.get().contains(&id);
                                            let (label, sub, badge, price, day, can_remove) = if is_cash {
                                                (
                                                    "Efectivo".to_string(),
                                                    "Residual sin invertir".to_string(),
                                                    "badge badge-cash".to_string(),
                                                    1.0_f64,
                                                    None,
                                                    false,
                                                )
                                            } else if let Some(h) = pf.as_ref().and_then(|p| p.holdings.iter().find(|h| h.id == id)) {
                                                (
                                                    h.symbol.clone(),
                                                    h.name.clone(),
                                                    h.asset_class.badge_class().to_string(),
                                                    h.price.max(1e-9),
                                                    h.day_change_pct,
                                                    true,
                                                )
                                            } else {
                                                (id.clone(), String::new(), "badge badge-other".to_string(), 1.0, None, false)
                                            };
                                            let usd = weight * total_v;
                                            let qty = if is_cash { 0.0 } else { usd / price };
                                            let pct = weight * 100.0;
                                            let bar_w = pct.clamp(0.0, 100.0);
                                            let row_id_slider = id.clone();
                                            let row_id_num = id.clone();
                                            let row_id_lock = id.clone();
                                            let hid = id.clone();
                                            let pid_rm = pid.clone();
                                            let cur = currency.clone();
                                            let unit_usd = edit_unit.get() == "usd";
                                            let slider_max = if unit_usd { total_v.max(1.0) } else { 100.0 };
                                            let slider_step = if unit_usd {
                                                (total_v / 1000.0).max(1.0)
                                            } else {
                                                0.1
                                            };
                                            let slider_val = if unit_usd { usd } else { pct };
                                            let num_display = if unit_usd {
                                                format!("{usd:.2}")
                                            } else {
                                                format!("{pct:.1}")
                                            };
                                            view! {
                                                <div
                                                    class="alloc-row"
                                                    class:alloc-row-cash=is_cash
                                                    class:alloc-row-locked=is_locked
                                                >
                                                    <div class="alloc-id">
                                                        <span class=badge.clone()>{if is_cash { "Cash".to_string() } else { label.clone() }}</span>
                                                        <div class="alloc-id-text">
                                                            <strong>{if is_cash { "Efectivo".to_string() } else { label }}</strong>
                                                            <span class="muted">{sub}</span>
                                                        </div>
                                                    </div>
                                                    <div class="alloc-slider-wrap">
                                                        <div class="alloc-bar-track">
                                                            <div
                                                                class="alloc-bar-fill"
                                                                class:alloc-bar-locked=is_locked
                                                                style=format!("width:{bar_w:.2}%")
                                                            ></div>
                                                        </div>
                                                        <input
                                                            class="alloc-slider"
                                                            type="range"
                                                            min="0"
                                                            max=format!("{slider_max:.4}")
                                                            step=format!("{slider_step:.4}")
                                                            prop:value=format!("{slider_val:.4}")
                                                            prop:disabled=is_locked
                                                            on:input=move |ev| {
                                                                if locked.get_untracked().contains(&row_id_slider) {
                                                                    return;
                                                                }
                                                                let v: f64 = event_target_value(&ev).parse().unwrap_or(0.0);
                                                                let idx = weights
                                                                    .get_untracked()
                                                                    .iter()
                                                                    .position(|(i, _)| i == &row_id_slider);
                                                                if let Some(idx) = idx {
                                                                    on_weight_input(idx, v);
                                                                }
                                                            }
                                                            on:change=move |_| {
                                                                save_allocation();
                                                            }
                                                        />
                                                    </div>
                                                    <div class="alloc-nums">
                                                        <div class="alloc-num-edit">
                                                            <input
                                                                class="input alloc-num-input mono"
                                                                type="number"
                                                                min="0"
                                                                step=if unit_usd { "1" } else { "0.1" }
                                                                prop:value=num_display.clone()
                                                                prop:disabled=is_locked
                                                                on:change=move |ev| {
                                                                    if locked.get_untracked().contains(&row_id_num) {
                                                                        return;
                                                                    }
                                                                    let v: f64 = event_target_value(&ev).parse().unwrap_or(0.0);
                                                                    let idx = weights
                                                                        .get_untracked()
                                                                        .iter()
                                                                        .position(|(i, _)| i == &row_id_num);
                                                                    if let Some(idx) = idx {
                                                                        on_weight_input(idx, v);
                                                                        save_allocation();
                                                                    }
                                                                }
                                                            />
                                                            <span class="alloc-num-unit muted">
                                                                {if unit_usd { "USD" } else { "%" }}
                                                            </span>
                                                        </div>
                                                        <span class="alloc-secondary muted mono">
                                                            {if unit_usd {
                                                                format!("{pct:.1}%")
                                                            } else {
                                                                format_money(usd, &cur)
                                                            }}
                                                        </span>
                                                        {if is_cash {
                                                            view! { <span class="alloc-qty muted">" "</span> }.into_any()
                                                        } else {
                                                            view! {
                                                                <span class="alloc-qty muted mono">{format!("qty {qty:.4}")}</span>
                                                            }.into_any()
                                                        }}
                                                        {day.map(|d| {
                                                            let cls = if d >= 0.0 { "alloc-day pos" } else { "alloc-day neg" };
                                                            view! { <span class=cls>{format!("{d:+.2}%")}</span> }.into_any()
                                                        }).unwrap_or_else(|| view! { <span></span> }.into_any())}
                                                    </div>
                                                    <div class="alloc-actions">
                                                        <button
                                                            type="button"
                                                            class=if is_locked { "btn btn-secondary btn-sm alloc-lock-btn locked" } else { "btn btn-ghost btn-sm alloc-lock-btn" }
                                                            title=if is_locked { "Desbloquear" } else { "Bloquear tramo" }
                                                            on:click=move |_| toggle_lock(row_id_lock.clone())
                                                        >
                                                            {if is_locked { "🔒" } else { "🔓" }}
                                                        </button>
                                                        {if can_remove {
                                                            view! {
                                                                <button class="btn btn-ghost btn-sm" title="Quitar activo" on:click=move |_| {
                                                                    let portfolio_id = pid_rm.clone();
                                                                    let holding_id = hid.clone();
                                                                    spawn_local(async move {
                                                                        match api::remove_holding(&portfolio_id, &holding_id).await {
                                                                            Ok(updated) => {
                                                                                set_portfolios.update(|list| {
                                                                                    if let Some(slot) = list.iter_mut().find(|x| x.id == updated.id) {
                                                                                        *slot = updated;
                                                                                    }
                                                                                });
                                                                                set_alloc_dirty.set(false);
                                                                                set_locked.update(|lk| { lk.remove(&holding_id); });
                                                                                set_status.set(Some((true, "Activo eliminado".into())));
                                                                            }
                                                                            Err(e) => set_status.set(Some((false, e))),
                                                                        }
                                                                    });
                                                                }>"✕"</button>
                                                            }.into_any()
                                                        } else {
                                                            view! { <span class="alloc-spacer"></span> }.into_any()
                                                        }}
                                                    </div>
                                                </div>
                                            }
                                        }
                                    />
                                </div>

                                <p class="muted alloc-hint">
                                    "Definí el capital en USD, asigná montos o % a cada activo. Bloqueá 🔒 lo que no quieras que se mueva al rebalancear. Al soltar o confirmar se guarda todo."
                                </p>

                                // ── Add asset CTA at end of list ──
                                <div class="pf-add-row">
                                    <button
                                        type="button"
                                        class=move || if show_add_asset.get() { "btn btn-secondary pf-add-btn open" } else { "btn btn-primary pf-add-btn" }
                                        on:click=move |_| set_show_add_asset.update(|v| *v = !*v)
                                    >
                                        {move || if show_add_asset.get() {
                                            "✕ Cerrar buscador"
                                        } else {
                                            "+ Agregar activo"
                                        }}
                                    </button>
                                </div>

                                <Show when=move || show_add_asset.get()>
                                    <div class="pf-add-panel search-card">
                                        <div class="pf-add-panel-head">
                                            <h3 class="card-title">"Agregar activo"</h3>
                                            <p class="card-desc">"Buscá por nombre o ticker (nu bank, MELI, AAPL, TTWO…)"</p>
                                        </div>
                                        <div class="form-panel">
                                            <div class="search-bar">
                                                <span class="search-icon">"⌕"</span>
                                                <input
                                                    class="input search-input"
                                                    type="search"
                                                    placeholder="Buscar… "
                                                    prop:value=move || search_q.get()
                                                    on:input=move |ev| set_search_q.set(event_target_value(&ev))
                                                />
                                                <select class="select" style="width:auto"
                                                    prop:value=move || alloc_mode.get()
                                                    on:change=move |ev| set_alloc_mode.set(event_target_value(&ev))
                                                >
                                                    <option value="qty">"Qty"</option>
                                                    <option value="usd">"USD"</option>
                                                    <option value="pct">"%"</option>
                                                </select>
                                                <input
                                                    class="input input-cell"
                                                    type="number"
                                                    step="any"
                                                    min="0"
                                                    prop:value=move || add_amount.get()
                                                    on:input=move |ev| set_add_amount.set(event_target_value(&ev))
                                                />
                                            </div>
                                            <div class="search-hints">
                                                <button type="button" class="chip" on:click=move |_| set_search_q.set("nu bank".into())>"nu bank"</button>
                                                <button type="button" class="chip" on:click=move |_| set_search_q.set("meli".into())>"meli"</button>
                                                <button type="button" class="chip" on:click=move |_| set_search_q.set("apple".into())>"apple"</button>
                                                <button type="button" class="chip" on:click=move |_| set_search_q.set("bitcoin".into())>"bitcoin"</button>
                                                <button type="button" class="chip" on:click=move |_| set_search_q.set("spy".into())>"spy"</button>
                                            </div>
                                            <Show when=move || search_busy.get()>
                                                <p class="muted" style="font-size:0.8rem">"Buscando…"</p>
                                            </Show>
                                            <Show when=move || !search_hits.get().is_empty()>
                                                <div class="search-results">
                                                    <For
                                                        each=move || search_hits.get()
                                                        key=|h| format!("{}-{}", h.polygon_ticker, h.source)
                                                        children=move |h| {
                                                            let hit = h.clone();
                                                            let hit_add = h.clone();
                                                            view! {
                                                                <div class="search-hit">
                                                                    <div class="search-hit-main">
                                                                        <div class="search-hit-sym">
                                                                            <strong>{hit.symbol.clone()}</strong>
                                                                            <span class="badge badge-other" style="margin-left:0.35rem">{hit.market.clone()}</span>
                                                                        </div>
                                                                        <div class="search-hit-name muted">{hit.name.clone()}</div>
                                                                    </div>
                                                                    <div class="search-hit-meta">
                                                                        {hit.seed_price.map(|p| format!("~${p:.2}")).unwrap_or_else(|| "live".into())}
                                                                    </div>
                                                                    <button class="btn btn-primary btn-sm" on:click=move |_| {
                                                                        let Some(sel) = selected_id.get() else { return; };
                                                                        let mode = alloc_mode.get();
                                                                        let raw: f64 = add_amount.get().parse().unwrap_or(0.0);
                                                                        let hit = hit_add.clone();
                                                                        let total = selected().map(|p| p.total_value()).unwrap_or(0.0);
                                                                        let price_hint = hit.seed_price.unwrap_or(0.0);
                                                                        spawn_local(async move {
                                                                            let mut hit = hit;
                                                                            let price = hit.seed_price.filter(|p| *p > 0.0).unwrap_or(price_hint);
                                                                            let quantity = match mode.as_str() {
                                                                                "usd" => api::qty_from_usd(raw, if price > 0.0 { price } else { 1.0 }).unwrap_or(0.0),
                                                                                "pct" => {
                                                                                    let t = if total > 0.0 { total } else { 10_000.0 };
                                                                                    api::qty_from_weight_pct(raw, t, if price > 0.0 { price } else { 1.0 }).unwrap_or(0.0)
                                                                                }
                                                                                _ => raw,
                                                                            };
                                                                            if quantity <= 0.0 {
                                                                                set_status.set(Some((false, "Monto inválido".into())));
                                                                                return;
                                                                            }
                                                                            if hit.seed_price.unwrap_or(0.0) <= 0.0 && price > 0.0 {
                                                                                hit.seed_price = Some(price);
                                                                            }
                                                                            match api::add_asset_to_portfolio(&sel, &hit, quantity).await {
                                                                                Ok(p) => {
                                                                                    set_portfolios.update(|list| {
                                                                                        if let Some(slot) = list.iter_mut().find(|x| x.id == p.id) {
                                                                                            *slot = p;
                                                                                        }
                                                                                    });
                                                                                    // Allow weight Effect to rebuild sliders with the new holding
                                                                                    set_alloc_dirty.set(false);
                                                                                    set_status.set(Some((true, format!("{} agregado", hit.symbol))));
                                                                                    set_search_q.set(String::new());
                                                                                    set_search_hits.set(Vec::new());
                                                                                }
                                                                                Err(e) => set_status.set(Some((false, e))),
                                                                            }
                                                                        });
                                                                    }>"+ Agregar"</button>
                                                                </div>
                                                            }
                                                        }
                                                    />
                                                </div>
                                            </Show>
                                        </div>
                                    </div>
                                </Show>
                            </div>
                        </div>
                    }
                })}
            </Show>
        </div>
    }
}

// ── Analysis / Exposure ──────────────────────────────────────────────────────

#[component]
pub fn AnalysisPage(
    portfolios: ReadSignal<Vec<Portfolio>>,
    selected_id: ReadSignal<Option<String>>,
    set_selected_id: WriteSignal<Option<String>>,
    set_status: WriteSignal<Option<(bool, String)>>,
) -> impl IntoView {
    let (report, set_report) = signal(Option::<ExposureReport>::None);
    let (busy, set_busy) = signal(false);

    let run_analysis = move || {
        let Some(id) = selected_id.get() else {
            set_status.set(Some((false, "Seleccioná un portfolio".into())));
            return;
        };
        set_busy.set(true);
        spawn_local(async move {
            match api::analyze_exposure(&id, 3).await {
                Ok(r) => {
                    set_report.set(Some(r));
                    set_status.set(Some((true, "Exposure calculado".into())));
                }
                Err(e) => set_status.set(Some((false, e))),
            }
            set_busy.set(false);
        });
    };

    // Auto-run when selection changes
    Effect::new(move |_| {
        if selected_id.get().is_some() {
            run_analysis();
        }
    });

    view! {
        <header class="page-header">
            <div>
                <h1 class="page-title">"Análisis de exposure"</h1>
                <p class="page-desc">
                    "Pesos por holding y asset class, concentración (top-N) y HHI. Totales reconcilian a ~100%."
                </p>
            </div>
            <div class="toolbar">
                <select class="select" style="width:auto;min-width:200px"
                    prop:value=move || selected_id.get().unwrap_or_default()
                    on:change=move |ev| {
                        let v = event_target_value(&ev);
                        if v.is_empty() { set_selected_id.set(None); } else { set_selected_id.set(Some(v)); }
                    }
                >
                    <option value="">"— Portfolio —"</option>
                    <For
                        each=move || portfolios.get()
                        key=|p| p.id.clone()
                        children=move |p| {
                            view! { <option value=p.id.clone()>{p.name.clone()}</option> }
                        }
                    />
                </select>
                <button class="btn btn-primary" disabled=move || busy.get() on:click=move |_| run_analysis()>
                    {move || if busy.get() { "Calculando…" } else { "Recalcular" }}
                </button>
            </div>
        </header>

        <div class="page-body">
            <Show
                when=move || report.get().is_some()
                fallback=|| view! { <div class="alert alert-info">"Seleccioná un portfolio para ver el exposure."</div> }
            >
                {move || report.get().map(|r| {
                    view! {
                        <div class="metrics">
                            <div class="metric">
                                <p class="metric-label">"Valor total"</p>
                                <p class="metric-value">{format_money(r.total_value, "USD")}</p>
                                <p class="metric-sub">{r.portfolio_name.clone()}</p>
                            </div>
                            <div class="metric">
                                <p class="metric-label">"HHI (concentración)"</p>
                                <p class="metric-value">{format!("{:.4}", r.hhi)}</p>
                                <p class="metric-sub">"1.0 = 100% en un solo activo"</p>
                            </div>
                            <div class="metric">
                                <p class="metric-label">{format!("Top-{} holdings", r.top_n)}</p>
                                <p class="metric-value">{format_pct(r.top_n_concentration)}</p>
                                <p class="metric-sub">"Peso conjunto de los mayores"</p>
                            </div>
                            <div class="metric">
                                <p class="metric-label">"Suma de pesos"</p>
                                <p class="metric-value">{format_pct(r.weight_total)}</p>
                                <p class="metric-sub">{format!("Cash residual {}", format_pct(r.cash_weight))}</p>
                            </div>
                        </div>

                        <div class="split">
                            <div class="card">
                                <div class="card-header">
                                    <div>
                                        <h2 class="card-title">"Por asset class"</h2>
                                        <p class="card-desc">"Exposición multi-asset"</p>
                                    </div>
                                </div>
                                <div class="card-content">
                                    <div class="bar-list">
                                        {r.by_class.iter().map(|c| {
                                            let pct = (c.weight * 100.0).clamp(0.0, 100.0);
                                            let label = c.asset_class.label().to_string();
                                            let bar = c.asset_class.bar_class();
                                            let w = format_pct(c.weight);
                                            let mv = format_money(c.market_value, "USD");
                                            view! {
                                                <div class="bar-row">
                                                    <span><span class=c.asset_class.badge_class()>{label}</span></span>
                                                    <div class="bar-track"><div class=bar style=format!("width:{pct}%")></div></div>
                                                    <span class="num mono">{w}<div class="muted" style="font-size:0.7rem">{mv}</div></span>
                                                </div>
                                            }
                                        }).collect_view()}
                                    </div>
                                </div>
                            </div>

                            <div class="card">
                                <div class="card-header">
                                    <div>
                                        <h2 class="card-title">"Holdings por peso"</h2>
                                        <p class="card-desc">"Ordenados por contribución al book"</p>
                                    </div>
                                </div>
                                <div class="card-content">
                                    <div class="table-wrap">
                                        <table class="data">
                                            <thead>
                                                <tr>
                                                    <th>"Symbol"</th>
                                                    <th>"Clase"</th>
                                                    <th class="num">"Valor"</th>
                                                    <th class="num">"Peso"</th>
                                                </tr>
                                            </thead>
                                            <tbody>
                                                {r.holdings.iter().map(|h| {
                                                    view! {
                                                        <tr>
                                                            <td><strong>{h.symbol.clone()}</strong><div class="muted" style="font-size:0.75rem">{h.name.clone()}</div></td>
                                                            <td><span class=h.asset_class.badge_class()>{h.asset_class.label()}</span></td>
                                                            <td class="num">{format_money(h.market_value, "USD")}</td>
                                                            <td class="num">{format_pct(h.weight)}</td>
                                                        </tr>
                                                    }
                                                }).collect_view()}
                                                <tr>
                                                    <td><strong>"CASH"</strong></td>
                                                    <td><span class=AssetClass::Cash.badge_class()>"Efectivo"</span></td>
                                                    <td class="num">{format_money(r.cash, "USD")}</td>
                                                    <td class="num">{format_pct(r.cash_weight)}</td>
                                                </tr>
                                            </tbody>
                                        </table>
                                    </div>
                                </div>
                            </div>
                        </div>
                    }
                })}
            </Show>
        </div>
    }
}

// ── Simulation ───────────────────────────────────────────────────────────────

#[component]
pub fn SimulatePage(
    portfolios: ReadSignal<Vec<Portfolio>>,
    selected_id: ReadSignal<Option<String>>,
    set_selected_id: WriteSignal<Option<String>>,
    set_status: WriteSignal<Option<(bool, String)>>,
) -> impl IntoView {
    let (horizon, set_horizon) = signal(String::from("1"));
    let (mu, set_mu) = signal(String::from("8"));
    let (vol, set_vol) = signal(String::from("15"));
    let (paths, set_paths) = signal(String::from("1000"));
    let (seed, set_seed) = signal(String::from("42"));
    let (result, set_result) = signal(Option::<SimulationResult>::None);
    let (busy, set_busy) = signal(false);

    let run = move |_| {
        let Some(id) = selected_id.get() else {
            set_status.set(Some((false, "Seleccioná un portfolio".into())));
            return;
        };
        let horizon_years: f64 = horizon.get().parse().unwrap_or(1.0);
        let expected_return: f64 = mu.get().parse().unwrap_or(8.0) / 100.0;
        let volatility: f64 = vol.get().parse().unwrap_or(15.0) / 100.0;
        let npaths: usize = paths.get().parse().unwrap_or(1000);
        let nseed: u64 = seed.get().parse().unwrap_or(42);
        set_busy.set(true);
        spawn_local(async move {
            match api::simulate_portfolio(
                &id,
                horizon_years,
                expected_return,
                volatility,
                npaths,
                nseed,
            )
            .await
            {
                Ok(r) => {
                    set_result.set(Some(r));
                    set_status.set(Some((true, "Simulación completada".into())));
                }
                Err(e) => set_status.set(Some((false, e))),
            }
            set_busy.set(false);
        });
    };

    view! {
        <header class="page-header">
            <div>
                <h1 class="page-title">"Proyección y simulación"</h1>
                <p class="page-desc">
                    "Monte Carlo GBM sobre el valor total del portfolio. Seed fijo = resultados reproducibles."
                </p>
            </div>
        </header>

        <div class="page-body">
            <div class="card">
                <div class="card-header">
                    <div>
                        <h2 class="card-title">"Parámetros"</h2>
                        <p class="card-desc">"Horizonte, retorno esperado anual, volatilidad, paths y seed"</p>
                    </div>
                </div>
                <div class="card-content">
                    <div class="inline-form">
                        <div class="field">
                            <label class="label">"Portfolio"</label>
                            <select class="select"
                                prop:value=move || selected_id.get().unwrap_or_default()
                                on:change=move |ev| {
                                    let v = event_target_value(&ev);
                                    if v.is_empty() { set_selected_id.set(None); } else { set_selected_id.set(Some(v)); }
                                }
                            >
                                <option value="">"— Elegir —"</option>
                                <For
                                    each=move || portfolios.get()
                                    key=|p| p.id.clone()
                                    children=move |p| view! { <option value=p.id.clone()>{p.name.clone()}</option> }
                                />
                            </select>
                        </div>
                        <div class="field">
                            <label class="label">"Horizonte (años)"</label>
                            <input class="input" type="number" step="0.1" prop:value=move || horizon.get()
                                on:input=move |ev| set_horizon.set(event_target_value(&ev)) />
                        </div>
                        <div class="field">
                            <label class="label">"Retorno esp. % a.a."</label>
                            <input class="input" type="number" step="0.1" prop:value=move || mu.get()
                                on:input=move |ev| set_mu.set(event_target_value(&ev)) />
                        </div>
                        <div class="field">
                            <label class="label">"Volatilidad % a.a."</label>
                            <input class="input" type="number" step="0.1" prop:value=move || vol.get()
                                on:input=move |ev| set_vol.set(event_target_value(&ev)) />
                        </div>
                        <div class="field">
                            <label class="label">"Paths"</label>
                            <input class="input" type="number" prop:value=move || paths.get()
                                on:input=move |ev| set_paths.set(event_target_value(&ev)) />
                        </div>
                        <div class="field">
                            <label class="label">"Seed"</label>
                            <input class="input" type="number" prop:value=move || seed.get()
                                on:input=move |ev| set_seed.set(event_target_value(&ev)) />
                        </div>
                        <div class="field">
                            <label class="label">" "</label>
                            <button class="btn btn-primary" disabled=move || busy.get() on:click=run>
                                {move || if busy.get() { "Simulando…" } else { "Correr simulación" }}
                            </button>
                        </div>
                    </div>
                </div>
            </div>

            <Show when=move || result.get().is_some()>
                {move || result.get().map(|r| {
                    let path = r.mean_path.clone();
                    let max_p = path.iter().cloned().fold(0.0_f64, f64::max).max(1.0);
                    view! {
                        <div class="metrics">
                            <div class="metric">
                                <p class="metric-label">"Valor inicial"</p>
                                <p class="metric-value">{format_money(r.initial_value, "USD")}</p>
                            </div>
                            <div class="metric">
                                <p class="metric-label">"Media terminal"</p>
                                <p class="metric-value">{format_money(r.mean, "USD")}</p>
                                <p class="metric-sub">{format!("σ = {}", format_money(r.std_dev, "USD"))}</p>
                            </div>
                            <div class="metric">
                                <p class="metric-label">"Mediana"</p>
                                <p class="metric-value">{format_money(r.median, "USD")}</p>
                            </div>
                            <div class="metric">
                                <p class="metric-label">"P5 – P95"</p>
                                <p class="metric-value" style="font-size:1rem">
                                    {format!("{} – {}", format_money(r.p05, "USD"), format_money(r.p95, "USD"))}
                                </p>
                            </div>
                            <div class="metric">
                                <p class="metric-label">"Drift determinístico"</p>
                                <p class="metric-value">{format_money(r.deterministic_end, "USD")}</p>
                                <p class="metric-sub">{format!("{} paths · seed {}", r.paths, r.seed)}</p>
                            </div>
                            <div class="metric">
                                <p class="metric-label">"P25 – P75"</p>
                                <p class="metric-value" style="font-size:1rem">
                                    {format!("{} – {}", format_money(r.p25, "USD"), format_money(r.p75, "USD"))}
                                </p>
                            </div>
                        </div>

                        <div class="card">
                            <div class="card-header">
                                <div>
                                    <h2 class="card-title">"Trayectoria media (sample path avg)"</h2>
                                    <p class="card-desc">{format!("Horizonte {} años", r.horizon_years)}</p>
                                </div>
                            </div>
                            <div class="card-content">
                                <div class="spark">
                                    {path.iter().map(|v| {
                                        let h = ((*v / max_p) * 100.0).clamp(4.0, 100.0);
                                        view! { <span style=format!("height:{h}%")></span> }
                                    }).collect_view()}
                                </div>
                            </div>
                        </div>
                    }
                })}
            </Show>
        </div>
    }
}

// ── Migration ────────────────────────────────────────────────────────────────

#[component]
pub fn MigratePage(
    portfolios: ReadSignal<Vec<Portfolio>>,
    set_portfolios: WriteSignal<Vec<Portfolio>>,
    selected_id: ReadSignal<Option<String>>,
    set_status: WriteSignal<Option<(bool, String)>>,
) -> impl IntoView {
    let (export_json, set_export_json) = signal(String::new());
    let (import_json, set_import_json) = signal(String::new());
    let (busy, set_busy) = signal(false);

    let export_all = move |_| {
        set_busy.set(true);
        spawn_local(async move {
            match api::export_portfolios(None).await {
                Ok(json) => {
                    set_export_json.set(json);
                    set_status.set(Some((true, "Export de todos los portfolios listo".into())));
                }
                Err(e) => set_status.set(Some((false, e))),
            }
            set_busy.set(false);
        });
    };

    let export_one = move |_| {
        let Some(id) = selected_id.get() else {
            set_status.set(Some((false, "Seleccioná un portfolio en Portfolios primero".into())));
            return;
        };
        set_busy.set(true);
        spawn_local(async move {
            match api::export_portfolios(Some(id)).await {
                Ok(json) => {
                    set_export_json.set(json);
                    set_status.set(Some((true, "Export del portfolio seleccionado listo".into())));
                }
                Err(e) => set_status.set(Some((false, e))),
            }
            set_busy.set(false);
        });
    };

    let do_import = move |_| {
        let json = import_json.get();
        if json.trim().is_empty() {
            set_status.set(Some((false, "Pegá un JSON de export".into())));
            return;
        }
        set_busy.set(true);
        spawn_local(async move {
            match api::import_portfolios(&json, true).await {
                Ok(res) => {
                    set_portfolios.set(res.portfolios);
                    set_status.set(Some((
                        true,
                        format!("Importados {} portfolio(s)", res.imported_count),
                    )));
                }
                Err(e) => set_status.set(Some((false, e))),
            }
            set_busy.set(false);
        });
    };

    view! {
        <header class="page-header">
            <div>
                <h1 class="page-title">"Migración"</h1>
                <p class="page-desc">
                    "Exportá / importá portfolios en JSON portable (format: portfolio-manager-export v1)."
                </p>
            </div>
        </header>

        <div class="page-body">
            <div class="split">
                <div class="card">
                    <div class="card-header">
                        <div>
                            <h2 class="card-title">"Exportar"</h2>
                            <p class="card-desc">
                                {move || format!("{} portfolio(s) en store", portfolios.get().len())}
                            </p>
                        </div>
                    </div>
                    <div class="card-content form-panel">
                        <div class="toolbar">
                            <button class="btn btn-primary" disabled=move || busy.get() on:click=export_all>
                                "Exportar todos"
                            </button>
                            <button class="btn btn-secondary" disabled=move || busy.get() on:click=export_one>
                                "Exportar seleccionado"
                            </button>
                        </div>
                        <div class="field">
                            <label class="label">"JSON de export"</label>
                            <textarea class="textarea" prop:value=move || export_json.get() readonly></textarea>
                        </div>
                        <p class="muted" style="font-size:0.8rem">
                            "Copiá este JSON a un archivo para backup o migración entre máquinas."
                        </p>
                    </div>
                </div>

                <div class="card">
                    <div class="card-header">
                        <div>
                            <h2 class="card-title">"Importar"</h2>
                            <p class="card-desc">"Bundle, lista o portfolio individual"</p>
                        </div>
                    </div>
                    <div class="card-content form-panel">
                        <div class="field">
                            <label class="label">"Pegar JSON"</label>
                            <textarea class="textarea" prop:value=move || import_json.get()
                                on:input=move |ev| set_import_json.set(event_target_value(&ev))
                                placeholder="{\n  \"format\": \"portfolio-manager-export\",\n  ..."
                            ></textarea>
                        </div>
                        <button class="btn btn-primary" disabled=move || busy.get() on:click=do_import>
                            "Importar (overwrite por id)"
                        </button>
                    </div>
                </div>
            </div>
        </div>
    }
}

// ── Markets catalog browser ──────────────────────────────────────────────────

#[component]
pub fn MarketsPage(
    portfolios: ReadSignal<Vec<Portfolio>>,
    set_portfolios: WriteSignal<Vec<Portfolio>>,
    selected_id: ReadSignal<Option<String>>,
    set_status: WriteSignal<Option<(bool, String)>>,
) -> impl IntoView {
    let _ = portfolios; // available for future “portfolio coverage” badge
    let (cat, set_cat) = signal(String::from("stocks"));
    let (query, set_query) = signal(String::new());
    let (assets, set_assets) = signal(Vec::<api::CatalogAsset>::new());
    let (qty, set_qty) = signal(String::from("1"));
    let (busy, set_busy) = signal(false);

    let load = move || {
        let c = cat.get();
        let q = query.get();
        spawn_local(async move {
            let category = if c.is_empty() { None } else { Some(c) };
            let query = if q.trim().is_empty() { None } else { Some(q) };
            match api::list_catalog(category.as_deref(), query.as_deref()).await {
                Ok(list) => set_assets.set(list),
                Err(e) => set_status.set(Some((false, e))),
            }
        });
    };

    Effect::new(move |_| {
        let _ = cat.get();
        let _ = query.get();
        load();
    });

    view! {
        <header class="page-header">
            <div>
                <h1 class="page-title">"Mercados"</h1>
                <p class="page-desc">
                    "Catálogo predefinido (Polygon tickers). Filtrá por clase y agregá al portfolio seleccionado."
                </p>
            </div>
            <div class="toolbar">
                <button class="btn btn-secondary" disabled=move || busy.get() on:click=move |_| {
                    let c = cat.get();
                    set_busy.set(true);
                    spawn_local(async move {
                        let category = if c.is_empty() { None } else { Some(c.as_str()) };
                        match api::refresh_live_quotes(None, category).await {
                            Ok(map) => set_status.set(Some((true, format!("{} quotes", map.len())))),
                            Err(e) => set_status.set(Some((false, e))),
                        }
                        set_busy.set(false);
                    });
                }>"◉ Refresh quotes categoría"</button>
            </div>
        </header>
        <div class="page-body">
            <div class="card">
                <div class="card-content">
                    <div class="inline-form">
                        <div class="field">
                            <label class="label">"Categoría"</label>
                            <select class="select" prop:value=move || cat.get()
                                on:change=move |ev| set_cat.set(event_target_value(&ev))>
                                <option value="">"Todas"</option>
                                <option value="stocks">"Stocks US"</option>
                                <option value="crypto">"Crypto"</option>
                                <option value="rwa">"RWA"</option>
                                <option value="bonds">"Bonos"</option>
                                <option value="commodities">"Commodities"</option>
                                <option value="etfs">"ETFs"</option>
                            </select>
                        </div>
                        <div class="field">
                            <label class="label">"Buscar"</label>
                            <input class="input" prop:value=move || query.get()
                                on:input=move |ev| set_query.set(event_target_value(&ev)) />
                        </div>
                        <div class="field">
                            <label class="label">"Qty default"</label>
                            <input class="input" type="number" step="any" prop:value=move || qty.get()
                                on:input=move |ev| set_qty.set(event_target_value(&ev)) />
                        </div>
                    </div>
                </div>
            </div>

            <div class="table-wrap">
                <table class="data">
                    <thead>
                        <tr>
                            <th>"Symbol"</th>
                            <th>"Nombre"</th>
                            <th>"Cat."</th>
                            <th class="mono">"Polygon"</th>
                            <th class="num">"Seed px"</th>
                            <th></th>
                        </tr>
                    </thead>
                    <tbody>
                        <For
                            each=move || assets.get()
                            key=|a| a.id.clone()
                            children=move |a| {
                                let id = a.id.clone();
                                let sym = a.symbol.clone();
                                view! {
                                    <tr>
                                        <td><strong>{sym}</strong></td>
                                        <td>{a.name.clone()}</td>
                                        <td><span class=a.asset_class.badge_class()>{a.category.label()}</span></td>
                                        <td class="mono muted">{a.polygon_ticker.clone()}</td>
                                        <td class="num">{format_num(a.seed_price)}</td>
                                        <td>
                                            <button class="btn btn-primary btn-sm" on:click=move |_| {
                                                let Some(pid) = selected_id.get() else {
                                                    set_status.set(Some((false, "Seleccioná un portfolio en Portfolios".into())));
                                                    return;
                                                };
                                                let cid = id.clone();
                                                let q: f64 = qty.get().parse().unwrap_or(1.0);
                                                spawn_local(async move {
                                                    match api::add_holding_from_catalog(&pid, &cid, q).await {
                                                        Ok(p) => {
                                                            set_portfolios.update(|list| {
                                                                if let Some(slot) = list.iter_mut().find(|x| x.id == p.id) {
                                                                    *slot = p;
                                                                }
                                                            });
                                                            set_status.set(Some((true, "Agregado al portfolio".into())));
                                                        }
                                                        Err(e) => set_status.set(Some((false, e))),
                                                    }
                                                });
                                            }>"+ Agregar"</button>
                                        </td>
                                    </tr>
                                }
                            }
                        />
                    </tbody>
                </table>
            </div>
            <p class="muted" style="font-size:0.8rem">
                {move || format!("{} activos · portfolio activo: {}",
                    assets.get().len(),
                    selected_id.get().unwrap_or_else(|| "ninguno".into()))}
            </p>
        </div>
    }
}

// ── Charts ───────────────────────────────────────────────────────────────────

#[component]
pub fn ChartsPage(
    portfolios: ReadSignal<Vec<Portfolio>>,
    selected_id: ReadSignal<Option<String>>,
    set_selected_id: WriteSignal<Option<String>>,
    set_status: WriteSignal<Option<(bool, String)>>,
) -> impl IntoView {
    let (days, set_days) = signal(String::from("90"));
    let (pf_hist, set_pf_hist) = signal(Option::<api::PortfolioHistoryResult>::None);
    let (busy, set_busy) = signal(false);
    // Indexed (base 100) vs raw portfolio value + raw prices (less comparable).
    let (indexed, set_indexed) = signal(true);
    // perf | dd | vol | corr | stats | hist | greeks
    let (chart_tab, set_chart_tab) = signal(String::from("perf"));
    let (progress, set_progress) = signal(Option::<api::LoadProgress>::None);

    let selected_portfolio = move || {
        let id = selected_id.get()?;
        portfolios.get().into_iter().find(|p| p.id == id)
    };

    let load = move |_| {
        let d: i64 = days.get().parse().unwrap_or(90);
        let Some(pid) = selected_id.get() else {
            set_status.set(Some((false, "Seleccioná un portfolio".into())));
            return;
        };
        set_busy.set(true);
        set_progress.set(Some(api::LoadProgress {
            done: 0,
            total: 1,
            label: "Conectando…".into(),
            phase: "start".into(),
        }));
        spawn_local(async move {
            // Progress events from Tauri backend (per-ticker fetch)
            let unlisten = api::listen_chart_progress(move |p| {
                set_progress.set(Some(p));
            })
            .await
            .ok();

            match api::get_portfolio_history(&pid, d).await {
                Ok(h) => {
                    set_pf_hist.set(Some(h));
                    set_status.set(Some((true, "Series y stats cargadas".into())));
                    set_progress.set(Some(api::LoadProgress {
                        done: 1,
                        total: 1,
                        label: "Completo".into(),
                        phase: "done".into(),
                    }));
                }
                Err(e) => {
                    set_status.set(Some((false, e)));
                    set_progress.set(None);
                }
            }
            if let Some(u) = unlisten {
                let _ = u.call0(&wasm_bindgen::JsValue::NULL);
            }
            set_busy.set(false);
        });
    };

    // Build multi-series for comparison — aligned to common window + optional rebase
    let chart_series = move || -> Vec<api::ChartSeries> {
        let Some(h) = pf_hist.get() else {
            return Vec::new();
        };
        let pf = selected_portfolio();
        let pf_name = pf
            .as_ref()
            .map(|p| p.name.clone())
            .unwrap_or_else(|| "Portfolio".into());
        let use_idx = indexed.get();

        let mut raw: Vec<(String, Vec<api::SeriesPoint>)> = Vec::new();
        if !h.history.points.is_empty() {
            raw.push((format!("__portfolio__|{pf_name}"), h.history.points.clone()));
        }
        let mut legs: Vec<_> = h.history.legs.into_iter().collect();
        legs.sort_by(|a, b| a.0.cmp(&b.0));
        for (ticker, pts) in legs {
            if pts.is_empty() {
                continue;
            }
            let label = api::pretty_ticker_label(&ticker, pf.as_ref());
            raw.push((label, pts));
        }

        let aligned = api::align_series_common_window(&raw, use_idx);
        let mut out = Vec::with_capacity(aligned.len());
        for (i, (label, points)) in aligned.into_iter().enumerate() {
            let is_pf = label.starts_with("__portfolio__|");
            let display = if is_pf {
                label
                    .strip_prefix("__portfolio__|")
                    .map(|n| format!("Portfolio · {n}"))
                    .unwrap_or_else(|| "Portfolio".into())
            } else {
                label
            };
            let color_idx = if is_pf { 0 } else { (i % (api::CHART_COLORS.len() - 1)) + 1 };
            out.push(api::ChartSeries {
                label: display,
                color: api::CHART_COLORS[color_idx].to_string(),
                points,
                emphasis: is_pf,
            });
        }
        // Keep portfolio first in legend / draw order
        out.sort_by(|a, b| b.emphasis.cmp(&a.emphasis));
        out
    };

    view! {
        <header class="page-header">
            <div>
                <h1 class="page-title">"Gráficos e histórico"</h1>
                <p class="page-desc">
                    "Series alineadas a la ventana común (misma fecha de inicio/fin). Indexado 100 = performance comparable; todas arrancan en 100."
                </p>
            </div>
            <div class="toolbar">
                <select class="select" style="width:auto;min-width:180px"
                    prop:value=move || selected_id.get().unwrap_or_default()
                    on:change=move |ev| {
                        let v = event_target_value(&ev);
                        if v.is_empty() { set_selected_id.set(None); } else { set_selected_id.set(Some(v)); }
                    }
                >
                    <option value="">"— Portfolio —"</option>
                    <For
                        each=move || portfolios.get()
                        key=|p| p.id.clone()
                        children=move |p| view! { <option value=p.id.clone()>{p.name.clone()}</option> }
                    />
                </select>
                <input class="input" style="width:90px" type="number" min="7" max="3650"
                    prop:value=move || days.get()
                    on:input=move |ev| set_days.set(event_target_value(&ev))
                    title="Días de historia" />
                <button
                    class=move || if indexed.get() { "btn btn-primary btn-sm" } else { "btn btn-secondary btn-sm" }
                    on:click=move |_| set_indexed.set(true)
                >"Indexado 100"</button>
                <button
                    class=move || if !indexed.get() { "btn btn-primary btn-sm" } else { "btn btn-secondary btn-sm" }
                    on:click=move |_| set_indexed.set(false)
                    title="Valores absolutos (portfolio en $; activos en precio)"
                >"Valores"</button>
                <button class="btn btn-primary" disabled=move || busy.get() on:click=load>
                    {move || if busy.get() { "Cargando…" } else { "Cargar comparación" }}
                </button>
            </div>
        </header>

        <div class="page-body">
            <Show when=move || busy.get() || progress.get().is_some()>
                {move || progress.get().map(|p| {
                    let pct = p.pct();
                    let phase_done = p.phase == "done" && !busy.get();
                    view! {
                        <div class=if phase_done { "card progress-card progress-done" } else { "card progress-card" }>
                            <div class="card-content">
                                <div class="progress-head">
                                    <span class="progress-label">{p.label.clone()}</span>
                                    <span class="mono muted">{format!("{:.0}% · {}/{}", pct, p.done, p.total)}</span>
                                </div>
                                <div class="progress-track">
                                    <div class="progress-fill" style=format!("width:{pct:.1}%")></div>
                                </div>
                                <p class="muted" style="font-size:0.75rem;margin:0.4rem 0 0">
                                    {if busy.get() {
                                        "Descargando históricos ticker por ticker (días grandes tardan más con API rate-limit)…"
                                    } else {
                                        "Carga finalizada."
                                    }}
                                </p>
                            </div>
                        </div>
                    }
                })}
            </Show>

            <Show when=move || pf_hist.get().is_some()>
                <div class="tabs chart-tabs">
                    <button type="button" class=move || if chart_tab.get() == "perf" { "tab active" } else { "tab" }
                        on:click=move |_| set_chart_tab.set("perf".into())>"Performance"</button>
                    <button type="button" class=move || if chart_tab.get() == "dd" { "tab active" } else { "tab" }
                        on:click=move |_| set_chart_tab.set("dd".into())>"Drawdown"</button>
                    <button type="button" class=move || if chart_tab.get() == "vol" { "tab active" } else { "tab" }
                        on:click=move |_| set_chart_tab.set("vol".into())>"Vol rolling"</button>
                    <button type="button" class=move || if chart_tab.get() == "corr" { "tab active" } else { "tab" }
                        on:click=move |_| set_chart_tab.set("corr".into())>"Correlación"</button>
                    <button type="button" class=move || if chart_tab.get() == "stats" { "tab active" } else { "tab" }
                        on:click=move |_| set_chart_tab.set("stats".into())>"Stats"</button>
                    <button type="button" class=move || if chart_tab.get() == "hist" { "tab active" } else { "tab" }
                        on:click=move |_| set_chart_tab.set("hist".into())>"Distribución"</button>
                    <button type="button" class=move || if chart_tab.get() == "greeks" { "tab active" } else { "tab" }
                        on:click=move |_| set_chart_tab.set("greeks".into())>"Greeks"</button>
                </div>
            </Show>

            <Show
                when=move || pf_hist.get().is_some()
                fallback=|| view! {
                    <div class="alert alert-info">
                        "Elegí un portfolio y tocá «Cargar comparación» para ver performance, correlación y stats."
                    </div>
                }
            >
                {move || {
                    let tab = chart_tab.get();
                    let h = pf_hist.get();
                    let Some(h) = h else {
                        return view! { <div></div> }.into_any();
                    };
                    let analytics = h.analytics.clone();
                    let greeks = h.greeks.clone();
                    let stats = h.stats.clone();
                    let source = h.source.clone();
                    let missing = h.missing_tickers.clone();

                    if tab == "corr" {
                        return render_corr_tab(analytics, source).into_any();
                    }
                    if tab == "stats" {
                        return render_stats_tab(analytics, stats).into_any();
                    }
                    if tab == "hist" {
                        return render_hist_tab(analytics).into_any();
                    }
                    if tab == "dd" {
                        return render_drawdown_tab(analytics, stats).into_any();
                    }
                    if tab == "vol" {
                        return render_vol_tab(analytics).into_any();
                    }
                    if tab == "greeks" {
                        return render_greeks_tab(greeks).into_any();
                    }

                    // ── Performance tab (interactive) ──
                    let series = chart_series();
                    if series.is_empty() {
                        return view! { <div class="alert alert-info">"Sin puntos para graficar."</div> }.into_any();
                    }
                    let y_label = if indexed.get() {
                        "Performance (base 100)".to_string()
                    } else {
                        "Valor / precio".to_string()
                    };
                    view! {
                        <div class="card chart-card">
                            <div class="card-header">
                                <div>
                                    <h2 class="card-title">"Comparación multi-activo (interactiva)"</h2>
                                    <p class="card-desc">
                                        {format!(
                                            "{} · {} series · portfolio ret {:.1}% · max DD {:.1}%",
                                            source,
                                            series.len(),
                                            stats.total_return * 100.0,
                                            stats.max_drawdown * 100.0
                                        )}
                                    </p>
                                </div>
                            </div>
                            <div class="card-content">
                                {explain_box("¿Qué es este gráfico?", view! {
                                    <p>
                                        "Compara la evolución del "
                                        <strong>"portfolio"</strong>
                                        " y de cada "
                                        <strong>"holding"</strong>
                                        " en la misma ventana de fechas (alineadas)."
                                    </p>
                                    <ul>
                                        <li><strong>"Indexado 100"</strong>": todas las series arrancan en 100 para comparar performance (%). Ideal si mezclás BTC y acciones."</li>
                                        <li><strong>"Valores"</strong>": muestra precios/valor en unidades originales (pueden tener escalas muy distintas)."</li>
                                        <li><strong>"Hover"</strong>": crosshair + tooltip con el valor de cada serie en esa fecha."</li>
                                        <li><strong>"Línea gruesa teal"</strong>": el portfolio (suma qty × precio + cash)."</li>
                                    </ul>
                                })}
                                <crate::charts::InteractiveLineChart
                                    series=series
                                    y_label=y_label
                                />
                                <div class="metrics" style="margin-top:1rem">
                                    <div class="metric">
                                        <p class="metric-label">"Portfolio inicio → fin"</p>
                                        <p class="metric-value" style="font-size:1rem">
                                            {format!(
                                                "{} → {}",
                                                format_money(stats.start_value, "USD"),
                                                format_money(stats.end_value, "USD")
                                            )}
                                        </p>
                                    </div>
                                    <div class="metric">
                                        <p class="metric-label">"Retorno portfolio"</p>
                                        <p class="metric-value">{format!("{:.1}%", stats.total_return * 100.0)}</p>
                                    </div>
                                    <div class="metric">
                                        <p class="metric-label">"Max drawdown"</p>
                                        <p class="metric-value">{format!("{:.1}%", stats.max_drawdown * 100.0)}</p>
                                    </div>
                                    <div class="metric">
                                        <p class="metric-label">"Sharpe ~"</p>
                                        <p class="metric-value">{format!("{:.2}", stats.sharpe_approx)}</p>
                                    </div>
                                </div>
                                {if missing.is_empty() {
                                    view! { <span></span> }.into_any()
                                } else {
                                    let note = format!("Sin serie: {}", missing.join(", "));
                                    view! {
                                        <p class="muted" style="font-size:0.8rem;margin-top:0.5rem">{note}</p>
                                    }.into_any()
                                }}
                            </div>
                        </div>
                    }.into_any()
                }}
            </Show>
        </div>
    }
}

fn explain_box(title: &'static str, body: impl IntoView) -> impl IntoView {
    view! {
        <div class="explain-box">
            <h3>{title}</h3>
            {body}
        </div>
    }
}

fn render_drawdown_tab(
    analytics: Option<api::PortfolioAnalytics>,
    stats: api::PathStats,
) -> impl IntoView {
    let Some(an) = analytics else {
        return view! { <div class="alert alert-info">"Sin serie de drawdown."</div> }.into_any();
    };
    if an.drawdown_path.len() < 2 {
        return view! {
            <div class="alert alert-info">
                "Drawdown necesita más historia. Cargá de nuevo con más días."
            </div>
        }
        .into_any();
    }
    let series = vec![api::ChartSeries {
        label: "Drawdown portfolio".into(),
        color: "#f87171".into(),
        points: an.drawdown_path,
        emphasis: true,
    }];
    view! {
        <div class="card chart-card">
            <div class="card-header">
                <div>
                    <h2 class="card-title">"Underwater / Drawdown"</h2>
                    <p class="card-desc">
                        {format!("Máx DD en la ventana: {:.1}%", stats.max_drawdown * 100.0)}
                    </p>
                </div>
            </div>
            <div class="card-content">
                {explain_box("¿Qué es el drawdown?", view! {
                    <p>
                        "Mide la "
                        <strong>"caída desde el máximo histórico"</strong>
                        " del valor del portfolio en la ventana cargada. 0% = en un pico; −15% = estás 15% abajo del máximo reciente."
                    </p>
                    <ul>
                        <li><strong>"Eje Y"</strong>": porcentaje bajo el agua (más negativo = peor racha)."</li>
                        <li><strong>"Max DD"</strong>": la peor caída observada (útil para tolerancia al riesgo)."</li>
                        <li><strong>"Hover"</strong>": valor exacto del drawdown en cada fecha."</li>
                    </ul>
                })}
                <crate::charts::InteractiveLineChart
                    series=series
                    y_label="Drawdown".to_string()
                    as_percent=true
                    show_zero_line=true
                />
            </div>
        </div>
    }.into_any()
}

fn render_vol_tab(analytics: Option<api::PortfolioAnalytics>) -> impl IntoView {
    let Some(an) = analytics else {
        return view! { <div class="alert alert-info">"Sin datos de vol rolling. Cargá el gráfico primero."</div> }.into_any();
    };
    let vol_pts = an.rolling_vol.clone();
    let corr_pts = an.rolling_corr_sample.clone();
    let vol_n = vol_pts.len();
    let corr_n = corr_pts.len();

    // Scale vol to percent units for the chart (0.25 → 25) so tooltips read naturally
    let vol_series = if vol_pts.len() >= 2 {
        vec![api::ChartSeries {
            label: "Vol anualizada (ventana ~21d)".into(),
            color: "#a78bfa".into(),
            points: vol_pts
                .into_iter()
                .map(|p| api::SeriesPoint {
                    t: p.t,
                    value: p.value * 100.0,
                })
                .collect(),
            emphasis: true,
        }]
    } else {
        vec![]
    };
    let corr_series = if corr_pts.len() >= 2 {
        vec![api::ChartSeries {
            label: "Corr rolling (1er activo vs portfolio)".into(),
            color: "#38bdf8".into(),
            points: corr_pts,
            emphasis: true,
        }]
    } else {
        vec![]
    };

    view! {
        <div class="stack-sm">
            <div class="card chart-card">
                <div class="card-header">
                    <div>
                        <h2 class="card-title">"Volatilidad rolling"</h2>
                        <p class="card-desc">{format!("{vol_n} puntos de vol calculados")}</p>
                    </div>
                </div>
                <div class="card-content">
                    {explain_box("¿Qué es la vol rolling?", view! {
                        <p>
                            "Es la "
                            <strong>"volatilidad anualizada"</strong>
                            " del portfolio estimada con una ventana móvil de retornos diarios (≈21 días, o menos si la historia es corta)."
                        </p>
                        <ul>
                            <li><strong>"Fórmula"</strong>": "
                                <span class="formula">"σ_anual ≈ σ_diaria × √252"</span>
                            </li>
                            <li><strong>"Valor alto (ej. 30–50%)"</strong>": el book se mueve mucho día a día (más riesgo)."</li>
                            <li><strong>"Valor bajo (ej. 8–12%)"</strong>": trayectoria más estable."</li>
                            <li>"Si el gráfico sale vacío, cargá "
                                <strong>"más días"</strong>
                                " de historia (mínimo ~1–2 semanas de puntos)."</li>
                        </ul>
                    })}
                    {if vol_series.is_empty() {
                        view! {
                            <div class="alert alert-info">
                                "Aún no hay suficientes retornos para vol rolling. Probá «Cargar comparación» con 60–90+ días."
                            </div>
                        }.into_any()
                    } else {
                        view! {
                            <crate::charts::InteractiveLineChart
                                series=vol_series
                                y_label="Vol anualizada (%)".to_string()
                                show_zero_line=false
                            />
                        }.into_any()
                    }}
                </div>
            </div>

            <div class="card chart-card">
                <div class="card-header">
                    <div>
                        <h2 class="card-title">"Correlación rolling (muestra)"</h2>
                        <p class="card-desc">{format!("{corr_n} puntos · primer holding vs valor del portfolio")}</p>
                    </div>
                </div>
                <div class="card-content">
                    {explain_box("¿Qué es la corr rolling?", view! {
                        <p>
                            "Pearson de retornos diarios entre el "
                            <strong>"primer activo del book"</strong>
                            " y el "
                            <strong>"portfolio completo"</strong>
                            ", recalculado en ventana móvil."
                        </p>
                        <ul>
                            <li><strong>"+1"</strong>": se mueven casi igual (poco diversificación con ese activo)."</li>
                            <li><strong>"0"</strong>": movimiento poco relacionado."</li>
                            <li><strong>"−1"</strong>": se mueven al revés (cobertura natural)."</li>
                        </ul>
                    })}
                    {if corr_series.is_empty() {
                        view! {
                            <div class="alert alert-info">
                                "Necesitás al menos un holding con historia alineada al portfolio."
                            </div>
                        }.into_any()
                    } else {
                        view! {
                            <crate::charts::InteractiveLineChart
                                series=corr_series
                                y_label="Correlación (−1 … +1)".to_string()
                                show_zero_line=true
                            />
                        }.into_any()
                    }}
                </div>
            </div>
        </div>
    }.into_any()
}

fn render_greeks_tab(greeks: Option<api::PortfolioGreeksReport>) -> impl IntoView {
    let Some(g) = greeks else {
        return view! { <div class="alert alert-info">"Sin greeks. Cargá el gráfico primero."</div> }.into_any();
    };
    view! {
        <div class="stack-sm">
            {explain_box("¿Qué son los Greeks?", view! {
                <p>
                    "Los "
                    <strong>"Greeks"</strong>
                    " miden cómo cambia el precio de una opción (o del riesgo de una posición) cuando se mueve el mercado. "
                    "Acá calculamos dos capas:"
                </p>
                <ul>
                    <li><strong>"Equity (acción)"</strong>": tenés el activo mismo → Δ ≈ 1 por acción (riesgo spot lineal)."</li>
                    <li><strong>"ATM Call / Put sintéticos"</strong>": opciones europeas teóricas ATM (strike = spot) con Black–Scholes, "
                        "usando la "
                        <strong>"volatilidad histórica"</strong>
                        " del activo, r ≈ 4.5% y horizonte ~90 días. "
                        <strong>"No es una cadena live de opciones"</strong>"."
                    </li>
                </ul>
                <p><strong>"Cómo leer cada Greek:"</strong></p>
                <ul>
                    <li><strong>"Delta (Δ)"</strong>": sensibilidad al precio del subyacente. "
                        "Call Δ entre 0 y 1 (ATM ~0.5). Put Δ entre −1 y 0. "
                        "Ej: Δ=0.55 → si la acción sube $1, la call sube ~$0.55."
                    </li>
                    <li><strong>"Gamma (Γ)"</strong>": cuánto cambia el Δ cuando se mueve el spot. "
                        "Γ alto = el riesgo se acelera cerca del strike (ATM suele ser máximo)."
                    </li>
                    <li><strong>"Vega (ν)"</strong>": sensibilidad a la "
                        <strong>"volatilidad"</strong>
                        " (acá por +1% de σ). "
                        "Vega alta = te beneficia un aumento de vol implícita/histórica."
                    </li>
                    <li><strong>"Theta (Θ)"</strong>": pérdida/ganancia "
                        <strong>"por el paso de un día"</strong>
                        " (time decay). "
                        "En calls largas suele ser negativo: cada día que pasa, la opción vale un poco menos si nada más cambia."
                    </li>
                    <li><strong>"Rho (ρ)"</strong>": sensibilidad a la "
                        <strong>"tasa de interés"</strong>
                        " (por +1% de r). "
                        "Calls suelen tener ρ > 0; puts ρ < 0."
                    </li>
                    <li><strong>"Call px"</strong>": precio teórico BS de la call ATM (no es el mercado real de opciones)."
                    </li>
                    <li><strong>"Eq Δ $"</strong>": exposición en dólares a un movimiento del spot ≈ qty × precio (nocional de la acción)."
                    </li>
                    <li><strong>"σ hist"</strong>": vol anualizada estimada de retornos diarios (√252). Entrada clave del modelo BS."
                    </li>
                </ul>
                <p>
                    "Los totales de arriba suman qty × greek de cada activo (para calls ATM sintéticas). "
                    "Sirven para comparar "
                    <strong>"cuánto riesgo tipo opción"</strong>
                    " tendrías si cubrieras/especularas con ATM calls, no para ejecutar trades sin cadena real."
                </p>
            })}
            <div class="metrics">
                <div class="metric">
                    <p class="metric-label">"Equity Δ notional"</p>
                    <p class="metric-value" style="font-size:1rem">{format_money(g.total_equity_delta_notional, "USD")}</p>
                    <p class="metric-sub">"Σ qty × S — cuánto $ de spot tenés"</p>
                </div>
                <div class="metric">
                    <p class="metric-label">"ATM Call Δ notional"</p>
                    <p class="metric-value" style="font-size:1rem">{format_money(g.total_call_delta_notional, "USD")}</p>
                    <p class="metric-sub">{format!("T≈{:.0}d · r={:.1}% · Σ qty×Δ×S", g.horizon_years * 365.0, g.risk_free * 100.0)}</p>
                </div>
                <div class="metric">
                    <p class="metric-label">"Σ Call Vega (1% vol)"</p>
                    <p class="metric-value" style="font-size:1rem">{format!("{:.2}", g.total_call_vega)}</p>
                    <p class="metric-sub">"P&L teórico si la vol +1%"</p>
                </div>
                <div class="metric">
                    <p class="metric-label">"Σ Call Θ / día"</p>
                    <p class="metric-value" style="font-size:1rem">{format!("{:.2}", g.total_call_theta_daily)}</p>
                    <p class="metric-sub">"Decay diario teórico de las calls ATM"</p>
                </div>
                <div class="metric">
                    <p class="metric-label">"Σ Call Γ"</p>
                    <p class="metric-value" style="font-size:1rem">{format!("{:.4}", g.total_call_gamma)}</p>
                    <p class="metric-sub">"Convexidad agregada (Δ que cambia con el spot)"</p>
                </div>
            </div>
            <div class="card">
                <div class="card-header">
                    <div>
                        <h2 class="card-title">"Greeks por activo"</h2>
                        <p class="card-desc">{g.notes.clone()}</p>
                    </div>
                </div>
                <div class="card-content">
                    <div class="table-wrap">
                        <table class="data">
                            <thead>
                                <tr>
                                    <th>"Symbol"</th>
                                    <th class="num">"Spot"</th>
                                    <th class="num">"Qty"</th>
                                    <th class="num">"σ hist"</th>
                                    <th class="num">"Eq Δ $"</th>
                                    <th class="num">"Call Δ"</th>
                                    <th class="num">"Call Γ"</th>
                                    <th class="num">"Call ν"</th>
                                    <th class="num">"Call Θ/d"</th>
                                    <th class="num">"Call ρ"</th>
                                    <th class="num">"Put Δ"</th>
                                    <th class="num">"Call px"</th>
                                </tr>
                            </thead>
                            <tbody>
                                {g.assets.iter().map(|a| {
                                    view! {
                                        <tr>
                                            <td><strong>{a.symbol.clone()}</strong></td>
                                            <td class="num">{format!("{:.2}", a.spot)}</td>
                                            <td class="num">{format!("{:.4}", a.quantity)}</td>
                                            <td class="num">{format!("{:.1}%", a.hist_vol_annual * 100.0)}</td>
                                            <td class="num">{format_money(a.equity_delta_notional, "USD")}</td>
                                            <td class="num">{format!("{:.3}", a.atm_call.delta)}</td>
                                            <td class="num">{format!("{:.5}", a.atm_call.gamma)}</td>
                                            <td class="num">{format!("{:.3}", a.atm_call.vega)}</td>
                                            <td class="num">{format!("{:.3}", a.atm_call.theta)}</td>
                                            <td class="num">{format!("{:.3}", a.atm_call.rho)}</td>
                                            <td class="num">{format!("{:.3}", a.atm_put.delta)}</td>
                                            <td class="num">{format!("{:.2}", a.atm_call.price)}</td>
                                        </tr>
                                    }
                                }).collect_view()}
                            </tbody>
                        </table>
                    </div>
                </div>
            </div>
        </div>
    }.into_any()
}

fn render_corr_tab(analytics: Option<api::PortfolioAnalytics>, source: String) -> impl IntoView {
    let Some(an) = analytics else {
        return view! { <div class="alert alert-info">"Sin analytics de correlación."</div> }.into_any();
    };
    let labels = an.correlation.labels.clone();
    let matrix = an.correlation.matrix.clone();
    let n = labels.len();
    let avg = an.avg_pairwise_corr;
    view! {
        <div class="card">
            <div class="card-header">
                <div>
                    <h2 class="card-title">"Matriz de correlación"</h2>
                    <p class="card-desc">
                        {format!(
                            "Pearson de retornos diarios · corr. media entre holdings {:.2} · {}",
                            avg, source
                        )}
                    </p>
                </div>
            </div>
            <div class="card-content">
                {explain_box("¿Qué muestra esta matriz?", view! {
                    <p>
                        "Cada celda es la "
                        <strong>"correlación de Pearson"</strong>
                        " entre los "
                        <strong>"retornos diarios"</strong>
                        " de dos series (portfolio + cada activo) en la ventana cargada."
                    </p>
                    <ul>
                        <li><strong>"+1 (teal)"</strong>": se mueven casi en la misma dirección."</li>
                        <li><strong>"0 (gris)"</strong>": poca relación lineal."</li>
                        <li><strong>"−1 (rojo)"</strong>": se mueven al revés (hedge natural)."</li>
                        <li><strong>"Diagonal = 1"</strong>": cada serie consigo misma."</li>
                        <li><strong>"Corr. media holdings"</strong>": promedio de pares entre activos (sin portfolio). "
                            "Alta → poca diversificación; baja → el book mezcla riesgos distintos."
                        </li>
                    </ul>
                })}
                <div class="corr-wrap">
                    <table class="corr-table">
                        <thead>
                            <tr>
                                <th></th>
                                {labels.iter().map(|l| {
                                    let l = l.clone();
                                    view! { <th class="corr-th">{l}</th> }
                                }).collect_view()}
                            </tr>
                        </thead>
                        <tbody>
                            {(0..n).map(|i| {
                                let row_label = labels[i].clone();
                                let row = matrix[i].clone();
                                view! {
                                    <tr>
                                        <th class="corr-row-label">{row_label}</th>
                                        {row.into_iter().enumerate().map(|(j, c)| {
                                            let bg = api::corr_color(c);
                                            let strong = i == j;
                                            view! {
                                                <td class=if strong { "corr-cell diag" } else { "corr-cell" }
                                                    style=format!("background:{bg}")
                                                    title=format!("{c:.3}")
                                                >
                                                    {format!("{c:.2}")}
                                                </td>
                                            }
                                        }).collect_view()}
                                    </tr>
                                }
                            }).collect_view()}
                        </tbody>
                    </table>
                </div>
                <div class="corr-legend muted">
                    <span class="corr-swatch" style="background:rgba(248,113,113,0.85)"></span>" −1"
                    <span class="corr-swatch" style="background:rgba(100,116,139,0.35);margin-left:0.75rem"></span>" 0"
                    <span class="corr-swatch" style="background:rgba(45,212,191,0.9);margin-left:0.75rem"></span>" +1"
                </div>
            </div>
        </div>
    }.into_any()
}

fn render_stats_tab(
    analytics: Option<api::PortfolioAnalytics>,
    pf_stats: api::PathStats,
) -> impl IntoView {
    let Some(an) = analytics else {
        return view! { <div class="alert alert-info">"Sin stats por activo."</div> }.into_any();
    };
    view! {
        <div class="card">
            <div class="card-header">
                <div>
                    <h2 class="card-title">"Estadísticas por activo"</h2>
                    <p class="card-desc">
                        {format!(
                            "Portfolio: ret {:.1}% · vol diaria {:.2}% · Sharpe {:.2} · max DD {:.1}%",
                            pf_stats.total_return * 100.0,
                            pf_stats.volatility_daily * 100.0,
                            pf_stats.sharpe_approx,
                            pf_stats.max_drawdown * 100.0
                        )}
                    </p>
                </div>
            </div>
            <div class="card-content">
                {explain_box("Columnas de la tabla", view! {
                    <ul>
                        <li><strong>"Retorno"</strong>": (valor final / valor inicial) − 1 en la ventana. Positivo = ganó; negativo = perdió."</li>
                        <li><strong>"Vol diaria"</strong>": desviación estándar de retornos diarios (no anualizada). Más alta = más ruido día a día."</li>
                        <li><strong>"Sharpe ~"</strong>": retorno medio diario / vol diaria, anualizado de forma simple (×√252). "
                            "Más alto = mejor retorno por unidad de riesgo (aprox.; sin tasa libre de riesgo)."
                        </li>
                        <li><strong>"Max DD"</strong>": peor caída desde un pico del activo en la ventana."</li>
                        <li><strong>"Corr vs PF"</strong>": Pearson de retornos del activo vs el portfolio (diversificación)."</li>
                        <li><strong>"β vs PF"</strong>": regresión del retorno del activo sobre el del portfolio. "
                            "β=1 se mueve como el book; β>1 amplifica; β<1 amortigua."
                        </li>
                        <li><strong>"n"</strong>": cantidad de retornos diarios usados en las stats."</li>
                    </ul>
                })}
                <div class="table-wrap">
                    <table class="data">
                        <thead>
                            <tr>
                                <th>"Activo"</th>
                                <th class="num">"Retorno"</th>
                                <th class="num">"Vol diaria"</th>
                                <th class="num">"Sharpe ~"</th>
                                <th class="num">"Max DD"</th>
                                <th class="num">"Corr vs PF"</th>
                                <th class="num">"β vs PF"</th>
                                <th class="num">"n"</th>
                            </tr>
                        </thead>
                        <tbody>
                            {an.legs.iter().map(|l| {
                                view! {
                                    <tr>
                                        <td><strong>{l.label.clone()}</strong></td>
                                        <td class="num">{format!("{:.1}%", l.total_return * 100.0)}</td>
                                        <td class="num">{format!("{:.2}%", l.volatility_daily * 100.0)}</td>
                                        <td class="num">{format!("{:.2}", l.sharpe_approx)}</td>
                                        <td class="num">{format!("{:.1}%", l.max_drawdown * 100.0)}</td>
                                        <td class="num">{format!("{:.2}", l.corr_to_portfolio)}</td>
                                        <td class="num">{format!("{:.2}", l.beta_to_portfolio)}</td>
                                        <td class="num">{l.n_returns.to_string()}</td>
                                    </tr>
                                }
                            }).collect_view()}
                        </tbody>
                    </table>
                </div>
            </div>
        </div>
    }.into_any()
}

fn render_hist_tab(analytics: Option<api::PortfolioAnalytics>) -> impl IntoView {
    let Some(an) = analytics else {
        return view! { <div class="alert alert-info">"Sin histograma de retornos."</div> }.into_any();
    };
    let buckets = an.portfolio_return_hist.clone();
    let max_c = buckets.iter().map(|b| b.count).max().unwrap_or(1).max(1);
    view! {
        <div class="card">
            <div class="card-header">
                <div>
                    <h2 class="card-title">"Distribución de retornos diarios (portfolio)"</h2>
                    <p class="card-desc">"Histograma de retornos simples día a día en la ventana cargada."</p>
                </div>
            </div>
            <div class="card-content">
                {explain_box("¿Cómo leer el histograma?", view! {
                    <p>
                        "Cada barra cuenta "
                        <strong>"cuántos días"</strong>
                        " el portfolio tuvo un retorno diario cerca del valor del eje (ej. +0.5% o −1%)."
                    </p>
                    <ul>
                        <li><strong>"Campana centrada en 0"</strong>": días normales, subas y bajas chicas."</li>
                        <li><strong>"Cola izquierda gruesa"</strong>": más días de pérdidas fuertes (riesgo de cola)."</li>
                        <li><strong>"Cola derecha"</strong>": días de ganancias grandes."</li>
                        <li>"Hover en cada columna (título) muestra el centro del bucket y la cantidad de días."</li>
                    </ul>
                })}
                <div class="hist-chart">
                    {buckets.iter().map(|b| {
                        let h = (b.count as f64 / max_c as f64 * 100.0).max(2.0);
                        let label = format!("{:.1}%", b.mid * 100.0);
                        let count = b.count;
                        let title = format!("{label}: {count} días");
                        view! {
                            <div class="hist-col" title=title>
                                <div class="hist-bar" style=format!("height:{h}%")></div>
                                <div class="hist-lbl mono">{label}</div>
                            </div>
                        }
                    }).collect_view()}
                </div>
            </div>
        </div>
    }.into_any()
}

// ── Settings ─────────────────────────────────────────────────────────────────

#[component]
pub fn SettingsPage(
    set_status: WriteSignal<Option<(bool, String)>>,
) -> impl IntoView {
    let (key, set_key) = signal(String::new());
    let (poll, set_poll) = signal(String::from("30"));
    let (configured, set_configured) = signal(false);
    let (masked, set_masked) = signal(String::new());

    Effect::new(move |_| {
        spawn_local(async move {
            if let Ok(s) = api::get_app_settings().await {
                set_configured.set(s.api_key_configured);
                set_masked.set(s.polygon_api_key);
                set_poll.set(s.poll_interval_secs.to_string());
            }
        });
    });

    let save = move |_| {
        let k = key.get();
        let secs: u64 = poll.get().parse().unwrap_or(30);
        spawn_local(async move {
            let key_ref = if k.trim().is_empty() {
                None
            } else {
                Some(k.as_str())
            };
            match api::save_app_settings(key_ref, Some(secs)).await {
                Ok(s) => {
                    set_configured.set(s.api_key_configured);
                    set_masked.set(s.polygon_api_key);
                    set_key.set(String::new());
                    set_status.set(Some((true, "Ajustes guardados".into())));
                }
                Err(e) => set_status.set(Some((false, e))),
            }
        });
    };

    view! {
        <header class="page-header">
            <div>
                <h1 class="page-title">"Ajustes"</h1>
                <p class="page-desc">
                    "Polygon.io API key para precios en vivo e histórico real. Sin key: seed + series sintéticas offline."
                </p>
            </div>
        </header>
        <div class="page-body">
            <div class="card" style="max-width:560px">
                <div class="card-header">
                    <div>
                        <h2 class="card-title">"Polygon.io"</h2>
                        <p class="card-desc">
                            {move || if configured.get() {
                                format!("Configurada · {}", masked.get())
                            } else {
                                "No configurada (modo demo)".into()
                            }}
                        </p>
                    </div>
                </div>
                <div class="card-content form-panel">
                    <div class="field">
                        <label class="label">"API Key"</label>
                        <input class="input" type="password" placeholder="pegá tu key de polygon.io"
                            prop:value=move || key.get()
                            on:input=move |ev| set_key.set(event_target_value(&ev)) />
                    </div>
                    <div class="field">
                        <label class="label">"Poll interval (s) — live REST"</label>
                        <input class="input" type="number" prop:value=move || poll.get()
                            on:input=move |ev| set_poll.set(event_target_value(&ev)) />
                    </div>
                    <button class="btn btn-primary" on:click=save>"Guardar"</button>
                    <p class="muted" style="font-size:0.8rem;margin-top:0.5rem">
                        "También podés exportar POLYGON_API_KEY en el entorno. Docs: https://polygon.io/docs"
                    </p>
                </div>
            </div>
        </div>
    }
}
