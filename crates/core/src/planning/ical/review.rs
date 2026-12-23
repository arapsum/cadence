use std::collections::{BTreeSet, HashSet};

use jiff::{Timestamp, tz::TimeZone};

use crate::{
    domain::{
        Category, CategoryColor, CategoryId, Event, EventDraft, EventId, RecurrenceException,
        RecurrenceSeries, RecurrenceSeriesId, RepositoryError, find_event_conflict,
        find_series_conflict,
    },
    planning::DateSpan,
    store::PersistenceSnapshot,
};

use super::{CalendarEvent, CalendarImport, Routine, Schedule, local_uid};

/// Result of checking one import entry against the current timetable and chosen rows.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ImportStatus {
    /// This entry can be imported if selected.
    Ready,
    /// A matching item or UID is already represented.
    Duplicate,
    /// An existing or selected timed occurrence overlaps this item.
    Conflict(String),
    /// This entry cannot be represented in Cadence.
    Unsupported(String),
}

/// Result of applying an import selection to a copy of the timetable.
#[derive(Debug)]
pub struct ImportReview {
    /// Status of each row in the original import order.
    pub statuses: Vec<ImportStatus>,
    /// Indices of selected rows that were accepted.
    pub included: BTreeSet<usize>,
    snapshot: PersistenceSnapshot,
}

impl ImportReview {
    /// Returns the validated candidates merged into the source snapshot.
    #[must_use]
    pub fn into_snapshot(self) -> PersistenceSnapshot {
        self.snapshot
    }
}

/// Reviews all rows. The given selection controls which eligible rows are staged.
/// Conflicting or duplicate candidates never change the snapshot.
/// # Errors
/// Returns an error if the timetable time zone changed while the file was open.
pub fn review_import(
    calendar: &CalendarImport,
    source: &PersistenceSnapshot,
    selected: &BTreeSet<usize>,
    timestamp: Timestamp,
) -> Result<ImportReview, String> {
    let timezone =
        TimeZone::get(source.settings.time_zone().as_str()).map_err(|error| error.to_string())?;
    if timezone != *calendar.timezone() {
        return Err("The timetable time zone changed. Open the calendar file again.".to_owned());
    }
    let mut snapshot = source.clone();
    let mut statuses = vec![ImportStatus::Ready; calendar.entries().len()];
    let mut included = BTreeSet::new();
    let mut uids = source
        .events
        .iter()
        .map(|item| (item.id(), false))
        .chain(source.planning.spans.iter().map(|item| (item.id, false)))
        .chain(
            source
                .recurrence_series
                .iter()
                .map(|item| (EventId::from_uuid(item.id().as_uuid()), true)),
        )
        .map(|(id, routine)| {
            source
                .planning
                .ical_uids
                .get(&id)
                .cloned()
                .unwrap_or_else(|| local_uid(id, routine))
        })
        .collect::<HashSet<_>>();
    // Check unselected rows against the complete selection, even when a
    // conflicting event occurs later in the file. Preserve file order within
    // each group so the initial "select all" preview is deterministic.
    let indices = 0..calendar.entries().len();
    let chosen = indices.clone().filter(|index| selected.contains(index));
    let remaining = indices.filter(|index| !selected.contains(index));
    for index in chosen.chain(remaining) {
        let entry = &calendar.entries()[index];
        let (event, routine) = match &entry.item {
            Ok(item) => item,
            Err(reason) => {
                statuses[index] = ImportStatus::Unsupported(reason.clone());
                continue;
            }
        };
        if entry.uid.as_ref().is_some_and(|uid| uids.contains(uid))
            || duplicate_content(&snapshot, event, routine.as_ref())
        {
            statuses[index] = ImportStatus::Duplicate;
            continue;
        }
        match prepare_item(&snapshot, event, routine.as_ref(), timestamp) {
            Ok(item) => {
                if selected.contains(&index) {
                    let id = item.append(&mut snapshot);
                    if let Some(uid) = &entry.uid {
                        snapshot.planning.ical_uids.insert(id, uid.clone());
                        uids.insert(uid.clone());
                    }
                    included.insert(index);
                }
            }
            Err(RepositoryError::ScheduleConflict(conflict)) => {
                statuses[index] =
                    ImportStatus::Conflict(RepositoryError::ScheduleConflict(conflict).to_string());
            }
            Err(error) => statuses[index] = ImportStatus::Unsupported(error.to_string()),
        }
    }
    Ok(ImportReview {
        statuses,
        included,
        snapshot,
    })
}

fn duplicate_content(
    snapshot: &PersistenceSnapshot,
    event: &CalendarEvent,
    routine: Option<&Routine>,
) -> bool {
    match (event.schedule, routine) {
        (Schedule::AllDay { start, end, free }, _) => snapshot.planning.spans.iter().any(|span| {
            span.start == start
                && span.end == end
                && span.title == event.title
                && snapshot.planning.free_spans.contains(&span.id) == free
        }),
        (Schedule::Timed { date, start, end }, None) => snapshot.events.iter().any(|item| {
            item.date() == date
                && item.start_time() == start
                && item.end_time() == end
                && item.title() == event.title
        }),
        (Schedule::Timed { date, start, end }, Some(routine)) => {
            snapshot.recurrence_series.iter().any(|series| {
                let draft = series.template();
                series.rule() == routine.rule
                    && series.ends_on() == routine.ends_on
                    && draft.date == date
                    && draft.start_time == start
                    && draft.end_time == end
                    && draft.title == event.title
            })
        }
    }
}

