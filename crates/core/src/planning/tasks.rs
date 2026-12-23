//! Local planning tasks and named snapshots of their schedule.

use std::collections::{HashMap, HashSet};

use jiff::civil::{Date, DateTime, Time};
use serde::{Deserialize, Serialize};

use crate::domain::{CategoryId, EventId, OccurrenceId};

pub const DEFAULT_TASK_MINUTES: u16 = 60;
pub const MAX_TASK_MINUTES: u16 = 1_439;

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct TaskBoard {
    pub items: Vec<PlanningTask>,
    pub dependencies: Vec<TaskDependency>,
    pub baselines: Vec<ScheduleBaseline>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct PlanningTask {
    pub id: EventId,
    pub title: String,
    pub category_id: CategoryId,
    pub kind: TaskKind,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum TaskKind {
    Timed { duration_minutes: Option<u16> },
    Milestone { date: Date },
}

impl PlanningTask {
    /// Returns a wall-clock interval when the task fits on the same date.
    #[must_use]
    pub fn end_time(&self, start: Time) -> Option<Time> {
        let TaskKind::Timed { duration_minutes } = self.kind else {
            return None;
        };
        let minutes = duration_minutes.unwrap_or(DEFAULT_TASK_MINUTES);
        start
            .checked_add(jiff::SignedDuration::from_mins(i64::from(minutes)))
            .ok()
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub struct TaskDependency {
    pub predecessor: EventId,
    pub successor: EventId,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ScheduleBaseline {
    pub id: EventId,
    pub name: String,
    pub start: Date,
    pub end: Date,
    pub entries: Vec<BaselineEntry>,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub enum ScheduleItemId {
    Occurrence(OccurrenceId),
    Span(EventId),
    Milestone(EventId),
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct BaselineEntry {
    pub id: ScheduleItemId,
    pub title: String,
    pub category_id: CategoryId,
    pub start: DateTime,
    pub end: DateTime,
}

impl TaskBoard {
    #[must_use]
    pub fn task(&self, id: EventId) -> Option<&PlanningTask> {
        self.items.iter().find(|item| item.id == id)
    }

    pub fn predecessors(&self, id: EventId) -> impl Iterator<Item = EventId> + '_ {
        self.dependencies
            .iter()
            .filter_map(move |link| (link.successor == id).then_some(link.predecessor))
    }

    pub fn remove(&mut self, id: EventId) {
        self.items.retain(|item| item.id != id);
        self.dependencies
            .retain(|link| link.predecessor != id && link.successor != id);
    }

    /// Verifies local identifiers, task values, dependency ordering, and saved baseline intervals.
    ///
    /// # Errors
    ///
    /// Returns an explanation if a record is invalid or the dependency graph contains a cycle.
    pub fn validate(&self) -> Result<(), String> {
        let mut incoming = HashMap::with_capacity(self.items.len());
        for task in &self.items {
            if incoming.insert(task.id, 0_usize).is_some() {
                return Err("A task identifier is duplicated.".to_owned());
            }
            if task.title.trim().is_empty() {
                return Err("Enter a task title.".to_owned());
            }
            if let TaskKind::Timed {
                duration_minutes: Some(minutes),
            } = task.kind
                && !(1..=MAX_TASK_MINUTES).contains(&minutes)
            {
                return Err("Duration must be between 1 and 1,439 minutes.".to_owned());
            }
        }
        self.validate_dependencies(incoming)?;
        self.validate_baselines()
    }

    fn validate_dependencies(&self, mut incoming: HashMap<EventId, usize>) -> Result<(), String> {
        let mut unique = HashSet::with_capacity(self.dependencies.len());
        let mut successors: HashMap<EventId, Vec<EventId>> = HashMap::new();
        for &link in &self.dependencies {
            if link.predecessor == link.successor {
                return Err("A task cannot depend on itself.".to_owned());
            }
            if !incoming.contains_key(&link.predecessor) {
                return Err("A dependency refers to a missing task.".to_owned());
            }
            let Some(count) = incoming.get_mut(&link.successor) else {
                return Err("A dependency refers to a missing task.".to_owned());
            };
            if !unique.insert(link) {
                return Err("That dependency already exists.".to_owned());
            }
            *count += 1;
            successors
                .entry(link.predecessor)
                .or_default()
                .push(link.successor);
        }
        let mut ready: Vec<_> = incoming
            .iter()
            .filter_map(|(&id, &count)| (count == 0).then_some(id))
            .collect();
        let mut visited = 0;
        while let Some(id) = ready.pop() {
            visited += 1;
            for successor in successors.get(&id).into_iter().flatten() {
                if let Some(count) = incoming.get_mut(successor) {
                    *count -= 1;
                    if *count == 0 {
                        ready.push(*successor);
                    }
                }
            }
        }
        if visited == self.items.len() {
            Ok(())
        } else {
            Err("That dependency would create a cycle.".to_owned())
        }
    }

    fn validate_baselines(&self) -> Result<(), String> {
        let mut ids = HashSet::with_capacity(self.baselines.len());
        let mut names = HashSet::with_capacity(self.baselines.len());
        for baseline in &self.baselines {
            let name = baseline.name.trim();
            if name.is_empty() {
                return Err("Enter a baseline name.".to_owned());
            }
            if !ids.insert(baseline.id) || !names.insert(name.to_lowercase()) {
                return Err("That baseline already exists.".to_owned());
            }
            if baseline.start >= baseline.end {
                return Err("A baseline must cover a valid date range.".to_owned());
            }
            let mut entries = HashSet::with_capacity(baseline.entries.len());
            for entry in &baseline.entries {
                let milestone = matches!(entry.id, ScheduleItemId::Milestone(_));
                if !entries.insert(entry.id)
                    || entry.title.trim().is_empty()
                    || (milestone && entry.start != entry.end)
                    || (!milestone && entry.start >= entry.end)
                {
                    return Err("A baseline contains an invalid schedule entry.".to_owned());
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(title: &str) -> PlanningTask {
        PlanningTask {
            id: EventId::new(),
            title: title.into(),
            category_id: CategoryId::new(),
            kind: TaskKind::Timed {
                duration_minutes: None,
            },
        }
    }

    #[test]
    fn dependency_paths_reject_cycles_and_removing_tasks_removes_links() {
        let items = [task("Outline"), task("Draft"), task("Publish")];
        let [first, second, third] = items.each_ref().map(|item| item.id);
        let mut board = TaskBoard {
            items: items.into(),
            ..TaskBoard::default()
        };
        board.dependencies.extend([
            TaskDependency {
                predecessor: first,
                successor: second,
            },
            TaskDependency {
                predecessor: second,
                successor: third,
            },
        ]);
        assert!(board.validate().is_ok());
        board.dependencies.push(TaskDependency {
            predecessor: third,
            successor: first,
        });
        assert!(board.validate().unwrap_err().contains("cycle"));
        board.remove(second);
        assert!(board.validate().is_ok());
        assert_eq!(board.dependencies.len(), 1);
    }

    #[test]
    fn default_duration_fits_only_before_midnight() {
        let task = task("Draft");
        assert_eq!(
            task.end_time(Time::constant(8, 30, 0, 0)),
            Some(Time::constant(9, 30, 0, 0))
        );
        assert_eq!(task.end_time(Time::constant(23, 30, 0, 0)), None);
    }
}
