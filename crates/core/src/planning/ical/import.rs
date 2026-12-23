use std::{
    collections::{BTreeMap, HashSet},
    fs::File,
    io::Read,
    path::Path,
};

use jiff::{
    SignedDuration, Span,
    civil::{Date, DateTime, Time, Weekday},
    tz::TimeZone,
};

use crate::domain::{RecurrenceRule, WeekdaySet};

use super::{CalendarEvent, Routine, Schedule, weekday_name};

/// Maximum size of a local iCalendar file read into the preview.
pub const MAX_CALENDAR_BYTES: usize = 4 * 1024 * 1024;
const MAX_EVENTS: usize = 2_000;
const MAX_COMPONENT_DEPTH: usize = 16;

/// A parsed iCalendar file. Unsupported or malformed events remain visible in the preview.
#[derive(Clone, Debug)]
pub struct CalendarImport {
    timezone: TimeZone,
    entries: Vec<ImportEntry>,
}

/// One standalone event, routine with its overrides, or unsupported entry.
#[derive(Clone, Debug)]
pub struct ImportEntry {
    pub(super) uid: Option<String>,
    pub(super) item: Result<(CalendarEvent, Option<Routine>), String>,
    title: String,
}

impl ImportEntry {
    /// Title displayed in the preview.
    #[must_use]
    pub fn title(&self) -> &str {
        &self.title
    }

    /// Event date, timing, and recurrence summary for the preview.
    #[must_use]
    pub fn schedule_label(&self) -> Option<String> {
        let (event, routine) = self.item.as_ref().ok()?;
        let when = match event.schedule {
            Schedule::Timed { date, start, end } => {
                format!(
                    "{date} · {}–{}",
                    start.strftime("%H:%M"),
                    end.strftime("%H:%M")
                )
            }
            Schedule::AllDay { start, end, free } => {
                let label = if free {
                    "All day · Free"
                } else {
                    "All day · Busy"
                };
                match end.yesterday() {
                    Ok(last) if last != start => format!("{start} to {last} · {label}"),
                    _ => format!("{start} · {label}"),
                }
            }
        };
        Some(if let Some(routine) = routine {
            let repeat = match routine.rule {
                RecurrenceRule::Daily => "Repeats daily",
                RecurrenceRule::Weekdays => "Repeats on weekdays",
                RecurrenceRule::Weekly(_) => "Repeats weekly",
            };
            format!("{when} · {repeat}")
        } else {
            when
        })
    }
}

impl CalendarImport {
    /// Reads and parses a bounded local file. The timetable is unchanged.
    /// # Errors
    /// Returns a message if the file is inaccessible or not a supported calendar document.
    pub fn read(path: &Path, timezone: &TimeZone) -> Result<Self, String> {
        let mut bytes = Vec::new();
        File::open(path)
            .map_err(|error| error.to_string())?
            .take(MAX_CALENDAR_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|error| error.to_string())?;
        Self::parse(&bytes, timezone)
    }

    /// Parses a UTF-8 iCalendar document in the given timetable time zone.
    /// # Errors
    /// Returns a message for invalid document structure or a file over the size or event limits.
    pub fn parse(bytes: &[u8], timezone: &TimeZone) -> Result<Self, String> {
        if bytes.len() > MAX_CALENDAR_BYTES {
            return Err("The calendar file exceeds 4 MiB.".to_owned());
        }
        let events = read_calendar(bytes)?;
        let mut overrides: BTreeMap<String, Vec<Properties>> = BTreeMap::new();
        let mut masters = Vec::new();
        for properties in events {
            let uid = decoded_uid(&properties);
            if properties.contains_key("RECURRENCE-ID")
                && let Some(uid) = uid
            {
                overrides.entry(uid).or_default().push(properties);
                continue;
            }
            masters.push((uid, properties));
        }
        let mut entries = Vec::with_capacity(masters.len());
        let master_uids = masters
            .iter()
            .filter_map(|(uid, _)| uid.clone())
            .collect::<HashSet<_>>();
        for (uid, properties) in masters {
            let edits = uid.as_ref().and_then(|uid| overrides.get(uid));
            let title = title(&properties);
            let item = parse_item(&properties, edits.map_or(&[], Vec::as_slice), timezone);
            entries.push(ImportEntry { uid, item, title });
        }
        for (uid, overrides) in &overrides {
            if master_uids.contains(uid) {
                continue;
            }
            entries.extend(overrides.iter().map(|properties| {
                unsupported(
                    properties,
                    "This override has no matching recurring event in the file.",
                )
            }));
        }
        Ok(Self {
            timezone: timezone.clone(),
            entries,
        })
    }

