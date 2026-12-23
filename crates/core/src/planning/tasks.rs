//! Local planning tasks and named snapshots of their schedule.

use std::collections::{BTreeMap, HashMap, HashSet};

use jiff::{
    Timestamp,
    civil::{Date, DateTime, Time},
};
use serde::{Deserialize, Serialize};

use crate::domain::{CategoryId, EventId, OccurrenceId};

pub const DEFAULT_TASK_MINUTES: u16 = 60;
pub const MAX_TASK_MINUTES: u16 = 1_439;

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct TaskBoard {
    pub items: Vec<PlanningTask>,
    pub dependencies: Vec<TaskDependency>,
    pub baselines: Vec<ScheduleBaseline>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub details: BTreeMap<EventId, TaskDetails>,
}

/// Task progress and commitments are independent of the scheduled event.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TaskDetails {
    pub completed_at: Option<Timestamp>,
    pub priority: TaskPriority,
    pub deadline: Option<Date>,
    pub checklist: Vec<TaskStep>,
}

/// Ordered from the most urgent to the default priority.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
pub enum TaskPriority {
    Urgent,
    High,
    Medium,
    #[default]
    Normal,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct TaskStep {
    pub id: EventId,
    pub title: String,
    pub complete: bool,
}

impl TaskDetails {
    #[must_use]
    pub const fn is_complete(&self) -> bool {
        self.completed_at.is_some()
    }

    #[must_use]
    pub fn is_overdue(&self, today: Date) -> bool {
        !self.is_complete() && self.deadline.is_some_and(|deadline| deadline < today)
    }

    #[must_use]
    pub fn checklist_progress(&self) -> (usize, usize) {
        (
            self.checklist.iter().filter(|step| step.complete).count(),
            self.checklist.len(),
        )
    }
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

    #[must_use]
    pub fn task_details(&self, id: EventId) -> Option<&TaskDetails> {
        self.details.get(&id)
    }

    /// Updates one task's independent fields, omitting rows with default values.
    ///
    /// # Errors
    /// Returns an error if the task no longer exists or a checklist step is invalid.
    pub fn set_task_details(&mut self, id: EventId, details: TaskDetails) -> Result<(), String> {
        if self.task(id).is_none() {
            return Err("This task is no longer available.".to_owned());
        }
        validate_steps(&details.checklist)?;
        if details == TaskDetails::default() {
            self.details.remove(&id);
        } else {
            self.details.insert(id, details);
        }
        Ok(())
    }

    pub fn predecessors(&self, id: EventId) -> impl Iterator<Item = EventId> + '_ {
        self.dependencies
            .iter()
            .filter_map(move |link| (link.successor == id).then_some(link.predecessor))
    }

    pub fn remove(&mut self, id: EventId) {
        self.items.retain(|item| item.id != id);
        self.details.remove(&id);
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
        for (id, details) in &self.details {
            if !incoming.contains_key(id) {
                return Err("Task details refer to a missing task.".to_owned());
            }
            validate_steps(&details.checklist)?;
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

fn validate_steps(checklist: &[TaskStep]) -> Result<(), String> {
    let mut ids = HashSet::with_capacity(checklist.len());
    for step in checklist {
        if !ids.insert(step.id) {
            return Err("A checklist step identifier is duplicated.".to_owned());
        }
        if step.title.trim().is_empty() {
            return Err("Enter a name for each checklist step.".to_owned());
        }
    }
    Ok(())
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

    #[test]
    fn legacy_tasks_default_to_open_normal_priority() {
        let mut previous = serde_json::to_value(TaskBoard {
            items: vec![task("Existing task")],
            ..TaskBoard::default()
        })
        .unwrap();
        previous.as_object_mut().unwrap().remove("details");
        let board: TaskBoard = serde_json::from_value(previous).unwrap();
        let details = board
            .task_details(board.items[0].id)
            .cloned()
            .unwrap_or_default();
        assert!(!details.is_complete());
        assert_eq!(details.priority, TaskPriority::Normal);
        assert_eq!(details.deadline, None);
        assert_eq!(details.checklist_progress(), (0, 0));
        assert!(board.validate().is_ok());
    }

    #[test]
    fn completion_deadline_and_steps_round_trip_independently() {
        let existing = task("Draft");
        let id = existing.id;
        let mut board = TaskBoard {
            items: vec![existing.clone()],
            ..TaskBoard::default()
        };
        let deadline = Date::constant(2026, 12, 20);
        let today = Date::constant(2026, 12, 23);
        let mut details = TaskDetails {
            priority: TaskPriority::High,
            deadline: Some(deadline),
            checklist: vec![TaskStep {
                id: EventId::new(),
                title: "Outline".into(),
                complete: true,
            }],
            ..TaskDetails::default()
        };
        assert!(!details.is_overdue(deadline));
        assert!(details.is_overdue(today));
        details.completed_at = Some(Timestamp::UNIX_EPOCH);
        assert!(!details.is_overdue(today));
        board.set_task_details(id, details.clone()).unwrap();
        let restored: TaskBoard =
            serde_json::from_value(serde_json::to_value(&board).unwrap()).unwrap();
        assert_eq!(restored.task_details(id), Some(&details));
        assert_eq!(restored.task(id), Some(&existing));
        assert_eq!(details.checklist_progress(), (1, 1));

        details.completed_at = None;
        details.deadline = None;
        board.set_task_details(id, details.clone()).unwrap();
        assert!(!details.is_overdue(today));
        assert_eq!(board.task_details(id).unwrap().checklist_progress(), (1, 1));
        board.remove(id);
        assert!(board.task_details(id).is_none());
        assert!(board.validate().is_ok());
    }

    #[test]
    fn invalid_checklists_and_orphaned_details_are_rejected() {
        let existing = task("Draft");
        let id = existing.id;
        let mut board = TaskBoard {
            items: vec![existing],
            ..TaskBoard::default()
        };
        let step = TaskStep {
            id: EventId::new(),
            title: "Outline".into(),
            complete: false,
        };
        let details = TaskDetails {
            checklist: vec![step.clone(), step],
            ..TaskDetails::default()
        };
        assert!(board.set_task_details(id, details).is_err());
        board.details.insert(EventId::new(), TaskDetails::default());
        assert!(board.validate().is_err());
    }
}
