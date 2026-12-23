use std::collections::{HashMap, HashSet};

use cadence_core::planning::tasks::{BaselineEntry, ScheduleBaseline, ScheduleItemId, TaskKind};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _, StyledExt as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    dialog::{DialogAction, DialogClose, DialogFooter},
    input::{Input, InputState},
    menu::{DropdownMenu as _, PopupMenuItem},
};
use gpui_kit::{AnyElement, Context, IntoElement, Window, div, prelude::*, px, relative};
use jiff::civil::{DateTime, Time};

use crate::{
    domain::{CategoryColor, DateRange, EventId, EventOccurrence, OccurrenceId},
    store::TimetableRepository,
};

use super::super::{state::CadenceView, style::category_palette};
use super::{BarSpan, ROW_HEIGHT, RowComparison, TimeAxis, TimelinePositions, render_event_label};

pub(super) fn schedule_entries(view: &CadenceView, range: DateRange) -> Vec<BaselineEntry> {
    let Some(snapshot) = view.planning_surface() else {
        return Vec::new();
    };
    let plan = view.repository.planning();
    let events = snapshot
        .events
        .iter()
        .filter(|event| range.contains(event.date()))
        .map(event_entry);
    let spans = plan
        .spans
        .iter()
        .filter(|span| {
            span.start < range.end()
                && range.start() < span.end
                && view.matches_record(span.category_id, &span.title, span.notes.as_deref())
        })
        .map(|span| BaselineEntry {
            id: ScheduleItemId::Span(span.id),
            title: span.title.clone(),
            category_id: span.category_id,
            start: span.start.to_datetime(Time::MIN),
            end: span.end.to_datetime(Time::MIN),
        });
    let milestones = plan.tasks.items.iter().filter_map(|task| {
        let TaskKind::Milestone { date } = task.kind else {
            return None;
        };
        if !range.contains(date) || !view.matches_record(task.category_id, &task.title, None) {
            return None;
        }
        let point = date.to_datetime(Time::constant(12, 0, 0, 0));
        Some(BaselineEntry {
            id: ScheduleItemId::Milestone(task.id),
            title: task.title.clone(),
            category_id: task.category_id,
            start: point,
            end: point,
        })
    });
    events.chain(spans).chain(milestones).collect()
}

fn event_entry(event: &EventOccurrence) -> BaselineEntry {
    BaselineEntry {
        id: ScheduleItemId::Occurrence(event.id()),
        title: event.title().to_owned(),
        category_id: event.category_id(),
        start: event.date().to_datetime(event.start_time()),
        end: event.date().to_datetime(event.end_time()),
    }
}

pub(super) struct ChartPlan<'a> {
    pub(super) current: Vec<BaselineEntry>,
    pub(super) baseline: Option<&'a ScheduleBaseline>,
    pub(super) warnings: HashMap<EventId, String>,
}

impl<'a> ChartPlan<'a> {
    pub(super) fn new(view: &'a CadenceView, range: DateRange) -> Self {
        let board = &view.repository.planning().tasks;
        let baseline = board
            .baselines
            .iter()
            .find(|baseline| Some(baseline.id) == view.task_ui.baseline);
        let current = schedule_entries(view, range);
        let bounds: HashMap<_, _> = board
            .items
            .iter()
            .filter_map(|task| {
                let interval = match task.kind {
                    TaskKind::Milestone { date } => {
                        let point = date.to_datetime(Time::constant(12, 0, 0, 0));
                        (point, point, true)
                    }
                    TaskKind::Timed { .. } => {
                        let event = view.repository.event(task.id).ok()??;
                        (
                            event.date().to_datetime(event.start_time()),
                            event.date().to_datetime(event.end_time()),
                            false,
                        )
                    }
                };
                Some((task.id, interval))
            })
            .collect();
        let names: HashMap<_, _> = board
            .items
            .iter()
            .map(|task| (task.id, task.title.clone()))
            .collect();
        let mut warnings: HashMap<EventId, String> = HashMap::new();
        for link in &board.dependencies {
            let (Some(&(_, end, first_milestone)), Some(&(start, _, second_milestone))) =
                (bounds.get(&link.predecessor), bounds.get(&link.successor))
            else {
                continue;
            };
            let out_of_order = if first_milestone || second_milestone {
                start.date() < end.date()
            } else {
                start < end
            };
            if out_of_order {
                let name = &names[&link.predecessor];
                let warning = format!("Starts before {name} finishes");
                warnings
                    .entry(link.successor)
                    .and_modify(|message| {
                        message.push('\n');
                        message.push_str(&warning);
                    })
                    .or_insert(warning);
            }
        }
        Self {
            current,
            baseline,
            warnings,
        }
    }

