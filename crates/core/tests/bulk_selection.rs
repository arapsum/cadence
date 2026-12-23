use cadence_core::{
    domain::{
        Category, CategoryColor, CategoryId, DateRange, Event, EventDraft, EventId, OccurrenceId,
        RecurrenceException, RecurrenceRule, RecurrenceSeries, RecurrenceSeriesId, ReminderOffset,
        RepositoryError,
    },
    planning::tasks::{PlanningTask, TaskKind},
    store::{InMemoryRepository, TimetableRepository as _},
};
use jiff::{
    Timestamp,
    civil::{Date, date, time},
};

fn setup() -> (InMemoryRepository, CategoryId, CategoryId) {
    let mut repo = InMemoryRepository::with_defaults();
    let original = CategoryId::new();
    let updated = CategoryId::new();
    for (id, name) in [(original, "Original"), (updated, "Updated")] {
        repo.create_category(Category::new(id, name, CategoryColor::Blue, true).unwrap())
            .unwrap();
    }
    (repo, original, updated)
}

fn draft(category: CategoryId, date: Date, hour: i8, title: &str) -> EventDraft {
    EventDraft::new(
        title,
        date,
        time(hour, 0, 0, 0),
        time(hour + 1, 0, 0, 0),
        category,
        Some("Keep this note".into()),
    )
    .with_reminder(Some(ReminderOffset::new(15).unwrap()))
}

fn add_event(repo: &mut InMemoryRepository, draft: EventDraft) -> EventId {
    let id = EventId::new();
    repo.create_event(Event::new(id, draft, Timestamp::UNIX_EPOCH).unwrap())
        .unwrap();
    id
}

#[test]
fn reclassifies_standalone_and_moved_occurrences_without_revising_the_series() {
    let (mut repo, original, updated) = setup();
    let start = date(2026, 12, 21);
    let moved_from = date(2026, 12, 22);
    let moved_to = date(2026, 12, 23);
    let standalone = add_event(&mut repo, draft(original, start, 9, "Standalone"));
    let series_id = RecurrenceSeriesId::new();
    let series = RecurrenceSeries::new(
        series_id,
        draft(original, start, 11, "Routine"),
        RecurrenceRule::Daily,
        None,
        Timestamp::UNIX_EPOCH,
    )
    .unwrap();
    repo.create_series(series.clone()).unwrap();
    let moved = draft(original, moved_to, 13, "Moved session");
    repo.upsert_exception(
        RecurrenceException::modified(series_id, moved_from, moved.clone(), Timestamp::UNIX_EPOCH)
            .unwrap(),
    )
    .unwrap();
    let moved_id = OccurrenceId::Recurring {
        series_id,
        original_date: moved_from,
    };
    let normal_id = OccurrenceId::Recurring {
        series_id,
        original_date: start,
    };
    let timestamp = Timestamp::UNIX_EPOCH
        .checked_add(jiff::SignedDuration::from_secs(1))
        .unwrap();
    repo.reclassify_occurrences(
        &[OccurrenceId::Standalone(standalone), moved_id, normal_id],
        updated,
        timestamp,
    )
    .unwrap();
    assert_eq!(repo.series(series_id).unwrap(), Some(series.clone()));
    let mut expected = moved;
    expected.category_id = updated;
    assert_eq!(
        repo.occurrence(moved_id).unwrap().unwrap().draft(),
        expected
    );
    assert_eq!(
        repo.occurrence(normal_id).unwrap().unwrap().category_id(),
        updated
    );
    assert_eq!(
        repo.occurrence(OccurrenceId::Recurring {
            series_id,
            original_date: moved_to
        })
        .unwrap()
        .unwrap()
        .category_id(),
        original
    );
    let event = repo.event(standalone).unwrap().unwrap();
    assert_eq!(event.category_id(), updated);
    assert_eq!(event.notes(), Some("Keep this note"));
    assert_eq!(event.reminder(), Some(ReminderOffset::new(15).unwrap()));
    assert_eq!(event.created_at(), Timestamp::UNIX_EPOCH);
    assert_eq!(event.updated_at(), timestamp);

    let before = repo.snapshot().unwrap();
    assert!(
        repo.reclassify_occurrences(
            &[normal_id, OccurrenceId::Standalone(EventId::new())],
            original,
            timestamp
        )
        .is_err()
    );
    assert_eq!(repo.snapshot().unwrap(), before);
    repo.reclassify_occurrences(&[normal_id, moved_id], updated, timestamp)
        .unwrap();
    assert_eq!(repo.snapshot().unwrap(), before);
}

