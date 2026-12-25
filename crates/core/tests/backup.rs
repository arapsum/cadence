use std::fs;

use cadence_core::{
    domain::{
        ClockFormat, Event, EventDraft, EventId, RecurrenceException, RecurrenceRule,
        RecurrenceSeries, RecurrenceSeriesId, ReminderOffset, Settings, SnapInterval, TimeZoneId,
        WeekStart,
    },
    store::{
        InMemoryRepository, PersistenceSnapshot, SqliteRepository, StorageClient,
        TimetableRepository, ValidatedBackup, default_categories,
    },
};
use jiff::{
    Timestamp,
    civil::{Date, Time},
};
use rusqlite::Connection;
use serde_json::{Value, json};
use tempfile::tempdir;

fn source_snapshot() -> PersistenceSnapshot {
    let settings = Settings::new(
        WeekStart::Monday,
        ClockFormat::TwentyFourHour,
        TimeZoneId::new("America/New_York").unwrap(),
        SnapInterval::new(30).unwrap(),
        Time::constant(7, 0, 0, 0),
        Time::constant(22, 0, 0, 0),
    )
    .unwrap();
    let mut repository = InMemoryRepository::new(settings);
    for category in default_categories() {
        repository.create_category(category).unwrap();
    }
    let category = repository.categories().unwrap()[0].id();
    let timestamp = Timestamp::from_second(100).unwrap();
    let draft = EventDraft::new(
        "Backup round trip",
        Date::constant(2026, 3, 7),
        Time::constant(8, 0, 0, 0),
        Time::constant(9, 0, 0, 0),
        category,
        Some("Keep notes and local clock times".to_owned()),
    )
    .with_reminder(Some(ReminderOffset::new(15).unwrap()));
    repository
        .create_event(Event::new(EventId::new(), draft.clone(), timestamp).unwrap())
        .unwrap();
    let mut template = draft;
    template.start_time = Time::constant(11, 0, 0, 0);
    template.end_time = Time::constant(12, 0, 0, 0);
    let series_id = RecurrenceSeriesId::new();
    repository
        .create_series(
            RecurrenceSeries::new(
                series_id,
                template.clone(),
                RecurrenceRule::Daily,
                None,
                timestamp,
            )
            .unwrap(),
        )
        .unwrap();
    repository
        .upsert_exception(RecurrenceException::cancelled(
            series_id,
            Date::constant(2026, 3, 8),
        ))
        .unwrap();
    template.date = Date::constant(2026, 3, 9);
    "Changed routine".clone_into(&mut template.title);
    repository
        .upsert_exception(
            RecurrenceException::modified(series_id, template.date, template, timestamp).unwrap(),
        )
        .unwrap();
    let mut preferences = repository.preferences().unwrap();
    preferences.category_filter = Some(category);
    preferences.notifications_enabled = true;
    preferences.reduce_motion = true;
    preferences.appearance.font_size = 18;
    repository.replace_preferences(preferences).unwrap();
    repository.snapshot().unwrap()
}

fn backup_value() -> Value {
    json!({
        "format_version": 4,
        "application_version": "0.1.10",
        "exported_at": "2026-11-08T10:00:00Z",
        "data": source_snapshot(),
    })
}

#[test]
fn export_preview_restore_round_trip_preserves_all_data_and_previous_timetable() {
    let directory = tempdir().unwrap();
    let source = StorageClient::spawn(directory.path().join("source.sqlite3"));
    let expected = source_snapshot();
    source
        .replace(expected.clone())
        .recv_blocking()
        .unwrap()
        .unwrap();
    let backup_path = directory.path().join("backup.json");
    source
        .export_to_path(&backup_path)
        .recv_blocking()
        .unwrap()
        .unwrap();

    let target_path = directory.path().join("target.sqlite3");
    let target = StorageClient::spawn(&target_path);
    let previous = target.load().recv_blocking().unwrap().unwrap();
    let preview = target
        .preview_backup(&backup_path)
        .recv_blocking()
        .unwrap()
        .unwrap();
    assert_eq!(preview.snapshot(), &expected);
    assert_eq!(target.load().recv_blocking().unwrap().unwrap(), previous);

    // Confirmation restores what was reviewed, even if another process edits the file.
    fs::write(&backup_path, "changed after preview").unwrap();
    let result = target
        .restore_backup(preview)
        .recv_blocking()
        .unwrap()
        .unwrap();
    assert_eq!(result.snapshot, expected);
    assert_eq!(target.load().recv_blocking().unwrap().unwrap(), expected);
    assert_eq!(
        SqliteRepository::open(&target_path)
            .unwrap()
            .load_snapshot()
            .unwrap(),
        expected
    );
    let preserved =
        ValidatedBackup::from_json(&fs::read_to_string(result.previous_backup_path).unwrap())
            .unwrap();
    assert_eq!(preserved.snapshot(), &previous);
}

