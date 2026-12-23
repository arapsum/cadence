use gpui_kit::component::Root;
use gpui_kit::{AppContext as _, Entity, Modifiers, TestAppContext, VisualTestContext, px, size};
use jiff::civil::{Date, date};

use super::{CadenceView, GanttScale, WorkspaceMode};
use crate::{
    app::actions,
    calendar::CategoryFilter,
    domain::DateRange,
    store::{InMemoryRepository, TimetableRepository, seed_sample_week},
};

fn seed(view: &mut CadenceView, start: Date, cx: &mut gpui_kit::Context<'_, CadenceView>) {
    view.repository = InMemoryRepository::new(view.settings.clone());
    seed_sample_week(&mut view.repository, start, view.now).unwrap();
    view.go_to_date(start, cx);
}

fn fixture(
    cx: &mut TestAppContext,
    width: f32,
    height: f32,
) -> (Entity<CadenceView>, VisualTestContext) {
    cx.update(gpui_kit::init);
    cx.update(actions::bind);
    let mut captured = None;
    let window = cx.open_window(size(px(width), px(height)), |window, cx| {
        let calendar = cx.new(|cx| CadenceView::new(window, cx));
        calendar.update(cx, |view, cx| seed(view, date(2026, 12, 20), cx));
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

fn settle_sheet(cx: &mut VisualTestContext) {
    draw(cx);
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(500));
    cx.run_until_parked();
    draw(cx);
}

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let bounds = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("missing {selector}"));
    cx.simulate_click(bounds.center(), Modifiers::none());
    draw(cx);
}

#[gpui_kit::test]
fn month_and_gantt_drill_down_at_the_minimum_window_size(cx: &mut TestAppContext) {
    let (calendar, mut cx) = fixture(cx, 640., 480.);
    assert!(
        cx.debug_bounds("planning-menu").unwrap().right()
            < cx.debug_bounds("new-event").unwrap().left()
    );
    click(&mut cx, "view-month");
    let calendar_bounds = cx.debug_bounds("month-calendar").unwrap();
    assert!(calendar_bounds.size.height > px(300.));
    click(&mut cx, "month-more-2026-12-21");
    assert!(cx.debug_bounds("day-plan-sheet").is_some());
    calendar.read_with(&cx, |view, _| {
        assert_eq!(view.state.selected_date(), date(2026, 12, 21));
        assert!(view.snapshot.as_ref().unwrap().day.events.len() > 1);
    });
    cx.simulate_keystrokes("escape");
    draw(&mut cx);
    click(&mut cx, "month-new-event-2026-12-30");
    assert!(cx.debug_bounds("event-editor-form").is_some());
    cx.update(gpui_kit::component::WindowExt::close_all_dialogs);
    draw(&mut cx);
    click(&mut cx, "view-gantt");
    assert!(cx.debug_bounds("gantt-surface").is_some());
    let next = cx.debug_bounds("next-period").unwrap();
    assert!(next.right() <= px(640.));
    click(&mut cx, "gantt-scale-day");
    calendar.read_with(&cx, |view, _| {
        assert_eq!(view.gantt_scale, GanttScale::Day);
        assert_eq!(
            view.planning_surface().unwrap().range,
            DateRange::day(date(2026, 12, 21)).unwrap()
        );
    });
    click(&mut cx, "gantt-event-row-0");
    assert!(cx.debug_bounds("event-inspector-details").is_some());
    calendar.read_with(&cx, |view, _| {
        let first = &view.planning_surface().unwrap().events[0];
        assert_eq!(view.state.selected_event(), Some(first.id()));
    });
}

#[gpui_kit::test]
fn calendar_shortcuts_stay_active_across_views(cx: &mut TestAppContext) {
    let (_, mut cx) = fixture(cx, 1180., 760.);
    for (shortcut, panel) in [
        ("ctrl-2", "month-workspace-panel"),
        ("ctrl-3", "gantt-workspace-panel"),
        ("ctrl-1", "week-workspace-panel"),
    ] {
        cx.simulate_keystrokes(shortcut);
        draw(&mut cx);
        assert!(
            cx.debug_bounds(panel).is_some(),
            "{shortcut} should show {panel}"
        );
    }
    cx.simulate_keystrokes("ctrl-g");
    draw(&mut cx);
    assert!(cx.debug_bounds("date-go").is_some());
}