    pub(super) fn previous(&self, id: ScheduleItemId) -> Option<&BaselineEntry> {
        self.baseline?.entries.iter().find(|entry| entry.id == id)
    }

    pub(super) fn historical_rows(
        &self,
        view: &CadenceView,
        range: DateRange,
    ) -> Vec<&BaselineEntry> {
        let current: HashSet<_> = self.current.iter().map(|entry| entry.id).collect();
        self.baseline
            .into_iter()
            .flat_map(|baseline| &baseline.entries)
            .filter(|entry| {
                !current.contains(&entry.id)
                    && view.matches_record(entry.category_id, &entry.title, None)
                    && entry.start.date() < range.end()
                    && entry.end >= range.start().to_datetime(Time::MIN)
            })
            .collect()
    }

    pub(super) fn warning(&self, id: ScheduleItemId) -> Option<&str> {
        self.warnings.get(&task_identity(id)?).map(String::as_str)
    }
}

pub(super) const fn task_identity(id: ScheduleItemId) -> Option<EventId> {
    match id {
        ScheduleItemId::Occurrence(OccurrenceId::Standalone(id))
        | ScheduleItemId::Milestone(id) => Some(id),
        _ => None,
    }
}

pub(super) fn entry_bar(
    axis: &TimeAxis,
    entry: &BaselineEntry,
    range: DateRange,
) -> Option<BarSpan> {
    let first = range.start().to_datetime(Time::MIN);
    let last = range.end().to_datetime(Time::MIN);
    if entry.start >= last || entry.end < first || (entry.start < first && entry.end == first) {
        return None;
    }
    let left = if entry.start < first {
        0.0
    } else {
        axis.position(entry.start.date(), entry.start.time())?
    };
    let right = if entry.end >= last {
        1.0
    } else {
        axis.position(entry.end.date(), entry.end.time())?
    };
    Some(BarSpan {
        left,
        width: (right - left).max(0.0),
    })
}

pub(super) fn comparison(
    previous: &BaselineEntry,
    now_start: DateTime,
    now_end: DateTime,
) -> String {
    let starts = now_start.duration_since(previous.start).as_secs();
    let finishes = now_end.duration_since(previous.end).as_secs();
    let duration = now_end.duration_since(now_start).as_secs()
        - previous.end.duration_since(previous.start).as_secs();
    format!(
        "Baseline {} → {}\nStart {} · Finish {} · Duration {}",
        previous.start.strftime("%b %-d %H:%M"),
        previous.end.strftime("%b %-d %H:%M"),
        difference(starts),
        difference(finishes),
        difference(duration)
    )
}

fn difference(seconds: i64) -> String {
    if seconds == 0 {
        return "unchanged".to_owned();
    }
    let absolute = seconds.unsigned_abs();
    let sign = if seconds < 0 { '−' } else { '+' };
    let (hours, minutes) = (absolute / 3_600, (absolute / 60) % 60);
    if hours > 0 {
        format!("{sign}{hours}h {minutes}m")
    } else if minutes > 0 {
        format!("{sign}{minutes}m")
    } else {
        format!("{sign}{absolute}s")
    }
}

