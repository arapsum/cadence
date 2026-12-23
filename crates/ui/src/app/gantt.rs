mod planning;

use std::collections::HashMap;

use cadence_core::planning::tasks::{BaselineEntry, ScheduleItemId};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _, StyledExt as _,
    button::{Button, ButtonVariants as _},
    scroll::ScrollableElement as _,
    tooltip::Tooltip,
};
use gpui_kit::{AnyElement, Context, IntoElement, Role, Window, div, prelude::*, px, relative};
use jiff::civil::{Date, Time, Weekday};

use crate::domain::{CategoryColor, ClockFormat, EventOccurrence, format_time};

use super::{
    presentation::{SurfaceSnapshot, dates_in_range, local_date_time},
    state::CadenceView,
    style::category_palette,
};

const HEADER_HEIGHT: f32 = 42.0;
const ROW_HEIGHT: f32 = 46.0;
const COMPACT_LABEL_WIDTH: f32 = 158.0;
const HOURS_PER_DAY: u16 = 24;
const SECONDS_PER_DAY: f64 = 86_400.0;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) enum GanttScale {
    Day,
    #[default]
    Week,
}

struct TimeAxis {
    dates: Vec<Date>,
    days: f32,
}

impl TimeAxis {
    fn new(dates: Vec<Date>) -> Self {
        let days = u16::try_from(dates.len()).expect("Gantt date count fits in u16");
        Self {
            dates,
            days: f32::from(days.max(1)),
        }
    }

    fn position(&self, date: Date, time: Time) -> Option<f32> {
        let index = self.dates.iter().position(|&candidate| candidate == date)?;
        let day = f32::from(u16::try_from(index).ok()?);
        Some((day + day_fraction(time)) / self.days)
    }

    fn bar(&self, date: Date, start: Time, end: Time) -> Option<BarSpan> {
        Some(BarSpan {
            left: self.position(date, start)?,
            width: (day_fraction(end) - day_fraction(start)) / self.days,
        })
    }
}

#[derive(Clone, Copy)]
struct BarSpan {
    left: f32,
    width: f32,
}

#[allow(clippy::cast_possible_truncation)]
fn day_fraction(time: Time) -> f32 {
    let hours = f64::from(time.hour());
    let minutes = f64::from(time.minute());
    let seconds = f64::from(time.second()) + f64::from(time.subsec_nanosecond()) / 1_000_000_000.0;
    (hours.mul_add(3_600.0, minutes.mul_add(60.0, seconds)) / SECONDS_PER_DAY) as f32
}

pub(super) fn render(
    view: &CadenceView,
    window: &Window,
    cx: &Context<'_, CadenceView>,
) -> AnyElement {
    let Some(snapshot) = view.planning_surface() else {
        return div().into_any_element();
    };
    let scale = view.gantt_scale;
    let axis = TimeAxis::new(dates_in_range(snapshot.range));
    let today = local_date_time(view.now, &view.settings);
    let now = axis.position(today.0, today.1);
    let label_width = if window.viewport_size().width.as_f32() < 820.0 {
        COMPACT_LABEL_WIDTH
    } else {
        208.0
    };
    let plan = planning::ChartPlan::new(view, snapshot.range);
    let (rows, timeline_positions) = render_rows(view, snapshot, &axis, &plan, label_width, cx);
    let empty = rows.is_empty();
    let scroll_id = format!("gantt-scroll-{scale:?}-{}", snapshot.range.start());

    div()
        .id("gantt-surface")
        .debug_selector(|| "gantt-surface".into())
        .v_flex()
        .flex_1()
        .min_h_0()
        .child(planning::render_controls(view, plan.baseline, cx))
        .child(render_header(view, &axis, today.0, now, label_width, cx))
        .child(
            div()
                .relative()
                .v_flex()
                .flex_1()
                .min_h_0()
                .overflow_hidden()
                .child(render_grid(&axis, scale, today.0, now, label_width, cx))
                .when(empty, |this| this.child(render_empty(view, cx)))
                .when(!empty, |this| {
                    this.child(
                        div()
                            .v_flex()
                            .relative()
                            .flex_1()
                            .min_h_0()
                            .child(planning::render_links(
                                view,
                                &timeline_positions,
                                &plan,
                                label_width,
                                cx,
                            ))
                            .children(rows)
                            .overflow_y_scrollbar()
                            .id(scroll_id),
                    )
                }),
        )
        .into_any_element()
}

type TimelinePositions = HashMap<crate::domain::EventId, (u16, BarSpan)>;

