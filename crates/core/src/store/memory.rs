use std::collections::HashMap;

use jiff::{
    Timestamp,
    civil::{Date, Time},
};
use uuid::Uuid;

use crate::domain::{
    Category, CategoryColor, CategoryId, DateRange, Event, EventDraft, EventId,
    RecurrenceException, RecurrenceExceptionKind, RecurrenceSeries, RecurrenceSeriesId,
    RepositoryError, Settings, WeekStart, find_event_conflict, find_exception_conflict,
    find_series_conflict,
};

use super::{AppPreferences, PersistenceSnapshot, TimetableRepository};

mod selection;

/// In-memory implementation of the timetable repository contract.
///
/// # Fields
///
/// - `events`: Events keyed by stable identifier.
/// - `categories`: Categories keyed by stable identifier.
/// - `settings`: Current application settings.
#[derive(Debug, Clone, Default)]
pub struct InMemoryRepository {
    events: HashMap<EventId, Event>,
    recurrence_series: HashMap<RecurrenceSeriesId, RecurrenceSeries>,
    recurrence_exceptions: HashMap<(RecurrenceSeriesId, jiff::civil::Date), RecurrenceException>,
    categories: HashMap<CategoryId, Category>,
    settings: Settings,
    preferences: AppPreferences,
    planning: crate::planning::PlanningData,
}

impl InMemoryRepository {
    /// Creates an empty in-memory repository.
    ///
    /// # Parameters
    ///
    /// - `settings`: Initial application settings.
    ///
    /// # Returns
    ///
    /// An empty repository configured with `settings`.
    #[must_use]
    pub fn new(settings: Settings) -> Self {
        Self {
            events: HashMap::new(),
            recurrence_series: HashMap::new(),
            recurrence_exceptions: HashMap::new(),
            categories: HashMap::new(),
            settings,
            preferences: AppPreferences::default(),
            planning: crate::planning::PlanningData::default(),
        }
    }

    /// Creates an empty repository with default settings.
    ///
    /// # Returns
    ///
    /// An empty repository configured with `Settings::default()`.
    #[must_use]
    pub fn with_defaults() -> Self {
        Self::new(Settings::default())
    }

