use gpui_kit::Context;
use jiff::civil::Date;

use crate::{calendar::CalendarViewMode, domain::DateRange, store::TimetableRepository};

use super::super::{
    presentation::{SurfaceSnapshot, WorkspaceSnapshot, event_matches_filter, layout_events},
    workspace::WorkspaceMode,
};
use crate::domain::find_occurrence_conflicts;

use super::{CadenceView, PersistenceState};

impl CadenceView {
    pub(in crate::app) fn refresh_snapshot(&mut self) {
        if !matches!(
            self.persistence_state,
            PersistenceState::Ready | PersistenceState::Writing
        ) {
            self.snapshot = None;
            return;
        }
        if self.workspace == WorkspaceMode::Gantt && !self.selection_in_week() {
            self.set_week_window_start(self.state.selected_date());
            self.reset_scroll_initialization();
        }
        match self.build_snapshot() {
            Ok(snapshot) => {
                self.snapshot = Some(snapshot);
                self.error = None;
            }
            Err(error) => {
                self.error = Some(error);
                self.snapshot = None;
            }
        }
    }

    fn build_snapshot(&self) -> Result<WorkspaceSnapshot, String> {
        let day_range = DateRange::day(self.state.selected_date()).map_err(|e| e.to_string())?;
        let range = self.query_range().map_err(|e| e.to_string())?;
        let categories = self.repository.categories().map_err(|e| e.to_string())?;
        let visible = |event: &crate::domain::EventOccurrence| {
            categories
                .iter()
                .any(|category| category.id() == event.category_id() && category.is_visible())
        };
        let visible_events = self
            .repository
            .occurrences(range)
            .map_err(|e| e.to_string())?
            .into_iter()
            .filter(visible)
            .collect::<Vec<_>>();
        // The Week viewport can scroll away from a selected date. Opening a
        // reminder or a Day plan there must still show that date's events.
        let summary_events = if range.contains(day_range.start()) {
            visible_events
                .iter()
                .filter(|event| event.date() == day_range.start())
                .cloned()
                .collect::<Vec<_>>()
        } else {
            self.repository
                .occurrences(day_range)
                .map_err(|e| e.to_string())?
                .into_iter()
                .filter(visible)
                .collect()
        };
        // Occurrences are sorted by date. Conflicts can only occur within
        // one day, even when the workspace shows six full weeks.
        let conflict_ids = visible_events
            .chunk_by(|a, b| a.date() == b.date())
            .chain((!range.contains(day_range.start())).then_some(summary_events.as_slice()))
            .flat_map(find_occurrence_conflicts)
            .flat_map(|conflict| [conflict.first(), conflict.second()])
            .collect();
        let filter = self.state.category_filter();
        let filters = &self.repository.planning().filters;
        let matches = |event: &crate::domain::EventOccurrence| {
            event_matches_filter(event, filter)
                && filters.matches(event.category_id(), event.title(), event.notes())
        };
        let events = visible_events
            .into_iter()
            .filter(matches)
            .collect::<Vec<_>>();
        let day_events = summary_events
            .iter()
            .filter(|event| matches(event))
            .cloned()
            .collect::<Vec<_>>();
        let layout_error = |error| format!("Could not lay out calendar: {error:?}");
        let positions = if self.workspace == WorkspaceMode::Week {
            layout_events(&events, range).map_err(layout_error)?
        } else {
            Vec::new()
        };
        let day_positions = layout_events(&day_events, day_range).map_err(layout_error)?;

        Ok(WorkspaceSnapshot {
            day: SurfaceSnapshot {
                range: day_range,
                events: day_events,
                positions: day_positions,
            },
            primary: SurfaceSnapshot {
                range,
                events,
                positions,
            },
            categories,
            summary_events,
            conflict_ids,
        })
    }

    pub(in crate::app) fn clear_selection(&mut self, cx: &mut Context<'_, Self>) {
        if self.is_bulk_selecting() {
            return;
        }
        self.state.clear_selection();
        cx.notify();
    }

    pub(in crate::app) fn select_event(
        &mut self,
        event_id: crate::domain::OccurrenceId,
        date: Date,
        cx: &mut Context<'_, Self>,
    ) {
        if !self.is_interactive() {
            return;
        }
        self.state.select_event(event_id, date);
        cx.notify();
    }

    pub(in crate::app) fn activate_surface(
        &mut self,
        view_mode: CalendarViewMode,
        cx: &mut Context<'_, Self>,
    ) {
        if self.is_bulk_selecting() {
            return;
        }
        if self.state.view_mode() == view_mode {
            return;
        }
        self.state.set_view_mode(view_mode);
        if let Err(error) = self.repository.replace_preferences(self.preferences()) {
            self.error = Some(error.to_string());
        }
        cx.notify();
    }

    pub(in crate::app) fn open_day_plan(
        &mut self,
        date: Date,
        window: &mut gpui_kit::Window,
        cx: &mut Context<'_, Self>,
    ) {
        if !self.is_interactive() {
            return;
        }
        self.event_selection = super::EventSelection::Single;
        self.day_plan_previous_focus = window.focused(cx);
        self.pending_scroll_minutes =
            (self.workspace == WorkspaceMode::Week).then(|| self.current_scroll_minutes());
        self.state.select_date(date);
        self.state.set_view_mode(CalendarViewMode::Day);
        self.day_plan_open = true;
        self.reset_scroll_initialization();
        self.refresh_snapshot();
        if let Err(error) = self.repository.replace_preferences(self.preferences()) {
            self.error = Some(error.to_string());
        }
        self.day_plan_focus.focus(window, cx);
        cx.notify();
    }

    pub(in crate::app) fn close_day_plan(
        &mut self,
        window: &mut gpui_kit::Window,
        cx: &mut Context<'_, Self>,
    ) {
        if !self.day_plan_open {
            return;
        }
        if self.is_bulk_selecting() {
            self.cancel_event_selection(cx);
        }
        self.cancel_manipulation(window, cx);
        self.day_plan_open = false;
        self.state.set_view_mode(CalendarViewMode::Week);
        if let Err(error) = self.repository.replace_preferences(self.preferences()) {
            self.error = Some(error.to_string());
        }
        if let Some(handle) = self.day_plan_previous_focus.take() {
            window.focus(&handle, cx);
        }
        cx.notify();
    }

    pub(in crate::app) const fn is_interactive(&self) -> bool {
        matches!(self.persistence_state, PersistenceState::Ready) && self.manipulation.is_none()
    }

    pub(in crate::app) const fn is_calendar_editable(&self) -> bool {
        self.is_interactive() && !self.is_bulk_selecting()
    }
}