fn render_rows(
    view: &CadenceView,
    snapshot: &SurfaceSnapshot,
    axis: &TimeAxis,
    plan: &planning::ChartPlan<'_>,
    label_width: f32,
    cx: &Context<'_, CadenceView>,
) -> (Vec<AnyElement>, TimelinePositions) {
    let mut timeline_positions = HashMap::new();
    let mut rows = Vec::new();
    for (index, event) in snapshot.events.iter().enumerate() {
        let id = ScheduleItemId::Occurrence(event.id());
        let Some(bar) = axis.bar(event.date(), event.start_time(), event.end_time()) else {
            continue;
        };
        if let Some(id) = planning::task_identity(id)
            && let Ok(row) = u16::try_from(rows.len())
        {
            timeline_positions.insert(id, (row, bar));
        }
        let previous = plan.previous(id);
        let comparison = RowComparison {
            previous,
            baseline_bar: previous
                .and_then(|entry| planning::entry_bar(axis, entry, snapshot.range)),
            warning: plan.warning(id),
            historical: false,
        };
        rows.push(render_event_row(
            view,
            event,
            index,
            bar,
            label_width,
            comparison,
            cx,
        ));
    }
    for entry in &plan.current {
        if matches!(entry.id, ScheduleItemId::Occurrence(_)) {
            continue;
        }
        let Some(bar) = planning::entry_bar(axis, entry, snapshot.range) else {
            continue;
        };
        if let Some(id) = planning::task_identity(entry.id)
            && let Ok(row) = u16::try_from(rows.len())
        {
            timeline_positions.insert(id, (row, bar));
        }
        let previous = plan.previous(entry.id);
        rows.push(planning::render_plan_row(
            view,
            entry,
            bar,
            RowComparison {
                previous,
                baseline_bar: previous
                    .and_then(|old| planning::entry_bar(axis, old, snapshot.range)),
                warning: plan.warning(entry.id),
                historical: false,
            },
            label_width,
            cx,
        ));
    }
    for entry in plan.historical_rows(view, snapshot.range) {
        if let Some(bar) = planning::entry_bar(axis, entry, snapshot.range) {
            rows.push(planning::render_plan_row(
                view,
                entry,
                bar,
                RowComparison {
                    previous: None,
                    baseline_bar: None,
                    warning: None,
                    historical: true,
                },
                label_width,
                cx,
            ));
        }
    }
    (rows, timeline_positions)
}

fn render_header(
    view: &CadenceView,
    axis: &TimeAxis,
    today: Date,
    now: Option<f32>,
    label_width: f32,
    cx: &Context<'_, CadenceView>,
) -> impl IntoElement {
    let columns = match view.gantt_scale {
        GanttScale::Day => render_hour_headers(view.settings.clock_format(), cx),
        GanttScale::Week => axis
            .dates
            .iter()
            .map(|&date| render_day_header(view, date, today, cx))
            .collect(),
    };

    div()
        .flex()
        .h(px(HEADER_HEIGHT))
        .flex_shrink_0()
        .bg(cx.theme().secondary.opacity(0.4))
        .border_b_1()
        .border_color(cx.theme().border)
        .child(
            div()
                .flex()
                .items_center()
                .flex_shrink_0()
                .w(px(label_width))
                .px_3()
                .text_xs()
                .font_semibold()
                .text_color(cx.theme().muted_foreground)
                .child("Events"),
        )
        .child(
            div()
                .relative()
                .flex()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .children(columns)
                .when_some(now, |this, position| {
                    this.child(
                        timeline_line(position, cx.theme().danger)
                            .top_auto()
                            .h(px(6.0))
                            .w(px(2.0)),
                    )
                }),
        )
}

fn render_day_header(
    view: &CadenceView,
    date: Date,
    today: Date,
    cx: &Context<'_, CadenceView>,
) -> AnyElement {
    let selected = date == view.state.selected_date();
    let label = date.strftime("%a %-d").to_string();
    let accessible_label = format!("Open day plan for {}", date.strftime("%A, %B %-d"));

    Button::new(format!("gantt-day-{date}"))
        .debug_selector(|| "gantt-day-header".into())
        .ghost()
        .small()
        .disabled(!view.is_interactive())
        .h_full()
        .flex_1()
        .min_w_0()
        .px_0()
        .rounded_none()
        .border_l_1()
        .border_color(cx.theme().border.opacity(0.65))
        .when(date == today, |this| this.text_color(cx.theme().primary))
        .when(selected, |this| this.bg(cx.theme().primary.opacity(0.1)))
        .accessibility_label(accessible_label)
        .label(label)
        .on_click(cx.listener(move |view, _, window, cx| view.open_day_plan(date, window, cx)))
        .into_any_element()
}

