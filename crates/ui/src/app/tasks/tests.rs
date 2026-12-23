use cadence_core::planning::tasks::{PlanningTask, TaskDetails, TaskKind, TaskPriority};
use gpui_kit::component::Root;
use gpui_kit::{AppContext as _, Entity, Modifiers, TestAppContext, VisualTestContext, px, size};
use jiff::civil::{Date, Time};
use uuid::Uuid;

use crate::{
    app::actions,
    domain::{Event, EventDraft, EventId},
    store::{InMemoryRepository, TimetableRepository, default_categories},
};

use super::CadenceView;

const SCHEDULED: EventId = EventId::from_uuid(Uuid::from_u128(1));
const OTHER: EventId = EventId::from_uuid(Uuid::from_u128(2));
const DATE: Date = Date::constant(2026, 12, 23);
const DEADLINE: Date = Date::constant(2026, 12, 22);
const COMPLETE: &str = "task-complete-00000000-0000-0000-0000-000000000001";
const SCHEDULED_ROW: &str = "inbox-task-00000000-0000-0000-0000-000000000001";
const OTHER_ROW: &str = "inbox-task-00000000-0000-0000-0000-000000000002";
const DETAILS: &str = "task-details-00000000-0000-0000-0000-000000000001";

fn fixture(cx: &mut TestAppContext) -> (Entity<CadenceView>, VisualTestContext) {
    cx.update(gpui_kit::init);
    cx.update(actions::bind);
    let mut captured = None;
    let window = cx.open_window(size(px(640.0), px(480.0)), |window, cx| {
        let calendar = cx.new(|cx| CadenceView::new(window, cx));
        calendar.update(cx, |view, cx| {
            view.repository = InMemoryRepository::new(view.settings.clone());
            let category = default_categories().into_iter().next().unwrap();
            let category_id = category.id();
            view.repository.create_category(category).unwrap();
            let board = &mut view.repository.planning_mut().tasks;
            for (id, title) in [(SCHEDULED, "Draft proposal"), (OTHER, "Review notes")] {
                board.items.push(PlanningTask {
                    id,
                    category_id,
                    title: title.to_owned(),
                    kind: TaskKind::Timed {
                        duration_minutes: None,
                    },
                });
            }
            board
                .set_task_details(
                    SCHEDULED,
                    TaskDetails {
                        priority: TaskPriority::Urgent,
                        deadline: Some(DEADLINE),
                        ..TaskDetails::default()
                    },
                )
                .unwrap();
            let event = Event::new(
                SCHEDULED,
                EventDraft::new(
                    "Draft proposal",
                    DATE,
                    Time::constant(9, 0, 0, 0),
                    Time::constant(10, 0, 0, 0),
                    category_id,
                    None,
                ),
                view.now,
            )
            .unwrap();
            view.repository.create_event(event).unwrap();
            view.go_to_date(DATE, cx);
            view.open_day_plan(DATE, window, cx);
            view.open_tasks(window, cx);
        });
        captured = Some(calendar.clone());
        Root::new(calendar, window, cx)
    });
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    cx.run_until_parked();
    draw(&mut cx);
    (captured.unwrap(), cx)
}

fn draw(cx: &mut VisualTestContext) {
    cx.update(|window, app| window.draw(app).clear(app));
}

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let bounds = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("missing {selector}"));
    assert!(
        bounds.right() <= px(640.0),
        "clipped {selector}: {bounds:?}"
    );
    assert!(
        bounds.bottom() <= px(480.0),
        "clipped {selector}: {bounds:?}"
    );
    cx.simulate_click(bounds.center(), Modifiers::none());
    draw(cx);
}

#[gpui_kit::test]
fn priority_completion_and_reopen_keep_the_scheduled_event(cx: &mut TestAppContext) {
    let (view, mut cx) = fixture(cx);
    let first = cx.debug_bounds(SCHEDULED_ROW).unwrap();
    let other = cx.debug_bounds(OTHER_ROW).unwrap();
    assert!(
        first.top() < other.top(),
        "urgent scheduled work precedes normal unscheduled work"
    );
    click(&mut cx, COMPLETE);
    assert!(cx.debug_bounds(SCHEDULED_ROW).is_none());
    view.read_with(&cx, |view, _| {
        let board = &view.repository.planning().tasks;
        assert!(board.task_details(SCHEDULED).unwrap().is_complete());
        assert_eq!(
            view.repository.event(SCHEDULED).unwrap().unwrap().date(),
            DATE
        );
    });

    click(&mut cx, "completed-tasks");
    click(&mut cx, COMPLETE);
    assert!(cx.debug_bounds(SCHEDULED_ROW).is_none());
    click(&mut cx, "active-tasks");
    assert!(cx.debug_bounds(SCHEDULED_ROW).is_some());
    view.read_with(&cx, |view, _| {
        let details = view
            .repository
            .planning()
            .tasks
            .task_details(SCHEDULED)
            .unwrap();
        assert!(!details.is_complete());
        assert_eq!(details.deadline, Some(DEADLINE));
        assert_eq!(details.priority, TaskPriority::Urgent);
        assert_eq!(
            view.repository.event(SCHEDULED).unwrap().unwrap().date(),
            DATE
        );
    });
}

#[gpui_kit::test]
fn scheduled_task_details_clear_deadline_and_save_checklist_progress(cx: &mut TestAppContext) {
    let (view, mut cx) = fixture(cx);
    click(&mut cx, DETAILS);
    click(&mut cx, "task-priority");
    cx.simulate_keystrokes("down enter");
    draw(&mut cx);
    click(&mut cx, "task-clear-deadline");
    click(&mut cx, "task-editor-checklist");
    click(&mut cx, "task-step-input");
    cx.simulate_input("Outline the proposal");
    draw(&mut cx);
    click(&mut cx, "task-add-step");
    click(&mut cx, "check-task-step-0");
    assert!(cx.debug_bounds("task-checklist-progress").is_some());
    click(&mut cx, "task-save");

    view.read_with(&cx, |view, _| {
        let details = view
            .repository
            .planning()
            .tasks
            .task_details(SCHEDULED)
            .unwrap();
        assert_eq!(details.deadline, None);
        assert_eq!(details.priority, TaskPriority::High);
        assert_eq!(details.checklist_progress(), (1, 1));
        assert_eq!(details.checklist[0].title, "Outline the proposal");
        let event = view.repository.event(SCHEDULED).unwrap().unwrap();
        assert_eq!(event.date(), DATE);
        assert_eq!(event.start_time(), Time::constant(9, 0, 0, 0));
    });
}