    /// Reports whether the repository has no stored data.
    ///
    /// # Returns
    ///
    /// `true` when events, recurring series, exceptions, and categories are empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
            && self.recurrence_series.is_empty()
            && self.recurrence_exceptions.is_empty()
            && self.categories.is_empty()
    }

    fn category_name_in_use(&self, category: &Category) -> bool {
        self.categories.values().any(|existing| {
            existing.id() != category.id()
                && existing.name().to_lowercase() == category.name().to_lowercase()
        })
    }

    #[must_use]
    pub const fn planning(&self) -> &crate::planning::PlanningData {
        &self.planning
    }

    pub const fn planning_mut(&mut self) -> &mut crate::planning::PlanningData {
        &mut self.planning
    }

    /// Rebuilds an in-memory cache from a persisted snapshot.
    ///
    /// # Parameters
    ///
    /// - `snapshot`: Complete state loaded from durable storage.
    ///
    /// # Returns
    ///
    /// An in-memory repository containing the snapshot.
    ///
    /// # Errors
    ///
    /// Returns an error when:
    ///
    /// - A category or event is duplicated.
    /// - An event references an unknown category.
    /// - A recurring series or exception references an unknown entity.
    pub fn from_snapshot(snapshot: &PersistenceSnapshot) -> Result<Self, RepositoryError> {
        let mut repository = Self::new(snapshot.settings.clone());
        snapshot
            .planning
            .validate(&snapshot.categories, &snapshot.events)
            .map_err(RepositoryError::InvalidEntity)?;
        repository.planning.clone_from(&snapshot.planning);
        repository.preferences.clone_from(&snapshot.preferences);
        for category in snapshot.categories.iter().cloned() {
            repository.create_category(category)?;
        }
        for event in snapshot.events.iter().cloned() {
            if !repository.categories.contains_key(&event.category_id()) {
                return Err(RepositoryError::CategoryNotFound);
            }
            if repository.events.insert(event.id(), event).is_some() {
                return Err(RepositoryError::DuplicateEvent);
            }
        }
        for series in snapshot.recurrence_series.iter().cloned() {
            if repository
                .categories
                .contains_key(&series.template().category_id)
                && repository
                    .recurrence_series
                    .insert(series.id(), series)
                    .is_none()
            {
                continue;
            }
            return Err(RepositoryError::InvalidEntity(
                "snapshot references an unknown or duplicate recurring series".to_owned(),
            ));
        }
        for exception in snapshot.recurrence_exceptions.iter().cloned() {
            let valid_series = repository
                .recurrence_series
                .contains_key(&exception.series_id());
            let valid_category = match exception.kind() {
                RecurrenceExceptionKind::Cancelled => true,
                RecurrenceExceptionKind::Modified(draft) => {
                    repository.categories.contains_key(&draft.category_id)
                }
            };
            if !valid_series || !valid_category {
                return Err(RepositoryError::InvalidEntity(
                    "snapshot references an unknown recurring exception entity".to_owned(),
                ));
            }
            if repository
                .recurrence_exceptions
                .insert(
                    (exception.series_id(), exception.original_date()),
                    exception,
                )
                .is_some()
            {
                return Err(RepositoryError::InvalidEntity(
                    "snapshot contains duplicate recurring exceptions".to_owned(),
                ));
            }
        }
        Ok(repository)
    }

    fn schedule_conflict_for_event(&self, event: &Event) -> Option<RepositoryError> {
        let events = self.events.values().cloned().collect::<Vec<_>>();
        let series = self.recurrence_series.values().cloned().collect::<Vec<_>>();
        let exceptions = self
            .recurrence_exceptions
            .values()
            .cloned()
            .collect::<Vec<_>>();
        find_event_conflict(event, &events, &series, &exceptions)
            .map(RepositoryError::ScheduleConflict)
    }

    fn schedule_conflict_for_series(
        &self,
        candidate: &RecurrenceSeries,
    ) -> Option<RepositoryError> {
        let events = self.events.values().cloned().collect::<Vec<_>>();
        let series = self.recurrence_series.values().cloned().collect::<Vec<_>>();
        let exceptions = self
            .recurrence_exceptions
            .values()
            .cloned()
            .collect::<Vec<_>>();
        let candidate_exceptions = exceptions
            .iter()
            .filter(|exception| exception.series_id() == candidate.id())
            .cloned()
            .collect::<Vec<_>>();
        find_series_conflict(
            candidate,
            &candidate_exceptions,
            &events,
            &series,
            &exceptions,
        )
        .map(RepositoryError::ScheduleConflict)
    }

    fn schedule_conflict_for_exception(
        &self,
        candidate: &RecurrenceException,
    ) -> Result<Option<RepositoryError>, RepositoryError> {
        let series = self
            .recurrence_series
            .get(&candidate.series_id())
            .ok_or(RepositoryError::SeriesNotFound)?;
        let events = self.events.values().cloned().collect::<Vec<_>>();
        let series_list = self.recurrence_series.values().cloned().collect::<Vec<_>>();
        let exceptions = self
            .recurrence_exceptions
            .values()
            .filter(|exception| {
                (exception.series_id(), exception.original_date())
                    != (candidate.series_id(), candidate.original_date())
            })
            .cloned()
            .collect::<Vec<_>>();
        Ok(
            find_exception_conflict(candidate, series, &events, &series_list, &exceptions)
                .map(RepositoryError::ScheduleConflict),
        )
    }
}

impl TimetableRepository for InMemoryRepository {
    fn event(&self, id: EventId) -> Result<Option<Event>, RepositoryError> {
        Ok(self.events.get(&id).cloned())
    }