    /// The document entries in file order, with orphaned overrides listed last.
    #[must_use]
    pub fn entries(&self) -> &[ImportEntry] {
        &self.entries
    }

    pub(super) const fn timezone(&self) -> &TimeZone {
        &self.timezone
    }
}

#[derive(Clone, Debug)]
struct Property {
    value: String,
    params: BTreeMap<String, String>,
}

type Properties = BTreeMap<String, Vec<Property>>;

fn read_calendar(bytes: &[u8]) -> Result<Vec<Properties>, String> {
    let unfolded = unfold(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes));
    let contents = std::str::from_utf8(&unfolded)
        .map_err(|_| "iCalendar files must contain valid UTF-8.".to_owned())?;
    let mut stack: Vec<String> = Vec::new();
    let mut complete = false;
    let mut version = false;
    let mut events = Vec::new();
    let mut event = Properties::new();
    for line in contents.lines().filter(|line| !line.is_empty()) {
        let (name, property) = parse_property(line)?;
        match name.as_str() {
            "BEGIN" => {
                let component = property.value.to_ascii_uppercase();
                if complete
                    || (stack.is_empty() && component != "VCALENDAR")
                    || (!stack.is_empty() && component == "VCALENDAR")
                    || stack.len() >= MAX_COMPONENT_DEPTH
                {
                    return Err("Invalid iCalendar component structure.".to_owned());
                }
                stack.push(component);
            }
            "END" => {
                if stack.pop().as_deref() != Some(&property.value.to_ascii_uppercase()) {
                    return Err("An iCalendar component is missing its matching end.".to_owned());
                }
                if stack.len() == 1 && property.value.eq_ignore_ascii_case("VEVENT") {
                    if events.len() >= MAX_EVENTS {
                        return Err(format!("The file contains more than {MAX_EVENTS} events."));
                    }
                    events.push(std::mem::take(&mut event));
                }
                complete = stack.is_empty();
            }
            "VERSION" if stack.len() == 1 => version = property.value == "2.0",
            "METHOD" if stack.len() == 1 && property.value.eq_ignore_ascii_case("CANCEL") => {
                return Err("An iCalendar cancellation cannot be imported as an event.".to_owned());
            }
            "CALSCALE" if stack.len() == 1 && !property.value.eq_ignore_ascii_case("GREGORIAN") => {
                return Err("The calendar must use the Gregorian calendar scale.".to_owned());
            }
            _ if stack.is_empty() => {
                return Err("The file must contain one VCALENDAR object.".to_owned());
            }
            _ if stack.len() == 2 && stack[1] == "VEVENT" => {
                event.entry(name).or_default().push(property);
            }
            _ => {}
        }
    }
    if !complete || !version {
        return Err("Expected a complete iCalendar 2.0 file.".to_owned());
    }
    Ok(events)
}

fn unfold(bytes: &[u8]) -> Vec<u8> {
    let mut output = Vec::with_capacity(bytes.len());
    for (index, line) in bytes.split(|byte| *byte == b'\n').enumerate() {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        if index > 0 && matches!(line.first(), Some(b' ' | b'\t')) {
            output.extend_from_slice(&line[1..]);
        } else {
            if index > 0 {
                output.push(b'\n');
            }
            output.extend_from_slice(line);
        }
    }
    output
}

