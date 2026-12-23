use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{Context, IntoElement, Render, Window, div, prelude::*, px};
use jiff::{
    Timestamp,
    civil::{Date, Time},
};

use crate::{
    calendar::CalendarViewMode,
    domain::{DateRange, Event, EventDraft, EventId, minutes_since_midnight},
    store::TimetableRepository,
};

use super::super::{presentation::day_index, state::CadenceView, style::PIXELS_PER_MINUTE};

#[derive(Clone)]
pub(in crate::app) struct InboxDrag {
    pub(super) id: EventId,
    pub(super) title: String,
}

pub(super) struct TaskAvatar(pub(super) String);

impl Render for TaskAvatar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        div()
            .px_3()
            .py_2()
            .rounded_md()
            .bg(cx.theme().background)
            .border_1()
            .border_color(cx.theme().primary)
            .text_sm()
            .child(self.0.clone())
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::app) struct TaskDropPreview {
    id: EventId,
    surface: CalendarViewMode,
    date: Date,
    start: Time,
    end: Time,
    conflicted: bool,
}

impl CadenceView {
    pub(in crate::app) fn schedule_task(
        &mut self,
        id: EventId,
        date: Date,
        start: Time,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> bool {
        if !self.is_calendar_editable() {
            return false;
        }
        self.commit_plan(window, cx, move |repo| {
            let board = &repo.planning().tasks;
            if board
                .task_details(id)
                .is_some_and(cadence_core::planning::tasks::TaskDetails::is_complete)
            {
                return Err("Reopen this task before scheduling it.".to_owned());
            }
            let task = board
                .task(id)
                .ok_or_else(|| "This task is no longer available.".to_owned())?;
            let end = task.end_time(start).ok_or_else(|| {
                "Choose a start time that fits the task before midnight.".to_owned()
            })?;
            let draft = EventDraft::new(&task.title, date, start, end, task.category_id, None);
            let event =
                Event::new(id, draft, Timestamp::now()).map_err(|error| error.to_string())?;
            repo.create_event(event).map_err(|error| error.to_string())
        })
    }

    fn drop_position(
        &self,
        surface: CalendarViewMode,
        column_width: f32,
        window: &Window,
    ) -> Option<(Date, Time)> {
        let handle = &self.viewport(surface).handle;
        let bounds = handle.bounds();
        let pointer = window.mouse_position();
        if !bounds.contains(&pointer) {
            return None;
        }
        let local = pointer - bounds.origin - handle.offset();
        let range = self.surface_snapshot(surface)?.range;
        slot_at(
            range,
            local.x.as_f32(),
            local.y.as_f32(),
            column_width,
            self.settings.snap_interval().minutes(),
        )
    }

    pub(in crate::app) fn preview_task_drop(
        &mut self,
        payload: &InboxDrag,
        surface: CalendarViewMode,
        column_width: f32,
        window: &Window,
        cx: &mut Context<'_, Self>,
    ) {
        let next = self.task_preview_at(payload, surface, column_width, window);
        if self.task_ui.drop_preview != next {
            self.task_ui.drop_preview = next;
            cx.notify();
        }
    }

    fn task_preview_at(
        &self,
        payload: &InboxDrag,
        surface: CalendarViewMode,
        column_width: f32,
        window: &Window,
    ) -> Option<TaskDropPreview> {
        let (date, start) = self.drop_position(surface, column_width, window)?;
        let board = &self.repository.planning().tasks;
        if board
            .task_details(payload.id)
            .is_some_and(cadence_core::planning::tasks::TaskDetails::is_complete)
        {
            return None;
        }
        let end = board.task(payload.id)?.end_time(start)?;
        if let Some(previous) = self.task_ui.drop_preview
            && previous.id == payload.id
            && previous.surface == surface
            && previous.date == date
            && previous.start == start
            && previous.end == end
        {
            return Some(previous);
        }
        let range = DateRange::day(date).ok()?;
        let conflicted = self
            .repository
            .occurrences(range)
            .ok()?
            .iter()
            .any(|event| {
                event.date() == date && start < event.end_time() && event.start_time() < end
            });
        Some(TaskDropPreview {
            id: payload.id,
            surface,
            date,
            start,
            end,
            conflicted,
        })
    }

    pub(in crate::app) fn finish_task_drop(
        &mut self,
        payload: &InboxDrag,
        surface: CalendarViewMode,
        column_width: f32,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.task_ui.drop_preview = None;
        if let Some((date, start)) = self.drop_position(surface, column_width, window) {
            self.schedule_task(payload.id, date, start, window, cx);
        }
        cx.notify();
    }
}

pub(in crate::app) fn render_drop_preview(
    view: &CadenceView,
    surface: CalendarViewMode,
    column_width: f32,
    cx: &Context<'_, CadenceView>,
) -> Option<gpui_kit::AnyElement> {
    let preview = view
        .task_ui
        .drop_preview
        .filter(|preview| cx.has_active_drag() && preview.surface == surface)?;
    let snapshot = view.surface_snapshot(surface)?;
    let day = f32::from(u16::try_from(day_index(snapshot.range, preview.date)?).ok()?);
    let start = minutes_since_midnight(preview.start);
    let duration = minutes_since_midnight(preview.end) - start;
    let color = if preview.conflicted {
        cx.theme().danger
    } else {
        cx.theme().primary
    };
    let task = view.repository.planning().tasks.task(preview.id)?;
    Some(
        div()
            .absolute()
            .left(px(day.mul_add(column_width, 2.0)))
            .top(px(f32::from(start) * PIXELS_PER_MINUTE))
            .w(px(column_width - 4.0))
            .h(px(f32::from(duration) * PIXELS_PER_MINUTE))
            .rounded_md()
            .border_1()
            .border_color(color)
            .bg(cx.theme().background.blend(color.opacity(0.2)))
            .p_1()
            .overflow_hidden()
            .text_xs()
            .child(if preview.conflicted {
                "Time already occupied".to_owned()
            } else {
                task.title.clone()
            })
            .into_any_element(),
    )
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn slot_at(range: DateRange, x: f32, y: f32, column: f32, snap: u16) -> Option<(Date, Time)> {
    if !(x.is_finite() && y.is_finite() && x >= 0.0 && y >= 0.0 && column > 0.0 && snap > 0) {
        return None;
    }
    let column_index = (x / column).floor() as i32;
    let date = range
        .start()
        .checked_add(jiff::Span::new().days(column_index))
        .ok()?;
    if !range.contains(date) {
        return None;
    }
    let minute = ((y / PIXELS_PER_MINUTE / f32::from(snap)).round() as u16)
        .saturating_mul(snap)
        .min(1_439);
    let time = Time::new(
        i8::try_from(minute / 60).ok()?,
        i8::try_from(minute % 60).ok()?,
        0,
        0,
    )
    .ok()?;
    Some((date, time))
}

#[cfg(test)]
mod tests {
    use super::{Date, DateRange, Time, slot_at};
    use crate::{
        app::state::CadenceView,
        calendar::CalendarViewMode,
        domain::EventId,
        store::{InMemoryRepository, TimetableRepository, default_categories},
    };
    use cadence_core::planning::tasks::{PlanningTask, TaskKind};
    use gpui_kit::component::Root;
    use gpui_kit::{
        AppContext as _, Modifiers, MouseButton, TestAppContext, VisualTestContext, point, px, size,
    };

    #[test]
    fn drag_target_uses_the_actual_day_column_and_configured_snap() {
        let first = Date::constant(2026, 12, 31);
        let second = Date::constant(2027, 1, 1);
        let range = DateRange::new(first, second.tomorrow().unwrap()).unwrap();
        assert_eq!(
            slot_at(range, 110.0, 1021.0, 100.0, 15),
            Some((second, Time::constant(8, 30, 0, 0)))
        );
        assert!(slot_at(range, 200.0, 1021.0, 100.0, 15).is_none());
    }

    #[gpui_kit::test]
    fn dragging_an_inbox_item_creates_an_event_and_undo_returns_it(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let date = Date::constant(2026, 12, 31);
        let id = EventId::new();
        let mut captured = None;
        let handle = cx.open_window(size(px(1120.0), px(780.0)), |window, cx| {
            let calendar = cx.new(|cx| CadenceView::new(window, cx));
            calendar.update(cx, |view, cx| {
                view.repository = InMemoryRepository::new(view.settings.clone());
                let category = default_categories().into_iter().next().unwrap();
                let category_id = category.id();
                view.repository.create_category(category).unwrap();
                view.repository
                    .planning_mut()
                    .tasks
                    .items
                    .push(PlanningTask {
                        id,
                        category_id,
                        title: "Draft proposal".into(),
                        kind: TaskKind::Timed {
                            duration_minutes: Some(45),
                        },
                    });
                view.go_to_date(date, cx);
                view.open_tasks(window, cx);
            });
            captured = Some(calendar.clone());
            Root::new(calendar, window, cx)
        });
        let calendar = captured.unwrap();
        let mut cx = VisualTestContext::from_window(handle.into(), cx);
        cx.run_until_parked();
        cx.update(|window, app| window.draw(app).clear(app));
        let source = cx.debug_bounds("task-drag-handle").unwrap().center();
        let target = calendar.read_with(&cx, |view, _| {
            let bounds = view.viewport(CalendarViewMode::Week).handle.bounds();
            bounds.origin + point(px(20.0), px(54.0))
        });
        cx.simulate_mouse_down(source, MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_move(
            source + point(px(12.0), px(0.0)),
            MouseButton::Left,
            Modifiers::none(),
        );
        cx.simulate_mouse_move(target, MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_up(target, MouseButton::Left, Modifiers::none());
        let event = calendar.read_with(&cx, |view, _| view.repository.event(id).unwrap().unwrap());
        assert_eq!(event.date(), date);
        assert_eq!(event.title(), "Draft proposal");
        assert_eq!(
            event
                .end_time()
                .duration_since(event.start_time())
                .as_mins(),
            45
        );
        cx.update(|window, app| calendar.update(app, |view, cx| view.undo(window, cx)));
        calendar.read_with(&cx, |view, _| {
            assert!(view.repository.event(id).unwrap().is_none());
            assert!(view.repository.planning().tasks.task(id).is_some());
        });
    }
}
