mod dialogs;
mod drag;
mod editor;

#[cfg(test)]
mod tests;

use std::cmp::Reverse;

use cadence_core::planning::tasks::{PlanningTask, TaskDetails, TaskKind, TaskPriority};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, IconName, Selectable as _, Sizable as _, StyledExt as _,
    button::{Button, ButtonVariants as _},
    checkbox::Checkbox,
    menu::{DropdownMenu as _, PopupMenuItem},
    scroll::ScrollableElement as _,
    tooltip::Tooltip,
};
use gpui_kit::{AnyElement, Context, IntoElement, Window, div, prelude::*, px};
use jiff::civil::Date;

use crate::{
    domain::{Event, EventId, OccurrenceId},
    store::TimetableRepository,
};

use super::{presentation::local_date_time, state::CadenceView};

pub(super) use drag::{InboxDrag, TaskDropPreview, render_drop_preview};

#[derive(Default)]
pub(super) struct TaskUi {
    open: bool,
    show_all: bool,
    show_completed: bool,
    pub(super) baseline: Option<EventId>,
    pub(super) drop_preview: Option<TaskDropPreview>,
}

struct InboxItem<'a> {
    task: &'a PlanningTask,
    details: &'a TaskDetails,
    event: Option<Event>,
}

impl InboxItem<'_> {
    const fn can_schedule(&self) -> bool {
        !self.details.is_complete()
            && self.event.is_none()
            && matches!(self.task.kind, TaskKind::Timed { .. })
    }
}

impl CadenceView {
    pub(in crate::app) fn open_tasks(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) {
        if self.is_interactive() {
            self.task_ui.open = !self.task_ui.open;
            cx.notify();
        }
    }

    fn set_task_completion(
        &mut self,
        id: EventId,
        complete: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let now = self.now;
        self.commit_plan(window, cx, move |repo| {
            let board = &mut repo.planning_mut().tasks;
            let mut details = board.task_details(id).cloned().unwrap_or_default();
            if details.is_complete() != complete {
                details.completed_at = complete.then_some(now);
            }
            board.set_task_details(id, details)
        });
    }
}

pub(super) fn render_inbox(view: &CadenceView, cx: &Context<'_, CadenceView>) -> AnyElement {
    if !view.task_ui.open {
        return div().into_any_element();
    }
    let board = &view.repository.planning().tasks;
    let defaults = TaskDetails::default();
    let mut filtered = false;
    let mut items: Vec<_> = board
        .items
        .iter()
        .filter_map(|task| {
            let details = board.task_details(task.id).unwrap_or(&defaults);
            if details.is_complete() != view.task_ui.show_completed {
                return None;
            }
            let event = view.repository.event(task.id).ok().flatten();
            let matches = event.as_ref().map_or_else(
                || view.matches_record(task.category_id, &task.title, None),
                |event| view.matches_record(event.category_id(), event.title(), event.notes()),
            );
            filtered |= !matches && !view.task_ui.show_all;
            (view.task_ui.show_all || matches).then_some(InboxItem {
                task,
                details,
                event,
            })
        })
        .collect();
    sort_inbox(&mut items, view.task_ui.show_completed);
    let enabled = view.is_calendar_editable();
    let empty_label = if filtered {
        "No tasks match the active filters."
    } else if view.task_ui.show_completed {
        "Completed tasks appear here."
    } else {
        "Add a task to schedule it later."
    };
    let (today, _) = local_date_time(view.now, &view.settings);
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
                .children(items.iter().map(|item| task_row(item, today, enabled, cx)))
                .overflow_y_scrollbar()
                .id(if view.task_ui.show_completed {
                    "completed-inbox-scroll"
                } else {
                    "active-inbox-scroll"
                }),
        )
        .into_any_element()
}

fn sort_inbox(items: &mut [InboxItem<'_>], completed: bool) {
    if completed {
        items.sort_by_key(|item| Reverse(item.details.completed_at));
    } else {
        items.sort_by_key(|item| (item.details.priority, !item.can_schedule()));
    }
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
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_sm()
                .font_semibold()
                .truncate()
                .child("Task inbox"),
        )
        .child(
            div().h_flex().gap_1().children(
                [
                    (false, "active-tasks", "Active"),
                    (true, "completed-tasks", "Completed"),
                ]
                .map(|(completed, id, label)| {
                    Button::new(id)
                        .debug_selector(move || id.into())
                        .ghost()
                        .small()
                        .compact()
                        .selected(view.task_ui.show_completed == completed)
                        .label(label)
                        .on_click(cx.listener(move |view, _, _, cx| {
                            view.task_ui.show_completed = completed;
                            cx.notify();
                        }))
                }),
            ),
        )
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
        .child(inbox_menu(view.task_ui.show_all, enabled, filtered, cx))
        .child(
            Button::new("close-task-inbox")
                .ghost()
                .small()
                .icon(IconName::Close)
                .tooltip("Close task inbox")
                .on_click(cx.listener(|view, _, window, cx| view.open_tasks(window, cx))),
        )
}

fn inbox_menu(
    show_all: bool,
    enabled: bool,
    filtered: bool,
    cx: &Context<'_, CadenceView>,
) -> impl IntoElement {
    let owner = cx.entity().downgrade();
    Button::new("task-inbox-menu")
        .ghost()
        .small()
        .icon(IconName::Ellipsis)
        .tooltip("Task inbox options")
        .dropdown_menu(move |menu, _, _| {
            let milestone = owner.clone();
            let filters = owner.clone();
            menu.item(
                PopupMenuItem::new("New milestone")
                    .disabled(!enabled)
                    .on_click(move |_, window, app| {
                        milestone
                            .update(app, |view, cx| view.edit_task(None, true, window, cx))
                            .ok();
                    }),
            )
            .when(filtered || show_all, |menu| {
                menu.item(
                    PopupMenuItem::new(if show_all {
                        "Apply filters"
                    } else {
                        "Show all tasks"
                    })
                    .on_click(move |_, _, app| {
                        filters
                            .update(app, |view, cx| {
                                view.task_ui.show_all = !show_all;
                                cx.notify();
                            })
                            .ok();
                    }),
                )
            })
        })
}