#[gpui_kit::test]
fn month_arrow_keys_and_enter_open_the_focused_date(cx: &mut TestAppContext) {
    let (calendar, mut cx) = fixture(cx, 1200., 800.);
    for key in ["ctrl-2", "right", "down", "enter"] {
        cx.simulate_keystrokes(key);
        draw(&mut cx);
    }
    cx.simulate_event(gpui_kit::KeyUpEvent {
        keystroke: gpui_kit::Keystroke::parse("enter").unwrap(),
    });
    draw(&mut cx);
    assert!(cx.debug_bounds("day-plan-sheet").is_some());
    calendar.read_with(&cx, |view, _| {
        assert_eq!(view.state.selected_date(), date(2026, 12, 28));
    });
}

#[gpui_kit::test]
fn successive_month_shortcuts_follow_the_selected_date_across_years(cx: &mut TestAppContext) {
    let (calendar, mut cx) = fixture(cx, 1000., 700.);
    for (key, selected) in [
        ("ctrl-2", date(2026, 12, 20)),
        ("alt-right", date(2027, 1, 20)),
        ("alt-right", date(2027, 2, 20)),
        ("alt-left", date(2027, 1, 20)),
    ] {
        cx.simulate_keystrokes(key);
        draw(&mut cx);
        calendar.read_with(&cx, |view, _| {
            assert_eq!(view.state.selected_date(), selected);
        });
    }
    calendar.read_with(&cx, |view, _| {
        assert_eq!(view.state.selected_date(), date(2027, 1, 20));
        assert_eq!(view.range_label(), "January 2027");
    });
    cx.simulate_keystrokes("ctrl-3");
    draw(&mut cx);
    assert!(cx.debug_bounds("gantt-workspace-panel").is_some());
    assert!(cx.debug_bounds("gantt-create-event").is_some());
}

#[gpui_kit::test]
fn navigation_uses_active_period_and_keeps_the_category_filter(cx: &mut TestAppContext) {
    let (calendar, mut cx) = fixture(cx, 1200., 800.);
    calendar.update_in(&mut cx, |view, window, cx| {
        let category = view.snapshot.as_ref().unwrap().categories[0].id();
        view.state
            .set_category_filter(CategoryFilter::Only(category));
        view.switch_workspace(WorkspaceMode::Month, window, cx);
        assert_ne!(view.planning_surface().unwrap().events, []);
        assert!(
            view.planning_surface()
                .unwrap()
                .events
                .iter()
                .all(|event| event.category_id() == category)
        );
        view.go_to_date(date(2024, 1, 31), cx);
        view.shift_period(true, cx);
        assert_eq!(view.state.selected_date(), date(2024, 2, 29));
        assert_eq!(view.range_label(), "February 2024");
        view.switch_workspace(WorkspaceMode::Gantt, window, cx);
        view.shift_period(true, cx);
        assert_eq!(view.state.selected_date(), date(2024, 3, 7));
        view.set_gantt_scale(GanttScale::Day, cx);
        view.shift_period(false, cx);
        assert_eq!(view.state.selected_date(), date(2024, 3, 6));
        view.switch_workspace(WorkspaceMode::Week, window, cx);
        assert!(
            view.visible_week_range()
                .unwrap()
                .contains(date(2024, 3, 6))
        );
        assert_eq!(view.state.category_filter(), CategoryFilter::Only(category));
    });
}

