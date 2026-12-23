use std::collections::BTreeSet;

use jiff::{Timestamp, civil::Date};

use crate::domain::{
    CategoryId, Event, EventId, EventOccurrence, OccurrenceId, RecurrenceException, RepositoryError,
};

use super::{InMemoryRepository, TimetableRepository};

impl InMemoryRepository {
    /// Changes the category of every selected timed occurrence as one operation.
    /// Recurring occurrences keep their original identity and become individual overrides.
    /// # Errors
    /// Returns an error without changing the repository if the category or any occurrence
    /// is unavailable, or if any revised occurrence fails validation.
    pub fn reclassify_occurrences(
        &mut self,
        selected: &[OccurrenceId],
        category: CategoryId,
        timestamp: Timestamp,
    ) -> Result<(), RepositoryError> {
        self.ensure_category(category)?;
        let mut staged = self.clone();
        for occurrence in self.resolve_selection(selected)? {
            if occurrence.category_id() == category {
                continue;
            }
            let mut draft = occurrence.draft();
            draft.category_id = category;
            match occurrence.id() {
                OccurrenceId::Standalone(id) => {
                    let mut event = self.event(id)?.ok_or(RepositoryError::EventNotFound)?;
                    event
                        .revise(draft, timestamp)
                        .map_err(|error| RepositoryError::InvalidEntity(error.to_string()))?;
                    staged.update_event(event)?;
                }
                OccurrenceId::Recurring {
                    series_id,
                    original_date,
                } => {
                    let exception =
                        RecurrenceException::modified(series_id, original_date, draft, timestamp)
                            .map_err(|error| RepositoryError::InvalidEntity(error.to_string()))?;
                    staged.upsert_exception(exception)?;
                }
            }
        }
        *self = staged;
        Ok(())
    }

    /// Copies the selection to standalone events starting on `first_date`.
    /// Dates move by a common civil-day offset. Times, categories, notes, and reminders
    /// are retained. Task links and recurrence rules remain with the originals.
    /// # Errors
    /// Returns an error without inserting any copies if a selected event is unavailable,
    /// a destination date is out of range, or any of the copies would overlap.
    pub fn copy_schedule(
        &mut self,
        selected: &[OccurrenceId],
        first_date: Date,
        timestamp: Timestamp,
    ) -> Result<(), RepositoryError> {
        let occurrences = self.resolve_selection(selected)?;
        let Some(first) = occurrences.first().map(EventOccurrence::date) else {
            return Ok(());
        };
        let mut staged = self.clone();
        for occurrence in occurrences {
            let mut draft = occurrence.draft();
            draft.date = first_date
                .checked_add(first.duration_until(draft.date))
                .map_err(|_| {
                    RepositoryError::InvalidEntity(
                        "The copied schedule would extend past the supported dates.".to_owned(),
                    )
                })?;
            let event = Event::new(EventId::new(), draft, timestamp)
                .map_err(|error| RepositoryError::InvalidEntity(error.to_string()))?;
            staged.create_event(event)?;
        }
        *self = staged;
        Ok(())
    }

    fn resolve_selection(
        &self,
        selected: &[OccurrenceId],
    ) -> Result<Vec<EventOccurrence>, RepositoryError> {
        let unique = selected.iter().copied().collect::<BTreeSet<_>>();
        let mut occurrences = unique
            .into_iter()
            .map(|id| {
                self.occurrence(id)?.ok_or_else(|| {
                    RepositoryError::InvalidEntity(
                        "One or more selected events are no longer available.".to_owned(),
                    )
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        occurrences.sort_by_key(|occurrence| {
            (occurrence.date(), occurrence.start_time(), occurrence.id())
        });
        Ok(occurrences)
    }
}