fn parse_property(line: &str) -> Result<(String, Property), String> {
    let mut quoted = false;
    let end = line
        .char_indices()
        .find_map(|(index, ch)| match ch {
            '"' => {
                quoted = !quoted;
                None
            }
            ':' if !quoted => Some(index),
            _ => None,
        })
        .ok_or_else(|| "An iCalendar content line is missing its value separator.".to_owned())?;
    let (head, value) = line.split_at(end);
    let mut parts = split_parameters(head);
    let name = parts.next().unwrap_or_default().to_ascii_uppercase();
    if name.is_empty()
        || !name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    {
        return Err("Invalid iCalendar property name.".to_owned());
    }
    let mut params = BTreeMap::new();
    for parameter in parts {
        let (key, value) = parameter
            .split_once('=')
            .ok_or_else(|| "Invalid iCalendar parameter.".to_owned())?;
        params.insert(key.to_ascii_uppercase(), value.trim_matches('"').to_owned());
    }
    Ok((
        name,
        Property {
            value: value[1..].to_owned(),
            params,
        },
    ))
}

fn split_parameters(value: &str) -> impl Iterator<Item = &str> {
    let mut quoted = false;
    value.split(move |character| {
        if character == '"' {
            quoted = !quoted;
        }
        character == ';' && !quoted
    })
}

fn one<'a>(props: &'a Properties, key: &str) -> Option<&'a Property> {
    props.get(key).and_then(|values| values.first())
}

fn title(properties: &Properties) -> String {
    one(properties, "SUMMARY")
        .map(|property| unescape(&property.value))
        .filter(|summary| !summary.trim().is_empty())
        .map_or_else(
            || "Untitled event".to_owned(),
            |summary| summary.trim().to_owned(),
        )
}

fn decoded_uid(properties: &Properties) -> Option<String> {
    one(properties, "UID")
        .map(|uid| unescape(&uid.value))
        .filter(|uid| !uid.trim().is_empty() && !uid.chars().any(char::is_control))
}

fn unsupported(properties: &Properties, reason: &str) -> ImportEntry {
    ImportEntry {
        uid: decoded_uid(properties),
        title: title(properties),
        item: Err(reason.to_owned()),
    }
}

fn unescape(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(character) = chars.next() {
        if character == '\\' {
            match chars.next() {
                Some('n' | 'N') => output.push('\n'),
                Some(value @ ('\\' | ',' | ';')) => output.push(value),
                Some(value) => {
                    output.push('\\');
                    output.push(value);
                }
                None => output.push('\\'),
            }
        } else {
            output.push(character);
        }
    }
    output
}

fn first_category(value: &str) -> Option<String> {
    let mut escaped = false;
    let first = value
        .split(|character| {
            let separator = character == ',' && !escaped;
            escaped = character == '\\' && !escaped;
            separator
        })
        .next()?;
    let category = unescape(first).trim().to_owned();
    (!category.is_empty()).then_some(category)
}

