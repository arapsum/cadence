use std::{
    collections::HashMap,
    fs::{self, OpenOptions},
    io::Write,
    path::Path,
};

use jiff::{
    Timestamp,
    civil::{Date, DateTime},
    tz::TimeZone,
};

use crate::{
    domain::{CategoryId, EventDraft, EventId, RecurrenceExceptionKind, RecurrenceRule},
    planning::DateSpan,
    store::PersistenceSnapshot,
};

use super::{local_uid, weekday_name};

/// Formats a timetable snapshot as an iCalendar 2.0 document.
/// Recurring entries use floating wall-clock times so they repeat at the displayed hour.
/// # Errors
/// Returns an error for dates or times outside the representable iCalendar format.
pub fn export_calendar(
    snapshot: &PersistenceSnapshot,
    timestamp: Timestamp,
) -> Result<String, String> {
    let timezone =
        TimeZone::get(snapshot.settings.time_zone().as_str()).map_err(|error| error.to_string())?;
    let categories = snapshot
        .categories
        .iter()
        .map(|value| (value.id(), value.name()))
        .collect::<HashMap<_, _>>();
    let uid = |id, routine| {
        snapshot
            .planning
            .ical_uids
            .get(&id)
            .filter(|value| !value.trim().is_empty() && !value.chars().any(char::is_control))
            .cloned()
            .unwrap_or_else(|| local_uid(id, routine))
    };
    let mut calendar = Writer::default();
    calendar.line("BEGIN:VCALENDAR");
    calendar.line("VERSION:2.0");
    calendar.line("PRODID:-//Cadence//Cadence Timetable//EN");
    calendar.line("CALSCALE:GREGORIAN");
    for event in &snapshot.events {
        calendar.begin_event(&uid(event.id(), false), event.updated_at())?;
        calendar.timed_event(&event.draft(), &categories, Some(&timezone))?;
        calendar.line("END:VEVENT");
    }
    for span in &snapshot.planning.spans {
        calendar.begin_event(&uid(span.id, false), timestamp)?;
        calendar.all_day_event(
            span,
            categories.get(&span.category_id).copied(),
            snapshot.planning.free_spans.contains(&span.id),
        )?;
        calendar.line("END:VEVENT");
    }
    for series in &snapshot.recurrence_series {
        let mut draft = series.template();
        if series.rule() != RecurrenceRule::Daily {
            let Some(start) = first_matching_date(draft.date, series.rule()) else {
                continue;
            };
            draft.date = start;
        }
        if series.ends_on().is_some_and(|end| end < draft.date) {
            continue;
        }
        let uid = uid(EventId::from_uuid(series.id().as_uuid()), true);
        calendar.begin_event(&uid, series.updated_at())?;
        calendar.timed_event(&draft, &categories, None)?;
        let mut rule = match series.rule() {
            RecurrenceRule::Daily => "RRULE:FREQ=DAILY".to_owned(),
            RecurrenceRule::Weekdays => "RRULE:FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR".to_owned(),
            RecurrenceRule::Weekly(days) => {
                let days = days
                    .days()
                    .into_iter()
                    .map(weekday_name)
                    .collect::<Vec<_>>()
                    .join(",");
                format!("RRULE:FREQ=WEEKLY;BYDAY={days}")
            }
        };
        if let Some(end) = series.ends_on() {
            rule.push_str(";UNTIL=");
            rule.push_str(&datetime(end.to_datetime(draft.start_time))?);
        }
        calendar.line(&rule);
        let exceptions = snapshot
            .recurrence_exceptions
            .iter()
            .filter(|exception| exception.series_id() == series.id());
        for exception in exceptions.clone() {
            if matches!(exception.kind(), RecurrenceExceptionKind::Cancelled) {
                calendar.line(&format!(
                    "EXDATE:{}",
                    datetime(exception.original_date().to_datetime(draft.start_time))?
                ));
            }
        }
        calendar.line("END:VEVENT");
        for exception in exceptions {
            if let RecurrenceExceptionKind::Modified(replacement) = exception.kind() {
                calendar.begin_event(&uid, series.updated_at())?;
                calendar.line(&format!(
                    "RECURRENCE-ID:{}",
                    datetime(exception.original_date().to_datetime(draft.start_time))?
                ));
                calendar.timed_event(replacement, &categories, None)?;
                if replacement.notes.is_none() && draft.notes.is_some() {
                    calendar.text("DESCRIPTION", "");
                }
                calendar.line("END:VEVENT");
            }
        }
    }
    calendar.line("END:VCALENDAR");
    Ok(calendar.output)
}

