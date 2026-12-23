use std::collections::BTreeMap;

use gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, Sizable as _, StyledExt as _, scroll::ScrollableElement as _,
    tooltip::Tooltip,
};
use gpui_kit::{
    AnyElement, App, ClickEvent, Context, Div, FocusHandle, IntoElement, KeyDownEvent, Modifiers,
    Role, ScrollHandle, Stateful, StatefulInteractiveElement as _, Window, div, prelude::*, px,
};
use jiff::{Span, civil::Date};

use crate::domain::{CategoryColor, DateRange, EventOccurrence, OccurrenceId, format_time};

use super::{
    presentation::{dates_in_range, day_index, local_date_time},
    spans::SpanLayout,
    state::CadenceView,
    style::category_palette,
};

const DAYS_PER_WEEK: usize = 7;
const WEEKDAY_HEADER_HEIGHT: f32 = 28.0;

#[derive(Default)]
pub(super) struct MonthFocus {
    days: BTreeMap<Date, FocusHandle>,
    selected_date: Option<Date>,
    tab_date: Option<Date>,
    scroll: ScrollHandle,
}

impl MonthFocus {
    pub(super) fn focus_date(&mut self, date: Date, window: &mut Window, cx: &mut App) {
        self.tab_date = Some(date);
        self.days
            .entry(date)
            .or_insert_with(|| cx.focus_handle())
            .focus(window, cx);
    }

    fn sync(&mut self, range: DateRange, dates: &[Date], selected: Date, cx: &App) {
        self.days.retain(|date, _| range.contains(*date));
        for &date in dates {
            self.days.entry(date).or_insert_with(|| cx.focus_handle());
        }
        if self.selected_date != Some(selected)
            || !self.tab_date.is_some_and(|date| range.contains(date))
        {
            self.selected_date = Some(selected);
            self.tab_date = Some(selected);
            if let Some(index) = day_index(range, selected) {
                self.scroll.scroll_to_item(index / DAYS_PER_WEEK);
            }
        }
    }

    fn move_to(&mut self, range: DateRange, date: Date, window: &mut Window, cx: &mut App) -> bool {
        let Some(index) = day_index(range, date) else {
            return false;
        };
        self.scroll.scroll_to_item(index / DAYS_PER_WEEK);
        self.focus_date(date, window, cx);
        true
    }
}

#[derive(Clone, Copy)]
struct MonthMetrics {
    compact: bool,
    show_inline_time: bool,
    event_limit: usize,
}

impl MonthMetrics {
    fn new(viewport_width: f32, viewport_height: f32, weeks: usize) -> Self {
        // Budget for the title bar, panel heading, weekday strip, and workspace padding.
        let available_height = viewport_height - 154.0;
        let row_height = available_height / f32::from(u8::try_from(weeks).unwrap_or(6));
        let event_limit = if row_height >= 124.0 {
            3
        } else if row_height >= 94.0 {
            2
        } else {
            1
        };
        Self {
            compact: row_height < 94.0,
            show_inline_time: viewport_width >= 1_010.0,
            event_limit,
        }
    }

    fn minimum_row_height(self) -> f32 {
        let event_rows = f32::from(u8::try_from(self.event_limit).unwrap_or(3));
        let vertical_padding = if self.compact { 2.0 } else { 8.0 };
        let fixed_height = vertical_padding + self.header_height() + self.overflow_height();
        // Each event is followed by a 2px gap, plus the header gap and border.
        event_rows.mul_add(self.event_height() + 2.0, fixed_height + 3.0)
    }

    const fn header_height(self) -> f32 {
        if self.compact { 18.0 } else { 24.0 }
    }

    const fn event_height(self) -> f32 {
        if self.compact { 15.0 } else { 22.0 }
    }

    const fn overflow_height(self) -> f32 {
        if self.compact { 14.0 } else { 18.0 }
    }
}

