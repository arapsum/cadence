mod budgets;

use cadence_core::planning::report::{CategoryWeek, WeeklyReport};
use gpui_kit::component::{
    ActiveTheme as _, IconName, Placement, Sizable as _, StyledExt as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    notification::Notification,
};
use gpui_kit::{
    Context, IntoElement, Render, Role, Subscription, WeakEntity, Window, div, prelude::*, px,
    relative,
};
use jiff::Span;

use super::{
    agenda::duration,
    presentation::local_date_time,
    state::CadenceView,
    style::{category_dot, category_palette},
};

struct ReportPanel {
    owner: WeakEntity<CadenceView>,
    report: WeeklyReport,
    day: Option<usize>,
    _subscription: Subscription,
}

impl CadenceView {
    pub(super) fn open_weekly_report(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if !self.is_calendar_editable() {
            return;
        }
        let selected = self.state.selected_date();
        let date = self
            .visible_surface_range(self.state.view_mode())
            .filter(|range| !range.contains(selected))
            .map_or(selected, crate::domain::DateRange::start);
        let report = match WeeklyReport::read(&self.repository, date) {
            Ok(report) => report,
            Err(error) => return self.show_error(error, window, cx),
        };
        let owner = cx.entity();
        let panel = cx.new(|cx| ReportPanel {
            owner: owner.downgrade(),
            report,
            day: None,
            _subscription: cx.observe(&owner, |panel: &mut ReportPanel, owner, cx| {
                let view = owner.read(cx);
                if let Ok(week) = WeeklyReport::read(&view.repository, panel.report.dates[0]) {
                    panel.report = week;
                    cx.notify();
                }
            }),
        });
        window.open_sheet_at(Placement::Right, cx, move |sheet, _, _| {
            sheet
                .title("Weekly report")
                .size(px(542.0))
                .child(panel.clone())
        });
    }
}

impl ReportPanel {
    fn navigate(&mut self, weeks: i32, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        let view = owner.read(cx);
        let date = if weeks == 0 {
            local_date_time(view.now, &view.settings).0
        } else if let Ok(date) = self.report.dates[0].checked_add(Span::new().weeks(weeks)) {
            date
        } else {
            window.push_notification(Notification::error("No more weeks in that direction."), cx);
            return;
        };
        match WeeklyReport::read(&view.repository, date) {
            Ok(report) => {
                self.report = report;
                self.day = None;
                cx.notify();
            }
            Err(error) => {
                window.push_notification(Notification::error(error), cx);
            }
        }
    }

    fn export_csv(&self, window: &Window, cx: &Context<'_, Self>) {
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        let path = &owner.read(cx).storage_path;
        let directory = path.parent().unwrap_or_else(|| std::path::Path::new("."));
        let filename = format!("cadence-week-{}.csv", self.report.dates[0]);
        let picker = cx.prompt_for_new_path(directory, Some(&filename));
        let executor = cx.background_executor().clone();
        // Freeze the week the user saw even if the calendar changes during the prompt.
        let report = self.report.clone();
        cx.spawn_in(window, async move |_, cx| {
            let result = match picker.await {
                Ok(Ok(Some(mut path))) => {
                    if path.extension().is_none() {
                        path.set_extension("csv");
                    }
                    executor
                        .spawn(async move { report.export_csv(&path) })
                        .await
                }
                Ok(Err(error)) => Err(error.to_string()),
                _ => return,
            };
            let _ = owner.update_in(cx, |view, window, cx| match result {
                Ok(()) => {
                    window.push_notification(Notification::success("Weekly report exported"), cx);
                }
                Err(error) => {
                    view.show_error(format!("Could not export the report. {error}"), window, cx);
                }
            });
        })
        .detach();
    }

    fn navigation(&self, cx: &Context<'_, Self>) -> impl IntoElement + use<> {
        let [first, .., last] = self.report.dates;
        let label = format!(
            "{} – {}",
            first.strftime("%b %-d, %Y"),
            last.strftime("%b %-d, %Y")
        );
        div()
            .h_flex()
            .gap_1()
            .child(
                Button::new("report-previous")
                    .icon(IconName::ChevronLeft)
                    .ghost()
                    .small()
                    .tooltip("Previous week")
                    .on_click(cx.listener(|panel, _, window, cx| panel.navigate(-1, window, cx))),
            )
            .child(div().flex_1().text_sm().font_semibold().child(label))
            .child(
                Button::new("report-next")
                    .icon(IconName::ChevronRight)
                    .ghost()
                    .small()
                    .tooltip("Next week")
                    .on_click(cx.listener(|panel, _, window, cx| panel.navigate(1, window, cx))),
            )
            .child(
                Button::new("report-this-week")
                    .small()
                    .outline()
                    .label("This week")
                    .on_click(cx.listener(|panel, _, window, cx| panel.navigate(0, window, cx))),
            )
    }

