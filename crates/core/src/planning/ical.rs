//! Local iCalendar exchange for timed events, routines, and all-day spans.

mod export;
mod import;
mod review;

use jiff::civil::{Date, Time};

use crate::domain::{EventId, RecurrenceRule};

pub use export::{export_calendar, export_to_path};
pub use import::{CalendarImport, ImportEntry, MAX_CALENDAR_BYTES};
pub use review::{ImportReview, ImportStatus, review_import};

#[derive(Clone, Debug, Eq, PartialEq)]
struct CalendarEvent {
    title: String,
    notes: Option<String>,
    category: Option<String>,
    schedule: Schedule,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Schedule {
    Timed { date: Date, start: Time, end: Time },
    AllDay { start: Date, end: Date, free: bool },
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct Routine {
    rule: RecurrenceRule,
    ends_on: Option<Date>,
    exceptions: Vec<(Date, Option<CalendarEvent>)>,
}

const CADENCE_UID_DOMAIN: &str = "@cadence.local";

fn local_uid(id: EventId, routine: bool) -> String {
    if routine {
        format!("series-{id}{CADENCE_UID_DOMAIN}")
    } else {
        format!("{id}{CADENCE_UID_DOMAIN}")
    }
}

const fn weekday_name(day: jiff::civil::Weekday) -> &'static str {
    use jiff::civil::Weekday;
    match day {
        Weekday::Monday => "MO",
        Weekday::Tuesday => "TU",
        Weekday::Wednesday => "WE",
        Weekday::Thursday => "TH",
        Weekday::Friday => "FR",
        Weekday::Saturday => "SA",
        Weekday::Sunday => "SU",
    }
}
