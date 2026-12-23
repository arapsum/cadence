use cadence_core::planning::{
    DateSpan,
    tasks::{PlanningTask, TaskKind},
};
use gpui_kit::{Context, Window};
use jiff::{Span, Timestamp, civil::Date};

use crate::{
    app::history::{CalendarChange, ChangeKind},
    app::{
        gantt::GanttScale,
        presentation::{SurfaceSnapshot, local_date_time},
        workspace::WorkspaceMode,
    },
    calendar::CategoryFilter,
    domain::{CalendarError, CategoryId, DateRange},
    store::{InMemoryRepository, TimetableRepository},
};

use super::{CadenceView, EventSelection, viewport::shift_date};

impl CadenceView {
    pub(in crate::app) fn matches_record(
        &self,
        id: CategoryId,
        title: &str,
        notes: Option<&str>,
    ) -> bool {
        self.matches_category(id) && self.repository.planning().filters.matches(id, title, notes)
    }

    pub(in crate::app) fn visible_spans(
        &self,
        range: DateRange,
    ) -> impl Iterator<Item = &DateSpan> {
        self.repository.planning().spans.iter().filter(move |span| {
            span.start < range.end()
                && range.start() < span.end
                && self.matches_record(span.category_id, &span.title, span.notes.as_deref())
        })
    }

    pub(in crate::app) fn visible_milestones(
        &self,
        range: DateRange,
    ) -> impl Iterator<Item = (&PlanningTask, Date)> {
        self.repository
            .planning()
            .tasks
            .items
            .iter()
            .filter_map(move |task| {
                let TaskKind::Milestone { date } = task.kind else {
                    return None;
                };
                (range.contains(date) && self.matches_record(task.category_id, &task.title, None))
                    .then_some((task, date))
            })
    }

    pub(in crate::app) fn matches_category(&self, id: CategoryId) -> bool {
        let selected = match self.state.category_filter() {
            CategoryFilter::All => true,
            CategoryFilter::Only(active) => active == id,
        };
        selected
            && self.snapshot.as_ref().is_some_and(|snapshot| {
                snapshot
                    .categories
                    .iter()
                    .any(|c| c.id() == id && c.is_visible())
            })
    }

    /// Stage related records on a private copy. Publish them together only
    /// after validating the entire plan, including imported or linked items.
    pub(in crate::app) fn commit_plan(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
        update: impl FnOnce(&mut InMemoryRepository) -> Result<(), String>,
    ) -> bool {
        if !self.is_calendar_editable() {
            return false;
        }
        self.commit_calendar_change(ChangeKind::Plan, window, cx, update)
    }

    /// Applies a snapshot change and records it as one history action.
    pub(in crate::app) fn commit_calendar_change(
        &mut self,
        kind: ChangeKind,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
        update: impl FnOnce(&mut InMemoryRepository) -> Result<(), String>,
    ) -> bool {
        if !self.is_interactive() {
            return false;
        }
        let prepare = || {
            let before = self.repository.snapshot().map_err(|e| e.to_string())?;
            let mut edited = self.repository.clone();
            update(&mut edited)?;
            let after = edited.snapshot().map_err(|e| e.to_string())?;
            let validated = InMemoryRepository::from_snapshot(&after).map_err(|e| e.to_string())?;
            Ok::<_, String>((before, after, validated))
        };
        let (before, after, validated) = match prepare() {
            Ok(data) => data,
            Err(error) => {
                self.show_error(error, window, cx);
                return false;
            }
        };
        if before == after {
            return true;
        }
        let rollback = self.rollback_view_state();
        self.repository = validated;
        self.refresh_snapshot();
        self.persist_snapshot(
            before.clone(),
            rollback,
            super::HistoryEffect::Record(CalendarChange::Snapshot {
                before: Box::new(before),
                after: Box::new(after),
                kind,
            }),
            cx,
        );
        cx.notify();
        true
    }

    pub(super) fn subscribe_calendar_focus(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.calendar_focus.focus(window, cx);
        // A month change can remove the focused day, just as a filter can
        // remove a Gantt row. Only restore focus lost inside the calendar.
        self.subscriptions
            .push(cx.on_focus_lost(window, |view, window, cx| {
                if window.focus_lost_restore_target(cx).as_ref() != Some(&view.calendar_focus) {
                    return;
                }
                if view.workspace == WorkspaceMode::Month {
                    view.month_focus
                        .focus_date(view.state.selected_date(), window, cx);
                } else {
                    view.calendar_focus.focus(window, cx);
                }
                cx.notify();
            }));
    }