enum Candidate {
    Event(Event),
    Span { span: DateSpan, free: bool },
    Routine(RecurrenceSeries, Vec<RecurrenceException>),
}

struct PreparedItem {
    candidate: Candidate,
    categories: Vec<Category>,
}

impl PreparedItem {
    fn append(self, snapshot: &mut PersistenceSnapshot) -> EventId {
        snapshot.categories.extend(self.categories);
        match self.candidate {
            Candidate::Event(event) => {
                let id = event.id();
                snapshot.events.push(event);
                id
            }
            Candidate::Span { span, free } => {
                let id = span.id;
                if free {
                    snapshot.planning.free_spans.insert(id);
                }
                snapshot.planning.spans.push(span);
                id
            }
            Candidate::Routine(series, exceptions) => {
                let id = EventId::from_uuid(series.id().as_uuid());
                snapshot.recurrence_series.push(series);
                snapshot.recurrence_exceptions.extend(exceptions);
                id
            }
        }
    }
}

fn prepare_item(
    snapshot: &PersistenceSnapshot,
    event: &CalendarEvent,
    routine: Option<&Routine>,
    timestamp: Timestamp,
) -> Result<PreparedItem, RepositoryError> {
    let mut categories = Vec::new();
    let category = category_for(event, &snapshot.categories, &mut categories)?;
    let candidate = match event.schedule {
        Schedule::AllDay { start, end, free } => Candidate::Span {
            span: DateSpan {
                id: EventId::new(),
                title: event.title.clone(),
                start,
                end,
                category_id: category,
                notes: event.notes.clone(),
            },
            free,
        },
        Schedule::Timed { .. } => {
            let draft = event_draft(event, category)?;
            if let Some(routine) = routine {
                let id = RecurrenceSeriesId::new();
                let series =
                    RecurrenceSeries::new(id, draft, routine.rule, routine.ends_on, timestamp)
                        .map_err(|error| RepositoryError::InvalidEntity(error.to_string()))?;
                let mut exceptions = Vec::with_capacity(routine.exceptions.len());
                for (date, override_event) in &routine.exceptions {
                    let exception = if let Some(override_event) = override_event {
                        let category =
                            category_for(override_event, &snapshot.categories, &mut categories)?;
                        RecurrenceException::modified(
                            id,
                            *date,
                            event_draft(override_event, category)?,
                            timestamp,
                        )
                        .map_err(|error| RepositoryError::InvalidEntity(error.to_string()))?
                    } else {
                        RecurrenceException::cancelled(id, *date)
                    };
                    exceptions.push(exception);
                }
                if let Some(conflict) = find_series_conflict(
                    &series,
                    &exceptions,
                    &snapshot.events,
                    &snapshot.recurrence_series,
                    &snapshot.recurrence_exceptions,
                ) {
                    return Err(RepositoryError::ScheduleConflict(conflict));
                }
                Candidate::Routine(series, exceptions)
            } else {
                let event = Event::new(EventId::new(), draft, timestamp)
                    .map_err(|error| RepositoryError::InvalidEntity(error.to_string()))?;
                if let Some(conflict) = find_event_conflict(
                    &event,
                    &snapshot.events,
                    &snapshot.recurrence_series,
                    &snapshot.recurrence_exceptions,
                ) {
                    return Err(RepositoryError::ScheduleConflict(conflict));
                }
                Candidate::Event(event)
            }
        }
    };
    Ok(PreparedItem {
        candidate,
        categories,
    })
}

fn category_for(
    event: &CalendarEvent,
    existing: &[Category],
    staged: &mut Vec<Category>,
) -> Result<CategoryId, RepositoryError> {
    let name = event.category.as_deref().unwrap_or("Imported");
    let normalized = name.to_lowercase();
    if let Some(category) = existing
        .iter()
        .chain(staged.iter())
        .find(|category| category.name().to_lowercase() == normalized)
    {
        return Ok(category.id());
    }
    let category = Category::new(CategoryId::new(), name, CategoryColor::Slate, true)
        .map_err(|error| RepositoryError::InvalidEntity(error.to_string()))?;
    let id = category.id();
    staged.push(category);
    Ok(id)
}

fn event_draft(event: &CalendarEvent, category: CategoryId) -> Result<EventDraft, RepositoryError> {
    let Schedule::Timed { date, start, end } = event.schedule else {
        return Err(RepositoryError::InvalidEntity(
            "A recurring occurrence must be timed.".to_owned(),
        ));
    };
    Ok(EventDraft::new(
        event.title.clone(),
        date,
        start,
        end,
        category,
        event.notes.clone(),
    ))
}
