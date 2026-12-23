use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, IconName, Selectable as _, Sizable as _, StyledExt as _,
    WindowExt as _,
    button::{Button, ButtonVariants as _},
    calendar::{Calendar, CalendarState},
    dialog::{DialogAction, DialogClose, DialogFooter},
};
use gpui_kit::{AnyElement, Context, IntoElement, Window, div, prelude::*, px};

use super::{
    gantt::{self, GanttScale},
    month,
    presentation::local_timezone,
    sidebar,
    state::CadenceView,
    week,
};

/// The workspace behind the optional Day sheet. Week remains the startup view.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum WorkspaceMode {
    Week,
    Month,
    Gantt,
}

pub(super) fn render(
    view: &mut CadenceView,
    window: &Window,
    cx: &mut Context<'_, CadenceView>,
) -> impl IntoElement {
    let sidebar_collapsed = window.viewport_size().width.as_f32() < 1_320.0;

    div()
        .flex()
        .flex_1()
        .min_h_0()
        .bg(cx.theme().muted.opacity(0.22))
        .child(sidebar::render(view, sidebar_collapsed, cx))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .p_3()
                .child(render_panel(view, window, cx)),
        )
}

fn render_panel(
    view: &mut CadenceView,
    window: &Window,
    cx: &mut Context<'_, CadenceView>,
) -> AnyElement {
    let (id, content) = match view.workspace {
        WorkspaceMode::Week => (
            "week-workspace-panel",
            week::render(view, window, cx).into_any_element(),
        ),
        WorkspaceMode::Month => ("month-workspace-panel", month::render(view, window, cx)),
        WorkspaceMode::Gantt => ("gantt-workspace-panel", gantt::render(view, window, cx)),
    };
    let compact = window.viewport_size().width.as_f32() < 820.0;
    let enabled = view.is_calendar_editable() && !view.day_plan_open;
    let views = [
        (WorkspaceMode::Week, "view-week", "Week", "Week (Ctrl+1)"),
        (
            WorkspaceMode::Month,
            "view-month",
            "Month",
            "Month (Ctrl+2)",
        ),
        (
            WorkspaceMode::Gantt,
            "view-gantt",
            "Gantt",
            "Gantt (Ctrl+3)",
        ),
    ];
    let switcher = div()
        .flex()
        .items_center()
        .rounded_md()
        .p(px(2.0))
        .bg(cx.theme().muted)
        .children(views.map(|(mode, id, label, shortcut)| {
            Button::new(id)
                .debug_selector(move || id.into())
                .ghost()
                .small()
                .when(compact, Button::compact)
                .selected(view.workspace == mode)
                .disabled(!enabled)
                .label(label)
                .tooltip(shortcut)
                .on_click(
                    cx.listener(move |this, _, window, cx| this.switch_workspace(mode, window, cx)),
                )
        }));

    div()
        .id(id)
        .debug_selector(move || id.into())
        .v_flex()
        .size_full()
        .min_w_0()
        .overflow_hidden()
        .rounded_lg()
        .border_1()
        .border_color(cx.theme().primary.opacity(0.72))
        .bg(cx.theme().background)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .h(px(48.0))
                .flex_shrink_0()
                .px(px(if compact { 6.0 } else { 14.0 }))
                .border_b_1()
                .border_color(cx.theme().border.opacity(0.72))
                .child(switcher)
                .when(view.workspace == WorkspaceMode::Gantt, |this| {
                    this.child(render_scale(view, enabled, cx))
                })
                .child(render_period(view, enabled, compact, cx)),
        )
        .child(super::filters::active_bar(view, cx))
        .when(!view.day_plan_open, |this| {
            this.child(super::tasks::render_inbox(view, cx))
        })
        .child(content)
        .into_any_element()
}