#[gpui_kit::test]
fn jump_dialog_and_agenda_search_open_real_occurrences(cx: &mut TestAppContext) {
    let (calendar, mut cx) = fixture(cx, 1180., 760.);
    click(&mut cx, "view-month");
    click(&mut cx, "go-to-date");
    assert!(cx.update(gpui_kit::component::WindowExt::has_active_dialog));
    click(&mut cx, "date-go");
    assert!(!cx.update(gpui_kit::component::WindowExt::has_active_dialog));
    // Wait for the dialog exit transition to return keyboard focus to the calendar.
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(1));
    cx.run_until_parked();
    draw(&mut cx);
    cx.simulate_keystrokes("ctrl-f");
    draw(&mut cx);
    assert!(cx.debug_bounds("agenda-totals").is_some());
    cx.simulate_input("impossible-to-find");
    draw(&mut cx);
    assert!(cx.debug_bounds("agenda-empty").is_some());
    cx.simulate_keystrokes("ctrl-a");
    cx.simulate_input("SYSTEM 2026-12-21");
    draw(&mut cx);
    assert!(cx.debug_bounds("agenda-event").is_some());
    cx.simulate_keystrokes("enter");
    draw(&mut cx);
    assert!(cx.debug_bounds("event-inspector-details").is_some());
    calendar.read_with(&cx, |view, _| {
        assert_eq!(view.state.selected_date(), date(2026, 12, 21));
        let event = view
            .repository
            .occurrence(view.state.selected_event().unwrap())
            .unwrap()
            .unwrap();
        assert_eq!(event.title(), "System Design");
    });
}

#[gpui_kit::test]
fn saved_filter_applies_to_every_workspace_until_cleared(cx: &mut TestAppContext) {
    use gpui_kit::test::TestWindowExt as _;
    let (calendar, mut cx) = fixture(cx, 1100., 750.);
    calendar.update_in(&mut cx, |view, window, cx| view.open_filters(window, cx));
    cx.update(|window, app| {
        window.render_frame(app);
        window.click("filter-name", app);
        window.input("Technical prep", app);
        window.click("filter-query", app);
        window.input("system design", app);
        window.click("save-filter", app);
    });
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(1));
    cx.run_until_parked();
    draw(&mut cx);
    assert!(cx.debug_bounds("active-filter").is_some());
    for panel in ["view-month", "view-gantt"] {
        click(&mut cx, panel);
        calendar.read_with(&cx, |view, _| {
            let events = &view.planning_surface().unwrap().events;
            assert_ne!(events.as_slice(), []);
            assert!(
                events
                    .iter()
                    .all(|event| event.title().starts_with("System Design"))
            );
        });
    }
    click(&mut cx, "clear-filter");
    calendar.read_with(&cx, |view, _| {
        let saved = &view.repository.planning().filters;
        assert_eq!(saved.active, None);
        assert_eq!(saved.entries[0].name, "Technical prep");
        assert!(view.planning_surface().unwrap().events.len() > 10);
    });
}

#[gpui_kit::test]
fn agenda_opens_a_span_from_any_visible_day_through_its_last_day(cx: &mut TestAppContext) {
    use crate::domain::EventId;
    use cadence_core::planning::DateSpan;
    let (calendar, mut cx) = fixture(cx, 1100., 820.);
    calendar.update_in(&mut cx, |view, _, _| {
        let category_id = view.repository.categories().unwrap()[0].id();
        view.repository.planning_mut().spans.push(DateSpan {
            id: EventId::new(),
            title: "Retreat".into(),
            start: date(2026, 12, 18),
            end: date(2026, 12, 23),
            category_id,
            notes: Some("On site".into()),
        });
    });
    cx.simulate_keystrokes("ctrl-f");
    draw(&mut cx);
    for day in [19, 23] {
        cx.simulate_keystrokes("ctrl-a");
        cx.simulate_input(&format!("Retreat 2026-12-{day}"));
        draw(&mut cx);
        assert!(cx.debug_bounds("agenda-empty").is_some());
    }
    cx.simulate_keystrokes("ctrl-a");
    cx.simulate_input("site 2026-12-22");
    draw(&mut cx);
    assert!(cx.debug_bounds("agenda-event").is_some());
    cx.simulate_keystrokes("enter");
    draw(&mut cx);
    assert!(cx.debug_bounds("all-day-event-form").is_some());
}

