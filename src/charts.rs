//! Interactive SVG multi-series chart with crosshair + tooltip.

use crate::api::{self, ChartSeries, SeriesPoint};
use leptos::ev;
use leptos::prelude::*;
use leptos::wasm_bindgen::JsCast;
use leptos::web_sys;

#[derive(Clone, Debug)]
struct HoverState {
    x: f64,
    t: i64,
    values: Vec<(String, String, f64)>, // label, color, value
}

/// Interactive multi-line chart (mousemove crosshair + tooltip).
#[component]
pub fn InteractiveLineChart(
    series: Vec<ChartSeries>,
    #[prop(default = 920.0)] width: f64,
    #[prop(default = 400.0)] height: f64,
    #[prop(default = "Valor".to_string())] y_label: String,
    #[prop(default = false)] as_percent: bool,
    #[prop(default = false)] show_zero_line: bool,
) -> impl IntoView {
    // Empty / single-point series: avoid NaN layouts
    let series: Vec<ChartSeries> = series
        .into_iter()
        .filter(|s| s.points.len() >= 2)
        .collect();
    if series.is_empty() {
        return view! {
            <div class="alert alert-info">
                "No hay suficientes puntos para graficar esta serie (probá cargar más días de historia)."
            </div>
        }
        .into_any();
    }

    let layout = api::MultiChartLayout::from_series(&series, width, height);
    let (hover, set_hover) = signal(Option::<HoverState>::None);

    let plot_left = layout.pad_left;
    let plot_top = layout.pad_top;
    let plot_w = width - layout.pad_left - layout.pad_right;
    let plot_h = height - layout.pad_top - layout.pad_bottom;

    let series_store = series.clone();
    let layout_for_move = layout.clone();
    let layout_for_hover = layout.clone();

    let on_move = move |ev: ev::MouseEvent| {
        // offset_* is relative to the SVG target (works without web_sys Element features)
        let mx = ev.offset_x() as f64;
        let my = ev.offset_y() as f64;
        // Approximate scale: assume SVG is stretched to container width
        // Prefer client geometry when available via target as HtmlElement
        let (vx, vy) = if let Some(target) = ev.current_target() {
            if let Ok(el) = target.dyn_into::<web_sys::HtmlElement>() {
                let w = el.client_width() as f64;
                let h = el.client_height() as f64;
                let sx = width / w.max(1.0);
                let sy = height / h.max(1.0);
                (mx * sx, my * sy)
            } else {
                (mx, my)
            }
        } else {
            (mx, my)
        };
        if vx < plot_left || vx > plot_left + plot_w || vy < plot_top || vy > plot_top + plot_h {
            set_hover.set(None);
            return;
        }
        // Invert map_x: t from x
        let inner = plot_w;
        let frac = ((vx - plot_left) / inner).clamp(0.0, 1.0);
        let t_span = (layout_for_move.max_t - layout_for_move.min_t).max(1) as f64;
        let t_approx = layout_for_move.min_t as f64 + frac * t_span;

        // Nearest timestamp from first non-empty series grid
        let mut best_t = layout_for_move.min_t;
        let mut best_dist = f64::MAX;
        for s in &series_store {
            for p in &s.points {
                let d = (p.t as f64 - t_approx).abs();
                if d < best_dist {
                    best_dist = d;
                    best_t = p.t;
                }
            }
        }

        let mut values = Vec::new();
        for s in &series_store {
            if let Some(v) = nearest_value(&s.points, best_t) {
                values.push((s.label.clone(), s.color.clone(), v));
            }
        }
        let x = layout_for_move.map_x(best_t);
        set_hover.set(Some(HoverState {
            x,
            t: best_t,
            values,
        }));
    };

    let on_leave = move |_| set_hover.set(None);

    let y_ticks = layout.y_ticks();
    let x_ticks = layout.x_ticks();
    let series_draw = series.clone();

    view! {
        <div class="interactive-chart">
            <svg
                class="chart-svg-lg interactive"
                viewBox=format!("0 0 {width} {height}")
                preserveAspectRatio="xMidYMid meet"
                on:mousemove=on_move
                on:mouseleave=on_leave
            >
                <rect x=plot_left y=plot_top width=plot_w height=plot_h class="chart-plot-bg" />
                {y_ticks.iter().map(|v| {
                    let y = layout.map_y(*v);
                    let label = if as_percent {
                        format!("{:.0}%", v * 100.0)
                    } else if v.abs() >= 1000.0 {
                        format!("{:.1}k", v / 1000.0)
                    } else {
                        format!("{v:.2}")
                    };
                    let x2 = plot_left + plot_w;
                    view! {
                        <g>
                            <line x1=plot_left y1=y x2=x2 y2=y class="chart-grid" />
                            <text x={plot_left - 8.0} y={y + 4.0} class="chart-axis-label" text-anchor="end">{label}</text>
                        </g>
                    }
                }).collect_view()}
                {x_ticks.iter().enumerate().map(|(i, t)| {
                    let x = layout.map_x(*t);
                    let label = api::format_chart_date(*t);
                    let anchor = if i == 0 { "start" } else if i + 1 == x_ticks.len() { "end" } else { "middle" };
                    let y2 = plot_top + plot_h;
                    view! {
                        <g>
                            <line x1=x y1=plot_top x2=x y2=y2 class="chart-grid-v" />
                            <text x=x y={height - 12.0} class="chart-axis-label" text-anchor=anchor>{label}</text>
                        </g>
                    }
                }).collect_view()}
                <text
                    class="chart-axis-title"
                    transform=format!("translate(14 {}, rotate(-90))", plot_top + plot_h / 2.0)
                    text-anchor="middle"
                >{y_label.clone()}</text>

                {if show_zero_line {
                    let y0 = layout.map_y(0.0);
                    let x2 = plot_left + plot_w;
                    view! {
                        <line x1=plot_left y1=y0 x2=x2 y2=y0 class="chart-baseline" />
                    }.into_any()
                } else {
                    view! { <g></g> }.into_any()
                }}

                {series_draw.iter().map(|s| {
                    let poly = layout.polyline(&s.points);
                    let stroke_w = if s.emphasis { 3.0 } else { 1.75 };
                    let color = s.color.clone();
                    view! {
                        <polyline
                            fill="none"
                            stroke=color
                            stroke-width=stroke_w
                            stroke-linejoin="round"
                            stroke-linecap="round"
                            points=poly
                            class=if s.emphasis { "chart-line-em" } else { "chart-line-n" }
                        />
                    }
                }).collect_view()}

                // Crosshair
                {move || hover.get().map(|h| {
                    let x = h.x;
                    let y2 = plot_top + plot_h;
                    view! {
                        <g class="crosshair">
                            <line x1=x y1=plot_top x2=x y2=y2 class="crosshair-line" />
                            {h.values.iter().filter_map(|(lab, col, val)| {
                                // find y for this value
                                let y = layout_for_hover.map_y(*val);
                                let _ = lab;
                                Some(view! {
                                    <circle cx=x cy=y r="4" fill=col.clone() class="crosshair-dot" />
                                })
                            }).collect_view()}
                        </g>
                    }
                })}
            </svg>

            <Show when=move || hover.get().is_some()>
                {move || hover.get().map(|h| {
                    let date = api::format_chart_date(h.t);
                    view! {
                        <div class="chart-tooltip">
                            <div class="tooltip-date mono">{date}</div>
                            {h.values.iter().map(|(lab, col, val)| {
                                let txt = if as_percent {
                                    format!("{:.2}%", val * 100.0)
                                } else {
                                    format!("{val:.4}")
                                };
                                view! {
                                    <div class="tooltip-row">
                                        <span class="legend-swatch" style=format!("background:{col}")></span>
                                        <span class="tooltip-name">{lab.clone()}</span>
                                        <span class="mono tooltip-val">{txt}</span>
                                    </div>
                                }
                            }).collect_view()}
                        </div>
                    }
                })}
            </Show>

            <div class="chart-legend">
                {series.iter().map(|s| {
                    view! {
                        <div class=if s.emphasis { "legend-item legend-em" } else { "legend-item" }>
                            <span class="legend-swatch" style=format!("background:{}", s.color)></span>
                            <span class="legend-name">{s.label.clone()}</span>
                        </div>
                    }
                }).collect_view()}
            </div>
            <p class="muted" style="font-size:0.72rem;margin:0.35rem 0 0">
                "Pasá el mouse sobre el gráfico para ver valores en cada fecha."
            </p>
        </div>
    }
    .into_any()
}

fn nearest_value(points: &[SeriesPoint], t: i64) -> Option<f64> {
    if points.is_empty() {
        return None;
    }
    // Prefer exact, else closest
    let mut best = &points[0];
    let mut best_d = (best.t - t).abs();
    for p in points {
        let d = (p.t - t).abs();
        if d < best_d {
            best_d = d;
            best = p;
        }
    }
    Some(best.value)
}