fn render_scale(
    view: &CadenceView,
    enabled: bool,
    cx: &Context<'_, CadenceView>,
) -> impl IntoElement {
    div().flex().items_center().gap_1().children(
        [
            (GanttScale::Day, "gantt-scale-day", "1 day"),
            (GanttScale::Week, "gantt-scale-week", "7 days"),
        ]
        .map(|(scale, id, label)| {
            Button::new(id)
                .debug_selector(move || id.into())
                .ghost()
                .small()
                .compact()
                .label(label)
                .selected(view.gantt_scale == scale)
                .disabled(!enabled)
                .on_click(cx.listener(move |this, _, _, cx| this.set_gantt_scale(scale, cx)))
        }),
    )
}

fn render_period(
    view: &CadenceView,
    enabled: bool,
    compact: bool,
    cx: &Context<'_, CadenceView>,
) -> impl IntoElement {
    let label =
        if compact && view.workspace == WorkspaceMode::Gantt && view.gantt_scale == GanttScale::Day
        {
            view.state
                .selected_date()
                .strftime("%b %-d, %Y")
                .to_string()
        } else {
            view.range_label()
        };
    div()
        .flex()
        .items_center()
        .child(
            Button::new("previous-period")
                .debug_selector(|| "previous-period".into())
                .ghost()
                .small()
                .disabled(!enabled)
                .icon(IconName::ChevronLeft)
                .tooltip("Previous period (Alt+Left)")
                .on_click(cx.listener(|this, _, _, cx| this.shift_period(false, cx))),
        )
        .child(
            Button::new("go-to-date")
                .debug_selector(|| "go-to-date".into())
                .ghost()
                .small()
                .disabled(!enabled)
                .when(!compact, |button| button.icon(IconName::Calendar))
                .label(label)
                .tooltip("Go to date (Ctrl+G)")
                .on_click(cx.listener(|this, _, window, cx| this.open_date_picker(window, cx))),
        )
        .child(
            Button::new("next-period")
                .debug_selector(|| "next-period".into())
                .ghost()
                .small()
                .disabled(!enabled)
                .icon(IconName::ChevronRight)
                .tooltip("Next period (Alt+Right)")
                .on_click(cx.listener(|this, _, _, cx| this.shift_period(true, cx))),
        )
}

impl CadenceView {
    pub(super) fn open_date_picker(&self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if !self.is_calendar_editable() || self.day_plan_open || window.has_active_dialog(cx) {
            return;
        }
        let selected = if self.workspace == WorkspaceMode::Week
            && !self
                .visible_week_range()
                .is_some_and(|range| range.contains(self.state.selected_date()))
        {
            self.week_visible_start
        } else {
            self.state.selected_date()
        };
        let calendar = cx.new(|cx| {
            let mut calendar =
                CalendarState::new(window, cx).time_zone(local_timezone(&self.settings));
            calendar.set_date(selected, window, cx);
            calendar
        });
        let week_start = self.state.week_start().weekday();
        let owner = cx.entity().downgrade();
        window.open_dialog(cx, move |dialog, _, _| {
            let owner = owner.clone();
            let chooser = calendar.clone();
            dialog
                .title("Go to date")
                .w(px(334.0))
                .child(
                    div()
                        .flex()
                        .justify_center()
                        .child(Calendar::new(&calendar).first_day_of_week(week_start)),
                )
                .footer(
                    DialogFooter::new()
                        .child(
                            DialogClose::new()
                                .child(Button::new("date-cancel").outline().label("Cancel")),
                        )
                        .child(
                            DialogAction::new().child(
                                Button::new("date-go")
                                    .debug_selector(|| "date-go".into())
                                    .primary()
                                    .label("Go"),
                            ),
                        ),
                )
                .on_ok(move |_, _, app| {
                    let Some(date) = chooser.read(app).date().start() else {
                        return false;
                    };
                    owner
                        .update(app, |view, cx| view.go_to_date(date, cx))
                        .is_ok()
                })
        });
    }
}

#[cfg(test)]
mod tests;
