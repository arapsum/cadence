use std::{collections::BTreeSet, fs};

use cadence_core::{
    domain::{
        ClockFormat, RecurrenceExceptionKind, RecurrenceRule, Settings, SnapInterval, TimeZoneId,
        WeekStart,
    },
    planning::ical::{
        CalendarImport, ImportStatus, export_calendar, export_to_path, review_import,
    },
    store::{InMemoryRepository, PersistenceSnapshot, TimetableRepository as _},
};
use jiff::{
    Timestamp,
    civil::{date, time},
    tz::TimeZone,
};

fn snapshot(timezone: &str) -> PersistenceSnapshot {
    let settings = Settings::new(
        WeekStart::Monday,
        ClockFormat::TwentyFourHour,
        TimeZoneId::new(timezone).unwrap(),
        SnapInterval::default(),
        time(6, 0, 0, 0),
        time(21, 0, 0, 0),
    )
    .unwrap();
    InMemoryRepository::new(settings).snapshot().unwrap()
}

fn calendar(body: &str) -> String {
    format!(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Test//Cadence//EN\r\n{body}END:VCALENDAR\r\n"
    )
}

fn event(uid: &str, fields: &str) -> String {
    format!("BEGIN:VEVENT\r\nUID:{uid}\r\nDTSTAMP:20261201T080000Z\r\n{fields}END:VEVENT\r\n")
}

fn read(contents: &str, timezone: &str) -> CalendarImport {
    CalendarImport::parse(contents.as_bytes(), &TimeZone::get(timezone).unwrap()).unwrap()
}

fn all(calendar: &CalendarImport) -> BTreeSet<usize> {
    (0..calendar.entries().len()).collect()
}

#[test]
fn preview_checks_overlaps_and_duplicates_without_mutating_the_timetable() {
    let original = snapshot("Etc/UTC");
    let first = event(
        "first@example",
        "SUMMARY:First\r\nDTSTART:20261201T090000Z\r\nDTEND:20261201T100000Z\r\n",
    );
    let overlap = event(
        "overlap@example",
        "SUMMARY:Overlap\r\nDTSTART:20261201T093000Z\r\nDTEND:20261201T103000Z\r\n",
    );
    let adjacent = event(
        "adjacent@example",
        "SUMMARY:Adjacent\r\nDTSTART:20261201T103000Z\r\nDURATION:PT30M\r\n",
    );
    let unsupported = event(
        "monthly@example",
        "SUMMARY:Monthly\r\nDTSTART:20261201T110000Z\r\nDTEND:20261201T120000Z\r\nRRULE:FREQ=MONTHLY\r\n",
    );
    let input = read(
        &calendar(&format!("{first}{overlap}{adjacent}{first}{unsupported}")),
        "Etc/UTC",
    );
    let preview = review_import(&input, &original, &all(&input), Timestamp::UNIX_EPOCH).unwrap();
    assert_eq!(original.events, []);
    assert_eq!(preview.included, BTreeSet::from([0, 2]));
    assert!(matches!(preview.statuses[1], ImportStatus::Conflict(_)));
    assert_eq!(preview.statuses[3], ImportStatus::Duplicate);
    assert!(matches!(preview.statuses[4], ImportStatus::Unsupported(_)));

    let chosen = review_import(
        &input,
        &original,
        &BTreeSet::from([1, 2]),
        Timestamp::UNIX_EPOCH,
    )
    .unwrap();
    assert_eq!(chosen.included, BTreeSet::from([1, 2]));
    assert!(matches!(chosen.statuses[0], ImportStatus::Conflict(_)));
    assert_eq!(chosen.statuses[1], ImportStatus::Ready);
    let merged = chosen.into_snapshot();
    assert!(merged.events.iter().any(|item| item.title() == "Overlap"));

    let next = read(
        &calendar(&event(
            "overlap@example",
            "SUMMARY:External edit\r\nDTSTART:20261202T090000Z\r\nDTEND:20261202T100000Z\r\n",
        )),
        "Etc/UTC",
    );
    let duplicate = review_import(&next, &merged, &all(&next), Timestamp::UNIX_EPOCH).unwrap();
    assert_eq!(duplicate.statuses, [ImportStatus::Duplicate]);
    assert!(duplicate.included.is_empty());
}

