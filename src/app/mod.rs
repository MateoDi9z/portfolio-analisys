mod views;

use crate::api::{self, Portfolio};
use leptos::task::spawn_local;
use leptos::{ev, prelude::*};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Portfolios,
    Markets,
    Charts,
    Analysis,
    Simulate,
    Migrate,
    Settings,
}

#[component]
pub fn App() -> impl IntoView {
    let (page, set_page) = signal(Page::Portfolios);
    let (portfolios, set_portfolios) = signal(Vec::<Portfolio>::new());
    let (selected_id, set_selected_id) = signal(Option::<String>::None);
    let (status, set_status) = signal(Option::<(bool, String)>::None);
    let (loading, set_loading) = signal(true);

    // Load portfolios (seed demo if empty) on mount.
    Effect::new(move |_| {
        spawn_local(async move {
            set_loading.set(true);
            match api::seed_demo_if_empty().await {
                Ok(list) => {
                    if selected_id.get_untracked().is_none() {
                        if let Some(first) = list.first() {
                            set_selected_id.set(Some(first.id.clone()));
                        }
                    }
                    set_portfolios.set(list);
                    set_status.set(None);
                }
                Err(e) => {
                    // Fallback: try plain list (e.g. if seed fails)
                    match api::list_portfolios().await {
                        Ok(list) => {
                            set_portfolios.set(list);
                            set_status.set(None);
                        }
                        Err(_) => {
                            set_status.set(Some((
                                false,
                                format!(
                                    "No se pudo conectar con el backend Tauri: {e}. \
                                     Abrí la app con `cargo tauri dev`."
                                ),
                            )));
                        }
                    }
                }
            }
            set_loading.set(false);
        });
    });

    let refresh = move || {
        spawn_local(async move {
            match api::list_portfolios().await {
                Ok(list) => {
                    set_portfolios.set(list);
                }
                Err(e) => set_status.set(Some((false, e))),
            }
        });
    };

    let selected_portfolio = move || {
        let id = selected_id.get()?;
        portfolios.get().into_iter().find(|p| p.id == id)
    };

    view! {
        <div class="app-shell">
            <aside class="sidebar">
                <div class="brand">
                    <div class="brand-mark" title="Quantfolio">"Qf"</div>
                    <div class="brand-text">
                        <span class="brand-title">"Quantfolio"</span>
                        <span class="brand-sub">"Portfolio Manager"</span>
                    </div>
                </div>
                <nav class="nav">
                    <button
                        class=move || nav_class(page.get(), Page::Portfolios)
                        on:click=move |_| set_page.set(Page::Portfolios)
                    >
                        <span class="nav-icon">"◈"</span>
                        "Portfolios"
                    </button>
                    <button
                        class=move || nav_class(page.get(), Page::Markets)
                        on:click=move |_| set_page.set(Page::Markets)
                    >
                        <span class="nav-icon">"◎"</span>
                        "Mercados"
                    </button>
                    <button
                        class=move || nav_class(page.get(), Page::Charts)
                        on:click=move |_| set_page.set(Page::Charts)
                    >
                        <span class="nav-icon">"▃"</span>
                        "Gráficos"
                    </button>
                    <button
                        class=move || nav_class(page.get(), Page::Analysis)
                        on:click=move |_| set_page.set(Page::Analysis)
                    >
                        <span class="nav-icon">"▣"</span>
                        "Exposure"
                    </button>
                    <button
                        class=move || nav_class(page.get(), Page::Simulate)
                        on:click=move |_| set_page.set(Page::Simulate)
                    >
                        <span class="nav-icon">"↗"</span>
                        "Simulación"
                    </button>
                    <button
                        class=move || nav_class(page.get(), Page::Migrate)
                        on:click=move |_| set_page.set(Page::Migrate)
                    >
                        <span class="nav-icon">"⇄"</span>
                        "Migración"
                    </button>
                    <button
                        class=move || nav_class(page.get(), Page::Settings)
                        on:click=move |_| set_page.set(Page::Settings)
                    >
                        <span class="nav-icon">"⚙"</span>
                        "Ajustes"
                    </button>
                </nav>
                <div class="sidebar-footer">
                    "Local · macOS · Quant"
                    <br/>
                    <span class="mono">"com.dzmateozd.portfolio-manager"</span>
                </div>
            </aside>

            <main class="main">
                <Show when=move || status.get().is_some()>
                    {move || {
                        status.get().map(|(ok, msg)| {
                            let cls = if ok { "alert alert-success" } else { "alert alert-error" };
                            view! { <div class="page-body" style="padding-bottom:0"><div class=cls>{msg}</div></div> }
                        })
                    }}
                </Show>

                <Show when=move || loading.get()>
                    <div class="page-body">
                        <div class="alert alert-info">"Cargando portfolios…"</div>
                    </div>
                </Show>

                <Show when=move || !loading.get()>
                    {move || match page.get() {
                        Page::Portfolios => view! {
                            <views::PortfoliosPage
                                portfolios=portfolios
                                set_portfolios=set_portfolios
                                selected_id=selected_id
                                set_selected_id=set_selected_id
                                set_status=set_status
                                on_refresh=Callback::new(move |_| refresh())
                            />
                        }.into_any(),
                        Page::Markets => view! {
                            <views::MarketsPage
                                portfolios=portfolios
                                set_portfolios=set_portfolios
                                selected_id=selected_id
                                set_status=set_status
                            />
                        }.into_any(),
                        Page::Charts => view! {
                            <views::ChartsPage
                                portfolios=portfolios
                                selected_id=selected_id
                                set_selected_id=set_selected_id
                                set_status=set_status
                            />
                        }.into_any(),
                        Page::Analysis => view! {
                            <views::AnalysisPage
                                portfolios=portfolios
                                selected_id=selected_id
                                set_selected_id=set_selected_id
                                set_status=set_status
                            />
                        }.into_any(),
                        Page::Simulate => view! {
                            <views::SimulatePage
                                portfolios=portfolios
                                selected_id=selected_id
                                set_selected_id=set_selected_id
                                set_status=set_status
                            />
                        }.into_any(),
                        Page::Migrate => view! {
                            <views::MigratePage
                                portfolios=portfolios
                                set_portfolios=set_portfolios
                                selected_id=selected_id
                                set_status=set_status
                            />
                        }.into_any(),
                        Page::Settings => view! {
                            <views::SettingsPage set_status=set_status />
                        }.into_any(),
                    }}
                </Show>

                // Keep selected portfolio readable for child diagnostics
                <Show when=move || selected_portfolio().is_some() && false>
                    <span/>
                </Show>
            </main>
        </div>
    }
}

fn nav_class(current: Page, target: Page) -> &'static str {
    if current == target {
        "nav-item active"
    } else {
        "nav-item"
    }
}

// Silence unused import in some builds
#[allow(dead_code)]
fn _ev_marker(_: ev::MouseEvent) {}
