use cadence_core::{
    domain::{
        Category, CategoryColor, CategoryId, ClockFormat, EventDraft, RecurrenceException,
        RecurrenceRule, RecurrenceSeries, RecurrenceSeriesId, Settings, SnapInterval, TimeZoneId,
        WeekStart,
    },
    planning::report::WeeklyReport,
    store::{InMemoryRepository, TimetableRepository},
};
use jiff::{
    Timestamp,
    civil::{date, time},
};

fn report_calendar() -> InMemoryRepository {
    let settings = Settings::new(
        WeekStart::Monday,
        ClockFormat::TwentyFourHour,
        TimeZoneId::new("America/New_York").unwrap(),
        SnapInterval::default(),
        time(6, 0, 0, 0),
        time(22, 0, 0, 0),
    )
    .unwrap();
    let mut repo = InMemoryRepository::new(settings);
    let open = CategoryId::new();
    let hidden = CategoryId::new();
    repo.create_category(Category::new(open, "Studio", CategoryColor::Blue, true).unwrap())
        .unwrap();
    repo.create_category(Category::new(hidden, "Calls", CategoryColor::Teal, false).unwrap())
        .unwrap();
    let id = RecurrenceSeriesId::new();
    let mut draft = EventDraft::new(
        "Daily practice",
        date(2026, 12, 28),
        time(8, 0, 0, 0),
        time(8, 45, 0, 0),
        open,
        None,
    );
    repo.create_series(
        RecurrenceSeries::new(
            id,
            draft.clone(),
            RecurrenceRule::Daily,
            None,
            Timestamp::UNIX_EPOCH,
        )
        .unwrap(),
    )
    .unwrap();
    repo.upsert_exception(RecurrenceException::cancelled(id, date(2026, 12, 30)))
        .unwrap();
    draft.category_id = hidden;
    draft.date = date(2027, 1, 1);
    draft.start_time = time(12, 0, 0, 0);
    draft.end_time = time(13, 20, 0, 0);
    repo.upsert_exception(
        RecurrenceException::modified(id, date(2026, 12, 31), draft, Timestamp::UNIX_EPOCH)
            .unwrap(),
    )
    .unwrap();
    repo
}

#[test]
fn local_week_counts_rescheduled_and_hidden_work_on_the_actual_date() {
    let repo = report_calendar();
    let report = WeeklyReport::read(&repo, date(2027, 1, 1)).unwrap();
    assert_eq!(report.dates[0], date(2026, 12, 28));
    assert_eq!(report.dates[6], date(2027, 1, 3));
    assert_eq!(report.daily_minutes, [45, 45, 0, 0, 125, 45, 45]);
    assert_eq!(report.event_count, 6);
    assert_eq!(report.minutes(), 305);
    assert_eq!(report.categories[0].minutes(), 225);
    assert_eq!(report.categories[1].category.name(), "Calls");
    assert_eq!(report.categories[1].daily_minutes, [0, 0, 0, 0, 80, 0, 0]);
    let empty = WeeklyReport::read(&repo, date(2026, 12, 27)).unwrap();
    assert_eq!(empty.daily_minutes, [0; 7]);
    assert_eq!(empty.event_count, 0);
}

#[test]
fn allowances_track_overruns_and_follow_the_remaining_category() {
    let mut repo = report_calendar();
    let day = date(2026, 12, 31);
    let report = WeeklyReport::read(&repo, day).unwrap();
    let studio = report.categories[0].category.id();
    let calls = report.categories[1].category.id();
    assert_eq!(report.categories[0].remaining_minutes(), None);
    repo.planning_mut().weekly_budgets.insert(studio, 210);
    repo.planning_mut().weekly_budgets.insert(calls, 120);
    let report = WeeklyReport::read(&repo, day).unwrap();
    assert_eq!(report.categories[0].remaining_minutes(), Some(-15));
    assert_eq!(report.categories[1].remaining_minutes(), Some(40));
    let mut data = repo.snapshot().unwrap();
    let copy = serde_json::to_string(&data.planning).unwrap();
    assert_eq!(data.planning, serde_json::from_str(&copy).unwrap());
    data.planning.replace_category(studio, calls);
    assert_eq!(data.planning.weekly_budgets.len(), 1);
    assert_eq!(data.planning.weekly_budgets[&calls], 120);
    data.planning.replace_category(calls, studio);
    assert_eq!(data.planning.weekly_budgets[&studio], 120);
    for value in [0, 10_081] {
        data.planning.weekly_budgets.insert(studio, value);
        assert!(InMemoryRepository::from_snapshot(&data).is_err());
    }
}

#[test]
fn csv_preserves_local_dates_quotes_names_and_refuses_to_overwrite() {
    let mut repo = report_calendar();
    let date = date(2027, 1, 1);
    let id = WeeklyReport::read(&repo, date).unwrap().categories[0]
        .category
        .id();
    repo.planning_mut().weekly_budgets.insert(id, 195);
    let extra = Category::new(
        CategoryId::new(),
        "=Écrire, \"notes\"",
        CategoryColor::Blue,
        true,
    )
    .unwrap();
    repo.create_category(extra).unwrap();
    let report = WeeklyReport::read(&repo, date).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("week.csv");
    report.export_csv(&path).unwrap();
    let contents = std::fs::read_to_string(&path).unwrap();
    assert!(contents.starts_with(
        "Category,2026-12-28,2026-12-29,2026-12-30,2026-12-31,2027-01-01,2027-01-02,2027-01-03,"
    ));
    assert!(contents.contains("\"Studio\",45,45,0,0,45,45,45,225,195,-30\r\n"));
    assert!(contents.contains("\"Calls\",0,0,0,0,80,0,0,80,,\r\n"));
    assert!(contents.contains("\"'=Écrire, \"\"notes\"\"\","));
    assert!(contents.ends_with("Week total,45,45,0,0,125,45,45,305,,\r\n"));
    assert!(!contents.contains("Daily practice"));
    std::fs::write(&path, b"keep").unwrap();
    assert!(report.export_csv(&path).is_err());
    assert_eq!(std::fs::read_to_string(path).unwrap(), "keep");
}
