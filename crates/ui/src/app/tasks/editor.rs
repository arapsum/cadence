use cadence_core::planning::tasks::{PlanningTask, TaskDetails, TaskKind, TaskPriority, TaskStep};
use gpui_kit::component::{
    ActiveTheme as _, IconName, IndexPath, Selectable as _, Sizable as _, StyledExt as _,
    WindowExt as _,
    button::{Button, ButtonVariants as _},
    checkbox::Checkbox,
    date_picker::{DatePicker, DatePickerState},
    input::{Input, InputState},
    scroll::ScrollableElement as _,
    select::{Select, SelectItem, SelectState},
    window_paddings,
};
use gpui_kit::{
    AnyElement, App, Context, Entity, IntoElement, Render, SharedString, Subscription, WeakEntity,
    Window, div, prelude::*, px,
};

use crate::{
    calendar::CategoryFilter,
    domain::{Event, EventId},
    store::TimetableRepository,
};

use super::{
    super::{state::CadenceView, toolbar::FilterOption},
    dialogs::{date_picker, field, footer},
};

type CategorySelect = Entity<SelectState<Vec<FilterOption>>>;
type PrioritySelect = Entity<SelectState<Vec<PriorityOption>>>;

#[derive(Clone, Copy)]
struct PriorityOption(TaskPriority);

impl SelectItem for PriorityOption {
    type Value = TaskPriority;

    fn title(&self) -> SharedString {
        priority_label(self.0).into()
    }

    fn value(&self) -> &Self::Value {
        &self.0
    }
}

pub(super) const fn priority_label(priority: TaskPriority) -> &'static str {
    match priority {
        TaskPriority::Urgent => "P1 Urgent",
        TaskPriority::High => "P2 High",
        TaskPriority::Medium => "P3 Medium",
        TaskPriority::Normal => "P4 Normal",
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum TaskTab {
    Details,
    Checklist,
}

struct TaskForm {
    id: EventId,
    title: Entity<InputState>,
    duration: Entity<InputState>,
    date: Entity<DatePickerState>,
    category: CategorySelect,
    priority: PrioritySelect,
    deadline: Entity<DatePickerState>,
    prior: Option<PlanningTask>,
    details: TaskDetails,
    milestone: bool,
    scheduled: Option<Event>,
}

struct TaskEditor {
    form: TaskForm,
    tab: TaskTab,
    step_input: Entity<InputState>,
    _deadline_subscription: Subscription,
}

impl TaskForm {
    fn render_identity(&self) -> AnyElement {
        if let Some(scheduled) = &self.scheduled {
            return div()
                .v_flex()
                .gap_1()
                .child(
                    div()
                        .text_sm()
                        .font_medium()
                        .child(scheduled.title().to_owned()),
                )
                .child(div().text_sm().child(format!(
                    "Scheduled {}",
                    scheduled.date().strftime("%b %-d, %Y")
                )))
                .into_any_element();
        }
        div()
            .v_flex()
            .gap_2()
            .child(field(
                "Title",
                Input::new(&self.title).aria_label("Task title"),
            ))
            .child(field(
                "Category",
                Select::new(&self.category).accessibility_label("Task category"),
            ))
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

    fn render_details(&self, cx: &Context<'_, TaskEditor>) -> AnyElement {
        div()
            .v_flex()
            .gap_2()
            .child(self.render_identity())
            .child(
                div()
                    .h_flex()
                    .items_start()
                    .gap_2()
                    .child(
                        div()
                            .debug_selector(|| "task-priority".into())
                            .flex_1()
                            .min_w_0()
                            .child(field(
                                "Priority",
                                Select::new(&self.priority)
                                    .w_full()
                                    .accessibility_label("Task priority"),
                            )),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(field("Deadline", self.render_deadline(cx))),
                    ),
            )
            .into_any_element()
    }

    fn render_deadline(&self, cx: &Context<'_, TaskEditor>) -> impl IntoElement {
        let assigned = self.deadline.read(cx).date().is_some();
        let deadline = self.deadline.clone();
        div()
            .h_flex()
            .gap_1()
            .child(
                div()
                    .debug_selector(|| "task-deadline".into())
                    .flex_1()
                    .min_w_0()
                    .child(
                        DatePicker::new(&self.deadline)
                            .w_full()
                            .placeholder("No deadline")
                            .accessibility_label("Task deadline"),
                    ),
            )
            .when(assigned, |this| {
                this.child(
                    Button::new("task-clear-deadline")
                        .debug_selector(|| "task-clear-deadline".into())
                        .ghost()
                        .small()
                        .icon(IconName::Close)
                        .tooltip("Clear deadline")
                        .on_click(move |_, window, app| {
                            deadline.update(app, |date, cx| {
                                date.set_date(gpui_kit::base::Date::Single(None), window, cx);
                            });
                        }),
                )
            })
    }

    fn draft(&self, app: &App) -> Result<(PlanningTask, TaskDetails), String> {
        let details = TaskDetails {
            completed_at: self.details.completed_at,
            priority: self
                .priority
                .read(app)
                .selected_value()
                .copied()
                .unwrap_or_default(),
            deadline: self.deadline.read(app).date().start(),
            checklist: self.details.checklist.clone(),
        };
        if self.scheduled.is_some()
            && let Some(task) = &self.prior
        {
            return Ok((task.clone(), details));
        }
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
                .ok_or("Choose a milestone date.")?;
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
                        .map_err(|_| "Enter the duration as whole minutes.")?,
                )
            };
            TaskKind::Timed { duration_minutes }
        };
        Ok((
            PlanningTask {
                id: self.id,
                title,
                category_id,
                kind,
            },
            details,
        ))
    }
}