fn parse_item(
    properties: &Properties,
    overrides: &[Properties],
    timezone: &TimeZone,
) -> Result<(CalendarEvent, Option<Routine>), String> {
    if properties.contains_key("RECURRENCE-ID") {
        return Err("A recurrence override must have a usable UID.".to_owned());
    }
    if properties.contains_key("RDATE") || properties.contains_key("EXRULE") {
        return Err("Additional recurrence dates or exclusion rules are unsupported.".to_owned());
    }
    if cancelled(properties) {
        return Err("The event is cancelled.".to_owned());
    }
    let event = parse_event(properties, timezone)?;
    let Some(rule) = one(properties, "RRULE") else {
        if !overrides.is_empty() || properties.contains_key("EXDATE") {
            return Err("Occurrence overrides require a recurring event.".to_owned());
        }
        return Ok((event, None));
    };
    if properties
        .get("RRULE")
        .is_some_and(|rules| rules.len() != 1)
    {
        return Err("Multiple recurrence rules are unsupported.".to_owned());
    }
    let Schedule::Timed { date, start, .. } = event.schedule else {
        return Err("Recurring all-day events are unsupported.".to_owned());
    };
    let property = one(properties, "DTSTART").expect("a parsed event has DTSTART");
    if let DateValue::Timed(_, Some(source_zone)) = date_value(property)?
        && source_zone != *timezone
        && !(is_utc(&source_zone) && is_utc(timezone))
    {
        return Err(
            "A recurring event in another time zone cannot keep its local start time.".to_owned(),
        );
    }
    let (rule, ends_on) = parse_rule(&rule.value, date, start, timezone)?;
    let mut exceptions = BTreeMap::new();
    for property in properties.get("EXDATE").into_iter().flatten() {
        for value in property.value.split(',') {
            let original = recurrence_date(
                &Property {
                    value: value.to_owned(),
                    params: property.params.clone(),
                },
                start,
                timezone,
            )?;
            exceptions.insert(original, None);
        }
    }
    let mut replaced = std::collections::BTreeSet::new();
    for override_properties in overrides {
        let original_prop =
            one(override_properties, "RECURRENCE-ID").expect("grouped from RECURRENCE-ID");
        if original_prop.params.contains_key("RANGE") || override_properties.contains_key("RRULE") {
            return Err("Overrides that change a range of occurrences are unsupported.".to_owned());
        }
        let original = recurrence_date(original_prop, start, timezone)?;
        if !replaced.insert(original) {
            return Err("The file has multiple overrides for the same occurrence.".to_owned());
        }
        let replacement = if cancelled(override_properties) {
            None
        } else {
            let mut changed = parse_event(override_properties, timezone)?;
            if !matches!(changed.schedule, Schedule::Timed { .. }) {
                return Err(
                    "A timed occurrence cannot be replaced with an all-day event.".to_owned(),
                );
            }
            if !override_properties.contains_key("SUMMARY") {
                changed.title.clone_from(&event.title);
            }
            if !override_properties.contains_key("DESCRIPTION") {
                changed.notes.clone_from(&event.notes);
            }
            if !override_properties.contains_key("CATEGORIES") {
                changed.category.clone_from(&event.category);
            }
            Some(changed)
        };
        exceptions.insert(original, replacement);
    }
    if exceptions.keys().any(|original| {
        *original < date
            || ends_on.is_some_and(|end| *original > end)
            || !occurs_on(rule, *original)
    }) {
        return Err("A recurrence exception does not match a generated occurrence.".to_owned());
    }
    Ok((
        event,
        Some(Routine {
            rule,
            ends_on,
            exceptions: exceptions.into_iter().collect(),
        }),
    ))
}

fn cancelled(properties: &Properties) -> bool {
    one(properties, "STATUS").is_some_and(|status| status.value.eq_ignore_ascii_case("CANCELLED"))
}

#[derive(Clone)]
enum DateValue {
    AllDay(Date),
    Timed(DateTime, Option<TimeZone>),
}