pub(super) fn render_controls(
    view: &CadenceView,
    baseline: Option<&ScheduleBaseline>,
    cx: &Context<'_, CadenceView>,
) -> impl IntoElement {
    let options: Vec<_> = view
        .repository
        .planning()
        .tasks
        .baselines
        .iter()
        .map(|item| (item.id, item.name.clone()))
        .collect();
    let selected = baseline.map(|entry| entry.id);
    let selected_name =
        baseline.map_or_else(|| "Compare baseline".to_owned(), |entry| entry.name.clone());
    let owner = cx.entity().downgrade();
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_1()
        .px_2()
        .py_1()
        .flex_shrink_0()
        .border_b_1()
        .border_color(cx.theme().border)
        .child(
            div()
                .flex()
                .gap_1()
                .items_center()
                .child(
                    Button::new("gantt-save-baseline")
                        .debug_selector(|| "gantt-save-baseline".into())
                        .ghost()
                        .small()
                        .compact()
                        .label("Save baseline")
                        .disabled(!view.is_calendar_editable())
                        .on_click(
                            cx.listener(|view, _, window, cx| view.open_baseline_save(window, cx)),
                        ),
                )
                .child(
                    Button::new("gantt-compare-baseline")
                        .ghost()
                        .small()
                        .compact()
                        .label(selected_name)
                        .max_w(px(158.0))
                        .disabled(options.is_empty())
                        .dropdown_menu(move |menu, _, _| {
                            let disabled_owner = owner.clone();
                            let menu = menu.item(
                                PopupMenuItem::new("Comparison off")
                                    .checked(selected.is_none())
                                    .on_click(move |_, _, app| {
                                        disabled_owner
                                            .update(app, |view, cx| {
                                                view.task_ui.baseline = None;
                                                cx.notify();
                                            })
                                            .ok();
                                    }),
                            );
                            options.iter().fold(menu, |menu, (id, title)| {
                                let id = *id;
                                let choose = owner.clone();
                                menu.item(
                                    PopupMenuItem::new(title.clone())
                                        .checked(selected == Some(id))
                                        .on_click(move |_, _, app| {
                                            choose
                                                .update(app, |view, cx| {
                                                    view.task_ui.baseline = Some(id);
                                                    cx.notify();
                                                })
                                                .ok();
                                        }),
                                )
                            })
                        }),
                ),
        )
        .when(baseline.is_some(), |this| {
            this.child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(div().w(px(14.0)).h(px(3.0)).bg(cx.theme().muted_foreground))
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child("Baseline"),
                    ),
            )
        })
}

impl CadenceView {
    fn open_baseline_save(&self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(range) = self.planning_surface().map(|surface| surface.range) else {
            return;
        };
        let name = cx.new(|cx| InputState::new(window, cx).placeholder("Baseline name"));
        let owner = cx.entity().downgrade();
        window.open_dialog(cx, move |dialog, _, _| {
            let name_content = name.clone();
            let name_save = name.clone();
            let owner = owner.clone();
            dialog
                .title("Save baseline")
                .content(move |content, _, _| {
                    content.child(
                        div()
                            .v_flex()
                            .gap_2()
                            .child(
                                div()
                                    .text_sm()
                                    .child("Capture the dates and events visible in Gantt."),
                            )
                            .child(Input::new(&name_content).aria_label("Baseline name")),
                    )
                })
                .footer(
                    DialogFooter::new()
                        .child(
                            DialogClose::new()
                                .child(Button::new("baseline-cancel").outline().label("Cancel")),
                        )
                        .child(
                            DialogAction::new()
                                .child(Button::new("baseline-save").primary().label("Save")),
                        ),
                )
                .on_ok(move |_, window, app| {
                    let name = name_save.read(app).value().trim().to_owned();
                    owner
                        .update(app, |view, cx| {
                            let id = EventId::new();
                            let entries = schedule_entries(view, range);
                            let saved = view.commit_plan(window, cx, move |repo| {
                                repo.planning_mut().tasks.baselines.push(ScheduleBaseline {
                                    id,
                                    name,
                                    start: range.start(),
                                    end: range.end(),
                                    entries,
                                });
                                Ok(())
                            });
                            if saved {
                                view.task_ui.baseline = Some(id);
                                cx.notify();
                            }
                            saved
                        })
                        .unwrap_or(false)
                })
        });
    }
}