#[test]
fn roundtrip_preserves_local_dates_folds_unicode_and_encodes_portable_times() {
    let summary = format!("{}\\, planning\\; review", "é".repeat(64));
    let input = calendar(&format!(
        "{}{}{}",
        event(
            "all-day@example",
            &format!(
                "SUMMARY:{summary}\r\nDTSTART;VALUE=DATE:20261221\r\nDTEND;VALUE=DATE:20261224\r\nDESCRIPTION:First\\nSecond\\\\Line\r\nCATEGORIES:Work\\, School,Other\r\n"
            )
        ),
        event(
            "utc@example",
            "SUMMARY:UTC event\r\nDTSTART:20261221T223000Z\r\nDTEND:20261221T233000Z\r\n"
        ),
        event(
            "named@example",
            "SUMMARY:New York event\r\nDTSTART;TZID=\"America/New_York\":20261222T091500\r\nDTEND;TZID=America/New_York:20261222T100000\r\n"
        )
    ));
    let timezone = "Africa/Nairobi";
    let input = read(&input, timezone);
    let merged = review_import(
        &input,
        &snapshot(timezone),
        &all(&input),
        Timestamp::UNIX_EPOCH,
    )
    .unwrap()
    .into_snapshot();
    assert_eq!(merged.planning.spans.len(), 1);
    let span = &merged.planning.spans[0];
    assert_eq!(span.start, date(2026, 12, 21));
    assert_eq!(span.end, date(2026, 12, 24));
    assert_eq!(span.notes.as_deref(), Some("First\nSecond\\Line"));
    assert!(
        merged
            .categories
            .iter()
            .any(|category| category.name() == "Work, School")
    );
    assert_eq!(merged.events[0].date(), date(2026, 12, 22));
    assert_eq!(merged.events[0].start_time(), time(1, 30, 0, 0));
    assert_eq!(merged.events[1].start_time(), time(17, 15, 0, 0));
    let output = export_calendar(&merged, Timestamp::UNIX_EPOCH).unwrap();
    assert!(output.contains("DTSTART:20261221T223000Z\r\n"));
    assert!(output.contains("DTEND;VALUE=DATE:20261224\r\n"));
    assert!(output.contains("TRANSP:OPAQUE\r\n"));
    assert!(output.contains("UID:all-day@example\r\n"));
    assert!(output.split("\r\n").all(|line| line.len() <= 75));
    assert!(output.contains("\r\n "));
    let parsed = read(&output, timezone);
    let restored = review_import(
        &parsed,
        &snapshot(timezone),
        &all(&parsed),
        Timestamp::UNIX_EPOCH,
    )
    .unwrap()
    .into_snapshot();
    assert_eq!(restored.planning.spans[0].title, span.title);
    assert_eq!(restored.planning.spans[0].notes, span.notes);
    assert_eq!(
        restored
            .events
            .iter()
            .map(|item| item.draft().start_time)
            .collect::<Vec<_>>(),
        vec![time(1, 30, 0, 0), time(17, 15, 0, 0)]
    );
}

#[test]
fn transparent_all_day_events_round_trip_as_free() {
    let timezone = "Etc/UTC";
    let contents = calendar(&event(
        "free-span@example",
        "SUMMARY:Anniversary\r\nDTSTART;VALUE=DATE:20261224\r\nDTEND;VALUE=DATE:20261226\r\nTRANSP:transparent\r\n",
    ));
    let source = snapshot(timezone);
    let parsed = read(&contents, timezone);
    assert!(
        parsed.entries()[0]
            .schedule_label()
            .unwrap()
            .contains("Free")
    );
    let merged = review_import(&parsed, &source, &all(&parsed), Timestamp::UNIX_EPOCH)
        .unwrap()
        .into_snapshot();
    assert_eq!(
        merged.planning.free_spans,
        BTreeSet::from([merged.planning.spans[0].id])
    );
    InMemoryRepository::from_snapshot(&merged).unwrap();

    let output = export_calendar(&merged, Timestamp::UNIX_EPOCH).unwrap();
    assert!(output.contains("TRANSP:TRANSPARENT\r\n"));
    let reloaded = read(&output, timezone);
    let restored = review_import(&reloaded, &source, &all(&reloaded), Timestamp::UNIX_EPOCH)
        .unwrap()
        .into_snapshot();
    assert_eq!(
        restored.planning.free_spans,
        BTreeSet::from([restored.planning.spans[0].id])
    );
}