pub(super) fn render(
    view: &mut CadenceView,
    window: &Window,
    cx: &Context<'_, CadenceView>,
) -> AnyElement {
    let Some(range) = view.planning_surface().map(|snapshot| snapshot.range) else {
        return div().into_any_element();
    };
    let dates = dates_in_range(range);
    let Some(first_week) = dates.get(..DAYS_PER_WEEK) else {
        return div().into_any_element();
    };
    let selected = view.state.selected_date();
    view.month_focus.sync(range, &dates, selected, cx);
    let Some(snapshot) = view.planning_surface() else {
        return div().into_any_element();
    };

    let viewport = window.viewport_size();
    let (today, _) = local_date_time(view.now, &view.settings);
    let month = MonthGrid {
        view,
        range,
        today,
        selected,
        metrics: MonthMetrics::new(
            viewport.width.as_f32(),
            viewport.height.as_f32(),
            dates.len().div_ceil(DAYS_PER_WEEK),
        ),
        cx,
    };
    let rows = dates.chunks(DAYS_PER_WEEK).map(|week| {
        let spans = SpanLayout::for_view(view, week, if month.metrics.compact { 1 } else { 2 });
        let span_row_height = month.metrics.event_height() + 2.0;
        let spans_height = spans.height(span_row_height);
        let top_padding = if month.metrics.compact { 1.0 } else { 4.0 };
        div()
            .relative()
            .flex()
            .flex_1()
            .min_h(px(month.metrics.minimum_row_height() + spans_height))
            .border_b_1()
            .border_color(cx.theme().border.opacity(0.72))
            .children(week.iter().enumerate().map(|(column, &date)| {
                month.render_day(
                    column,
                    date,
                    events_on(&snapshot.events, date),
                    spans_height,
                    spans.hidden[column],
                )
            }))
            .when(spans_height > 0.0, |row| {
                row.child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .top(px(top_padding + month.metrics.header_height() + 2.0))
                        .child(spans.render_lanes(view, week, span_row_height, cx)),
                )
            })
    });
    let scroll = &view.month_focus.scroll;
    div()
        .id("month-calendar")
        .debug_selector(|| "month-calendar".into())
        .relative()
        .v_flex()
        .flex_1()
        .min_h_0()
        .min_w_0()
        .child(render_weekdays(first_week, cx))
        .child(
            div()
                .id("month-calendar-weeks")
                .v_flex()
                .flex_1()
                .min_h_0()
                .track_scroll(scroll)
                .overflow_y_scroll()
                .children(rows),
        )
        .vertical_scrollbar(scroll)
        .into_any_element()
}

fn render_weekdays(dates: &[Date], cx: &Context<'_, CadenceView>) -> Div {
    div()
        .flex()
        .h(px(WEEKDAY_HEADER_HEIGHT))
        .flex_shrink_0()
        .bg(cx.theme().muted.opacity(0.30))
        .border_b_1()
        .border_color(cx.theme().border)
        .children(dates.iter().enumerate().map(|(column, date)| {
            div()
                .flex()
                .flex_1()
                .min_w_0()
                .items_center()
                .px_2()
                .when(column > 0, gpui_kit::Styled::border_l_1)
                .border_color(cx.theme().border.opacity(0.72))
                .text_xs()
                .font_medium()
                .text_color(cx.theme().muted_foreground)
                .child(date.strftime("%a").to_string())
        }))
}

struct MonthGrid<'a, 'cx> {
    view: &'a CadenceView,
    range: DateRange,
    today: Date,
    selected: Date,
    metrics: MonthMetrics,
    cx: &'a Context<'cx, CadenceView>,
}

impl MonthGrid<'_, '_> {
    fn render_day(
        &self,
        column: usize,
        date: Date,
        events: &[EventOccurrence],
        spans_height: f32,
        hidden_spans: usize,
    ) -> Div {
        let theme = self.cx.theme();
        let in_month = date.month() == self.selected.month();
        let selected = date == self.selected;
        let date_name = date.strftime("%A, %B %-d, %Y").to_string();
        let in_tab_order = self.view.month_focus.tab_date == Some(date);
        let (visible, hidden_timed) = split_events(events, self.metrics.event_limit);
        let hidden = hidden_timed + hidden_spans;
        div()
            .v_flex()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .px_1()
            .when(self.metrics.compact, |this| this.py(px(1.0)))
            .when(!self.metrics.compact, gpui_kit::Styled::py_1)
            .gap(px(2.0))
            .when(column > 0, gpui_kit::Styled::border_l_1)
            .border_color(theme.border.opacity(0.72))
            .when(!in_month, |this| this.bg(theme.muted.opacity(0.36)))
            .when(selected, |this| this.bg(theme.primary.opacity(0.10)))
            .child(self.render_day_header(date, &date_name, in_month, in_tab_order))
            .when(spans_height > 0.0, |this| {
                this.child(div().h(px(spans_height - 2.0)).flex_shrink_0())
            })
            .children(
                visible
                    .iter()
                    .map(|event| self.render_event(event, &date_name, in_tab_order)),
            )
            .when(hidden > 0, |this| {
                this.child(self.render_overflow(date, &date_name, hidden, in_tab_order))
            })
    }

