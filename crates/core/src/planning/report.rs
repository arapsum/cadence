//! Scheduled minutes in one local calendar week.
use std::collections::HashMap;

use jiff::civil::Date;

use crate::{
    domain::{Category, DateRange, minutes_since_midnight},
    store::TimetableRepository,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WeeklyReport {
    pub dates: [Date; 7],
    pub daily_minutes: [u32; 7],
    pub categories: Vec<CategoryWeek>,
    pub event_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CategoryWeek {
    pub category: Category,
    pub daily_minutes: [u32; 7],
}

impl CategoryWeek {
    #[must_use]
    pub fn minutes(&self) -> u32 {
        self.daily_minutes.iter().sum()
    }
}

impl WeeklyReport {
    /// Counts every scheduled occurrence once, including hidden categories.
    /// All-day dates and milestones have no timed duration.
    ///
    /// # Errors
    /// Returns a message for an invalid week or an unreadable timetable.
    pub fn read(repo: &impl TimetableRepository, anchor: Date) -> Result<Self, String> {
        let settings = repo.settings().map_err(|e| e.to_string())?;
        let range =
            DateRange::week(anchor, settings.week_starts_on()).map_err(|e| e.to_string())?;
        let mut dates = [range.start(); 7];
        for index in 1..dates.len() {
            dates[index] = dates[index - 1].tomorrow().map_err(|e| e.to_string())?;
        }
        let mut rows: Vec<_> = repo
            .categories()
            .map_err(|e| e.to_string())?
            .into_iter()
            .map(|category| CategoryWeek {
                category,
                daily_minutes: [0; 7],
            })
            .collect();
        let indices: HashMap<_, _> = rows
            .iter()
            .enumerate()
            .map(|(i, row)| (row.category.id(), i))
            .collect();
        let events = repo.occurrences(range).map_err(|e| e.to_string())?;
        let mut daily_minutes = [0; 7];
        for event in &events {
            let day = dates
                .binary_search(&event.date())
                .map_err(|_| "Event outside the requested week.")?;
            let i = *indices
                .get(&event.category_id())
                .ok_or("An event is missing its category.")?;
            let minutes = u32::from(
                minutes_since_midnight(event.end_time())
                    - minutes_since_midnight(event.start_time()),
            );
            rows[i].daily_minutes[day] += minutes;
            daily_minutes[day] += minutes;
        }
        rows.sort_by_key(|row| std::cmp::Reverse(row.minutes()));
        Ok(Self {
            dates,
            daily_minutes,
            categories: rows,
            event_count: events.len(),
        })
    }

    #[must_use]
    pub fn minutes(&self) -> u32 {
        self.daily_minutes.iter().sum()
    }
}