pub(super) fn render_plan_row(
    view: &CadenceView,
    entry: &BaselineEntry,
    bar: BarSpan,
    row_state: RowComparison<'_>,
    label_width: f32,
    cx: &Context<'_, CadenceView>,
) -> AnyElement {
    let RowComparison {
        previous,
        baseline_bar,
        historical,
        warning,
    } = row_state;
    let category = view.snapshot.as_ref().and_then(|snapshot| {
        snapshot
            .categories
            .iter()
            .find(|category| category.id() == entry.category_id)
    });
    let color = category.map_or(CategoryColor::Blue, crate::domain::Category::color_token);
    let palette = category_palette(color, cx.theme());
    let marker = matches!(entry.id, ScheduleItemId::Milestone(_));
    let mut detail = plan_row_detail(entry, marker, historical);
    if warning.is_some() {
        detail.insert_str(0, "⚠ ");
    }
    let mut tooltip = format!("{}\n{detail}", entry.title);
    if let Some(past) = previous {
        tooltip.push('\n');
        tooltip.push_str(&comparison(past, entry.start, entry.end));
    }
    if let Some(warning) = warning {
        tooltip.push('\n');
        tooltip.push_str(warning);
    }
    let id = entry.id;
    let color = if historical {
        cx.theme().muted_foreground
    } else if warning.is_some() {
        cx.theme().warning
    } else {
        palette.indicator
    };
    let label = entry.title.clone();
    let row = div()
        .id(format!("gantt-planning-{id:?}"))
        .debug_selector(move || {
            if marker {
                "gantt-milestone".into()
            } else {
                "gantt-plan-row".into()
            }
        })
        .flex()
        .h(px(ROW_HEIGHT))
        .flex_shrink_0()
        .border_b_1()
        .border_color(cx.theme().border.opacity(0.5))
        .aria_label(tooltip.clone())
        .tooltip(move |window, app| {
            gpui_kit::component::tooltip::Tooltip::new(tooltip.clone()).build(window, app)
        })
        .child(render_event_label(label, detail, label_width, color, cx))
        .child(
            div()
                .relative()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .child(render_mark(
                    bar,
                    marker,
                    color,
                    if historical { 32.0 } else { 16.0 },
                ))
                .when_some(baseline_bar, |this, span| {
                    this.child(render_mark(span, marker, cx.theme().muted_foreground, 32.0))
                }),
        );
    row.when(!historical, |this| {
        this.role(gpui_kit::Role::Button)
            .tab_index(0)
            .cursor_pointer()
            .hover(|this| this.bg(cx.theme().primary.opacity(0.06)))
            .focus(|this| this.bg(cx.theme().primary.opacity(0.12)))
            .on_click(cx.listener(move |view, _, window, cx| open_plan_item(view, id, window, cx)))
            .on_key_down(
                cx.listener(move |view, event: &gpui_kit::KeyDownEvent, window, cx| {
                    if matches!(event.keystroke.key.as_str(), "enter" | "return" | "space") {
                        cx.stop_propagation();
                        open_plan_item(view, id, window, cx);
                    }
                }),
            )
    })
    .into_any_element()
}

fn plan_row_detail(entry: &BaselineEntry, marker: bool, historical: bool) -> String {
    if historical {
        "Baseline only".to_owned()
    } else if marker {
        format!("Milestone · {}", entry.start.date().strftime("%b %-d"))
    } else {
        let last = entry
            .end
            .date()
            .yesterday()
            .unwrap_or_else(|_| entry.end.date());
        if entry.start.date() == last {
            "All day".to_owned()
        } else {
            format!(
                "{} – {}",
                entry.start.date().strftime("%b %-d"),
                last.strftime("%b %-d")
            )
        }
    }
}

fn open_plan_item(
    view: &mut CadenceView,
    id: ScheduleItemId,
    window: &mut Window,
    cx: &mut Context<'_, CadenceView>,
) {
    match id {
        ScheduleItemId::Span(id) => view.edit_span(id, window, cx),
        ScheduleItemId::Milestone(id) => view.edit_task(Some(id), true, window, cx),
        ScheduleItemId::Occurrence(id) => {
            if let Ok(Some(event)) = view.repository.occurrence(id) {
                view.inspect_event(id, event.date(), window, cx);
            }
        }
    }
}

pub(super) fn render_mark(
    span: BarSpan,
    marker: bool,
    color: gpui_kit::Hsla,
    top: f32,
) -> gpui_kit::Div {
    let mark = div().absolute().left(relative(span.left)).top(px(top));
    if marker {
        mark.w(px(14.0))
            .ml(px(-7.0))
            .mt(px(-3.0))
            .text_sm()
            .text_center()
            .text_color(color)
            .child("◆")
    } else {
        mark.w(relative(span.width))
            .min_w(px(1.0))
            .h(px(if top < 30.0 { 13.0 } else { 3.0 }))
            .rounded_sm()
            .bg(color)
    }
}