#[test]
fn copies_across_dates_as_standalone_events_and_leaves_the_linked_task_in_place() {
    let (mut repo, original, _) = setup();
    let first_source = date(2026, 12, 29);
    let second_source = date(2027, 1, 1);
    let task_event = add_event(
        &mut repo,
        draft(original, first_source, 9, "Scheduled task"),
    );
    repo.planning_mut().tasks.items.push(PlanningTask {
        id: task_event,
        title: "Scheduled task".into(),
        category_id: original,
        kind: TaskKind::Timed {
            duration_minutes: Some(60),
        },
    });
    let series_id = RecurrenceSeriesId::new();
    repo.create_series(
        RecurrenceSeries::new(
            series_id,
            draft(original, second_source, 15, "Routine"),
            RecurrenceRule::Daily,
            Some(second_source),
            Timestamp::UNIX_EPOCH,
        )
        .unwrap(),
    )
    .unwrap();
    let selected = [
        OccurrenceId::Recurring {
            series_id,
            original_date: second_source,
        },
        OccurrenceId::Standalone(task_event),
    ];
    let dest = date(2028, 2, 27);
    repo.copy_schedule(&selected, dest, Timestamp::UNIX_EPOCH)
        .unwrap();
    let copied = repo
        .events(DateRange::new(dest, date(2028, 3, 2)).unwrap())
        .unwrap();
    assert_eq!(copied.len(), 2);
    assert_ne!(copied[0].id(), task_event);
    assert_eq!(
        copied[0].draft(),
        draft(original, dest, 9, "Scheduled task")
    );
    assert_eq!(
        copied[1].draft(),
        draft(original, date(2028, 3, 1), 15, "Routine")
    );
    assert_eq!(repo.planning().tasks.items.len(), 1);
    assert!(repo.planning().tasks.task(copied[0].id()).is_none());
    assert_eq!(repo.recurrence_series().unwrap().len(), 1);
    assert_eq!(
        repo.event(task_event).unwrap().unwrap().date(),
        first_source
    );
}

#[test]
fn copy_rolls_back_every_event_if_a_later_date_overlaps_or_overflows() {
    let (mut repo, original, _) = setup();
    let first = add_event(&mut repo, draft(original, date(2026, 12, 21), 9, "First"));
    let second = add_event(&mut repo, draft(original, date(2026, 12, 23), 13, "Second"));
    let occupied = date(2026, 12, 29);
    let recurring = RecurrenceSeries::new(
        RecurrenceSeriesId::new(),
        draft(original, occupied, 13, "Existing routine"),
        RecurrenceRule::Daily,
        Some(occupied),
        Timestamp::UNIX_EPOCH,
    )
    .unwrap();
    repo.create_series(recurring).unwrap();
    let selection = [
        OccurrenceId::Standalone(second),
        OccurrenceId::Standalone(first),
    ];
    let before = repo.snapshot().unwrap();
    let failure = repo.copy_schedule(&selection, date(2026, 12, 27), Timestamp::UNIX_EPOCH);
    assert!(
        matches!(failure, Err(RepositoryError::ScheduleConflict(conflict)) if conflict.date() == occupied && conflict.title() == "Existing routine")
    );
    assert_eq!(repo.snapshot().unwrap(), before);
    let overflow = Date::MAX.yesterday().unwrap();
    assert!(
        repo.copy_schedule(&selection, overflow, Timestamp::UNIX_EPOCH)
            .is_err()
    );
    assert_eq!(repo.snapshot().unwrap(), before);
}