fn date_value(property: &Property) -> Result<DateValue, String> {
    let value = property.value.as_str();
    let kind = property.params.get("VALUE").map(String::as_str);
    let tzid = property.params.get("TZID");
    if value.len() == 8 && kind.is_none_or(|kind| kind.eq_ignore_ascii_case("DATE")) {
        if tzid.is_some() {
            return Err("An all-day date cannot specify a time zone.".to_owned());
        }
        return parse_date(value).map(DateValue::AllDay);
    }
    if kind.is_some_and(|kind| !kind.eq_ignore_ascii_case("DATE-TIME")) {
        return Err("Unsupported calendar date format.".to_owned());
    }
    let utc = value.ends_with(['Z', 'z']);
    let value = if utc {
        &value[..value.len() - 1]
    } else {
        value
    };
    if value.len() != 15 || !value.is_ascii() || !matches!(value.as_bytes()[8], b'T' | b't') {
        return Err("Invalid date-time. Use local time, a named time zone, or UTC.".to_owned());
    }
    let date = parse_date(&value[..8])?;
    let components = &value[9..];
    let hour = number(&components[..2])?;
    let minute = number(&components[2..4])?;
    // RFC 5545 permits a leap second. Calendar implementations without leap-second support use 59.
    let second = match number(&components[4..])? {
        60 => 59,
        second => second,
    };
    let time = Time::new(hour, minute, second, 0).map_err(|_| "Invalid time of day.".to_owned())?;
    let source = match (utc, tzid) {
        (true, None) => Some(TimeZone::UTC),
        (false, Some(name)) => {
            Some(TimeZone::get(name).map_err(|_| format!("Unknown calendar time zone: {name}."))?)
        }
        (false, None) => None,
        (true, Some(_)) => return Err("A UTC date-time cannot also specify TZID.".to_owned()),
    };
    Ok(DateValue::Timed(date.to_datetime(time), source))
}

fn parse_date(value: &str) -> Result<Date, String> {
    if value.len() != 8 || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err("Invalid calendar date. Expected YYYYMMDD.".to_owned());
    }
    Date::new(
        number(&value[..4])?,
        number(&value[4..6])?,
        number(&value[6..])?,
    )
    .map_err(|_| "Invalid calendar date.".to_owned())
}

fn number<T: std::str::FromStr>(value: &str) -> Result<T, String> {
    if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err("Invalid numeric calendar value.".to_owned());
    }
    value
        .parse()
        .map_err(|_| "Invalid numeric calendar value.".to_owned())
}

fn local_datetime(
    datetime: DateTime,
    source: Option<&TimeZone>,
    timezone: &TimeZone,
) -> Result<DateTime, String> {
    let Some(source) = source else {
        return Ok(datetime);
    };
    datetime
        .to_zoned_datetime(source.clone())
        .map(|zoned| {
            zoned
                .timestamp()
                .to_zoned_datetime(timezone.clone())
                .datetime()
        })
        .map_err(|error| error.to_string())
}

fn is_utc(timezone: &TimeZone) -> bool {
    matches!(
        timezone.iana_name(),
        Some("UTC" | "Etc/UTC" | "Etc/GMT" | "GMT")
    ) || *timezone == TimeZone::UTC
}

