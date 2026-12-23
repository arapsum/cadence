//! Planning records shared by the calendar, backups and interchange.

pub mod availability;
pub mod filters;
pub mod ical;
pub mod report;
pub mod tasks;
pub mod templates;

use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    fs::{self, OpenOptions},
    io::Write,
    path::Path,
};

use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::domain::{Category, CategoryId, Event, EventId};

/// A date-only event. The end is the first date outside the event.
#[derive(Debug, Clone, Eq, PartialEq, Serialize, Deserialize)]
pub struct DateSpan {
    pub id: EventId,
    pub title: String,
    pub start: Date,
    pub end: Date,
    pub category_id: CategoryId,
    pub notes: Option<String>,
}

impl DateSpan {
    #[must_use]
    pub fn contains(&self, date: Date) -> bool {
        self.start <= date && date < self.end
    }
}

/// Additional calendar records saved in the same transaction as timed events.
#[derive(Debug, Clone, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlanningData {
    pub spans: Vec<DateSpan>,
    /// Date-only events that do not block the free-time finder.
    pub free_spans: BTreeSet<EventId>,
    pub working_hours: availability::WorkingHours,
    /// Desired break between scheduled events, in minutes. Zero disables the buffer.
    pub buffer_minutes: u16,
    pub filters: filters::SavedFilters,
    pub ical_uids: BTreeMap<EventId, String>,
    /// Recurring weekly allowances in minutes, keyed by category.
    pub weekly_budgets: BTreeMap<CategoryId, u16>,
    pub tasks: tasks::TaskBoard,
    pub templates: Vec<templates::EventTemplate>,
}

impl PlanningData {
    pub(crate) fn validate(&self, categories: &[Category], events: &[Event]) -> Result<(), String> {
        let known = |id| categories.iter().any(|category| category.id() == id);
        if self.buffer_minutes > 120 {
            return Err("Choose a buffer of at most two hours.".into());
        }
        for (&id, minutes) in &self.weekly_budgets {
            if !known(id) || !(1..=report::WEEK_MINUTES).contains(minutes) {
                return Err(
                    "A weekly budget needs a valid category and between 1 minute and 168 hours."
                        .into(),
                );
            }
        }
        self.filters.validate(categories)?;
        self.tasks.validate()?;
        templates::validate(&self.templates, categories)?;
        self.working_hours.validate()?;
        if self.tasks.items.iter().any(|task| !known(task.category_id)) {
            return Err("A planning task references an unknown category.".into());
        }
        let mut ids: HashSet<_> = events.iter().map(Event::id).collect();
        ids.extend(self.tasks.items.iter().map(|task| task.id));
        for span in &self.spans {
            if !ids.insert(span.id) || !known(span.category_id) {
                return Err("An all-day event has a duplicate ID or missing category.".into());
            }
            if span.start >= span.end || span.title.trim().is_empty() {
                return Err("All-day events need a title and at least one day.".into());
            }
        }
        if self
            .free_spans
            .iter()
            .any(|id| !self.spans.iter().any(|span| span.id == *id))
        {
            return Err("A free all-day event no longer exists.".into());
        }
        Ok(())
    }

    #[must_use]
    pub fn category_usage(&self, id: CategoryId) -> usize {
        self.filters.category_usage(id)
            + usize::from(self.weekly_budgets.contains_key(&id))
            + self
                .templates
                .iter()
                .filter(|template| template.category_id == id)
                .count()
            + self
                .tasks
                .items
                .iter()
                .filter(|task| task.category_id == id)
                .count()
            + self
                .spans
                .iter()
                .filter(|span| span.category_id == id)
                .count()
    }

    pub fn replace_category(&mut self, from: CategoryId, to: CategoryId) {
        self.filters.replace_category(from, to);
        if let Some(limit) = self.weekly_budgets.remove(&from) {
            // Reassigning events must not overwrite an existing target budget.
            self.weekly_budgets.entry(to).or_insert(limit);
        }
        for template in &mut self.templates {
            if template.category_id == from {
                template.category_id = to;
            }
        }
        for task in &mut self.tasks.items {
            if task.category_id == from {
                task.category_id = to;
            }
        }
        for span in &mut self.spans {
            if span.category_id == from {
                span.category_id = to;
            }
        }
    }
}

/// Both calendar and report exports must leave existing files alone.
fn write_new_export(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|error| {
            if error.kind() == std::io::ErrorKind::AlreadyExists {
                "That file already exists. Choose a new name for the export.".to_owned()
            } else {
                error.to_string()
            }
        })?;
    let result = file.write_all(bytes).and_then(|()| file.sync_all());
    if let Err(error) = result {
        drop(file);
        let _ = fs::remove_file(path);
        return Err(error.to_string());
    }
    Ok(())
}