#[gpui_kit::test]
fn agenda_search_opens_the_milestone_editor(cx: &mut TestAppContext) {
    use crate::domain::EventId;
    use cadence_core::planning::tasks::{PlanningTask, TaskKind};
    let (calendar, mut cx) = fixture(cx, 1100., 820.);
    calendar.update_in(&mut cx, |view, _, _| {
        let category_id = view.repository.categories().unwrap()[0].id();
        view.repository
            .planning_mut()
            .tasks
            .items
            .push(PlanningTask {
                id: EventId::new(),
                title: "Release".into(),
                category_id,
                kind: TaskKind::Milestone {
                    date: date(2026, 12, 23),
                },
            });
    });
    cx.simulate_keystrokes("ctrl-f");
    draw(&mut cx);
    cx.simulate_input("milestone release wednesday");
    draw(&mut cx);
    assert!(cx.debug_bounds("agenda-event").is_some());
    cx.simulate_keystrokes("enter");
    draw(&mut cx);
    assert!(cx.update(gpui_kit::component::WindowExt::has_active_dialog));
}

#[gpui_kit::test]
fn finder_saves_a_buffer_and_books_the_requested_duration(cx: &mut TestAppContext) {
    use gpui_kit::test::TestWindowExt as _;
    let (calendar, mut cx) = fixture(cx, 1100., 820.);
    calendar.update_in(&mut cx, |view, _, _| {
        view.now = "2026-12-19T00:00:00Z".parse().unwrap();
    });
    cx.simulate_keystrokes("ctrl-shift-f");
    draw(&mut cx);
    click(&mut cx, "finder-length-45");
    click(&mut cx, "finder-buffer-15");
    click(&mut cx, "save-buffer");
    calendar.read_with(&cx, |view, _| {
        assert_eq!(view.repository.planning().buffer_minutes, 15);
    });
    // Let the sheet finish sliding before hitting the newly positioned row.
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(350));
    cx.run_until_parked();
    draw(&mut cx);
    click(&mut cx, "book-opening-0");
    assert!(cx.debug_bounds("event-editor-form").is_some());
    assert!(cx.debug_bounds("buffer-notice").is_none());
    cx.simulate_input("First opening");
    draw(&mut cx);
    cx.update(|window, app| window.click("event-save", app));
    calendar.read_with(&cx, |view, _| {
        let day = DateRange::day(date(2026, 12, 20)).unwrap();
        let event = view
            .repository
            .events(day)
            .unwrap()
            .into_iter()
            .find(|event| event.title() == "First opening")
            .expect("saved suggested event");
        assert_eq!(event.start_time(), jiff::civil::time(6, 0, 0, 0));
        assert_eq!(event.end_time(), jiff::civil::time(6, 45, 0, 0));
    });
}

#[gpui_kit::test]
fn editor_previews_short_breaks_without_changing_the_schedule(cx: &mut TestAppContext) {
    let (calendar, mut cx) = fixture(cx, 1100., 820.);
    calendar.update_in(&mut cx, |view, window, cx| {
        view.repository.planning_mut().buffer_minutes = 15;
        view.new_event_between(
            date(2026, 12, 20),
            jiff::civil::time(6, 15, 0, 0),
            jiff::civil::time(7, 25, 0, 0),
            window,
            cx,
        );
    });
    draw(&mut cx);
    assert!(cx.debug_bounds("buffer-notice").is_some());
}

