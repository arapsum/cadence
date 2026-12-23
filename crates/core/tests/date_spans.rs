use cadence_core::{
    domain::EventId,
    planning::{DateSpan, availability::DayHours},
    store::{BACKUP_FORMAT_VERSION, SqliteRepository, TimetableRepository, ValidatedBackup},
};
use jiff::civil::{Weekday, date, time};
use serde_json::json;

#[test]
fn date_spans_survive_reopening_and_bad_replacements_are_atomic() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("calendar.sqlite3");
    let mut store = SqliteRepository::open(&path).unwrap();
    let mut data = store.snapshot().unwrap();
    let span = DateSpan {
        id: EventId::new(),
        title: "Field trip".into(),
        start: date(2028, 2, 28),
        end: date(2028, 3, 1),
        category_id: data.categories[0].id(),
        notes: Some("Bring boots".into()),
    };
    assert!(span.contains(date(2028, 2, 29)));
    assert!(!span.contains(date(2028, 3, 1)));
    data.planning.free_spans.insert(span.id);
    data.planning
        .working_hours
        .set(Weekday::Monday, DayHours::Off);
    data.planning.working_hours.set(
        Weekday::Tuesday,
        DayHours::Custom {
            start: time(10, 0, 0, 0),
            end: time(16, 0, 0, 0),
        },
    );
    data.planning.spans.push(span.clone());
    store.replace_snapshot(&data).unwrap();
    drop(store);
    let mut store = SqliteRepository::open(&path).unwrap();
    assert_eq!(store.snapshot().unwrap(), data);
    assert!(store.delete_category(span.category_id).is_err());
    let mut invalid = data.clone();
    invalid.planning.spans[0].end = span.start;
    assert!(store.replace_snapshot(&invalid).is_err());
    invalid.planning.spans = vec![span.clone(), span];
    assert!(store.replace_snapshot(&invalid).is_err());
    let mut invalid = data.clone();
    invalid.planning.spans.clear();
    assert!(store.replace_snapshot(&invalid).is_err());
    let mut invalid = data.clone();
    invalid.planning.working_hours.set(
        Weekday::Tuesday,
        DayHours::Custom {
            start: time(16, 0, 0, 0),
            end: time(10, 0, 0, 0),
        },
    );
    assert!(store.replace_snapshot(&invalid).is_err());
    assert_eq!(store.snapshot().unwrap(), data);
}

#[test]
fn a_backup_from_before_planning_data_still_opens() {
    let dir = tempfile::tempdir().unwrap();
    let data = SqliteRepository::open(dir.path().join("calendar.sqlite3"))
        .unwrap()
        .snapshot()
        .unwrap();
    let mut backup = json!({
        "format_version": BACKUP_FORMAT_VERSION,
        "application_version": "0.1.10",
        "exported_at": "2026-12-23T10:00:00Z",
        "data": data
    });
    backup["data"].as_object_mut().unwrap().remove("planning");
    let result = ValidatedBackup::from_json(&backup.to_string()).unwrap();
    assert_eq!(result.snapshot(), &data);
}