    fn events(&self, range: DateRange) -> Result<Vec<Event>, RepositoryError> {
        let mut events = self
            .events
            .values()
            .filter(|event| range.contains(event.date()))
            .cloned()
            .collect::<Vec<_>>();
        events.sort_by_key(|event| {
            (
                event.date(),
                event.start_time(),
                event.end_time(),
                event.id(),
            )
        });
        Ok(events)
    }

    fn recurrence_series(&self) -> Result<Vec<RecurrenceSeries>, RepositoryError> {
        let mut series = self.recurrence_series.values().cloned().collect::<Vec<_>>();
        series.sort_by_key(RecurrenceSeries::id);
        Ok(series)
    }

    fn series(&self, id: RecurrenceSeriesId) -> Result<Option<RecurrenceSeries>, RepositoryError> {
        Ok(self.recurrence_series.get(&id).cloned())
    }

    fn recurrence_exceptions(&self) -> Result<Vec<RecurrenceException>, RepositoryError> {
        let mut exceptions = self
            .recurrence_exceptions
            .values()
            .cloned()
            .collect::<Vec<_>>();
        exceptions.sort_by_key(|exception| (exception.series_id(), exception.original_date()));
        Ok(exceptions)
    }

    fn create_series(&mut self, series: RecurrenceSeries) -> Result<(), RepositoryError> {
        if self.recurrence_series.contains_key(&series.id()) {
            return Err(RepositoryError::DuplicateSeries);
        }
        self.ensure_category(series.template().category_id)?;
        if let Some(error) = self.schedule_conflict_for_series(&series) {
            return Err(error);
        }
        self.recurrence_series.insert(series.id(), series);
        Ok(())
    }

    fn update_series(&mut self, series: RecurrenceSeries) -> Result<(), RepositoryError> {
        if !self.recurrence_series.contains_key(&series.id()) {
            return Err(RepositoryError::SeriesNotFound);
        }
        self.ensure_category(series.template().category_id)?;
        if let Some(error) = self.schedule_conflict_for_series(&series) {
            return Err(error);
        }
        self.recurrence_series.insert(series.id(), series);
        Ok(())
    }

    fn delete_series(
        &mut self,
        id: RecurrenceSeriesId,
    ) -> Result<RecurrenceSeries, RepositoryError> {
        let series = self
            .recurrence_series
            .remove(&id)
            .ok_or(RepositoryError::SeriesNotFound)?;
        self.recurrence_exceptions
            .retain(|(series_id, _), _| *series_id != id);
        Ok(series)
    }

    fn upsert_exception(&mut self, exception: RecurrenceException) -> Result<(), RepositoryError> {
        if !self.recurrence_series.contains_key(&exception.series_id()) {
            return Err(RepositoryError::SeriesNotFound);
        }
        if let RecurrenceExceptionKind::Modified(draft) = exception.kind() {
            self.ensure_category(draft.category_id)?;
        }
        if let Some(error) = self.schedule_conflict_for_exception(&exception)? {
            return Err(error);
        }
        self.recurrence_exceptions.insert(
            (exception.series_id(), exception.original_date()),
            exception,
        );
        Ok(())
    }

    fn delete_exception(
        &mut self,
        series_id: RecurrenceSeriesId,
        original_date: jiff::civil::Date,
    ) -> Result<Option<RecurrenceException>, RepositoryError> {
        Ok(self
            .recurrence_exceptions
            .remove(&(series_id, original_date)))
    }

    fn create_event(&mut self, event: Event) -> Result<(), RepositoryError> {
        if self.events.contains_key(&event.id()) {
            return Err(RepositoryError::DuplicateEvent);
        }
        self.ensure_category(event.category_id())?;
        if let Some(error) = self.schedule_conflict_for_event(&event) {
            return Err(error);
        }
        self.events.insert(event.id(), event);
        Ok(())
    }

    fn update_event(&mut self, event: Event) -> Result<(), RepositoryError> {
        if !self.events.contains_key(&event.id()) {
            return Err(RepositoryError::EventNotFound);
        }
        self.ensure_category(event.category_id())?;
        if let Some(error) = self.schedule_conflict_for_event(&event) {
            return Err(error);
        }
        self.events.insert(event.id(), event);
        Ok(())
    }