    fn column(&self, i: usize, peak: u32, cx: &Context<'_, Self>) -> impl IntoElement + use<> {
        let minutes = self.report.daily_minutes[i];
        let date = self.report.dates[i];
        let theme = cx.theme();
        let selected = self.day == Some(i);
        let blocks = self.report.categories.iter().filter_map(|row| {
            let part = row.daily_minutes[i];
            (part > 0).then(|| {
                let color = category_palette(row.category.color_token(), theme).indicator;
                div().w_full().h(relative(fraction(part, peak))).bg(color)
            })
        });
        div()
            .id(("report-day", i))
            .debug_selector(move || format!("report-day-{i}"))
            .role(Role::Button)
            .aria_label(format!(
                "{}, {} scheduled",
                date.strftime("%A %B %-d"),
                duration(minutes)
            ))
            .tab_index(0)
            .cursor_pointer()
            .v_flex()
            .items_center()
            .flex_1()
            .min_w_0()
            .gap_1()
            .py_2()
            .text_xs()
            .rounded_md()
            .when(selected, |item| item.bg(theme.secondary))
            .hover(|item| item.bg(theme.muted))
            .focus(|item| item.bg(theme.secondary))
            .child(
                div()
                    .font_semibold()
                    .child(format!("{}:{:02}", minutes / 60, minutes % 60)),
            )
            .child(
                div()
                    .v_flex()
                    .justify_end()
                    .w(relative(0.54))
                    .h(px(96.0))
                    .rounded_sm()
                    .overflow_hidden()
                    .bg(theme.border.opacity(0.45))
                    .children(blocks),
            )
            .child(date.strftime("%a %-d").to_string())
            .on_click(cx.listener(move |panel, _, _, cx| {
                panel.day = (!selected).then_some(i);
                cx.notify();
            }))
    }

    fn category_row(&self, row: &CategoryWeek, cx: &Context<'_, Self>) -> impl IntoElement + use<> {
        let minutes = self
            .day
            .map_or_else(|| row.minutes(), |i| row.daily_minutes[i]);
        let color = row.category.color_token();
        let budget = row.budget_minutes.filter(|_| self.day.is_none());
        let header = div()
            .h_flex()
            .gap_2()
            .py_2()
            .text_sm()
            .child(category_dot(Some(color), cx.theme()))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(row.category.name().to_owned()),
            )
            .child(div().font_medium().child(duration(minutes)));
        div()
            .v_flex()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(header)
            .when_some(budget, |item, limit| {
                let limit = u32::from(limit);
                let (label, color) = if minutes > limit {
                    (
                        format!("{} over", duration(minutes - limit)),
                        cx.theme().danger,
                    )
                } else {
                    (
                        format!("{} left", duration(limit - minutes)),
                        category_palette(color, cx.theme()).indicator,
                    )
                };
                item.child(
                    div()
                        .h_flex()
                        .gap_2()
                        .pb_2()
                        .debug_selector(|| "report-budget".into())
                        .child(
                            div()
                                .flex_1()
                                .rounded_sm()
                                .overflow_hidden()
                                .h(px(5.))
                                .bg(cx.theme().border)
                                .child(
                                    div()
                                        .h_full()
                                        .w(relative(fraction(minutes.min(limit), limit)))
                                        .bg(color),
                                ),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(format!("{} budget", duration(limit))),
                        )
                        .child(div().text_xs().font_medium().text_color(color).child(label)),
                )
            })
    }
}

impl Render for ReportPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let peak = self
            .report
            .daily_minutes
            .into_iter()
            .max()
            .unwrap_or_default();
        let count = self.report.event_count;
        let label = if count == 1 { "event" } else { "events" };
        let heading = self.day.map_or_else(
            || "Time by category".to_owned(),
            |i| self.report.dates[i].strftime("%A, %B %-d").to_string(),
        );
        let help = "Includes timed events in all categories, even hidden ones. Select a day to see its breakdown.";
        let start = self.report.dates[0];
        div()
            .id("weekly-report")
            .debug_selector(move || format!("weekly-report-{start}"))
            .v_flex()
            .gap_3()
            .child(self.navigation(cx))
            .child(
                div()
                    .h_flex()
                    .gap_2()
                    .child(
                        div()
                            .text_xl()
                            .font_semibold()
                            .child(duration(self.report.minutes())),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(muted)
                            .child(format!("scheduled · {count} {label}")),
                    )
                    .child(div().flex_1())
                    .child(
                        Button::new("report-export")
                            .small()
                            .outline()
                            .label("Export CSV…")
                            .tooltip("Export all seven days in minutes")
                            .on_click(
                                cx.listener(|panel, _, window, cx| panel.export_csv(window, cx)),
                            ),
                    ),
            )
            .child(div().text_xs().text_color(muted).child(help))
            .child(
                div()
                    .h_flex()
                    .gap_1()
                    .children((0..7).map(|i| self.column(i, peak, cx))),
            )
            .child(
                div()
                    .h_flex()
                    .gap_2()
                    .child(div().flex_1().text_sm().font_semibold().child(heading))
                    .when(self.day.is_none(), |header| {
                        header.child(
                            Button::new("report-budgets")
                                .small()
                                .outline()
                                .label("Set budgets…")
                                .on_click(cx.listener(|panel, _, window, cx| {
                                    panel.edit_budgets(window, cx);
                                })),
                        )
                    })
                    .when(self.day.is_some(), |header| {
                        header.child(
                            Button::new("report-entire-week")
                                .ghost()
                                .small()
                                .debug_selector(|| "report-entire-week".into())
                                .label("Whole week")
                                .on_click(cx.listener(|panel, _, _, cx| {
                                    panel.day = None;
                                    cx.notify();
                                })),
                        )
                    }),
            )
            .child(
                div().v_flex().children(
                    self.report
                        .categories
                        .iter()
                        .map(|row| self.category_row(row, cx)),
                ),
            )
    }
}

// Bar lengths only need pixel precision.
#[allow(clippy::cast_precision_loss)]
fn fraction(value: u32, total: u32) -> f32 {
    value as f32 / total.max(1) as f32
}
