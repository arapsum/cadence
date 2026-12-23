//! Find open intervals without treating a hidden category as free time.
mod hours;

pub use hours::{DayHours, WorkingHours};

use jiff::civil::{Date, Time};

use crate::{
    domain::{DateRange, EventOccurrence, RepositoryError, minutes_since_midnight},
    store::{InMemoryRepository, TimetableRepository},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Opening {
    pub date: Date,
    pub start: Time,
    pub end: Time,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Availability {
    pub openings: Vec<Opening>,
    /// Number of transitions between busy blocks shorter than the requested gap.
    pub short_breaks: usize,
}

/// Working-hour boundaries and busy intervals for the visible civil dates.
pub struct Schedule {
    days: Vec<Workday>,
}

struct Workday {
    date: Date,
    start: u16,
    end: u16,
    busy: Vec<(u16, u16)>,
}

fn ceiling(time: Time) -> u16 {
    minutes_since_midnight(time) + u16::from(time.second() != 0 || time.subsec_nanosecond() != 0)
}

fn clock(minutes: u16) -> Time {
    Time::constant(
        i8::try_from(minutes / 60).expect("opening within day"),
        i8::try_from(minutes % 60).expect("minute within hour"),
        0,
        0,
    )
}

impl Schedule {
    /// Read all categories and recurrence exceptions before applying any view filters.
    ///
    /// # Errors
    /// Returns the repository error if the settings or schedule cannot be read.
    pub fn read(
        repo: &InMemoryRepository,
        range: DateRange,
        now: (Date, Time),
    ) -> Result<Self, RepositoryError> {
        let settings = repo.settings()?;
        let events = repo.occurrences(range)?;
        let planning = repo.planning();
        let calendar_hours = (settings.day_start(), settings.day_end());
        let mut days = Vec::new();
        let mut date = range.start().max(now.0);
        while date < range.end() {
            if let Some((start, end)) = planning
                .working_hours
                .get(date.weekday())
                .window(calendar_hours)
                && !planning
                    .spans
                    .iter()
                    .any(|span| span.contains(date) && !planning.free_spans.contains(&span.id))
            {
                let start = if date == now.0 {
                    now.1.max(start)
                } else {
                    start
                };
                let from = events.partition_point(|event| event.date() < date);
                let busy = events[from..]
                    .iter()
                    .take_while(|event| event.date() == date)
                    .map(|event| {
                        (
                            minutes_since_midnight(event.start_time()),
                            ceiling(event.end_time()),
                        )
                    })
                    .collect();
                days.push(Workday {
                    date,
                    start: ceiling(start),
                    end: minutes_since_midnight(end),
                    busy,
                });
            }
            date = date
                .tomorrow()
                .map_err(|e| RepositoryError::InvalidEntity(e.to_string()))?;
        }
        Ok(Self { days })
    }

    /// Expand both sides of busy blocks and return the remaining maximal openings.
    #[must_use]
    pub fn find(&self, duration: u16, buffer: u16) -> Availability {
        let mut result = Availability::default();
        for day in &self.days {
            let mut cursor = day.start;
            let mut previous_end = None;
            let mut gap = |from: u16, to: u16| {
                if to.saturating_sub(from) >= duration.max(1) {
                    result.openings.push(Opening {
                        date: day.date,
                        start: clock(from),
                        end: clock(to),
                    });
                }
            };
            for &(start, end) in &day.busy {
                if let Some(last) = previous_end
                    && start >= last
                    && start - last < buffer
                    && start >= day.start
                    && start < day.end
                {
                    result.short_breaks += 1;
                }
                previous_end = Some(previous_end.unwrap_or(0).max(end));
                gap(cursor, day.end.min(start.saturating_sub(buffer)));
                cursor = cursor.max(end.saturating_add(buffer));
            }
            gap(cursor, day.end);
        }
        result
    }
}

/// Whether the proposed interval leaves less than the desired transition time.
/// Actual overlaps are handled by the existing conflict checker.
#[must_use]
pub fn short_buffer(event: &EventOccurrence, start: Time, end: Time, minutes: u16) -> bool {
    let required = jiff::SignedDuration::from_mins(i64::from(minutes));
    let gap = if event.end_time() <= start {
        start.duration_since(event.end_time())
    } else if end <= event.start_time() {
        event.start_time().duration_since(end)
    } else {
        return false;
    };
    gap < required
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::{
        domain::{Event, EventDraft, EventId},
        planning::{DateSpan, PlanningData},
        store::default_categories,
    };
    use jiff::civil::{Weekday, date, time};

    #[test]
    fn buffers_respect_hidden_events_all_day_spans_and_current_time() {
        let mut repo = InMemoryRepository::with_defaults();
        let mut category = default_categories().remove(0);
        let id = category.id();
        category.set_visible(false);
        repo.create_category(category).unwrap();
        let day = date(2028, 2, 29);
        let tomorrow = day.tomorrow().unwrap();
        let end = tomorrow.tomorrow().unwrap();
        repo.planning_mut().spans.push(DateSpan {
            id: EventId::new(),
            title: "Away".into(),
            start: tomorrow,
            end,
            category_id: id,
            notes: None,
        });
        for (start, stop) in [
            (time(9, 0, 0, 0), time(10, 0, 0, 0)),
            (time(10, 10, 0, 0), time(11, 0, 0, 0)),
        ] {
            let event = Event::new(
                EventId::new(),
                EventDraft::new("Busy", day, start, stop, id, None),
                jiff::Timestamp::now(),
            )
            .unwrap();
            repo.create_event(event).unwrap();
        }
        let schedule = Schedule::read(
            &repo,
            DateRange::new(day, end).unwrap(),
            (day, time(8, 0, 1, 0)),
        )
        .unwrap();
        let day_events = repo.occurrences(DateRange::day(day).unwrap()).unwrap();
        assert!(short_buffer(
            &day_events[0],
            time(10, 10, 0, 0),
            time(11, 0, 0, 0),
            15
        ));
        assert!(!short_buffer(
            &day_events[0],
            time(10, 15, 0, 0),
            time(11, 0, 0, 0),
            15
        ));
        let gaps = schedule.find(30, 15);
        assert_eq!(gaps.short_breaks, 1);
        assert_eq!(
            gaps.openings,
            [
                Opening {
                    date: day,
                    start: time(8, 1, 0, 0),
                    end: time(8, 45, 0, 0)
                },
                Opening {
                    date: day,
                    start: time(11, 15, 0, 0),
                    end: time(22, 0, 0, 0)
                }
            ]
        );
        assert_eq!(schedule.find(10, 0).openings.len(), 3);
        assert_eq!(schedule.find(60, 15).openings.len(), 1);
    }

    #[test]
    fn legacy_overlaps_do_not_expose_a_false_gap() {
        let schedule = Schedule {
            days: vec![Workday {
                date: date(2026, 12, 31),
                start: 480,
                end: 720,
                busy: vec![(420, 600), (540, 560), (610, 720)],
            }],
        };
        assert_eq!(schedule.find(10, 0).openings.len(), 1);
        assert_eq!(schedule.find(10, 5).openings, []);
    }

    #[test]
    fn weekdays_can_use_custom_calendar_or_no_working_hours() {
        let mut repo = InMemoryRepository::with_defaults();
        let hours = &mut repo.planning_mut().working_hours;
        let monday = date(2027, 1, 4);
        let wednesday = date(2027, 1, 6);
        let start = time(9, 30, 0, 0);
        let end = time(16, 15, 0, 0);
        hours.set(Weekday::Monday, DayHours::Custom { start, end });
        hours.set(Weekday::Tuesday, DayHours::Off);
        assert!(hours.validate().is_ok());
        let round_trip: WorkingHours =
            serde_json::from_str(&serde_json::to_string(hours).unwrap()).unwrap();
        assert_eq!(*hours, round_trip);

        let range = DateRange::new(monday, wednesday.tomorrow().unwrap()).unwrap();
        let schedule = Schedule::read(&repo, range, (monday, time(10, 0, 0, 0))).unwrap();
        assert_eq!(
            schedule.find(30, 0).openings,
            [
                Opening {
                    date: monday,
                    start: time(10, 0, 0, 0),
                    end
                },
                Opening {
                    date: wednesday,
                    start: time(6, 0, 0, 0),
                    end: time(22, 0, 0, 0)
                },
            ]
        );

        let mut invalid = round_trip;
        invalid.set(
            Weekday::Monday,
            DayHours::Custom {
                start: end,
                end: start,
            },
        );
        assert!(invalid.validate().is_err());
    }

    #[test]
    fn free_all_day_spans_leave_openings_but_busy_overlaps_still_block() {
        let defaults: PlanningData = serde_json::from_str(r#"{"spans":[]}"#).unwrap();
        assert_eq!(
            defaults.working_hours.get(Weekday::Monday),
            DayHours::Calendar
        );
        assert_eq!(defaults.free_spans, BTreeSet::new());

        let mut repo = InMemoryRepository::with_defaults();
        let category = default_categories().remove(0);
        let category_id = category.id();
        repo.create_category(category).unwrap();
        let first = date(2027, 1, 8);
        let second = date(2027, 1, 9);
        let end = date(2027, 1, 10);
        let free_id = EventId::new();
        let busy_id = EventId::new();
        let planning = repo.planning_mut();
        planning.free_spans.insert(free_id);
        for (id, start, title) in [(free_id, first, "Day of note"), (busy_id, second, "Away")] {
            planning.spans.push(DateSpan {
                id,
                title: title.into(),
                start,
                end,
                category_id,
                notes: None,
            });
        }
        let range = DateRange::new(first, end).unwrap();
        let now = (first, time(7, 0, 0, 0));
        let schedule = Schedule::read(&repo, range, now).unwrap();
        assert_eq!(
            schedule.find(30, 0).openings,
            [Opening {
                date: first,
                start: now.1,
                end: time(22, 0, 0, 0)
            }]
        );

        let mut invalid = repo.snapshot().unwrap();
        invalid.planning.free_spans.insert(EventId::new());
        assert!(InMemoryRepository::from_snapshot(&invalid).is_err());
    }
}