impl TaskEditor {
    fn draft(&self, app: &App) -> Result<(PlanningTask, TaskDetails), String> {
        let (task, mut details) = self.form.draft(app)?;
        if let Some(step) = self.pending_step(app) {
            details.checklist.push(step);
        }
        Ok((task, details))
    }

    fn pending_step(&self, app: &App) -> Option<TaskStep> {
        let value = self.step_input.read(app).value();
        let title = value.trim();
        (!title.is_empty()).then(|| TaskStep {
            id: EventId::new(),
            title: title.to_owned(),
            complete: false,
        })
    }

    fn add_step(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(step) = self.pending_step(cx) else {
            return;
        };
        self.form.details.checklist.push(step);
        self.step_input.update(cx, |input, cx| {
            input.set_value("", window, cx);
            input.focus(window, cx);
        });
        cx.notify();
    }

    fn render_checklist(&self, cx: &Context<'_, Self>) -> AnyElement {
        let (complete, total) = self.form.details.checklist_progress();
        div()
            .v_flex()
            .gap_2()
            .when(total > 0, |this| {
                this.child(
                    div()
                        .text_sm()
                        .debug_selector(|| "task-checklist-progress".into())
                        .text_color(cx.theme().muted_foreground)
                        .child(format!("{complete} of {total} steps complete")),
                )
            })
            .child(
                div()
                    .h_flex()
                    .gap_2()
                    .child(
                        div()
                            .debug_selector(|| "task-step-input".into())
                            .flex_1()
                            .min_w_0()
                            .child(Input::new(&self.step_input).aria_label("New checklist step")),
                    )
                    .child(
                        Button::new("task-add-step")
                            .debug_selector(|| "task-add-step".into())
                            .small()
                            .outline()
                            .label("Add step")
                            .on_click(
                                cx.listener(|editor, _, window, cx| editor.add_step(window, cx)),
                            ),
                    ),
            )
            .children(
                self.form
                    .details
                    .checklist
                    .iter()
                    .enumerate()
                    .map(|(index, step)| render_step(step, index, cx)),
            )
            .into_any_element()
    }
}