/// Writes a local calendar file, reserving a new destination without replacing an existing file.
/// # Errors
/// Returns an error if the calendar cannot be written or the destination exists.
pub fn export_to_path(
    snapshot: &PersistenceSnapshot,
    path: &Path,
    timestamp: Timestamp,
) -> Result<(), String> {
    let contents = export_calendar(snapshot, timestamp)?;
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|error| {
            if error.kind() == std::io::ErrorKind::AlreadyExists {
                "That file already exists. Choose a new name to export your calendar.".to_owned()
            } else {
                error.to_string()
            }
        })?;
    let result = file
        .write_all(contents.as_bytes())
        .and_then(|()| file.sync_all());
    if let Err(error) = result {
        drop(file);
        let _ = fs::remove_file(path);
        return Err(error.to_string());
    }
    Ok(())
}

fn first_matching_date(mut date: Date, rule: RecurrenceRule) -> Option<Date> {
    for _ in 0..7 {
        let matches = match rule {
            RecurrenceRule::Daily => true,
            RecurrenceRule::Weekdays => date.weekday().to_monday_zero_offset() < 5,
            RecurrenceRule::Weekly(days) => days.contains(date.weekday()),
        };
        if matches {
            return Some(date);
        }
        date = date.tomorrow().ok()?;
    }
    None
}

#[derive(Default)]
struct Writer {
    output: String,
}

impl Writer {
    fn line(&mut self, line: &str) {
        let mut bytes = 0;
        for character in line.chars() {
            let width = character.len_utf8();
            if bytes + width > 75 {
                self.output.push_str("\r\n ");
                bytes = 1;
            }
            self.output.push(character);
            bytes += width;
        }
        self.output.push_str("\r\n");
    }

    fn text(&mut self, name: &str, value: &str) {
        self.line(&format!("{name}:{}", escape(value)));
    }

    fn begin_event(&mut self, uid: &str, timestamp: Timestamp) -> Result<(), String> {
        self.line("BEGIN:VEVENT");
        self.text("UID", uid);
        self.line(&format!(
            "DTSTAMP:{}Z",
            datetime(timestamp.to_zoned_datetime(TimeZone::UTC).datetime())?
        ));
        Ok(())
    }

    fn timed_event(
        &mut self,
        draft: &EventDraft,
        categories: &HashMap<CategoryId, &str>,
        timezone: Option<&TimeZone>,
    ) -> Result<(), String> {
        let start = draft.date.to_datetime(draft.start_time);
        let end = draft.date.to_datetime(draft.end_time);
        let instants = timezone.and_then(|timezone| {
            let start = timezone.to_ambiguous_timestamp(start).unambiguous().ok()?;
            let end = timezone.to_ambiguous_timestamp(end).unambiguous().ok()?;
            (start < end).then_some((start, end))
        });
        if let Some((start, end)) = instants {
            self.line(&format!(
                "DTSTART:{}Z",
                datetime(start.to_zoned_datetime(TimeZone::UTC).datetime())?
            ));
            self.line(&format!(
                "DTEND:{}Z",
                datetime(end.to_zoned_datetime(TimeZone::UTC).datetime())?
            ));
        } else {
            self.line(&format!("DTSTART:{}", datetime(start)?));
            self.line(&format!("DTEND:{}", datetime(end)?));
        }
        self.descriptive(
            &draft.title,
            draft.notes.as_deref(),
            categories.get(&draft.category_id).copied(),
        );
        Ok(())
    }

    fn all_day_event(
        &mut self,
        span: &DateSpan,
        category: Option<&str>,
        free: bool,
    ) -> Result<(), String> {
        self.line(&format!("DTSTART;VALUE=DATE:{}", date(span.start)?));
        self.line(&format!("DTEND;VALUE=DATE:{}", date(span.end)?));
        self.line(if free {
            "TRANSP:TRANSPARENT"
        } else {
            "TRANSP:OPAQUE"
        });
        self.descriptive(&span.title, span.notes.as_deref(), category);
        Ok(())
    }

    fn descriptive(&mut self, title: &str, notes: Option<&str>, category: Option<&str>) {
        self.text("SUMMARY", title);
        if let Some(notes) = notes {
            self.text("DESCRIPTION", notes);
        }
        if let Some(category) = category {
            self.text("CATEGORIES", category);
        }
    }
}

fn date(value: Date) -> Result<String, String> {
    if value.year() < 0 {
        return Err("iCalendar cannot represent dates before year zero.".to_owned());
    }
    Ok(value.strftime("%Y%m%d").to_string())
}

fn datetime(value: DateTime) -> Result<String, String> {
    let day = date(value.date())?;
    Ok(format!("{day}T{}", value.time().strftime("%H%M%S")))
}

fn escape(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    let mut characters = value.chars().peekable();
    while let Some(character) = characters.next() {
        match character {
            '\\' | ',' | ';' => {
                output.push('\\');
                output.push(character);
            }
            '\r' | '\n' => {
                if character == '\r' && characters.peek() == Some(&'\n') {
                    characters.next();
                }
                output.push_str("\\n");
            }
            character if !character.is_control() || character == '\t' => output.push(character),
            _ => {}
        }
    }
    output
}
