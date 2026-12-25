use gpui_kit::Context;
use gpui_kit::Window;
use gpui_kit::component::{WindowExt as _, notification::Notification};
use jiff::Timestamp;

use crate::{
    calendar::CategoryFilter,
    domain::{EventId, OccurrenceId, RepositoryError},
    store::{InMemoryRepository, PersistenceSnapshot, TimetableRepository},
};

use super::super::{history::CalendarChange, state::CadenceView};

impl CadenceView {
    pub(in crate::app) fn undo(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if !self.is_calendar_editable() || window.has_active_dialog(cx) {
            return;
        }
        let Some(change) = self.history.peek_undo().cloned() else {
            return;
        };
        self.apply_history_change(change, false, window, cx);
    }

    pub(in crate::app) fn redo(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if !self.is_calendar_editable() || window.has_active_dialog(cx) {
            return;
        }
        let Some(change) = self.history.peek_redo().cloned() else {
            return;
        };
        self.apply_history_change(change, true, window, cx);
    }

    fn apply_history_change(
        &mut self,
        change: CalendarChange,
        forward: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let rollback = self.rollback_view_state();
        let current = match self.repository.snapshot() {
            Ok(snapshot) => snapshot,
            Err(error) => {
                self.show_error(error.to_string(), window, cx);
                return;
            }
        };
        let result = match &change {
            CalendarChange::Create { event } if forward => {
                self.repository.create_event(event.clone())
            }
            CalendarChange::Create { event } => {
                self.repository.delete_event(event.id()).map(|_| ())
            }
            CalendarChange::Update {
                id, before, after, ..
            } => self.revise_event(*id, if forward { after } else { before }),
            CalendarChange::Delete { event } if forward => {
                self.repository.delete_event(event.id()).map(|_| ())
            }
            CalendarChange::Delete { event } => self.repository.create_event(event.clone()),
            CalendarChange::Snapshot { before, after, .. } => {
                let (source, target) = if forward {
                    (before, after)
                } else {
                    (after, before)
                };
                self.restore_calendar_snapshot(&current, source, target, window, cx)
            }
        };
        if let Err(error) = result {
            self.show_error(error.to_string(), window, cx);
            return;
        }

        match &change {
            CalendarChange::Create { event } => {
                if forward {
                    self.state
                        .select_event(OccurrenceId::Standalone(event.id()), event.date());
                    self.last_category = Some(event.category_id());
                } else {
                    self.state.clear_selection();
                }
            }
            CalendarChange::Update {
                id, before, after, ..
            } => {
                let draft = if forward { after } else { before };
                self.state
                    .select_event(OccurrenceId::Standalone(*id), draft.date);
                self.last_category = Some(draft.category_id);
            }
            CalendarChange::Delete { event } => {
                if forward {
                    self.state.clear_selection();
                } else {
                    self.state
                        .select_event(OccurrenceId::Standalone(event.id()), event.date());
                    self.last_category = Some(event.category_id());
                }
            }
            CalendarChange::Snapshot { .. } => {
                self.state.clear_selection();
            }
        }
        self.pending_scroll_minutes = None;
        self.reset_scroll_initialization();
        self.refresh_snapshot();
        let label = change.kind().label();
        let effect = if forward {
            super::super::state::HistoryEffect::Redo(change)
        } else {
            super::super::state::HistoryEffect::Undo(change)
        };
        self.persist_snapshot(current, rollback, effect, cx);
        window.push_notification(
            Notification::success(format!(
                "{} {label}",
                if forward { "Redid" } else { "Undid" }
            )),
            cx,
        );
        cx.notify();
    }

    fn revise_event(
        &mut self,
        event_id: EventId,
        draft: &crate::domain::EventDraft,
    ) -> Result<(), RepositoryError> {
        let mut event = self
            .repository
            .event(event_id)?
            .ok_or(RepositoryError::EventNotFound)?;
        event
            .revise(draft.clone(), Timestamp::now())
            .map_err(|error| RepositoryError::InvalidEntity(error.to_string()))?;
        self.repository.update_event(event)
    }

    fn restore_calendar_snapshot(
        &mut self,
        current: &PersistenceSnapshot,
        source: &PersistenceSnapshot,
        target: &PersistenceSnapshot,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Result<(), RepositoryError> {
        let mut repository = InMemoryRepository::from_snapshot(target)?;
        if current.settings != target.settings {
            repository.replace_settings(current.settings.clone())?;
        }

        // Hiding or deleting the filtered category clears the filter. Reverse that
        // change only if the user hasn't since chosen a different filter.
        let categories_changed = source.categories != target.categories;
        let mut filter = current.preferences.category_filter;
        if categories_changed && filter == source.preferences.category_filter {
            filter = target.preferences.category_filter;
        }
        filter = filter.filter(|id| {
            target
                .categories
                .iter()
                .any(|category| category.id() == *id && category.is_visible())
        });
        if current.preferences != target.preferences || filter != target.preferences.category_filter
        {
            let mut preferences = current.preferences.clone();
            preferences.category_filter = filter;
            repository.replace_preferences(preferences)?;
        }

        self.repository = repository;
        let filter = filter.map_or(CategoryFilter::All, CategoryFilter::Only);
        if categories_changed || self.state.category_filter() != filter {
            self.state.set_category_filter(filter);
            self.last_category = self.last_category.filter(|id| {
                target
                    .categories
                    .iter()
                    .any(|category| category.id() == *id)
            });
            self.sync_category_filter(window, cx);
        }
        Ok(())
    }
}