fn parse_event(properties: &Properties, timezone: &TimeZone) -> Result<CalendarEvent, String> {
    for field in ["UID", "DTSTART", "DTEND", "DURATION", "RECURRENCE-ID"] {
        if properties.get(field).is_some_and(|values| values.len() > 1) {
            return Err(format!("The event has multiple {field} values."));
        }
    }
    let start = one(properties, "DTSTART")
        .ok_or_else(|| "This event has no start date or time.".to_owned())?;
    let start = date_value(start)?;
    let end = one(properties, "DTEND").map(date_value).transpose()?;
    let duration = one(properties, "DURATION").map(|value| value.value.as_str());
    if end.is_some() && duration.is_some() {
        return Err("An event cannot have both an end time and a duration.".to_owned());
    }
    let schedule = match (start, end) {
        (DateValue::AllDay(start), end) => {
            let end = match end {
                Some(DateValue::AllDay(end)) => end,
                Some(DateValue::Timed(..)) => {
                    return Err("Start and end use different date types.".to_owned());
                }
                None => {
                    let days = duration.map_or(Ok(1), all_day_duration)?;
                    let span = Span::new()
                        .try_days(days)
                        .map_err(|error| error.to_string())?;
                    start.checked_add(span).map_err(|error| error.to_string())?
                }
            };
            if end <= start {
                return Err("The all-day end date must follow the start date.".to_owned());
            }
            let free = one(properties, "TRANSP")
                .is_some_and(|value| value.value.eq_ignore_ascii_case("TRANSPARENT"));
            Schedule::AllDay { start, end, free }
        }
        (DateValue::Timed(original, source), end) => {
            let start = local_datetime(original, source.as_ref(), timezone)?;
            let end = match end {
                Some(DateValue::Timed(end, zone)) => local_datetime(end, zone.as_ref(), timezone)?,
                Some(DateValue::AllDay(_)) => {
                    return Err("Start and end use different date types.".to_owned());
                }
                None => {
                    let duration = duration.ok_or_else(|| {
                        "A timed event needs a positive duration or end time.".to_owned()
                    })?;
                    let duration: SignedDuration = duration
                        .parse()
                        .map_err(|_| "Unsupported timed event duration.".to_owned())?;
                    if let Some(source) = source {
                        let zoned = original
                            .to_zoned_datetime(source)
                            .map_err(|error| error.to_string())?;
                        zoned
                            .timestamp()
                            .checked_add(duration)
                            .map_err(|error| error.to_string())?
                            .to_zoned_datetime(timezone.clone())
                            .datetime()
                    } else {
                        start
                            .checked_add(duration)
                            .map_err(|error| error.to_string())?
                    }
                }
            };
            if end.date() != start.date() {
                return Err("Timed events that cross midnight are unsupported.".to_owned());
            }
            if end.time() <= start.time() {
                return Err("The end time must be later than the start time.".to_owned());
            }
            Schedule::Timed {
                date: start.date(),
                start: start.time(),
                end: end.time(),
            }
        }
    };
    Ok(CalendarEvent {
        title: title(properties),
        notes: one(properties, "DESCRIPTION")
            .map(|notes| unescape(&notes.value))
            .map(|notes| notes.trim().to_owned())
            .filter(|notes| !notes.is_empty()),
        category: one(properties, "CATEGORIES")
            .and_then(|category| first_category(&category.value)),
        schedule,
    })
}

fn all_day_duration(value: &str) -> Result<i32, String> {
    let value = value.strip_prefix('+').unwrap_or(value);
    let duration = value
        .strip_prefix('P')
        .ok_or_else(|| "Invalid all-day event duration.".to_owned())?;
    if let Some(days) = duration.strip_suffix('D') {
        number(days)
    } else if let Some(weeks) = duration.strip_suffix('W') {
        number::<i32>(weeks)?
            .checked_mul(7)
            .ok_or_else(|| "All-day event duration is too large.".to_owned())
    } else {
        Err("All-day duration must use whole days or weeks.".to_owned())
    }
}

