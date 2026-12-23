use cadence_core::{
    domain::{Event, EventDraft, EventId, EventOccurrence, ReminderOffset},
    planning::templates::EventTemplate,
    store::{BACKUP_FORMAT_VERSION, SqliteRepository, TimetableRepository, ValidatedBackup},
};
use jiff::{
    Timestamp,
    civil::{date, time},
};
use serde_json::json;

#[test]
fn saved_templates_are_independent_and_follow_category_replacements() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("templates.sqlite3");
    let mut repo = SqliteRepository::open(&path).unwrap();
    let mut data = repo.snapshot().unwrap();
    let category = data.categories[0].id();
    let replacement = data.categories[1].id();
    let mut original = EventDraft::new(
        "Portfolio review",
        date(2027, 1, 12),
        time(11, 15, 0, 0),
        time(12, 0, 0, 0),
        category,
        Some("Include sketches".into()),
    )
    .with_reminder(Some(ReminderOffset::new(15).unwrap()));
    let event = Event::new(EventId::new(), original.clone(), Timestamp::UNIX_EPOCH).unwrap();
    let template = EventTemplate::capture("  Studio ", &EventOccurrence::standalone(&event));
    assert_eq!(template.name, "Studio");
    original.date = date(2028, 2, 29);
    let draft = template.for_date(original.date);
    assert_eq!(draft.recurrence, None);
    assert_eq!(draft.to_domain().unwrap(), original);
    data.planning.templates.push(template);
    repo.replace_snapshot(&data).unwrap();
    drop(repo);
    let mut repo = SqliteRepository::open(&path).unwrap();
    assert_eq!(repo.snapshot().unwrap(), data);
    let json = json!({
        "format_version": BACKUP_FORMAT_VERSION, "application_version": "0.1.10",
        "exported_at": "2026-12-23T10:00:00Z", "data": data,
    });
    assert_eq!(
        ValidatedBackup::from_json(&json.to_string())
            .unwrap()
            .snapshot(),
        &data
    );
    assert!(repo.delete_category(category).is_err());
    data.planning.replace_category(category, replacement);
    assert_eq!(data.planning.category_usage(category), 0);
    assert_eq!(data.planning.templates[0].category_id, replacement);
    repo.replace_snapshot(&data).unwrap();
    let mut invalid = data.clone();
    let mut duplicate = invalid.planning.templates[0].clone();
    duplicate.name = "STUDIO".to_owned();
    invalid.planning.templates.push(duplicate);
    assert!(repo.replace_snapshot(&invalid).is_err());
    assert_eq!(repo.snapshot().unwrap(), data);
}