fn task_row(
    item: &InboxItem<'_>,
    today: Date,
    enabled: bool,
    cx: &Context<'_, CadenceView>,
) -> AnyElement {
    let id = item.task.id;
    let title = item
        .event
        .as_ref()
        .map_or(item.task.title.as_str(), Event::title);
    let completed = item.details.is_complete();
    let completion_label = format!("{} {title}", if completed { "Reopen" } else { "Complete" });
    div()
        .id(format!("inbox-task-{}", id.as_uuid()))
        .debug_selector(move || format!("inbox-task-{}", id.as_uuid()))
        .h_flex()
        .gap_1()
        .px_2()
        .py_1()
        .border_t_1()
        .border_color(cx.theme().border.opacity(0.5))
        .child(
            Checkbox::new("task-complete")
                .debug_selector(move || format!("task-complete-{}", id.as_uuid()))
                .accessibility_label(completion_label)
                .checked(completed)
                .disabled(!enabled)
                .on_click(cx.listener(move |view, complete, window, cx| {
                    view.set_task_completion(id, *complete, window, cx);
                })),
        )
        .child(task_label(item, title, today, enabled, cx))
        .when(item.can_schedule(), |this| {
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
                .debug_selector(move || format!("task-details-{}", id.as_uuid()))
                .ghost()
                .small()
                .compact()
                .disabled(!enabled)
                .label("Details")
                .on_click(cx.listener(move |view, _, window, cx| {
                    view.edit_task(Some(id), false, window, cx);
                })),
        )
        .child(task_menu(item, enabled, cx))
        .into_any_element()
}

fn task_label(
    item: &InboxItem<'_>,
    title: &str,
    today: Date,
    enabled: bool,
    cx: &Context<'_, CadenceView>,
) -> impl IntoElement {
    let drag = InboxDrag {
        id: item.task.id,
        title: title.to_owned(),
    };
    let status = task_status(item, today);
    let overdue = item.details.is_overdue(today);
    let priority = editor::priority_label(item.details.priority);
    let tooltip = format!("{title}\n{priority}\n{status}");
    let title = title.to_owned();
    div()
        .id("task-drag-handle")
        .debug_selector(|| "task-drag-handle".into())
        .v_flex()
        .flex_1()
        .min_w_0()
        .tooltip(move |window, app| Tooltip::new(tooltip.clone()).build(window, app))
        .when(item.can_schedule() && enabled, |this| {
            this.cursor_grab().on_drag(drag, |payload, _, _, app| {
                app.new(|_| drag::TaskAvatar(payload.title.clone()))
            })
        })
        .child(div().text_sm().font_medium().truncate().child(title))
        .child(
            div()
                .text_xs()
                .truncate()
                .text_color(if overdue {
                    cx.theme().danger
                } else {
                    cx.theme().muted_foreground
                })
                .child(status),
        )
}

fn task_status(item: &InboxItem<'_>, today: Date) -> String {
    let mut fields = Vec::with_capacity(4);
    if item.details.priority != TaskPriority::Normal {
        fields.push(editor::priority_label(item.details.priority).to_owned());
    }
    if let Some(deadline) = item.details.deadline {
        let prefix = if item.details.is_overdue(today) {
            "Overdue"
        } else {
            "Due"
        };
        fields.push(format!("{prefix} {}", deadline.strftime("%b %-d")));
    }
    let (done, total) = item.details.checklist_progress();
    if total > 0 {
        fields.push(format!("{done}/{total} steps"));
    }
    if let Some(event) = &item.event {
        fields.push(format!("Scheduled {}", event.date().strftime("%b %-d")));
    } else {
        match item.task.kind {
            TaskKind::Milestone { date } => {
                fields.push(format!("Milestone {}", date.strftime("%b %-d")));
            }
            TaskKind::Timed { duration_minutes } => {
                let minutes =
                    duration_minutes.unwrap_or(cadence_core::planning::tasks::DEFAULT_TASK_MINUTES);
                fields.push(if item.details.is_complete() {
                    format!("{minutes} min")
                } else {
                    format!("{minutes} min · Drag to Week or Day")
                });
            }
        }
    }
    fields.join(" · ")
}

fn task_menu(
    item: &InboxItem<'_>,
    enabled: bool,
    cx: &Context<'_, CadenceView>,
) -> impl IntoElement {
    let id = item.task.id;
    let date = item.event.as_ref().map(Event::date);
    let owner = cx.entity().downgrade();
    Button::new("task-menu")
        .ghost()
        .small()
        .disabled(!enabled)
        .icon(IconName::Ellipsis)
        .tooltip("More task actions")
        .dropdown_menu(move |menu, _, _| {
            let inspect = owner.clone();
            let links = owner.clone();
            menu.when_some(date, |menu, date| {
                menu.item(PopupMenuItem::new("Open calendar event").on_click(
                    move |_, window, app| {
                        inspect
                            .update(app, |view, cx| {
                                view.inspect_event(OccurrenceId::Standalone(id), date, window, cx);
                            })
                            .ok();
                    },
                ))
            })
            .item(
                PopupMenuItem::new("Dependencies").on_click(move |_, window, app| {
                    links
                        .update(app, |view, cx| view.open_task_dependencies(id, window, cx))
                        .ok();
                }),
            )
        })
}