pub(super) fn render_links(
    view: &CadenceView,
    positions: &TimelinePositions,
    plan: &ChartPlan<'_>,
    label_width: f32,
    cx: &Context<'_, CadenceView>,
) -> impl IntoElement {
    let links = view
        .repository
        .planning()
        .tasks
        .dependencies
        .iter()
        .filter_map(|link| {
            let &(from_row, from) = positions.get(&link.predecessor)?;
            let &(to_row, to) = positions.get(&link.successor)?;
            let start = from.left + from.width;
            let end = to.left;
            let bend = if end >= start {
                f32::midpoint(start, end)
            } else {
                (start + 0.018).min(1.0)
            };
            let from_y = f32::from(from_row).mul_add(ROW_HEIGHT, 22.0);
            let to_y = f32::from(to_row).mul_add(ROW_HEIGHT, 22.0);
            let color = if plan.warnings.contains_key(&link.successor) {
                cx.theme().warning.opacity(0.8)
            } else {
                cx.theme().muted_foreground.opacity(0.62)
            };
            Some(
                div()
                    .absolute()
                    .inset_0()
                    .child(horizontal_line(start, bend, from_y, color))
                    .child(
                        div()
                            .absolute()
                            .left(relative(bend))
                            .top(px(from_y.min(to_y)))
                            .w(px(1.0))
                            .h(px((from_y - to_y).abs()))
                            .bg(color),
                    )
                    .child(horizontal_line(bend, end, to_y, color))
                    .child(
                        div()
                            .absolute()
                            .left(relative(end))
                            .top(px(to_y - 7.0))
                            .ml(px(if bend < end { -5.0 } else { 2.0 }))
                            .text_xs()
                            .text_color(color)
                            .child(if bend < end { "›" } else { "‹" }),
                    ),
            )
        });
    div()
        .absolute()
        .left(px(label_width))
        .top_0()
        .right_0()
        .bottom_0()
        .overflow_hidden()
        .children(links)
}

fn horizontal_line(first: f32, second: f32, y: f32, color: gpui_kit::Hsla) -> gpui_kit::Div {
    div()
        .absolute()
        .left(relative(first.min(second)))
        .top(px(y))
        .w(relative((first - second).abs()))
        .h(px(1.0))
        .bg(color)
}

pub(super) fn format_baseline_tooltip(previous: &BaselineEntry, event: &EventOccurrence) -> String {
    let start = event.date().to_datetime(event.start_time());
    let end = event.date().to_datetime(event.end_time());
    comparison(previous, start, end)
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::Date;

    #[test]
    fn a_multiday_bar_is_clipped_at_both_edges() {
        let first = Date::constant(2026, 12, 31);
        let axis = TimeAxis::new(vec![first]);
        let range = DateRange::day(first).unwrap();
        let baseline = BaselineEntry {
            id: ScheduleItemId::Span(EventId::new()),
            title: "Trip".into(),
            category_id: crate::domain::CategoryId::new(),
            start: first.yesterday().unwrap().to_datetime(Time::MIN),
            end: first.tomorrow().unwrap().to_datetime(Time::MIN),
        };
        let bar = entry_bar(&axis, &baseline, range).unwrap();
        assert!(bar.left.abs() < f32::EPSILON);
        assert!((bar.width - 1.0).abs() < f32::EPSILON);
    }

    #[test]
    fn baseline_comparison_reports_time_and_duration_changes() {
        let date = Date::constant(2026, 12, 31);
        let start = date.to_datetime(Time::constant(8, 0, 0, 0));
        let end = date.to_datetime(Time::constant(9, 0, 0, 0));
        let baseline = BaselineEntry {
            id: ScheduleItemId::Occurrence(OccurrenceId::Standalone(EventId::new())),
            title: "Draft".into(),
            category_id: crate::domain::CategoryId::new(),
            start,
            end,
        };
        let report = comparison(
            &baseline,
            date.to_datetime(Time::constant(8, 30, 0, 0)),
            end,
        );
        assert!(report.contains("Start +30m · Finish unchanged · Duration −30m"));
    }
}