    /// The rendered date range for the active workspace. Only Week needs
    /// off-screen dates to allow continuous horizontal scrolling.
    pub(super) fn query_range(&self) -> Result<DateRange, CalendarError> {
        let date = self.state.selected_date();
        match self.workspace {
            WorkspaceMode::Week => self.week_query_range(),
            WorkspaceMode::Month => DateRange::month_grid(date, self.state.week_start()),
            WorkspaceMode::Gantt => match self.gantt_scale {
                GanttScale::Day => DateRange::day(date),
                GanttScale::Week => self
                    .visible_week_range()
                    .ok_or(CalendarError::DateArithmetic),
            },
        }
    }

    pub(in crate::app) fn planning_surface(&self) -> Option<&SurfaceSnapshot> {
        self.snapshot.as_ref().map(|snapshot| &snapshot.primary)
    }

    pub(in crate::app) fn switch_workspace(
        &mut self,
        workspace: WorkspaceMode,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if !self.is_calendar_editable() || self.day_plan_open || workspace == self.workspace {
            return;
        }
        // Scrolling Week intentionally does not change selection. Carry the
        // scrolled dates forward if the old selection is no longer in view.
        if self.workspace == WorkspaceMode::Week && !self.selection_in_week() {
            self.state.select_date(self.week_visible_start);
        }
        self.workspace = workspace;
        if !self.selection_in_week() {
            self.set_week_window_start(self.state.selected_date());
            self.reset_scroll_initialization();
        }
        self.refresh_snapshot();
        // The previous view and its focused controls leave the window together.
        match workspace {
            WorkspaceMode::Week => self.week_viewport_focus.focus(window, cx),
            WorkspaceMode::Month => {
                self.month_focus
                    .focus_date(self.state.selected_date(), window, cx);
            }
            WorkspaceMode::Gantt => self.calendar_focus.focus(window, cx),
        }
        cx.notify();
    }

    pub(super) fn selection_in_week(&self) -> bool {
        self.visible_week_range()
            .is_some_and(|range| range.contains(self.state.selected_date()))
    }

    pub(in crate::app) fn set_gantt_scale(
        &mut self,
        scale: GanttScale,
        cx: &mut Context<'_, Self>,
    ) {
        if !self.is_calendar_editable()
            || self.day_plan_open
            || self.workspace != WorkspaceMode::Gantt
            || self.gantt_scale == scale
        {
            return;
        }
        self.gantt_scale = scale;
        self.refresh_snapshot();
        cx.notify();
    }

    pub(in crate::app) fn go_to_today(&mut self, cx: &mut Context<'_, Self>) {
        self.now = Timestamp::now();
        let (today, _) = local_date_time(self.now, &self.settings);
        self.go_to_date(today, cx);
    }

    pub(in crate::app) fn go_to_date(&mut self, date: Date, cx: &mut Context<'_, Self>) {
        self.navigate_to(date, date, cx);
    }

    pub(in crate::app) fn shift_period(&mut self, next: bool, cx: &mut Context<'_, Self>) {
        if !self.is_interactive() {
            return;
        }
        let step = if next { 1 } else { -1 };
        let selected = self.state.selected_date();
        let dates = match self.workspace {
            WorkspaceMode::Month => selected
                .checked_add(Span::new().months(step))
                .ok()
                .map(|date| (date, date)),
            WorkspaceMode::Gantt if self.gantt_scale == GanttScale::Day => {
                shift_date(selected, step).map(|date| (date, date))
            }
            _ => shift_date(self.week_visible_start, step * 7).zip(shift_date(selected, step * 7)),
        };
        if let Some((start, date)) = dates {
            self.navigate_to(start, date, cx);
        } else {
            self.error = Some(CalendarError::DateArithmetic.to_string());
            cx.notify();
        }
    }

    fn navigate_to(&mut self, start: Date, date: Date, cx: &mut Context<'_, Self>) {
        if !self.is_interactive() {
            return;
        }
        self.event_selection = EventSelection::Single;
        self.state.select_date(date);
        self.set_week_window_start(start);
        self.pending_scroll_minutes = None;
        self.reset_scroll_initialization();
        self.refresh_snapshot();
        cx.notify();
    }
}