    fn render_day_header(
        &self,
        date: Date,
        date_name: &str,
        in_month: bool,
        in_tab_order: bool,
    ) -> Div {
        let theme = self.cx.theme();
        let is_today = date == self.today;
        let day_label = if is_today {
            format!("Open day plan for {date_name}, today")
        } else {
            format!("Open day plan for {date_name}")
        };
        let selected = self.selected == date;
        let tab_stop = in_tab_order && self.view.is_calendar_editable();
        let focus = self.view.month_focus.days[&date]
            .clone()
            .tab_index(0)
            .tab_stop(tab_stop);
        let range = self.range;
        let day_button = self
            .button(
                format!("month-day-{date}"),
                day_label.clone(),
                MonthAction::OpenDay(date),
                in_tab_order,
            )
            .track_focus(&focus)
            .aria_selected(selected)
            .justify_center()
            .min_w(px(self.metrics.header_height()))
            .h_full()
            .text_xs()
            .font_semibold()
            .when(!in_month, |this| this.text_color(theme.muted_foreground))
            .when(is_today, |this| {
                this.bg(theme.primary).text_color(theme.primary_foreground)
            })
            .tooltip(move |window, cx| Tooltip::new(day_label.clone()).build(window, cx))
            .on_key_down(
                self.cx
                    .listener(move |view, event: &KeyDownEvent, window, cx| {
                        if event.keystroke.modifiers != Modifiers::none()
                            || !view.is_calendar_editable()
                        {
                            return;
                        }
                        let Some(target) = arrow_target(range, date, &event.keystroke.key) else {
                            return;
                        };
                        if view.month_focus.move_to(range, target, window, cx) {
                            cx.stop_propagation();
                            cx.notify();
                        }
                    }),
            )
            .child(date.day().to_string());
        let add_label = format!("New event on {date_name}");
        div()
            .flex()
            .items_center()
            .justify_between()
            .h(px(self.metrics.header_height()))
            .flex_shrink_0()
            .child(day_button)
            .child(
                self.button(
                    format!("month-new-event-{date}"),
                    add_label.clone(),
                    MonthAction::Create(date),
                    in_tab_order,
                )
                .w(px(self.metrics.header_height()))
                .h_full()
                .justify_center()
                .text_color(theme.muted_foreground)
                .tooltip(move |window, cx| Tooltip::new(add_label.clone()).build(window, cx))
                .child(Icon::new(IconName::Plus).xsmall()),
            )
    }

    fn render_event(
        &self,
        event: &EventOccurrence,
        date_name: &str,
        in_tab_order: bool,
    ) -> Stateful<Div> {
        let category = self.view.snapshot.as_ref().and_then(|snapshot| {
            snapshot
                .categories
                .iter()
                .find(|item| item.id() == event.category_id())
        });
        let palette = category_palette(
            category.map_or(CategoryColor::Blue, crate::domain::Category::color_token),
            self.cx.theme(),
        );
        let category_name = category.map_or("Uncategorized", crate::domain::Category::name);
        let clock = self.view.settings.clock_format();
        let start = format_time(event.start_time(), clock);
        let end = format_time(event.end_time(), clock);
        let title = event.title().to_owned();
        let label = format!("{title}, {category_name}, {date_name}, {start} to {end}");
        let tooltip = format!("{title}\n{category_name} · {start} – {end}");
        let id = event.id();
        let selected = self.view.state.selected_event() == Some(id);
        self.button(
            format!("month-event-{id:?}"),
            label,
            MonthAction::Inspect(id, event.date()),
            in_tab_order,
        )
        .aria_selected(selected)
        .h(px(self.metrics.event_height()))
        .min_w_0()
        .overflow_hidden()
        .gap(px(3.0))
        .px(px(3.0))
        .bg(palette.surface)
        .text_color(palette.foreground)
        .border_l_2()
        .border_color(palette.indicator)
        .when(selected, |this| this.border_color(palette.foreground))
        .text_xs()
        .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
        .when(self.metrics.show_inline_time, |this| {
            this.child(div().flex_shrink_0().child(start))
        })
        .child(div().min_w_0().truncate().child(title))
    }

    fn render_overflow(
        &self,
        date: Date,
        date_name: &str,
        hidden: usize,
        in_tab_order: bool,
    ) -> Stateful<Div> {
        let noun = if hidden == 1 { "event" } else { "events" };
        self.button(
            format!("month-more-{date}"),
            format!("Open {hidden} more {noun} on {date_name}"),
            MonthAction::OpenDay(date),
            in_tab_order,
        )
        .self_start()
        .max_w_full()
        .h(px(self.metrics.overflow_height()))
        .px_1()
        .text_xs()
        .font_medium()
        .text_color(self.cx.theme().muted_foreground)
        .child(div().truncate().child(format!("+{hidden} more")))
    }