fn parse_rule(
    value: &str,
    date: Date,
    start: Time,
    timezone: &TimeZone,
) -> Result<(RecurrenceRule, Option<Date>), String> {
    let upper = value.to_ascii_uppercase();
    let mut parts = BTreeMap::new();
    for part in upper.split(';') {
        let (key, value) = part
            .split_once('=')
            .ok_or_else(|| "Invalid recurrence rule.".to_owned())?;
        if parts.insert(key, value).is_some() {
            return Err("The recurrence rule repeats a field.".to_owned());
        }
    }
    if parts.keys().any(|key| {
        !matches!(
            *key,
            "FREQ" | "BYDAY" | "INTERVAL" | "WKST" | "COUNT" | "UNTIL"
        )
    }) || parts
        .get("INTERVAL")
        .is_some_and(|interval| number::<u32>(interval) != Ok(1))
        || parts
            .get("WKST")
            .is_some_and(|day| parse_weekday(day).is_none())
    {
        return Err(
            "Cadence supports daily and weekly recurrence with an interval of one.".to_owned(),
        );
    }
    let rule = match (parts.get("FREQ"), parts.get("BYDAY")) {
        (Some(&"DAILY"), None) => RecurrenceRule::Daily,
        (Some(&"WEEKLY"), None) => RecurrenceRule::Weekly(WeekdaySet::one(date.weekday())),
        (Some(&"WEEKLY"), Some(days)) => {
            let mut bits = 0;
            for day in days.split(',') {
                let day = parse_weekday(day)
                    .ok_or_else(|| "Invalid weekday in recurrence rule.".to_owned())?;
                bits |= WeekdaySet::one(day).bits();
            }
            if bits == 0b1_1111 {
                RecurrenceRule::Weekdays
            } else {
                RecurrenceRule::Weekly(
                    WeekdaySet::from_bits(bits).map_err(|error| error.to_string())?,
                )
            }
        }
        _ => return Err("Cadence supports daily and weekly recurrence rules.".to_owned()),
    };
    if !occurs_on(rule, date) {
        return Err("The recurrence rule does not include its start date.".to_owned());
    }
    let ends_on = match (parts.get("COUNT"), parts.get("UNTIL")) {
        (Some(_), Some(_)) => {
            return Err("The recurrence rule cannot specify both COUNT and UNTIL.".to_owned());
        }
        (Some(count), None) => Some(last_occurrence(rule, date, number(count)?)?),
        (None, Some(until)) => {
            let value = date_value(&Property {
                value: (*until).to_owned(),
                params: BTreeMap::new(),
            })?;
            let last = match value {
                DateValue::AllDay(date) => date,
                DateValue::Timed(value, source) => {
                    let until = local_datetime(value, source.as_ref(), timezone)?;
                    if until.time() < start {
                        until
                            .date()
                            .yesterday()
                            .map_err(|error| error.to_string())?
                    } else {
                        until.date()
                    }
                }
            };
            if last < date {
                return Err("The recurrence end precedes its start.".to_owned());
            }
            Some(last)
        }
        (None, None) => None,
    };
    Ok((rule, ends_on))
}

fn occurs_on(rule: RecurrenceRule, date: Date) -> bool {
    match rule {
        RecurrenceRule::Daily => true,
        RecurrenceRule::Weekdays => date.weekday().to_monday_zero_offset() < 5,
        RecurrenceRule::Weekly(days) => days.contains(date.weekday()),
    }
}

fn last_occurrence(rule: RecurrenceRule, date: Date, count: i32) -> Result<Date, String> {
    if count < 1 {
        return Err("A recurrence count must be positive.".to_owned());
    }
    let every_week = match rule {
        RecurrenceRule::Daily => 7,
        RecurrenceRule::Weekdays => 5,
        RecurrenceRule::Weekly(set) => {
            i32::try_from(set.bits().count_ones()).expect("at most seven weekdays")
        }
    };
    let weeks = (count - 1) / every_week;
    let mut remaining = (count - 1) % every_week;
    let mut last = Span::new()
        .try_weeks(weeks)
        .and_then(|span| date.checked_add(span))
        .map_err(|_| "The recurrence count exceeds the supported calendar dates.".to_owned())?;
    while remaining > 0 {
        last = last.tomorrow().map_err(|error| error.to_string())?;
        if occurs_on(rule, last) {
            remaining -= 1;
        }
    }
    Ok(last)
}

fn parse_weekday(value: &str) -> Option<Weekday> {
    (0..7)
        .filter_map(|offset| Weekday::from_monday_zero_offset(offset).ok())
        .find(|day| value == weekday_name(*day))
}

fn recurrence_date(property: &Property, start: Time, timezone: &TimeZone) -> Result<Date, String> {
    match date_value(property)? {
        DateValue::Timed(datetime, source) => {
            let local = local_datetime(datetime, source.as_ref(), timezone)?;
            if local.time() != start {
                return Err(
                    "A recurrence exception does not match the series start time.".to_owned(),
                );
            }
            Ok(local.date())
        }
        DateValue::AllDay(_) => {
            Err("Timed recurrence exceptions require a date and time.".to_owned())
        }
    }
}