impl Render for TaskEditor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let window_insets = window_paddings(window);
        let max_height =
            (window.viewport_size().height - window_insets.top - window_insets.bottom - px(176.0))
                .max(px(120.0));
        let body = match self.tab {
            TaskTab::Details => self.form.render_details(cx),
            TaskTab::Checklist => self.render_checklist(cx),
        };
        div()
            .debug_selector(|| "task-editor".into())
            .v_flex()
            .gap_2()
            .child(
                div().h_flex().gap_1().children(
                    [
                        (TaskTab::Details, "task-editor-details", "Details"),
                        (TaskTab::Checklist, "task-editor-checklist", "Checklist"),
                    ]
                    .map(|(tab, id, label)| {
                        Button::new(id)
                            .debug_selector(move || id.into())
                            .ghost()
                            .small()
                            .selected(self.tab == tab)
                            .label(label)
                            .on_click(cx.listener(move |editor, _, _, cx| {
                                editor.tab = tab;
                                cx.notify();
                            }))
                    }),
                ),
            )
            .child(
                div()
                    .v_flex()
                    .max_h(max_height)
                    .child(body)
                    .overflow_y_scrollbar()
                    .id(if self.tab == TaskTab::Details {
                        "task-details-scroll"
                    } else {
                        "task-checklist-scroll"
                    }),
            )
    }
}

fn render_step(step: &TaskStep, index: usize, cx: &Context<'_, TaskEditor>) -> impl IntoElement {
    let id = step.id;
    div()
        .id(format!("task-step-{}", id.as_uuid()))
        .h_flex()
        .gap_2()
        .child(
            Checkbox::new("check-step")
                .debug_selector(move || format!("check-task-step-{index}"))
                .checked(step.complete)
                .accessibility_label(step.title.clone())
                .on_click(cx.listener(move |editor, state, _, cx| {
                    if let Some(step) = editor
                        .form
                        .details
                        .checklist
                        .iter_mut()
                        .find(|step| step.id == id)
                    {
                        step.complete = *state;
                        cx.notify();
                    }
                })),
        )
        .child(div().flex_1().min_w_0().text_sm().child(step.title.clone()))
        .child(
            Button::new("remove-step")
                .ghost()
                .small()
                .icon(IconName::Close)
                .tooltip("Remove step")
                .on_click(cx.listener(move |editor, _, _, cx| {
                    editor.form.details.checklist.retain(|step| step.id != id);
                    cx.notify();
                })),
        )
}

impl CadenceView {
    pub(in crate::app) fn edit_task(
        &self,
        id: Option<EventId>,
        milestone: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if !self.is_calendar_editable()
            || id.is_some_and(|id| self.repository.planning().tasks.task(id).is_none())
        {
            return;
        }
        let form = create_form(self, id, milestone, window, cx);
        let title = match (id.is_some(), form.milestone, form.scheduled.is_some()) {
            (false, false, _) => "New task",
            (false, true, _) => "New milestone",
            (true, _, true) => "Task details",
            (true, false, false) => "Edit task",
            (true, true, false) => "Edit milestone",
        };
        let removable = id.filter(|_| form.scheduled.is_none());
        let step_input = cx.new(|cx| InputState::new(window, cx).placeholder("Checklist step"));
        let editor = cx.new(|cx| {
            let subscription = cx.observe(&form.deadline, |_, _, cx| cx.notify());
            TaskEditor {
                form,
                tab: TaskTab::Details,
                step_input,
                _deadline_subscription: subscription,
            }
        });
        let owner = cx.entity().downgrade();
        window.open_dialog(cx, move |dialog, _, _| {
            let content_editor = editor.clone();
            let save_editor = editor.clone();
            let save_owner = owner.clone();
            let remove_owner = owner.clone();
            dialog
                .title(title)
                .w(px(424.0))
                .content(move |content, _, _| content.child(content_editor.clone()))
                .footer(footer("Save").when_some(removable, |this, id| {
                    this.child(delete_task_button(id, remove_owner))
                }))
                .on_ok(move |_, window, app| {
                    let draft = save_editor.read(app).draft(app);
                    save_owner
                        .update(app, |view, cx| match draft {
                            Err(error) => {
                                view.show_error(error, window, cx);
                                false
                            }
                            Ok((task, details)) => {
                                let saved = save_task(view, task, details, window, cx);
                                if saved && id.is_none() {
                                    view.task_ui.show_completed = false;
                                    cx.notify();
                                }
                                saved
                            }
                        })
                        .unwrap_or(false)
                })
        });
    }
}

