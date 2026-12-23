//! Reusable event details. The user chooses a fresh date and any new recurrence.
use std::collections::HashSet;

use jiff::civil::{Date, Time};
use serde::{Deserialize, Serialize};

use crate::{
    domain::{Category, CategoryId, EventOccurrence, ReminderOffset},
    editor::FormDraft,
};

#[derive(Debug, Clone, Eq, PartialEq, Serialize, Deserialize)]
pub struct EventTemplate {
    pub name: String,
    pub title: String,
    pub category_id: CategoryId,
    pub start: Time,
    pub end: Time,
    pub notes: Option<String>,
    pub reminder: Option<ReminderOffset>,
}

impl EventTemplate {
    #[must_use]
    pub fn capture(name: &str, occurrence: &EventOccurrence) -> Self {
        let draft = occurrence.draft();
        Self {
            name: name.trim().to_owned(),
            title: draft.title,
            category_id: draft.category_id,
            start: draft.start_time,
            end: draft.end_time,
            notes: draft.notes,
            reminder: draft.reminder,
        }
    }

    #[must_use]
    pub fn for_date(&self, date: Date) -> FormDraft {
        FormDraft {
            title: self.title.clone(),
            notes: self.notes.clone().unwrap_or_default(),
            category_id: Some(self.category_id),
            start_time: self.start,
            end_time: self.end,
            date,
            reminder: self.reminder,
            recurrence: None,
            ends_on: None,
        }
    }
}

pub(super) fn validate(templates: &[EventTemplate], categories: &[Category]) -> Result<(), String> {
    let mut names = HashSet::with_capacity(templates.len());
    for template in templates {
        let name = template.name.trim();
        if name.is_empty() || !names.insert(name.to_lowercase()) {
            return Err("Choose a unique template name.".into());
        }
        if template.start >= template.end || template.title.trim().is_empty() {
            return Err("An event template needs a title and a valid time range.".into());
        }
        if !categories.iter().any(|c| c.id() == template.category_id) {
            return Err("An event template refers to a missing category.".into());
        }
        if let Some(offset) = template.reminder {
            ReminderOffset::new(offset.minutes()).map_err(|error| error.to_string())?;
        }
    }
    Ok(())
}