    fn delete_event(&mut self, id: EventId) -> Result<Event, RepositoryError> {
        self.events
            .remove(&id)
            .ok_or(RepositoryError::EventNotFound)
    }

    fn categories(&self) -> Result<Vec<Category>, RepositoryError> {
        let mut categories = self.categories.values().cloned().collect::<Vec<_>>();
        categories.sort_by_key(|category| (category.name().to_lowercase(), category.id()));
        Ok(categories)
    }

    fn category(&self, id: CategoryId) -> Result<Option<Category>, RepositoryError> {
        Ok(self.categories.get(&id).cloned())
    }

    fn create_category(&mut self, category: Category) -> Result<(), RepositoryError> {
        if self.categories.contains_key(&category.id()) {
            return Err(RepositoryError::DuplicateCategory);
        }
        if self.category_name_in_use(&category) {
            return Err(RepositoryError::DuplicateCategoryName);
        }
        self.categories.insert(category.id(), category);
        Ok(())
    }

    fn update_category(&mut self, category: Category) -> Result<(), RepositoryError> {
        if !self.categories.contains_key(&category.id()) {
            return Err(RepositoryError::CategoryNotFound);
        }
        if self.category_name_in_use(&category) {
            return Err(RepositoryError::DuplicateCategoryName);
        }
        self.categories.insert(category.id(), category);
        Ok(())
    }

    fn delete_category(&mut self, id: CategoryId) -> Result<Category, RepositoryError> {
        if !self.categories.contains_key(&id) {
            return Err(RepositoryError::CategoryNotFound);
        }
        if self.categories.len() == 1 {
            return Err(RepositoryError::LastCategory);
        }
        if self.planning.category_usage(id) != 0
            || self.events.values().any(|event| event.category_id() == id)
            || self
                .recurrence_series
                .values()
                .any(|series| series.template().category_id == id)
            || self.recurrence_exceptions.values().any(|exception| {
                matches!(
                    exception.kind(),
                    RecurrenceExceptionKind::Modified(draft) if draft.category_id == id
                )
            })
        {
            return Err(RepositoryError::CategoryInUse);
        }
        self.categories
            .remove(&id)
            .ok_or(RepositoryError::CategoryNotFound)
    }

    fn settings(&self) -> Result<Settings, RepositoryError> {
        Ok(self.settings.clone())
    }

    fn replace_settings(&mut self, settings: Settings) -> Result<(), RepositoryError> {
        self.settings = settings;
        Ok(())
    }

    fn preferences(&self) -> Result<AppPreferences, RepositoryError> {
        Ok(self.preferences.clone())
    }

    fn replace_preferences(&mut self, preferences: AppPreferences) -> Result<(), RepositoryError> {
        self.preferences = preferences;
        Ok(())
    }

    fn snapshot(&self) -> Result<PersistenceSnapshot, RepositoryError> {
        let mut categories = self.categories()?.into_iter().collect::<Vec<_>>();
        categories.sort_by_key(Category::id);
        let mut events = self.events(crate::domain::DateRange::new(
            jiff::civil::Date::MIN,
            jiff::civil::Date::MAX,
        )?)?;
        events.sort_by_key(Event::id);
        Ok(PersistenceSnapshot {
            settings: self.settings.clone(),
            preferences: self.preferences.clone(),
            planning: self.planning.clone(),
            categories,
            events,
            recurrence_series: self.recurrence_series()?,
            recurrence_exceptions: self.recurrence_exceptions()?,
        })
    }
}

/// Returns the six categories created for a new Cadence database.
///
/// # Returns
///
/// Stable default categories with no events.
///
/// # Panics
///
/// Panics when:
///
/// - A built-in category definition is invalid.
#[must_use]
pub fn default_categories() -> Vec<Category> {
    [
        ("Routine", CategoryColor::Lime),
        ("Focus", CategoryColor::Violet),
        ("Break", CategoryColor::Yellow),
        ("Career", CategoryColor::Cyan),
        ("Interview", CategoryColor::Coral),
        ("Planning", CategoryColor::Blue),
    ]
    .into_iter()
    .enumerate()
    .map(|(index, (name, color))| {
        let id = CategoryId::from_uuid(Uuid::from_u128(
            u128::from(u16::try_from(index).expect("category index fits in u16")) + 1,
        ));
        Category::new(id, name, color, true).expect("built-in category is valid")
    })
    .collect()
}