    fn button(
        &self,
        selector: String,
        label: String,
        action: MonthAction,
        in_tab_order: bool,
    ) -> Stateful<Div> {
        let editable = self.view.is_calendar_editable();
        let theme = self.cx.theme();
        div()
            .id(selector.clone())
            .debug_selector(move || selector)
            .role(Role::Button)
            .aria_label(label)
            .flex()
            .flex_shrink_0()
            .items_center()
            .rounded_sm()
            .border_1()
            .border_color(gpui_kit::Hsla::transparent_black())
            .when(self.metrics.compact, |this| this.line_height(px(12.0)))
            .when(editable, |this| {
                this.tab_index(0)
                    .tab_stop(in_tab_order)
                    .cursor_pointer()
                    .hover(|this| this.border_color(theme.primary))
                    .focus(|this| this.border_color(theme.foreground))
                    .on_click(
                        self.cx
                            .listener(move |view, event: &ClickEvent, window, cx| {
                                if event.standard_click() {
                                    action.run(view, window, cx);
                                }
                            }),
                    )
            })
    }
}

#[derive(Clone, Copy)]
enum MonthAction {
    OpenDay(Date),
    Create(Date),
    Inspect(OccurrenceId, Date),
}

impl MonthAction {
    fn run(self, view: &mut CadenceView, window: &mut Window, cx: &mut Context<'_, CadenceView>) {
        match self {
            Self::OpenDay(date) => view.open_day_plan(date, window, cx),
            Self::Create(date) => view.new_event_on(date, window, cx),
            Self::Inspect(id, date) => view.inspect_event(id, date, window, cx),
        }
    }
}

fn events_on(events: &[EventOccurrence], date: Date) -> &[EventOccurrence] {
    let start = events.partition_point(|event| event.date() < date);
    let count = events[start..].partition_point(|event| event.date() == date);
    &events[start..start + count]
}

fn split_events<T>(events: &[T], limit: usize) -> (&[T], usize) {
    let visible = events.len().min(limit);
    (&events[..visible], events.len() - visible)
}

fn arrow_target(range: DateRange, date: Date, key: &str) -> Option<Date> {
    let offset = match key {
        "left" => -1,
        "right" => 1,
        "up" => -7,
        "down" => 7,
        "home" | "end" => {
            let column = i32::try_from(day_index(range, date)? % DAYS_PER_WEEK).ok()?;
            if key == "home" { -column } else { 6 - column }
        }
        _ => return None,
    };
    let target = date.checked_add(Span::new().days(offset)).ok()?;
    (target != date && range.contains(target)).then_some(target)
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    #[test]
    fn overflow_reports_only_events_that_do_not_fit() {
        assert_eq!(split_events(&[1, 2, 3], 2), (&[1, 2][..], 1));
        assert_eq!(split_events(&[1, 2], 2), (&[1, 2][..], 0));
        assert_eq!(split_events::<i32>(&[], 2), (&[][..], 0));
    }

    #[test]
    fn six_week_month_keeps_one_event_and_overflow_at_minimum_window_size() {
        let metrics = MonthMetrics::new(640.0, 480.0, 6);
        assert_eq!(metrics.event_limit, 1);
        assert!(metrics.compact);
        assert!(!metrics.show_inline_time);
        assert!(metrics.minimum_row_height() * 6.0 <= 480.0 - 154.0);
        let roomy = MonthMetrics::new(1480.0, 880.0, 5);
        assert_eq!(roomy.event_limit, 3);
        assert!(roomy.show_inline_time);
    }

    #[test]
    fn keyboard_moves_across_weeks_and_respects_grid_boundaries() {
        let first = date(2026, 11, 30);
        let range = DateRange::new(first, date(2027, 1, 4)).unwrap();
        let sunday = date(2026, 12, 6);
        assert_eq!(arrow_target(range, first, "left"), None);
        assert_eq!(arrow_target(range, first, "up"), None);
        assert_eq!(
            arrow_target(range, sunday, "right"),
            Some(date(2026, 12, 7))
        );
        assert_eq!(
            arrow_target(range, sunday, "down"),
            Some(date(2026, 12, 13))
        );
        assert_eq!(arrow_target(range, sunday, "home"), Some(first));
        assert_eq!(arrow_target(range, first, "end"), Some(sunday));
    }
}
