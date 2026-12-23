use std::collections::BTreeSet;

use cadence_core::planning::tasks::TaskDependency;
use gpui_kit::component::{
    ActiveTheme as _, Selectable as _, Sizable as _, StyledExt as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    date_picker::{DatePicker, DatePickerState},
    dialog::{DialogAction, DialogClose, DialogFooter},
    input::{Input, InputState},
    scroll::ScrollableElement as _,
};
use gpui_kit::{Context, Entity, IntoElement, Render, Window, div, prelude::*, px};
use jiff::civil::{Date, Time};

use crate::domain::{EventId, format_time};

use super::super::{presentation::local_timezone, state::CadenceView};

impl CadenceView {
    pub(in crate::app) fn open_task_schedule(
        &self,
        id: EventId,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(task) = self.repository.planning().tasks.task(id) else {
            return;
        };
        let title = format!("Schedule {}", task.title);
        let date = date_picker(self, Some(self.state.selected_date()), window, cx);
        let start = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(format_time(
                    self.settings.day_start(),
                    crate::domain::ClockFormat::TwentyFourHour,
                ))
                .placeholder("HH:MM")
        });
        let owner = cx.entity().downgrade();
        window.open_dialog(cx, move |dialog, _, _| {
            let content_date = date.clone();
            let content_start = start.clone();
            let save_date = date.clone();
            let save_start = start.clone();
            let owner = owner.clone();
            dialog
                .title(title.clone())
                .content(move |content, _, _| {
                    content.child(
                        div()
                            .v_flex()
                            .gap_3()
                            .child(field("Date", DatePicker::new(&content_date).w_full()))
                            .child(field(
                                "Start time (24-hour)",
                                Input::new(&content_start).aria_label("Start time"),
                            )),
                    )
                })
                .footer(footer("Schedule"))
                .on_ok(move |_, window, app| {
                    let date = save_date.read(app).date().start();
                    let start = save_start.read(app).value().trim().parse::<Time>();
                    owner
                        .update(app, |view, cx| {
                            if let (Some(date), Ok(start)) = (date, start) {
                                view.schedule_task(id, date, start, window, cx)
                            } else {
                                view.show_error(
                                    "Choose a date and enter a start time such as 09:30.",
                                    window,
                                    cx,
                                );
                                false
                            }
                        })
                        .unwrap_or(false)
                })
        });
    }

    pub(in crate::app) fn open_task_dependencies(
        &self,
        id: EventId,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let board = &self.repository.planning().tasks;
        let Some(successor) = board.task(id) else {
            return;
        };
        let title = format!("Dependencies for {}", successor.title);
        let options = board
            .items
            .iter()
            .filter(|task| task.id != id)
            .map(|task| (task.id, task.title.clone()))
            .collect();
        let checked = board.predecessors(id).collect();
        let editor = cx.new(|_| DependencyFields { options, checked });
        let owner = cx.entity().downgrade();
        window.open_dialog(cx, move |dialog, _, _| {
            let content_editor = editor.clone();
            let save_editor = editor.clone();
            let owner = owner.clone();
            dialog
                .title(title.clone())
                .content(move |content, _, _| content.child(content_editor.clone()))
                .footer(footer("Save links"))
                .on_ok(move |_, window, app| {
                    let links = save_editor.read(app).checked.clone();
                    owner
                        .update(app, |view, cx| {
                            view.commit_plan(window, cx, move |repo| {
                                let board = &mut repo.planning_mut().tasks;
                                board.dependencies.retain(|link| link.successor != id);
                                board
                                    .dependencies
                                    .extend(links.into_iter().map(|predecessor| TaskDependency {
                                        predecessor,
                                        successor: id,
                                    }));
                                Ok(())
                            })
                        })
                        .unwrap_or(false)
                })
        });
    }
}

struct DependencyFields {
    options: Vec<(EventId, String)>,
    checked: BTreeSet<EventId>,
}

impl Render for DependencyFields {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        div()
            .v_flex()
            .gap_2()
            .child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(if self.options.is_empty() {
                        "Add another task to link it."
                    } else {
                        "Choose tasks that should finish first."
                    }),
            )
            .child(
                div()
                    .v_flex()
                    .gap_1()
                    .max_h(px(240.0))
                    .children(self.options.iter().map(|(id, title)| {
                        let id = *id;
                        let checked = self.checked.contains(&id);
                        Button::new(format!("predecessor-{}", id.as_uuid()))
                            .outline()
                            .small()
                            .selected(checked)
                            .label(title.clone())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if !this.checked.remove(&id) {
                                    this.checked.insert(id);
                                }
                                cx.notify();
                            }))
                    }))
                    .overflow_y_scrollbar()
                    .id("task-predecessors"),
            )
    }
}

pub(super) fn date_picker(
    view: &CadenceView,
    date: Option<Date>,
    window: &mut Window,
    cx: &mut Context<'_, CadenceView>,
) -> Entity<DatePickerState> {
    cx.new(|cx| {
        let mut state = DatePickerState::new(window, cx)
            .first_day_of_week(view.settings.week_starts_on().weekday())
            .time_zone(local_timezone(&view.settings));
        if let Some(date) = date {
            state.set_date(date, window, cx);
        }
        state
    })
}

pub(super) fn field(label: &'static str, child: impl IntoElement) -> impl IntoElement {
    div()
        .v_flex()
        .gap_1()
        .child(div().text_sm().font_medium().child(label))
        .child(child)
}

pub(super) fn footer(label: &'static str) -> DialogFooter {
    DialogFooter::new()
        .child(DialogClose::new().child(Button::new("task-cancel").outline().label("Cancel")))
        .child(
            DialogAction::new().child(
                Button::new("task-save")
                    .debug_selector(|| "task-save".into())
                    .primary()
                    .label(label),
            ),
        )
}