fn render_hour_headers(clock: ClockFormat, cx: &Context<'_, CadenceView>) -> Vec<AnyElement> {
    (0..24)
        .step_by(3)
        .map(|hour| {
            let text = format_time(Time::constant(hour, 0, 0, 0), clock);
            let text = if clock == ClockFormat::TwelveHour {
                text.trim_start_matches('0').replace(":00", "")
            } else {
                text
            };
            div()
                .flex()
                .flex_1()
                .min_w_0()
                .items_center()
                .border_l_1()
                .border_color(cx.theme().border.opacity(0.65))
                .pl_1()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(div().truncate().child(text))
                .into_any_element()
        })
        .collect()
}

fn render_grid(
    axis: &TimeAxis,
    scale: GanttScale,
    today: Date,
    now: Option<f32>,
    label_width: f32,
    cx: &Context<'_, CadenceView>,
) -> impl IntoElement {
    let border = cx.theme().border;
    let columns = axis.dates.iter().map(|&date| {
        let weekend = matches!(date.weekday(), Weekday::Saturday | Weekday::Sunday);
        div()
            .flex_1()
            .border_l_1()
            .border_color(border.opacity(0.65))
            .when(weekend, |this| this.bg(cx.theme().muted.opacity(0.2)))
            .when(date == today, |this| {
                this.bg(cx.theme().primary.opacity(0.045))
            })
    });
    let day_ticks = (1..HOURS_PER_DAY).map(|hour| {
        let strength = if hour % 3 == 0 { 0.64 } else { 0.25 };
        timeline_line(
            f32::from(hour) / f32::from(HOURS_PER_DAY),
            border.opacity(strength),
        )
    });
    let midday_ticks = axis.dates.iter().filter_map(|&date| {
        axis.position(date, Time::constant(12, 0, 0, 0))
            .map(|position| timeline_line(position, border.opacity(0.25)))
    });

    div()
        .absolute()
        .top_0()
        .bottom_0()
        .left(px(label_width))
        .right_0()
        .flex()
        .overflow_hidden()
        .children(columns)
        .when(scale == GanttScale::Day, |this| this.children(day_ticks))
        .when(scale == GanttScale::Week, |this| {
            this.children(midday_ticks)
        })
        .when_some(now, |this, position| {
            this.child(timeline_line(position, cx.theme().danger.opacity(0.8)))
        })
}

fn timeline_line(position: f32, color: gpui_kit::Hsla) -> gpui_kit::Div {
    div()
        .absolute()
        .top_0()
        .bottom_0()
        .left(relative(position))
        .w(px(1.0))
        .bg(color)
}

#[derive(Clone, Copy)]
struct RowComparison<'a> {
    previous: Option<&'a BaselineEntry>,
    baseline_bar: Option<BarSpan>,
    warning: Option<&'a str>,
    historical: bool,
}

fn render_event_row(
    view: &CadenceView,
    event: &EventOccurrence,
    index: usize,
    bar: BarSpan,
    label_width: f32,
    comparison: RowComparison<'_>,
    cx: &Context<'_, CadenceView>,
) -> AnyElement {
    let id = event.id();
    let date = event.date();
    let title = event.title().to_owned();
    let clock = view.settings.clock_format();
    let time = format!(
        "{} – {}",
        format_time(event.start_time(), clock),
        format_time(event.end_time(), clock)
    );
    let category = view.snapshot.as_ref().and_then(|snapshot| {
        snapshot
            .categories
            .iter()
            .find(|category| category.id() == event.category_id())
    });
    let color = category.map_or(CategoryColor::Blue, crate::domain::Category::color_token);
    let category_name = category.map_or("Uncategorized", crate::domain::Category::name);
    let palette = category_palette(color, cx.theme());
    let selected = view.state.selected_event() == Some(id);
    let recurring = if id.recurring().is_some() {
        ", recurring"
    } else {
        ""
    };
    let mut tooltip = format!(
        "{title}\n{category_name} · {} · {time}{recurring}",
        date.strftime("%a, %b %-d")
    );
    if let Some(previous) = comparison.previous {
        tooltip.push('\n');
        tooltip.push_str(&planning::format_baseline_tooltip(previous, event));
    }
    if let Some(warning) = comparison.warning {
        tooltip.push('\n');
        tooltip.push_str(warning);
    }
    let mut accessible_label = format!(
        "{title}, {category_name}, {}, {time}{recurring}",
        date.strftime("%A, %B %-d")
    );
    let color = comparison.warning.map_or(palette.indicator, |warning| {
        accessible_label.push_str(", ");
        accessible_label.push_str(warning);
        cx.theme().warning
    });
    let mut subtitle = match view.gantt_scale {
        GanttScale::Week if label_width > COMPACT_LABEL_WIDTH => {
            format!("{} · {time}", date.strftime("%a"))
        }
        _ => time,
    };
    if comparison.warning.is_some() {
        subtitle.insert_str(0, "⚠ ");
    }

    div()
        .id(format!("gantt-event-{id:?}"))
        .debug_selector(move || format!("gantt-event-row-{index}"))
        .role(Role::Button)
        .aria_label(accessible_label)
        .aria_selected(selected)
        .tab_index(0)
        .flex()
        .h(px(ROW_HEIGHT))
        .flex_shrink_0()
        .cursor_pointer()
        .border_b_1()
        .border_color(cx.theme().border.opacity(0.5))
        .when(selected, |this| this.bg(cx.theme().primary.opacity(0.1)))
        .hover(|this| this.bg(cx.theme().primary.opacity(0.06)))
        .focus(|this| this.bg(cx.theme().primary.opacity(0.12)))
        .tooltip(move |window, app| Tooltip::new(tooltip.clone()).build(window, app))
        .on_click(
            cx.listener(move |this, event: &gpui_kit::ClickEvent, window, cx| {
                if event.standard_click() {
                    this.inspect_event(id, date, window, cx);
                }
            }),
        )
        .on_key_down(
            cx.listener(move |this, event: &gpui_kit::KeyDownEvent, window, cx| {
                match event.keystroke.key.as_str() {
                    "enter" | "return" | "space" => {
                        cx.stop_propagation();
                        this.inspect_event(id, date, window, cx);
                    }
                    "up" => {
                        cx.stop_propagation();
                        window.focus_prev(cx);
                    }
                    "down" => {
                        cx.stop_propagation();
                        window.focus_next(cx);
                    }
                    _ => {}
                }
            }),
        )
        .child(render_event_label(title, subtitle, label_width, color, cx))
        .child(render_bar(bar, comparison.baseline_bar, color, cx))
        .into_any_element()
}