#[test]
fn recurring_event_roundtrips_count_cancellation_and_moved_occurrence() {
    let uid = "routine@example";
    let master = event(
        uid,
        "SUMMARY:Focus\r\nDESCRIPTION:Master note\r\nDTSTART:20261221T090000\r\nDTEND:20261221T100000\r\nRRULE:FREQ=WEEKLY;BYDAY=MO,WE;COUNT=4\r\nEXDATE:20261223T090000\r\n",
    );
    let edit = event(
        uid,
        "RECURRENCE-ID:20261228T090000\r\nSUMMARY:Moved focus\r\nDESCRIPTION:\r\nDTSTART:20261229T110000\r\nDTEND:20261229T120000\r\n",
    );
    let input = read(&calendar(&format!("{edit}{master}")), "Etc/UTC");
    let merged = review_import(
        &input,
        &snapshot("Etc/UTC"),
        &all(&input),
        Timestamp::UNIX_EPOCH,
    )
    .unwrap()
    .into_snapshot();
    assert_eq!(merged.recurrence_series.len(), 1);
    let routine = &merged.recurrence_series[0];
    assert!(matches!(routine.rule(), RecurrenceRule::Weekly(_)));
    assert_eq!(routine.ends_on(), Some(date(2026, 12, 30)));
    assert!(matches!(
        merged.recurrence_exceptions[0].kind(),
        RecurrenceExceptionKind::Cancelled
    ));
    assert!(
        matches!(merged.recurrence_exceptions[1].kind(), RecurrenceExceptionKind::Modified(draft) if draft.date == date(2026, 12, 29) && draft.notes.is_none())
    );

    let exported = export_calendar(&merged, Timestamp::UNIX_EPOCH).unwrap();
    assert_eq!(exported.matches("UID:routine@example\r\n").count(), 2);
    assert!(exported.contains("EXDATE:20261223T090000\r\n"));
    assert!(exported.contains("RECURRENCE-ID:20261228T090000\r\n"));
    let parsed = read(&exported, "Etc/UTC");
    let restored = review_import(
        &parsed,
        &snapshot("Etc/UTC"),
        &all(&parsed),
        Timestamp::UNIX_EPOCH,
    )
    .unwrap()
    .into_snapshot();
    assert_eq!(restored.recurrence_series[0].ends_on(), routine.ends_on());
    assert_eq!(restored.recurrence_exceptions.len(), 2);
    assert!(
        matches!(restored.recurrence_exceptions[1].kind(), RecurrenceExceptionKind::Modified(draft) if draft.notes.is_none())
    );
    let restored_from_backup = InMemoryRepository::from_snapshot(&restored)
        .unwrap()
        .snapshot()
        .unwrap();
    assert!(
        export_calendar(&restored_from_backup, Timestamp::UNIX_EPOCH)
            .unwrap()
            .contains("UID:routine@example\r\n")
    );
}

#[test]
fn invalid_or_unrepresentable_entries_are_reported_and_export_cannot_clobber_files() {
    let events = format!(
        "{}{}{}",
        event(
            "multi-day@example",
            "SUMMARY:Overnight\r\nDTSTART:20261221T230000\r\nDTEND:20261222T010000\r\n"
        ),
        event(
            "invalid-duration@example",
            "SUMMARY:Huge duration\r\nDTSTART;VALUE=DATE:20261221\r\nDURATION:P2147483647D\r\n"
        ),
        event(
            "unknown-zone@example",
            "SUMMARY:Unknown timezone\r\nDTSTART;TZID=Example/NotReal:20261221T090000\r\nDTEND;TZID=Example/NotReal:20261221T100000\r\n"
        )
    );
    let input = read(&calendar(&events), "Etc/UTC");
    let original = snapshot("Etc/UTC");
    let result = review_import(&input, &original, &all(&input), Timestamp::UNIX_EPOCH).unwrap();
    assert_eq!(result.statuses.len(), 3);
    assert!(
        result
            .statuses
            .iter()
            .all(|status| matches!(status, ImportStatus::Unsupported(_)))
    );
    assert!(result.included.is_empty());
    assert!(CalendarImport::parse(b"BEGIN:VCALENDAR\r\nEND:VEVENT\r\n", &TimeZone::UTC).is_err());
    assert!(CalendarImport::parse(&vec![0; 4 * 1024 * 1024 + 1], &TimeZone::UTC).is_err());

    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("cadence.ics");
    fs::write(&path, b"existing file").unwrap();
    assert!(export_to_path(&original, &path, Timestamp::UNIX_EPOCH).is_err());
    assert_eq!(fs::read(&path).unwrap(), b"existing file");
    let destination = directory.path().join("new.ics");
    export_to_path(&original, &destination, Timestamp::UNIX_EPOCH).unwrap();
    assert!(
        fs::read_to_string(destination)
            .unwrap()
            .ends_with("END:VCALENDAR\r\n")
    );
}

#[test]
fn reader_unfolds_utf8_bytes_and_writer_ignores_invalid_uid_metadata() {
    let mut input = b"BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nSUMMARY:Caf\xc3\r\n \xa9\r\nDTSTART:20261221T090000\r\nDTEND:20261221T100000\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n".to_vec();
    let timezone = TimeZone::get("Etc/UTC").unwrap();
    let calendar = CalendarImport::parse(&input, &timezone).unwrap();
    let mut merged = review_import(
        &calendar,
        &snapshot("Etc/UTC"),
        &all(&calendar),
        Timestamp::UNIX_EPOCH,
    )
    .unwrap()
    .into_snapshot();
    assert_eq!(merged.events[0].title(), "Café");
    let id = merged.events[0].id();
    merged
        .planning
        .ical_uids
        .insert(id, "malicious\r\nSUMMARY:Injected".to_owned());
    let output = export_calendar(&merged, Timestamp::UNIX_EPOCH).unwrap();
    assert!(output.contains(&format!("UID:{id}@cadence.local\r\n")));
    assert!(!output.contains("Injected"));

    input.truncate(input.len() - "END:VCALENDAR\r\n".len());
    assert!(CalendarImport::parse(&input, &timezone).is_err());
}