#[gpui_kit::test]
fn ical_preview_switches_overlapping_choices_and_undo_restores_the_plan(cx: &mut TestAppContext) {
    use gpui_kit::test::TestWindowExt as _;
    use std::fs;
    let (calendar, mut cx) = fixture(cx, 1100., 820.);
    let before = calendar.read_with(&cx, |view, _| view.repository.snapshot().unwrap());
    let base = std::env::temp_dir().join(format!("cadence-ical-{}", uuid::Uuid::now_v7()));
    let input = base.with_extension("input.ics");
    let exported = base.with_extension("ics");
    fs::write(
        &input,
        concat!(
            "BEGIN:VCALENDAR\r\nVERSION:2.0\r\n",
            "BEGIN:VEVENT\r\nUID:a@example.org\r\nSUMMARY:Original option\r\n",
            "DTSTART:20270105T090000\r\nDTEND:20270105T100000\r\nEND:VEVENT\r\n",
            "BEGIN:VEVENT\r\nUID:b@example.org\r\nSUMMARY:Preferred option\r\n",
            "DTSTART:20270105T093000\r\nDTEND:20270105T110000\r\nEND:VEVENT\r\n",
            "BEGIN:VEVENT\r\nUID:c@example.org\r\nSUMMARY:Retreat\r\n",
            "DTSTART;VALUE=DATE:20270106\r\nDTEND;VALUE=DATE:20270109\r\nEND:VEVENT\r\n",
            "END:VCALENDAR\r\n",
        ),
    )
    .unwrap();
    calendar.update_in(&mut cx, |view, window, cx| view.import_ical(window, cx));
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(|_| Some(vec![input.clone()]));
    cx.run_until_parked();
    fs::remove_file(input).unwrap();
    draw(&mut cx);
    let row = |index: usize| ("ical-select-entry", index);
    cx.update(|window, app| {
        assert_eq!(window.find(row(0)).checked(), Some(true));
        assert_eq!(window.find(row(1)).disabled(), Some(true));
        window.click(row(0), app);
    });
    draw(&mut cx);
    cx.update(|window, app| window.click(row(1), app));
    draw(&mut cx);
    calendar.read_with(&cx, |view, _| {
        assert_eq!(view.repository.snapshot().unwrap(), before);
    });
    cx.update(|window, app| {
        assert_eq!(window.find(row(0)).disabled(), Some(true));
        assert_eq!(window.find(row(1)).checked(), Some(true));
        window.click("ical-import-confirm", app);
    });
    cx.run_until_parked();
    draw(&mut cx);
    calendar.update_in(&mut cx, CadenceView::export_ical);
    assert!(cx.did_prompt_for_new_path());
    cx.simulate_new_path_selection(|_| Some(base));
    cx.run_until_parked();
    let data = fs::read_to_string(&exported).unwrap();
    fs::remove_file(exported).unwrap();
    assert!(data.contains("SUMMARY:Preferred option"));
    assert!(!data.contains("SUMMARY:Original option"));
    assert!(data.contains("DTEND;VALUE=DATE:20270109"));
    calendar.update_in(&mut cx, CadenceView::undo);
    calendar.read_with(&cx, |view, _| {
        assert_eq!(view.repository.snapshot().unwrap(), before);
    });
}

