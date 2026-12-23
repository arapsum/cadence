mod dialogs;
mod drag;

use cadence_core::planning::tasks::{PlanningTask, TaskKind};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _, StyledExt as _,
    button::{Button, ButtonVariants as _},
    scroll::ScrollableElement as _,
};
use gpui_kit::{AnyElement, Context, IntoElement, Window, div, prelude::*, px};

use crate::{
    domain::{EventId, OccurrenceId},
    store::TimetableRepository,
};

use super::state::CadenceView;

pub(super) use drag::{InboxDrag, TaskDropPreview, render_drop_preview};

#[derive(Default)]
pub(super) struct TaskUi {
    open: bool,
    show_all: bool,
    pub(super) baseline: Option<EventId>,
    pub(super) drop_preview: Option<TaskDropPreview>,
}

impl CadenceView {
    pub(in crate::app) fn open_tasks(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) {
        if self.is_interactive() {
            self.task_ui.open = !self.task_ui.open;
            cx.notify();
        }
    }
}

pub(super) fn render_inbox(view: &CadenceView, cx: &Context<'_, CadenceView>) -> AnyElement {
    if !view.task_ui.open {
        return div().into_any_element();
    }
    let board = &view.repository.planning().tasks;
    let mut items: Vec<_> = board
        .items
        .iter()
        .filter_map(|task| {
            let event = view.repository.event(task.id).ok().flatten();
            let matches = event.as_ref().map_or_else(
                || view.matches_record(task.category_id, &task.title, None),
                |event| view.matches_record(event.category_id(), event.title(), event.notes()),
            );
            (view.task_ui.show_all || matches).then_some((task, event))
        })
        .collect();
    items.sort_by_key(|(task, event)| {
        event.is_some() || matches!(task.kind, TaskKind::Milestone { .. })
    });
    let enabled = view.is_calendar_editable();
    let filtered = !view.task_ui.show_all && items.len() < board.items.len();
    let empty_label = if filtered {
        "No tasks match the active filters."
    } else {
        "Add a task to schedule it later."
    };
    div()
        .id("task-inbox")
        .debug_selector(|| "task-inbox".into())
        .v_flex()
        .flex_shrink_0()
        .h(px(146.0))
        .border_b_1()
        .border_color(cx.theme().border)
        .child(render_inbox_header(view, enabled, filtered, cx))
        .child(
            div()
                .v_flex()
                .flex_1()
                .min_h_0()
                .when(items.is_empty(), |this| {
                    this.child(
                        div()
                            .p_2()
                            .text_sm()
                            .text_color(cx.theme().muted_foreground)
                            .child(empty_label),
                    )
                })
                .children(
                    items
                        .into_iter()
                        .map(|(task, event)| task_row(task, event.as_ref(), enabled, cx)),
                )
                .overflow_y_scrollbar()
                .id("task-inbox-scroll"),
        )
        .into_any_element()
}

fn render_inbox_header(
    view: &CadenceView,
    enabled: bool,
    filtered: bool,
    cx: &Context<'_, CadenceView>,
) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap_1()
        .px_2()
        .py_1()
        .child(div().flex_1().text_sm().font_semibold().child("Task inbox"))
        .when(filtered || view.task_ui.show_all, |this| {
            this.child(
                Button::new("task-filter-mode")
                    .ghost()
                    .small()
                    .compact()
                    .label(if view.task_ui.show_all {
                        "Apply filters"
                    } else {
                        "Show all"
                    })
                    .on_click(cx.listener(|view, _, _, cx| {
                        view.task_ui.show_all = !view.task_ui.show_all;
                        cx.notify();
                    })),
            )
        })
        .child(
            Button::new("new-task")
                .debug_selector(|| "new-task".into())
                .outline()
                .small()
                .compact()
                .disabled(!enabled)
                .label("New task")
                .on_click(cx.listener(|view, _, window, cx| {
                    view.edit_task(None, false, window, cx);
                })),
        )
        .child(
            Button::new("new-milestone")
                .outline()
                .small()
                .compact()
                .disabled(!enabled)
                .label("Milestone")
                .on_click(cx.listener(|view, _, window, cx| {
                    view.edit_task(None, true, window, cx);
                })),
        )
        .child(
            Button::new("close-task-inbox")
                .ghost()
                .small()
                .compact()
                .label("Close")
                .on_click(cx.listener(|view, _, window, cx| view.open_tasks(window, cx))),
        )
}

fn task_row(
    task: &PlanningTask,
    event: Option<&crate::domain::Event>,
    enabled: bool,
    cx: &Context<'_, CadenceView>,
) -> AnyElement {
    let id = task.id;
    let unscheduled = event.is_none() && matches!(task.kind, TaskKind::Timed { .. });
    let title = event
        .map_or(task.title.as_str(), crate::domain::Event::title)
        .to_owned();
    let date = event.map(crate::domain::Event::date);
    let status = match (date, task.kind) {
        (Some(date), _) => date.strftime("%b %-d").to_string(),
        (None, TaskKind::Milestone { date }) => format!("Milestone · {}", date.strftime("%b %-d")),
        (None, TaskKind::Timed { duration_minutes }) => {
            let minutes =
                duration_minutes.unwrap_or(cadence_core::planning::tasks::DEFAULT_TASK_MINUTES);
            format!("Drag to Week or Day · {minutes} min")
        }
    };
    let drag = InboxDrag {
        id,
        title: title.clone(),
    };
    div()
        .id(format!("inbox-task-{}", id.as_uuid()))
        .debug_selector(|| "inbox-task".into())
        .flex()
        .items_center()
        .gap_1()
        .px_2()
        .py_1()
        .border_t_1()
        .border_color(cx.theme().border.opacity(0.5))
        .child(
            div()
                .id("task-drag-handle")
                .debug_selector(|| "task-drag-handle".into())
                .v_flex()
                .flex_1()
                .min_w_0()
                .when(unscheduled && enabled, |this| {
                    this.cursor_grab().on_drag(drag, |payload, _, _, app| {
                        app.new(|_| drag::TaskAvatar(payload.title.clone()))
                    })
                })
                .child(div().text_sm().font_medium().truncate().child(title))
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .truncate()
                        .child(status),
                ),
        )
        .when(unscheduled, |this| {
            this.child(
                Button::new("schedule-task")
                    .ghost()
                    .small()
                    .compact()
                    .disabled(!enabled)
                    .label("Schedule")
                    .on_click(cx.listener(move |view, _, window, cx| {
                        view.open_task_schedule(id, window, cx);
                    })),
            )
        })
        .child(
            Button::new("edit-task")
                .ghost()
                .small()
                .compact()
                .disabled(!enabled)
                .label(if date.is_some() { "Open" } else { "Edit" })
                .on_click(cx.listener(move |view, _, window, cx| {
                    if let Some(date) = date {
                        view.inspect_event(OccurrenceId::Standalone(id), date, window, cx);
                    } else {
                        view.edit_task(Some(id), false, window, cx);
                    }
                })),
        )
        .child(
            Button::new("task-dependencies")
                .ghost()
                .small()
                .compact()
                .disabled(!enabled)
                .label("Links")
                .on_click(cx.listener(move |view, _, window, cx| {
                    view.open_task_dependencies(id, window, cx);
                })),
        )
        .into_any_element()
}