fn render_event_label(
    title: String,
    subtitle: String,
    width: f32,
    color: gpui_kit::Hsla,
    cx: &Context<'_, CadenceView>,
) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .flex_shrink_0()
        .w(px(width))
        .gap_1()
        .px_2()
        .child(div().size(px(6.0)).flex_shrink_0().rounded_full().bg(color))
        .child(
            div()
                .v_flex()
                .min_w_0()
                .child(div().text_sm().font_medium().truncate().child(title))
                .child(
                    div()
                        .text_xs()
                        .truncate()
                        .text_color(cx.theme().muted_foreground)
                        .child(subtitle),
                ),
        )
}

fn render_bar(
    bar: BarSpan,
    baseline: Option<BarSpan>,
    color: gpui_kit::Hsla,
    cx: &Context<'_, CadenceView>,
) -> impl IntoElement {
    div()
        .relative()
        .flex_1()
        .min_w_0()
        .overflow_hidden()
        .child(planning::render_mark(bar, false, color, 16.0))
        .when_some(baseline, |this, bar| {
            this.child(planning::render_mark(
                bar,
                false,
                cx.theme().muted_foreground,
                32.0,
            ))
        })
}

fn render_empty(view: &CadenceView, cx: &Context<'_, CadenceView>) -> impl IntoElement {
    let date = view.state.selected_date();
    div()
        .flex_1()
        .v_flex()
        .items_center()
        .justify_center()
        .gap_2()
        .child(
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child("No events to show"),
        )
        .child(
            Button::new("gantt-create-event")
                .debug_selector(|| "gantt-create-event".into())
                .outline()
                .small()
                .disabled(!view.is_calendar_editable())
                .label("New event")
                .on_click(
                    cx.listener(move |view, _, window, cx| view.new_event_on(date, window, cx)),
                ),
        )
}

#[cfg(test)]
mod tests {
    use super::{Date, Time, TimeAxis};

    #[test]
    fn a_day_bar_positions_and_sizes_events_proportionally() {
        let date = Date::constant(2026, 12, 23);
        let axis = TimeAxis::new(vec![date]);
        let bar = axis
            .bar(date, Time::constant(6, 0, 0, 0), Time::constant(9, 0, 0, 0))
            .unwrap();

        assert!((bar.left - 0.25).abs() < f32::EPSILON);
        assert!((bar.width - 0.125).abs() < f32::EPSILON);
    }

    #[test]
    fn week_bars_follow_display_dates_and_keep_their_duration_scale() {
        let start = Date::constant(2026, 12, 28);
        let last = Date::constant(2027, 1, 3);
        let axis = TimeAxis::new(start.series(jiff::Span::new().days(1)).take(7).collect());
        let start_time = Time::constant(12, 0, 0, 0);
        let end_time = Time::constant(18, 0, 0, 0);
        let bar = axis.bar(last, start_time, end_time).unwrap();

        assert!((bar.left - 6.5 / 7.0).abs() < f32::EPSILON);
        assert!((bar.width - 0.25 / 7.0).abs() < f32::EPSILON);
        assert!(
            axis.bar(last.tomorrow().unwrap(), start_time, end_time)
                .is_none()
        );
    }
}
