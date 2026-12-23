use std::collections::BTreeSet;

use cadence_core::planning::tasks::{PlanningTask, TaskDependency, TaskKind};
use gpui_kit::component::{
    ActiveTheme as _, IndexPath, Selectable as _, Sizable as _, StyledExt as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    date_picker::{DatePicker, DatePickerState},
    dialog::{DialogAction, DialogClose, DialogFooter},
    input::{Input, InputState},
    scroll::ScrollableElement as _,
    select::{Select, SelectState},
};
use gpui_kit::{AnyElement, Context, Entity, IntoElement, Render, Window, div, prelude::*, px};
use jiff::civil::{Date, Time};

use crate::{
    calendar::CategoryFilter,
    domain::{EventId, format_time},
    store::TimetableRepository,
};

use super::super::{presentation::local_timezone, state::CadenceView, toolbar::FilterOption};

struct TaskFields {
    title: Entity<InputState>,
    duration: Entity<InputState>,
    date: Entity<DatePickerState>,
    category: Entity<SelectState<Vec<FilterOption>>>,
    milestone: bool,
}

impl TaskFields {
    fn render(&self) -> AnyElement {
        div()
            .v_flex()
            .gap_3()
            .child(field(
                "Title",
                Input::new(&self.title).aria_label("Task title"),
            ))
            .child(field("Category", Select::new(&self.category)))
            .when(self.milestone, |this| {
                this.child(field(
                    "Milestone date",
                    DatePicker::new(&self.date).w_full(),
                ))
            })
            .when(!self.milestone, |this| {
                this.child(field(
                    "Duration in minutes",
                    Input::new(&self.duration).aria_label("Optional duration in minutes"),
                ))
            })
            .into_any_element()
    }

    fn draft(&self, id: EventId, app: &gpui_kit::App) -> Result<PlanningTask, String> {
        let title = self.title.read(app).value().trim().to_owned();
        let category_id = match self.category.read(app).selected_value() {
            Some(CategoryFilter::Only(category)) => *category,
            _ => return Err("Choose a category.".to_owned()),
        };
        let kind = if self.milestone {
            let date = self
                .date
                .read(app)
                .date()
                .start()
                .ok_or_else(|| "Choose a milestone date.".to_owned())?;
            TaskKind::Milestone { date }
        } else {
            let value = self.duration.read(app).value();
            let duration_minutes = if value.trim().is_empty() {
                None
            } else {
                Some(
                    value
                        .trim()
                        .parse()
                        .map_err(|_| "Enter the duration as whole minutes.".to_owned())?,
                )
            };
            TaskKind::Timed { duration_minutes }
        };
        Ok(PlanningTask {
            id,
            title,
            category_id,
            kind,
        })
    }
}

impl CadenceView {
    pub(in crate::app) fn edit_task(
        &self,
        id: Option<EventId>,
        milestone: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if !self.is_calendar_editable() {
            return;
        }
        let prior = id
            .and_then(|id| self.repository.planning().tasks.task(id))
            .cloned();
        let milestone = prior.as_ref().map_or(milestone, |task| {
            matches!(task.kind, TaskKind::Milestone { .. })
        });
        let date = match prior.as_ref().map(|task| task.kind) {
            Some(TaskKind::Milestone { date }) => date,
            _ => self.state.selected_date(),
        };
        let duration = match prior.as_ref().map(|task| task.kind) {
            Some(TaskKind::Timed {
                duration_minutes: Some(minutes),
            }) => minutes.to_string(),
            _ => String::new(),
        };
        let options = self
            .repository
            .categories()
            .unwrap_or_default()
            .into_iter()
            .map(|category| FilterOption {
                filter: CategoryFilter::Only(category.id()),
                label: category.name().to_owned().into(),
                color: Some(category.color_token()),
            })
            .collect::<Vec<_>>();
        let preferred = prior.as_ref().map_or_else(
            || self.state.category_filter(),
            |task| CategoryFilter::Only(task.category_id),
        );
        let category_index = options
            .iter()
            .position(|option| option.filter == preferred)
            .or_else(|| (!options.is_empty()).then_some(0))
            .map(IndexPath::new);
        let title = prior
            .as_ref()
            .map_or(String::new(), |task| task.title.clone());
        let fields = std::rc::Rc::new(TaskFields {
            title: cx.new(|cx| InputState::new(window, cx).default_value(title)),
            duration: cx.new(|cx| {
                InputState::new(window, cx)
                    .default_value(duration)
                    .placeholder("Optional · defaults to 60")
            }),
            date: date_picker(self, date, window, cx),
            category: cx.new(|cx| SelectState::new(options, category_index, window, cx)),
            milestone,
        });
        let owner = cx.entity().downgrade();
        let id_to_save = id.unwrap_or_default();
        window.open_dialog(cx, move |dialog, _, _| {
            let fields_content = fields.clone();
            let fields_save = fields.clone();
            let owner_save = owner.clone();
            let owner_remove = owner.clone();
            dialog
                .title(match (id.is_some(), milestone) {
                    (false, false) => "New task",
                    (false, true) => "New milestone",
                    (true, false) => "Edit task",
                    (true, true) => "Edit milestone",
                })
                .content(move |content, _, _| content.child(fields_content.render()))
                .footer(footer("Save").when_some(id, |this, id| {
                    this.child(delete_task_button(id, owner_remove))
                }))
                .on_ok(move |_, window, app| {
                    let draft = fields_save.draft(id_to_save, app);
                    owner_save
                        .update(app, |view, cx| match draft {
                            Err(error) => {
                                view.show_error(error, window, cx);
                                false
                            }
                            Ok(task) => view.commit_plan(window, cx, move |repo| {
                                let items = &mut repo.planning_mut().tasks.items;
                                if let Some(existing) =
                                    items.iter_mut().find(|existing| existing.id == task.id)
                                {
                                    *existing = task;
                                } else {
                                    items.push(task);
                                }
                                Ok(())
                            }),
                        })
                        .unwrap_or(false)
                })
        });
    }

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
        let date = date_picker(self, self.state.selected_date(), window, cx);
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

fn delete_task_button(id: EventId, owner: gpui_kit::WeakEntity<CadenceView>) -> Button {
    Button::new("remove-task")
        .ghost()
        .danger()
        .label("Delete")
        .on_click(move |_, window, app| {
            owner
                .update(app, |view, cx| {
                    if view.commit_plan(window, cx, move |repo| {
                        if repo.event(id).map_err(|e| e.to_string())?.is_some() {
                            return Err(
                                "Delete the scheduled event before removing its task.".to_owned()
                            );
                        }
                        repo.planning_mut().tasks.remove(id);
                        Ok(())
                    }) {
                        window.close_dialog(cx);
                    }
                })
                .ok();
        })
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

fn date_picker(
    view: &CadenceView,
    date: Date,
    window: &mut Window,
    cx: &mut Context<'_, CadenceView>,
) -> Entity<DatePickerState> {
    cx.new(|cx| {
        let mut state = DatePickerState::new(window, cx)
            .first_day_of_week(view.settings.week_starts_on().weekday())
            .time_zone(local_timezone(&view.settings));
        state.set_date(date, window, cx);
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
        .child(DialogAction::new().child(Button::new("task-save").primary().label(label)))
}
