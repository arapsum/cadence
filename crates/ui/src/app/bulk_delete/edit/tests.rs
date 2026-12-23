use std::time::Duration;

use gpui_kit::{
    AppContext as _, Entity, Modifiers, TestAppContext, VisualTestContext,
    component::{Root, WindowExt},
    px, size,
    test::{TestQueryExt as _, TestWindowExt},
};
use jiff::{
    Timestamp,
    civil::{Date, date, time},
};

use crate::{
    app::{
        actions,
        history::{CalendarHistory, ChangeKind},
        state::CadenceView,
    },
    domain::{
        Category, CategoryColor, CategoryId, Event, EventDraft, EventId, OccurrenceId,
        RecurrenceRule, RecurrenceSeries, RecurrenceSeriesId,
    },
    store::{InMemoryRepository, TimetableRepository as _},
};

const FIRST: Date = Date::constant(2026, 7, 6);
const LATER: Date = Date::constant(2026, 7, 8);

fn draft(title: &str, date: Date, hour: i8, category: CategoryId) -> EventDraft {
    EventDraft::new(
        title,
        date,
        time(hour, 0, 0, 0),
        time(hour + 1, 0, 0, 0),
        category,
        Some("Notes".into()),
    )
}

struct CalendarFixture {
    original: CategoryId,
    destination: CategoryId,
    standalone: EventId,
    routine: RecurrenceSeriesId,
}

fn open_test_calendar(
    cx: &mut TestAppContext,
    day: bool,
) -> (Entity<CadenceView>, CalendarFixture, VisualTestContext) {
    cx.update(gpui_kit::init);
    cx.update(actions::bind);
    let fixture = CalendarFixture {
        original: CategoryId::new(),
        destination: CategoryId::new(),
        standalone: EventId::new(),
        routine: RecurrenceSeriesId::new(),
    };
    let mut captured = None;
    let window = cx.open_window(size(px(1200.), px(800.)), |window, cx| {
        let view = cx.new(|cx| CadenceView::new(window, cx));
        captured = Some(view.clone());
        Root::new(view, window, cx)
    });
    let calendar = captured.unwrap();
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    calendar.update_in(&mut cx, |view, window, cx| {
        let mut repo = InMemoryRepository::new(view.settings.clone());
        for (id, title) in [
            (fixture.original, "Existing"),
            (fixture.destination, "Reclassified"),
        ] {
            repo.create_category(Category::new(id, title, CategoryColor::Blue, true).unwrap())
                .unwrap();
        }
        let now = Timestamp::UNIX_EPOCH;
        repo.create_event(
            Event::new(
                fixture.standalone,
                draft("Standalone", FIRST, 8, fixture.original),
                now,
            )
            .unwrap(),
        )
        .unwrap();
        let routine_start = if day { FIRST } else { LATER };
        let ends_on = if day {
            FIRST.tomorrow().unwrap()
        } else {
            LATER
        };
        repo.create_series(
            RecurrenceSeries::new(
                fixture.routine,
                draft("Routine", routine_start, 13, fixture.original),
                RecurrenceRule::Daily,
                Some(ends_on),
                now,
            )
            .unwrap(),
        )
        .unwrap();
        view.repository = repo;
        view.history = CalendarHistory::new();
        view.go_to_date(FIRST, cx);
        if day {
            view.open_day_plan(FIRST, window, cx);
        } else {
            view.calendar_focus.focus(window, cx);
            view.begin_event_selection(cx);
            view.select_all_visible_events(cx);
        }
    });
    cx.update(TestWindowExt::render_frame);
    (calendar, fixture, cx)
}

fn click_label(cx: &mut VisualTestContext, label: &str) {
    let button = cx.update(|window, _| window.find_by_label(label).bounds().center());
    cx.simulate_click(button, Modifiers::none());
    cx.run_until_parked();
    cx.update(TestWindowExt::render_frame);
}