#[gpui_kit::test]
fn gantt_saves_the_visible_plan_without_changing_task_links(cx: &mut TestAppContext) {
    use crate::domain::{EventId, OccurrenceId};
    use cadence_core::planning::{
        DateSpan,
        tasks::{PlanningTask, ScheduleItemId, TaskDependency, TaskKind},
    };
    use gpui_kit::test::TestWindowExt as _;

    let (calendar, mut cx) = fixture(cx, 1100., 760.);
    let (task, milestone, span) = (EventId::new(), EventId::new(), EventId::new());
    let link = TaskDependency {
        predecessor: task,
        successor: milestone,
    };
    let start = date(2027, 1, 4);
    calendar.update_in(&mut cx, |view, window, cx| {
        let category_id = view.repository.categories().unwrap()[0].id();
        let plan = view.repository.planning_mut();
        plan.tasks.items.extend([
            PlanningTask {
                id: task,
                title: "Revise draft".into(),
                category_id,
                kind: TaskKind::Timed {
                    duration_minutes: Some(45),
                },
            },
            PlanningTask {
                id: milestone,
                title: "Publish".into(),
                category_id,
                kind: TaskKind::Milestone {
                    date: date(2027, 1, 6),
                },
            },
        ]);
        plan.tasks.dependencies.push(link);
        plan.spans.push(DateSpan {
            id: span,
            title: "Editing".into(),
            start,
            end: date(2027, 1, 6),
            category_id,
            notes: None,
        });
        view.go_to_date(start, cx);
        assert!(view.schedule_task(task, start, jiff::civil::time(10, 0, 0, 0), window, cx));
    });
    draw(&mut cx);
    click(&mut cx, "view-gantt");
    assert!(cx.debug_bounds("gantt-milestone").is_some());
    assert!(cx.debug_bounds("gantt-plan-row").is_some());
    click(&mut cx, "gantt-save-baseline");
    cx.update(|window, app| {
        window.click("baseline-name", app);
        window.input("Editorial plan", app);
        window.click("baseline-save", app);
    });
    draw(&mut cx);
    calendar.read_with(&cx, |view, _| {
        let board = &view.repository.planning().tasks;
        assert_eq!(board.dependencies, [link]);
        let [saved] = board.baselines.as_slice() else {
            panic!("expected one saved baseline")
        };
        assert_eq!(view.task_ui.baseline, Some(saved.id));
        assert_eq!(saved.name, "Editorial plan");
        assert_eq!(saved.start, start);
        assert_eq!(saved.end, date(2027, 1, 11));
        let ids: Vec<_> = saved.entries.iter().map(|entry| entry.id).collect();
        assert_eq!(
            ids,
            [
                ScheduleItemId::Occurrence(OccurrenceId::Standalone(task)),
                ScheduleItemId::Span(span),
                ScheduleItemId::Milestone(milestone),
            ]
        );
    });
    calendar.update_in(&mut cx, CadenceView::undo);
    calendar.read_with(&cx, |view, _| {
        let board = &view.repository.planning().tasks;
        assert_eq!(board.baselines, []);
        assert_eq!(board.dependencies, [link]);
        assert!(view.repository.event(task).unwrap().is_some());
    });
}

#[gpui_kit::test]
fn a_template_starts_a_new_event_on_the_selected_day_and_removal_can_be_undone(
    cx: &mut TestAppContext,
) {
    use gpui_kit::test::TestWindowExt as _;
    let (calendar, mut cx) = fixture(cx, 1040., 750.);
    let original = calendar.read_with(&cx, |view, _| {
        view.visible_surface_events(view.state.view_mode())[0].clone()
    });
    calendar.update_in(&mut cx, |view, window, cx| {
        view.inspect_event(original.id(), original.date(), window, cx);
    });
    draw(&mut cx);
    cx.update(|window, app| {
        window.click("save-as-template", app);
        window.render_frame(app);
        window.click("template-save", app);
    });
    cx.update(gpui_kit::component::WindowExt::close_all_dialogs);
    let target = date(2027, 2, 1);
    calendar.update_in(&mut cx, |view, window, cx| {
        assert_eq!(view.repository.planning().templates.len(), 1);
        view.go_to_date(target, cx);
        view.open_templates(window, cx);
    });
    settle_sheet(&mut cx);
    cx.update(|window, app| window.click(("template-use", 0_usize), app));
    draw(&mut cx);
    assert!(cx.debug_bounds("event-editor-form").is_some());
    cx.update(|window, app| window.click("event-save", app));
    calendar.update_in(&mut cx, |view, window, cx| {
        let saved = view
            .repository
            .events(DateRange::day(target).unwrap())
            .unwrap();
        assert_eq!(saved.len(), 1);
        let mut expected = original.draft();
        expected.date = target;
        assert_eq!(saved[0].draft(), expected);
        view.open_templates(window, cx);
    });
    settle_sheet(&mut cx);
    cx.update(|window, app| window.click(("template-remove", 0_usize), app));
    calendar.update_in(&mut cx, |view, window, cx| {
        assert_eq!(view.repository.planning().templates, []);
        view.undo(window, cx);
        assert_eq!(view.repository.planning().templates.len(), 1);
    });
}