impl InMemoryRepository {
    fn ensure_category(&self, id: CategoryId) -> Result<(), RepositoryError> {
        if self.categories.contains_key(&id) {
            Ok(())
        } else {
            Err(RepositoryError::CategoryNotFound)
        }
    }
}

#[derive(Clone, Copy)]
struct SampleSlot {
    start_hour: i8,
    start_minute: i8,
    end_hour: i8,
    end_minute: i8,
    category_index: usize,
    title: &'static str,
    notes: Option<&'static str>,
}

const ROUTINE: usize = 0;
const FOCUS: usize = 1;
const BREAK: usize = 2;
const CAREER: usize = 3;
const INTERVIEW: usize = 4;
const PLANNING: usize = 5;

const fn slot(
    start_hour: i8,
    start_minute: i8,
    end_hour: i8,
    end_minute: i8,
    category_index: usize,
    title: &'static str,
) -> SampleSlot {
    SampleSlot {
        start_hour,
        start_minute,
        end_hour,
        end_minute,
        category_index,
        title,
        notes: None,
    }
}

const fn slot_with_notes(
    start_hour: i8,
    start_minute: i8,
    end_hour: i8,
    end_minute: i8,
    category_index: usize,
    title: &'static str,
    notes: &'static str,
) -> SampleSlot {
    SampleSlot {
        start_hour,
        start_minute,
        end_hour,
        end_minute,
        category_index,
        title,
        notes: Some(notes),
    }
}

/// Populate a repository with the weekday blocks from the planning screenshot.
///
/// # Parameters
///
/// - `repository`: Repository to populate.
/// - `date`: Date used to locate the sample week.
/// - `timestamp`: Creation timestamp assigned to sample events.
///
/// # Returns
///
/// The Sunday date that starts the populated sample week.
///
/// # Errors
///
/// Returns an error when:
///
/// - Date arithmetic cannot produce the requested week.
/// - A sample category or event is invalid.
/// - The repository rejects a sample category or event.
///
/// # Panics
///
/// Panics when:
///
/// - A built-in sample category index cannot fit in the supported `u16` range.
pub fn seed_sample_week(
    repository: &mut InMemoryRepository,
    date: Date,
    timestamp: Timestamp,
) -> Result<Date, RepositoryError> {
    let week_start = crate::domain::start_of_week(date, WeekStart::Sunday)
        .map_err(|error| RepositoryError::InvalidEntity(error.to_string()))?;

    let category_ids = default_categories()
        .into_iter()
        .map(|category| {
            let id = category.id();
            repository.create_category(category)?;
            Ok::<_, RepositoryError>(id)
        })
        .collect::<Result<Vec<_>, _>>()?;

    let mut event_index = 100u128;
    for day_offset in 0..7u8 {
        let date = add_days(week_start, day_offset)
            .map_err(|error| RepositoryError::InvalidEntity(error.to_string()))?;
        for slot in sample_schedule(day_offset) {
            let draft = EventDraft::new(
                slot.title,
                date,
                Time::constant(slot.start_hour, slot.start_minute, 0, 0),
                Time::constant(slot.end_hour, slot.end_minute, 0, 0),
                category_ids[slot.category_index],
                slot.notes.map(str::to_owned),
            );
            let id = EventId::from_uuid(Uuid::from_u128(event_index));
            let event = Event::new(id, draft, timestamp)
                .map_err(|error| RepositoryError::InvalidEntity(error.to_string()))?;
            repository.create_event(event)?;
            event_index += 1;
        }
    }

    Ok(week_start)
}