#[test]
fn malformed_and_unsupported_backups_never_change_the_database() {
    let directory = tempdir().unwrap();
    let client = StorageClient::spawn(directory.path().join("cadence.sqlite3"));
    let before = client.load().recv_blocking().unwrap().unwrap();
    let path = directory.path().join("bad.json");
    for contents in [
        "{}",
        "not json",
        "{\"format_version\":999}",
        "{\"format_version\":3}",
    ] {
        fs::write(&path, contents).unwrap();
        assert!(
            client
                .preview_backup(&path)
                .recv_blocking()
                .unwrap()
                .is_err()
        );
        assert_eq!(client.load().recv_blocking().unwrap().unwrap(), before);
    }
    for entry in fs::read_dir(directory.path()).unwrap() {
        let name = entry.unwrap().file_name();
        assert!(name == "cadence.sqlite3" || name == "cadence.sqlite3.lock" || name == "bad.json");
    }
}

#[test]
fn exports_never_replace_files_or_create_missing_database_sidecars() {
    let directory = tempdir().unwrap();
    let root = directory.path();
    let client = StorageClient::spawn(root.join("cadence.sqlite3"));
    let before = client.load().recv_blocking().unwrap().unwrap();
    fs::create_dir(root.join("alias")).unwrap();
    for suffix in ["", "-journal", "-shm", "-wal", ".lock"] {
        let path = root.join(format!("alias/../cadence.sqlite3{suffix}"));
        let original = fs::read(&path).ok();
        assert!(
            client
                .export_to_path(&path)
                .recv_blocking()
                .unwrap()
                .is_err()
        );
        assert_eq!(fs::read(path).ok(), original);
    }

    let existing = root.join("my-backup.json");
    fs::write(&existing, "keep this").unwrap();
    assert!(
        client
            .export_to_path(&existing)
            .recv_blocking()
            .unwrap()
            .is_err()
    );
    assert_eq!(fs::read_to_string(existing).unwrap(), "keep this");
    assert_eq!(client.load().recv_blocking().unwrap().unwrap(), before);
}

#[cfg(unix)]
#[test]
fn exports_reject_symlinked_sidecars_and_database_aliases() {
    use std::os::unix::fs::symlink;

    let directory = tempdir().unwrap();
    let root = directory.path();
    let database = root.join("cadence.sqlite3");
    let client = StorageClient::spawn(&database);
    let before = client.load().recv_blocking().unwrap().unwrap();
    symlink(root, root.join("alias")).unwrap();
    symlink(root.join("cadence.sqlite3-wal"), root.join("link")).unwrap();
    fs::hard_link(&database, root.join("hard-link")).unwrap();
    for name in ["alias/cadence.sqlite3-shm", "link", "hard-link"] {
        assert!(
            client
                .export_to_path(root.join(name))
                .recv_blocking()
                .unwrap()
                .is_err()
        );
    }
    assert!(root.join("link").is_symlink());
    assert!(!root.join("cadence.sqlite3-wal").exists());
    assert!(!root.join("cadence.sqlite3-shm").exists());
    assert_eq!(
        fs::read(root.join("hard-link")).unwrap(),
        fs::read(database).unwrap()
    );
    assert_eq!(client.load().recv_blocking().unwrap().unwrap(), before);
}