#[gpui_kit::test]
fn weekly_report_drills_into_days_and_browses_weeks_independently(cx: &mut TestAppContext) {
    use gpui_kit::test::TestWindowExt as _;
    let (calendar, mut cx) = fixture(cx, 640., 480.);
    calendar.update_in(&mut cx, CadenceView::open_weekly_report);
    settle_sheet(&mut cx);
    assert!(cx.debug_bounds("weekly-report-2026-12-20").is_some());
    assert!(cx.debug_bounds("report-day-6").unwrap().right() <= px(640.));
    click(&mut cx, "report-day-1");
    assert!(cx.debug_bounds("report-entire-week").is_some());
    click(&mut cx, "report-entire-week");
    assert!(cx.debug_bounds("report-entire-week").is_none());
    cx.update(|window, app| window.click("report-next", app));
    draw(&mut cx);
    assert!(cx.debug_bounds("weekly-report-2026-12-27").is_some());
    cx.update(|window, app| window.click("report-previous", app));
    draw(&mut cx);
    assert!(cx.debug_bounds("weekly-report-2026-12-20").is_some());
    calendar.read_with(&cx, |view, _| {
        assert_eq!(view.state.selected_date(), date(2026, 12, 20));
    });
}

#[gpui_kit::test]
fn weekly_budgets_reject_invalid_minutes_and_update_the_open_report(cx: &mut TestAppContext) {
    use gpui_kit::test::TestWindowExt as _;
    let (calendar, mut cx) = fixture(cx, 1000., 830.);
    calendar.update_in(&mut cx, CadenceView::open_weekly_report);
    settle_sheet(&mut cx);
    cx.update(|window, app| {
        window.click("report-budgets", app);
        window.render_frame(app);
        window.click(("weekly-allowance", 0_usize), app);
        window.input("2:61", app);
        window.click("budgets-save", app);
    });
    draw(&mut cx);
    assert!(cx.debug_bounds("budget-error").is_some());
    cx.update(|window, app| window.click(("weekly-allowance", 0_usize), app));
    cx.simulate_keystrokes("ctrl-a");
    cx.simulate_input("2:30");
    draw(&mut cx);
    cx.update(|window, app| window.click("budgets-save", app));
    settle_sheet(&mut cx);
    assert!(cx.debug_bounds("report-budget").is_some());
    calendar.update_in(&mut cx, |view, window, cx| {
        let budgets = &view.repository.planning().weekly_budgets;
        assert_eq!(budgets.values().copied().collect::<Vec<_>>(), [150]);
        view.undo(window, cx);
    });
    settle_sheet(&mut cx);
    assert!(cx.debug_bounds("report-budget").is_none());
}

#[gpui_kit::test]
fn csv_export_uses_the_report_week_and_supports_cancel(cx: &mut TestAppContext) {
    use gpui_kit::test::TestWindowExt as _;
    let (calendar, mut cx) = fixture(cx, 900., 770.);
    calendar.update_in(&mut cx, CadenceView::open_weekly_report);
    settle_sheet(&mut cx);
    cx.update(|window, app| window.click("report-export", app));
    assert!(cx.did_prompt_for_new_path());
    cx.simulate_new_path_selection(|_| None);
    cx.run_until_parked();
    draw(&mut cx);
    cx.update(|window, app| window.click("report-next", app));
    draw(&mut cx);
    cx.update(|window, app| window.click("report-export", app));
    assert!(cx.did_prompt_for_new_path());
    let path = std::env::temp_dir().join(format!("cadence-week-{}", uuid::Uuid::now_v7()));
    let csv = path.with_extension("csv");
    cx.simulate_new_path_selection(|_| Some(path));
    cx.run_until_parked();
    let result = std::fs::read_to_string(&csv).unwrap();
    std::fs::remove_file(csv).unwrap();
    assert!(result.starts_with("Category,2026-12-27,2026-12-28,"));
    assert!(result.contains(",2027-01-02,Total minutes,"));
}
