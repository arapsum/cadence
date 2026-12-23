use jiff::civil::{Time, Weekday};
use serde::{Deserialize, Serialize};

/// Whether a weekday uses the calendar's default hours, is off, or has its own hours.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub enum DayHours {
    /// Use the start and end time from Calendar settings.
    #[default]
    Calendar,
    /// Exclude this day from the finder.
    Off,
    /// Use this day's own hours for the finder.
    Custom { start: Time, end: Time },
}

impl DayHours {
    #[must_use]
    pub(super) const fn window(self, calendar_hours: (Time, Time)) -> Option<(Time, Time)> {
        match self {
            Self::Calendar => Some(calendar_hours),
            Self::Off => None,
            Self::Custom { start, end } => Some((start, end)),
        }
    }
}

/// Work schedule for Monday through Sunday.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct WorkingHours {
    days: [DayHours; 7],
}

impl WorkingHours {
    /// Returns the rule for one weekday.
    #[must_use]
    pub fn get(&self, day: Weekday) -> DayHours {
        self.days[index(day)]
    }

    /// Sets the rule for one weekday. Call `validate` before saving.
    pub fn set(&mut self, day: Weekday, hours: DayHours) {
        self.days[index(day)] = hours;
    }

    /// Checks that every custom work period ends after it starts.
    ///
    /// # Errors
    /// Returns a message naming the first weekday with an invalid work period.
    pub fn validate(&self) -> Result<(), String> {
        let weekdays = [
            Weekday::Monday,
            Weekday::Tuesday,
            Weekday::Wednesday,
            Weekday::Thursday,
            Weekday::Friday,
            Weekday::Saturday,
            Weekday::Sunday,
        ];
        for (day, hours) in weekdays.into_iter().zip(self.days) {
            if let DayHours::Custom { start, end } = hours
                && start >= end
            {
                return Err(format!("{day:?} working hours must end after they start."));
            }
        }
        Ok(())
    }
}

fn index(day: Weekday) -> usize {
    usize::try_from(day.to_monday_zero_offset()).expect("weekday offset is nonnegative")
}