#[test]
fn backup_validation_rechecks_invariants_bypassed_by_serde() {
    let original = backup_value();
    let missing_id = json!(EventId::new());
    let cases = [
        ("/data/events/0/title", json!("   ")),
        ("/data/events/0/end_time", json!("07:00:00")),
        ("/data/events/0/reminder", json!(1441)),
        ("/data/events/0/category_id", missing_id.clone()),
        ("/data/settings/snap_minutes", json!(0)),
        ("/data/settings/time_zone", json!("Not/A_Zone")),
        ("/data/settings/day_end", json!("06:00:00")),
        ("/data/preferences/category_filter", missing_id.clone()),
        ("/data/preferences/appearance/font_size", json!(65535)),
        ("/data/categories/0/name", json!("")),
        ("/data/recurrence_series/0/rule", json!({"Weekly": 128})),
        ("/data/recurrence_series/0/ends_on", json!("2026-03-01")),
        ("/data/recurrence_series/0/template/reminder", json!(1441)),
        ("/data/recurrence_exceptions/0/series_id", missing_id),
        (
            "/data/recurrence_exceptions/0/original_date",
            json!("2026-03-01"),
        ),
        ("/exported_at", json!("invalid timestamp")),
    ];
    for (pointer, value) in cases {
        let mut invalid = original.clone();
        *invalid.pointer_mut(pointer).unwrap() = value;
        assert!(
            ValidatedBackup::from_json(&invalid.to_string()).is_err(),
            "accepted {pointer}"
        );
    }
    for collection in [
        "events",
        "categories",
        "recurrence_series",
        "recurrence_exceptions",
    ] {
        let mut invalid = original.clone();
        let values = invalid["data"][collection].as_array_mut().unwrap();
        values.push(values[0].clone());
        assert!(
            ValidatedBackup::from_json(&invalid.to_string()).is_err(),
            "accepted duplicate {collection}"
        );
    }
}

#[test]
fn failed_restore_transaction_preserves_every_table_and_the_safety_backup() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("cadence.sqlite3");
    let client = StorageClient::spawn(&path);
    let before = client.load().recv_blocking().unwrap().unwrap();
    Connection::open(&path).unwrap().execute_batch(
        "CREATE TRIGGER reject_restore BEFORE INSERT ON events BEGIN SELECT RAISE(ABORT, 'simulated failure'); END;"
    ).unwrap();
    let backup = ValidatedBackup::from_json(&backup_value().to_string()).unwrap();
    assert!(
        client
            .restore_backup(backup)
            .recv_blocking()
            .unwrap()
            .is_err()
    );
    assert_eq!(client.load().recv_blocking().unwrap().unwrap(), before);
    assert_eq!(
        SqliteRepository::open(&path)
            .unwrap()
            .load_snapshot()
            .unwrap(),
        before
    );
    let safety = fs::read_dir(directory.path())
        .unwrap()
        .map(Result::unwrap)
        .find(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with("cadence-before-restore-")
        })
        .unwrap();
    assert_eq!(
        ValidatedBackup::from_json(&fs::read_to_string(safety.path()).unwrap())
            .unwrap()
            .snapshot(),
        &before
    );
}

#[test]
fn failed_safety_backup_prevents_restore() {
    let directory = tempdir().unwrap();
    let original = directory.path().join("original");
    fs::create_dir(&original).unwrap();
    let client = StorageClient::spawn(original.join("cadence.sqlite3"));
    let before = client.load().recv_blocking().unwrap().unwrap();
    let moved = directory.path().join("moved");
    fs::rename(&original, &moved).unwrap();
    let backup = ValidatedBackup::from_json(&backup_value().to_string()).unwrap();
    assert!(
        client
            .restore_backup(backup)
            .recv_blocking()
            .unwrap()
            .is_err()
    );
    assert_eq!(client.load().recv_blocking().unwrap().unwrap(), before);
    assert_eq!(
        SqliteRepository::open(moved.join("cadence.sqlite3"))
            .unwrap()
            .load_snapshot()
            .unwrap(),
        before
    );
}

#[test]
fn legacy_schedule_overlaps_remain_available_for_explicit_repair() {
    let mut value = backup_value();
    let mut overlapping = value["data"]["events"][0].clone();
    overlapping["id"] = json!(EventId::new());
    value["data"]["events"]
        .as_array_mut()
        .unwrap()
        .push(overlapping);
    let backup = ValidatedBackup::from_json(&value.to_string()).unwrap();
    assert_eq!(backup.snapshot().events.len(), 2);
}