fn finish_dialog(cx: &mut VisualTestContext) {
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    cx.update(TestWindowExt::render_frame);
    assert!(!cx.update(WindowExt::has_active_dialog));
}

#[gpui_kit::test]
fn week_edit_menu_copies_the_selection_and_undoes_both_events(cx: &mut TestAppContext) {
    let (calendar, _, mut cx) = open_test_calendar(cx, false);
    let before = calendar.read_with(&cx, |view, _| view.repository.snapshot().unwrap());
    cx.update(|window, app| window.click("bulk-edit-selected", app));
    click_label(&mut cx, "Copy schedule…");
    assert!(cx.update(WindowExt::has_active_dialog));
    assert_eq!(
        calendar.read_with(&cx, |view, _| view.repository.snapshot().unwrap()),
        before
    );
    cx.update(|window, app| window.click("bulk-confirm-copy", app));
    finish_dialog(&mut cx);
    calendar.read_with(&cx, |view, _| {
        assert!(!view.is_bulk_selecting());
        let after = view.repository.snapshot().unwrap();
        assert_eq!(
            after.events.iter().map(Event::date).collect::<Vec<_>>(),
            [FIRST, date(2026, 7, 7), date(2026, 7, 9)]
        );
        assert_eq!(after.recurrence_series, before.recurrence_series);
        assert_eq!(
            view.history.peek_undo().unwrap().kind(),
            ChangeKind::CopySchedule
        );
    });
    cx.update(|window, app| window.dispatch_action(Box::new(actions::Undo), app));
    assert_eq!(
        calendar.read_with(&cx, |view, _| view.repository.snapshot().unwrap()),
        before
    );
    assert!(calendar.read_with(&cx, |view, _| !view.history.can_undo()));
}

#[gpui_kit::test]
fn day_plan_edit_menu_changes_both_categories_and_can_undo_once(cx: &mut TestAppContext) {
    let (calendar, fixture, mut cx) = open_test_calendar(cx, true);
    let before = calendar.read_with(&cx, |view, _| view.repository.snapshot().unwrap());
    cx.update(|window, app| window.click("day-select-events", app));
    cx.update(|window, app| {
        let mut controls = window.within("day-selection-controls");
        controls.click("bulk-select-all", app);
        controls.click("bulk-edit-selected", app);
    });
    click_label(&mut cx, "Change category…");
    click_label(&mut cx, "Category for selected events");
    let option = cx.update(|window, _| {
        window
            .within("dialog-0")
            .find_by_label("Reclassified")
            .bounds()
            .center()
    });
    cx.simulate_click(option, Modifiers::none());
    cx.update(TestWindowExt::render_frame);
    cx.update(|window, app| window.click("bulk-apply-category", app));
    finish_dialog(&mut cx);
    calendar.read_with(&cx, |view, _| {
        assert!(!view.is_bulk_selecting());
        assert_eq!(
            view.repository
                .event(fixture.standalone)
                .unwrap()
                .unwrap()
                .category_id(),
            fixture.destination
        );
        let routine_category = |date| {
            view.repository
                .occurrence(OccurrenceId::Recurring {
                    series_id: fixture.routine,
                    original_date: date,
                })
                .unwrap()
                .unwrap()
                .category_id()
        };
        assert_eq!(routine_category(FIRST), fixture.destination);
        assert_eq!(
            routine_category(FIRST.tomorrow().unwrap()),
            fixture.original
        );
        assert_eq!(
            view.history.peek_undo().unwrap().kind(),
            ChangeKind::ReclassifyMany
        );
    });
    cx.update(|window, app| window.dispatch_action(Box::new(actions::Undo), app));
    assert_eq!(
        calendar.read_with(&cx, |view, _| view.repository.snapshot().unwrap()),
        before
    );
    assert!(calendar.read_with(&cx, |view, _| !view.history.can_undo()));
}