fn save_task(
    view: &mut CadenceView,
    task: PlanningTask,
    details: TaskDetails,
    window: &mut Window,
    cx: &mut Context<'_, CadenceView>,
) -> bool {
    view.commit_plan(window, cx, move |repo| {
        let board = &mut repo.planning_mut().tasks;
        let id = task.id;
        if let Some(existing) = board.items.iter_mut().find(|existing| existing.id == id) {
            *existing = task;
        } else {
            board.items.push(task);
        }
        board.set_task_details(id, details)
    })
}

fn create_form(
    view: &CadenceView,
    id: Option<EventId>,
    milestone: bool,
    window: &mut Window,
    cx: &mut Context<'_, CadenceView>,
) -> TaskForm {
    let board = &view.repository.planning().tasks;
    let prior = id.and_then(|id| board.task(id)).cloned();
    let details = id
        .and_then(|id| board.task_details(id))
        .cloned()
        .unwrap_or_default();
    let scheduled = id.and_then(|id| view.repository.event(id).ok().flatten());
    let kind = prior.as_ref().map(|task| task.kind);
    let milestone = kind.map_or(milestone, |kind| matches!(kind, TaskKind::Milestone { .. }));
    let date = match kind {
        Some(TaskKind::Milestone { date }) => date,
        _ => view.state.selected_date(),
    };
    let duration = match kind {
        Some(TaskKind::Timed {
            duration_minutes: Some(minutes),
        }) => minutes.to_string(),
        _ => String::new(),
    };
    let title = prior
        .as_ref()
        .map_or(String::new(), |task| task.title.clone());
    TaskForm {
        id: id.unwrap_or_default(),
        title: cx.new(|cx| InputState::new(window, cx).default_value(title)),
        duration: cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(duration)
                .placeholder("Optional · defaults to 60")
        }),
        date: date_picker(view, Some(date), window, cx),
        category: category_select(view, prior.as_ref(), window, cx),
        priority: priority_select(details.priority, window, cx),
        deadline: date_picker(view, details.deadline, window, cx),
        prior,
        details,
        milestone,
        scheduled,
    }
}

fn category_select(
    view: &CadenceView,
    prior: Option<&PlanningTask>,
    window: &mut Window,
    cx: &mut Context<'_, CadenceView>,
) -> CategorySelect {
    let options = view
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
    let preferred = prior.map_or_else(
        || view.state.category_filter(),
        |task| CategoryFilter::Only(task.category_id),
    );
    let index = options
        .iter()
        .position(|option| option.filter == preferred)
        .or_else(|| (!options.is_empty()).then_some(0))
        .map(IndexPath::new);
    cx.new(|cx| SelectState::new(options, index, window, cx))
}

fn priority_select(
    priority: TaskPriority,
    window: &mut Window,
    cx: &mut Context<'_, CadenceView>,
) -> PrioritySelect {
    let options = [
        TaskPriority::Urgent,
        TaskPriority::High,
        TaskPriority::Medium,
        TaskPriority::Normal,
    ]
    .map(PriorityOption);
    let index = options
        .iter()
        .position(|option| option.0 == priority)
        .map(IndexPath::new);
    cx.new(|cx| SelectState::new(options.to_vec(), index, window, cx))
}

fn delete_task_button(id: EventId, owner: WeakEntity<CadenceView>) -> Button {
    Button::new("remove-task")
        .ghost()
        .danger()
        .label("Delete")
        .on_click(move |_, window, app| {
            owner
                .update(app, |view, cx| {
                    if view.commit_plan(window, cx, move |repo| {
                        if repo.event(id).map_err(|error| error.to_string())?.is_some() {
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