fn sample_schedule(day_offset: u8) -> Vec<SampleSlot> {
    match day_offset {
        0 => sunday_schedule(),
        1 => common_schedule(
            "Portfolio",
            "System Design",
            "Behavioural + technical interview prep",
            "Applications",
            "Shutdown + plan",
        ),
        2 => common_schedule(
            "Portfolio",
            "Coding / DSA",
            "DSA interview prep",
            "Applications",
            "Shutdown + plan",
        ),
        3 => common_schedule(
            "Portfolio",
            "System Design",
            "Backend / database interview prep",
            "Applications",
            "Shutdown + plan",
        ),
        4 => common_schedule(
            "Portfolio",
            "Coding / DSA",
            "DSA + live coding",
            "Applications",
            "Shutdown + plan",
        ),
        5 => common_schedule(
            "Portfolio / GitHub cleanup",
            "System Design + review",
            "Mock interview + weekly review",
            "Applications + follow-ups",
            "Weekly review",
        ),
        6 => saturday_schedule(),
        _ => unreachable!("sample schedule only supports seven days"),
    }
}

fn common_schedule(
    focus_title: &'static str,
    technical_title: &'static str,
    interview_title: &'static str,
    afternoon_title: &'static str,
    closing_title: &'static str,
) -> Vec<SampleSlot> {
    vec![
        slot(7, 30, 8, 0, ROUTINE, "Breakfast + plan"),
        slot_with_notes(
            8,
            0,
            10,
            0,
            FOCUS,
            "Thesis",
            "Protect this deep-work block and leave a short progress note before the break.",
        ),
        slot(10, 0, 10, 20, BREAK, "Break"),
        slot(10, 20, 11, 50, FOCUS, technical_title),
        slot(11, 50, 12, 30, CAREER, "Job discovery"),
        slot(12, 30, 13, 30, ROUTINE, "Lunch"),
        slot(13, 30, 14, 45, CAREER, afternoon_title),
        slot(14, 45, 15, 0, BREAK, "Break"),
        slot(15, 0, 16, 15, INTERVIEW, interview_title),
        slot(16, 15, 16, 30, BREAK, "Break"),
        slot(16, 30, 18, 0, CAREER, focus_title),
        slot(18, 0, 18, 20, PLANNING, closing_title),
        slot(18, 30, 21, 30, ROUTINE, "Personal time"),
    ]
}

fn sunday_schedule() -> Vec<SampleSlot> {
    vec![
        slot(7, 30, 8, 0, ROUTINE, "Rest"),
        slot(18, 0, 18, 20, PLANNING, "Weekly planning"),
        slot(18, 30, 21, 30, ROUTINE, "Rest"),
    ]
}

fn saturday_schedule() -> Vec<SampleSlot> {
    vec![
        slot(7, 30, 8, 0, ROUTINE, "Slow start"),
        slot_with_notes(
            8,
            0,
            10,
            0,
            FOCUS,
            "Thesis / weekly catch-up",
            "Review the week's open questions, then choose the smallest useful next step.",
        ),
        slot(10, 0, 10, 20, BREAK, "Break"),
        slot(10, 20, 11, 50, FOCUS, "Coding / project build"),
        slot(11, 50, 12, 30, CAREER, "Job search review"),
        slot(12, 30, 13, 30, ROUTINE, "Lunch"),
        slot(13, 30, 14, 45, CAREER, "Optional applications"),
        slot(14, 45, 15, 0, BREAK, "Break"),
        slot(15, 0, 16, 15, INTERVIEW, "Interview weak spots"),
        slot(16, 15, 16, 30, BREAK, "Break"),
        slot(16, 30, 18, 0, CAREER, "Long project session"),
        slot(18, 0, 18, 20, PLANNING, "Finish / commit"),
        slot(18, 30, 21, 30, ROUTINE, "Personal time"),
    ]
}

fn add_days(date: Date, days: u8) -> Result<Date, jiff::Error> {
    let mut result = date;
    for _ in 0..days {
        result = result.tomorrow()?;
    }
    Ok(result)
}
