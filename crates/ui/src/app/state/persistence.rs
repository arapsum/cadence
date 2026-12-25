use gpui_kit::component::WindowExt as _;
use gpui_kit::{Context, Window};

use super::{CadenceView, RollbackViewState};
use crate::store::{
    InMemoryRepository, SaveResult, StorageClient, TimetableRepository, database_path,
};
use crate::{
    app::history::CalendarChange,
    calendar::{CalendarViewMode, CategoryFilter},
    store::{AppPreferences, CalendarViewModePreference, StorageError},
};

#[derive(Debug, Clone)]
pub(in crate::app) enum HistoryEffect {
    None,
    Record(CalendarChange),
    Undo(CalendarChange),
    Redo(CalendarChange),
}

#[derive(Debug, Clone)]
pub(super) struct PendingWrite {
    rollback: crate::store::PersistenceSnapshot,
    view_state: RollbackViewState,
    effect: HistoryEffect,
}

/// Lifecycle state shown while the local database is opened or written.
#[derive(Debug, Clone, Eq, PartialEq)]
pub(in crate::app) enum PersistenceState {
    /// The database is being opened or migrated.
    Opening,
    /// The database is available for normal use.
    Ready,
    /// A write is being committed.
    Writing,
    /// The database needs user-directed recovery.
    Recovery(StorageError),
}

impl PersistenceState {
    pub(in crate::app) const fn can_archive(&self) -> bool {
        matches!(
            self,
            Self::Recovery(
                StorageError::Sqlite(_)
                    | StorageError::Corrupt(_)
                    | StorageError::InvalidEntity(_)
                    | StorageError::IncompatibleSchema { .. }
                    | StorageError::Migration(_)
            )
        )
    }
}

impl CadenceView {
    pub(in crate::app) fn retry_storage(&mut self, window: &Window, cx: &mut Context<'_, Self>) {
        self.error = None;
        self.snapshot = None;
        let storage = match &self.storage {
            Some(storage) => storage.clone(),
            None => match database_path() {
                Ok(path) => self.storage.insert(StorageClient::spawn(path)).clone(),
                Err(error) => {
                    self.persistence_state = PersistenceState::Recovery(error);
                    cx.notify();
                    return;
                }
            },
        };
        self.persistence_state = PersistenceState::Opening;
        let weak_view = cx.entity().downgrade();
        self.storage_task = Some(cx.spawn_in(window, async move |_, cx| {
            let result = storage
                .load()
                .recv()
                .await
                .map_err(|_| StorageError::Io("storage worker stopped unexpectedly".to_owned()))
                .and_then(std::convert::identity);
            let _ = weak_view.update_in(cx, |view, window, cx| {
                view.apply_loaded(result, window, cx);
            });
        }));
    }

    pub(in crate::app) fn archive_and_start_fresh(
        &self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if !self.persistence_state.can_archive() {
            return;
        }
        let owner = cx.entity().downgrade();
        window.open_alert_dialog(cx, move |alert, _, _| {
            let owner = owner.clone();
            alert
                .title("Archive database and start fresh?")
                .description("The unreadable database will be moved into a recovery folder. This cannot be undone from Cadence.")
                .button_props(
                    gpui_kit::component::dialog::DialogButtonProps::default()
                        .ok_text("Archive and start fresh")
                        .ok_variant(gpui_kit::component::button::ButtonVariant::Danger)
                        .cancel_text("Keep database")
                        .show_cancel(true),
                )
                .on_ok(move |_, window, app| {
                    owner
                        .update(app, |view, cx| view.start_archive(window, cx))
                        .ok();
                    true
                })
        });
    }

    fn start_archive(&mut self, window: &Window, cx: &Context<'_, Self>) {
        let Some(storage) = self
            .storage
            .clone()
            .filter(|_| self.persistence_state.can_archive())
        else {
            return;
        };
        self.persistence_state = PersistenceState::Opening;
        self.error = None;
        self.snapshot = None;
        let weak_view = cx.entity().downgrade();
        self.storage_task = Some(cx.spawn_in(window, async move |_, cx| {
            let result = storage
                .archive_and_start_fresh()
                .recv()
                .await
                .map_err(|_| StorageError::Io("storage worker stopped unexpectedly".to_owned()))
                .and_then(std::convert::identity);
            let _ = weak_view.update_in(cx, |view, window, cx| {
                view.apply_loaded(result, window, cx);
            });
        }));
    }

    pub(in crate::app) fn preferences(&self) -> AppPreferences {
        AppPreferences {
            view_mode: match self.state.view_mode() {
                CalendarViewMode::Day => CalendarViewModePreference::Day,
                CalendarViewMode::Week => CalendarViewModePreference::Week,
            },
            category_filter: match self.state.category_filter() {
                CategoryFilter::All => None,
                CategoryFilter::Only(id) => Some(id),
            },
            notifications_enabled: self.notifications_enabled,
            reduce_motion: self.reduce_motion,
            appearance: self.appearance.clone(),
        }
    }

    pub(in crate::app) fn persist_snapshot(
        &mut self,
        before: crate::store::PersistenceSnapshot,
        view_state: RollbackViewState,
        effect: HistoryEffect,
        #[cfg(test)] cx: &mut Context<'_, Self>,
        #[cfg(not(test))] cx: &Context<'_, Self>,
    ) {
        if !matches!(self.persistence_state, PersistenceState::Ready) {
            return;
        }
        self.persistence_state = PersistenceState::Writing;
        self.pending_write = Some(PendingWrite {
            rollback: before,
            view_state,
            effect,
        });
        // Seeded visual fixtures have no worker. Tests that install a worker
        // exercise the same asynchronous commit and rollback as the desktop.
        #[cfg(test)]
        if self.storage.is_none() {
            self.complete_persist_success();
            cx.notify();
            return;
        }
        let storage = self
            .storage
            .as_ref()
            .expect("ready timetable has a storage worker");
        let after = self.repository.snapshot().expect("in-memory snapshot");
        let reply = storage.replace(after);
        self.pending_write_task = Some(cx.spawn(async move |view, cx| {
            let result = reply.recv().await.unwrap_or_else(|_| {
                Err(StorageError::Io(
                    "storage worker stopped unexpectedly".to_owned(),
                ))
            });
            let _ = view.update(cx, |view, cx| view.finish_persist(result, cx));
        }));
    }

    fn complete_persist_success(&mut self) {
        if let Some(pending) = self.pending_write.take() {
            match pending.effect {
                HistoryEffect::None => {}
                HistoryEffect::Record(change) => self.history.record(change),
                HistoryEffect::Undo(change) => {
                    let _ = self.history.finish_undo(&change);
                }
                HistoryEffect::Redo(change) => {
                    let _ = self.history.finish_redo(&change);
                }
            }
        }
        self.persistence_state = PersistenceState::Ready;
        self.error = None;
    }

    fn finish_persist(
        &mut self,
        result: Result<SaveResult, StorageError>,
        cx: &mut Context<'_, Self>,
    ) {
        match result {
            Ok(saved) => {
                self.complete_persist_success();
                if let Some(error) = saved.backup_error {
                    self.error = Some(format!(
                        "Timetable saved, but the automatic backup failed: {error}. Cadence will retry on the next save."
                    ));
                }
            }
            Err(error) => {
                if let Some(pending) = self.pending_write.take()
                    && let Ok(repository) = InMemoryRepository::from_snapshot(&pending.rollback)
                {
                    self.settings = pending.rollback.settings.clone();
                    self.notifications_enabled = pending.rollback.preferences.notifications_enabled;
                    self.reminder_check_at = self.now;
                    self.delivered_reminders.clear();
                    self.reduce_motion = pending.rollback.preferences.reduce_motion;
                    self.appearance = pending.rollback.preferences.appearance.clone();
                    cx.set_reduce_motion(self.reduce_motion);
                    super::super::appearance::apply(&self.appearance, None, cx);
                    self.repository = repository;
                    self.restore_view_state(pending.view_state);
                }
                self.persistence_state = PersistenceState::Ready;
                self.error = Some(format!("Could not save changes: {error}"));
            }
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::component::Root;
    use gpui_kit::{AppContext as _, Entity, TestAppContext, VisualTestContext, px, size};
    use rusqlite::Connection;

    use super::{CadenceView, PersistenceState, StorageClient, StorageError, TimetableRepository};

    fn fixture(cx: &mut TestAppContext) -> (Entity<CadenceView>, VisualTestContext) {
        cx.update(gpui_kit::init);
        let mut captured = None;
        let window = cx.open_window(size(px(640.), px(480.)), |window, cx| {
            let view = cx.new(|cx| CadenceView::new(window, cx));
            captured = Some(view.clone());
            Root::new(view, window, cx)
        });
        (
            captured.unwrap(),
            VisualTestContext::from_window(window.into(), cx),
        )
    }

    #[gpui_kit::test]
    fn failed_worker_commit_restores_plan_and_keeps_undo_available(cx: &mut TestAppContext) {
        let directory = tempfile::tempdir().unwrap();
        let storage = StorageClient::spawn(directory.path().join("cadence.sqlite3"));
        let original = storage.load().recv_blocking().unwrap().unwrap();
        let (calendar, mut cx) = fixture(cx);
        calendar.update_in(&mut cx, |view, window, app| {
            view.storage = Some(storage.clone());
            view.apply_loaded(Ok(original.clone()), window, app);
            assert!(view.commit_plan(window, app, |repo| {
                repo.planning_mut().buffer_minutes = 15;
                Ok(())
            }));
            assert_eq!(view.persistence_state, PersistenceState::Writing);
            assert!(!view.history.can_undo());
        });
        // The worker serializes commands: a load is a barrier for the preceding save.
        let saved = storage.load().recv_blocking().unwrap().unwrap();
        assert_eq!(saved.planning.buffer_minutes, 15);
        cx.run_until_parked();
        let db = Connection::open(storage.path()).unwrap();
        db.execute_batch("CREATE TRIGGER reject_save BEFORE UPDATE ON planning_data BEGIN SELECT RAISE(ABORT, 'write refused'); END;").unwrap();
        calendar.update_in(&mut cx, |view, window, app| {
            view.undo(window, app);
            assert_eq!(view.persistence_state, PersistenceState::Writing);
            assert_eq!(view.repository.planning().buffer_minutes, 0);
        });
        assert_eq!(storage.load().recv_blocking().unwrap().unwrap(), saved);
        cx.run_until_parked();
        calendar.read_with(&cx, |view, _| {
            assert_eq!(view.persistence_state, PersistenceState::Ready);
            assert_eq!(view.repository.snapshot().unwrap(), saved);
            assert!(view.history.can_undo());
            assert!(!view.history.can_redo());
            assert!(view.error.as_deref().unwrap().contains("write refused"));
        });
        db.execute_batch("DROP TRIGGER reject_save").unwrap();
        calendar.update_in(&mut cx, CadenceView::undo);
        assert_eq!(storage.load().recv_blocking().unwrap().unwrap(), original);
        cx.run_until_parked();
        calendar.read_with(&cx, |view, _| {
            assert!(view.history.can_redo());
            assert!(!view.history.can_undo());
            assert!(view.error.is_none());
        });
    }

    #[gpui_kit::test]
    fn backup_warning_does_not_roll_back_a_saved_plan(cx: &mut TestAppContext) {
        let directory = tempfile::tempdir().unwrap();
        let storage = StorageClient::spawn(directory.path().join("cadence.sqlite3"));
        let blocker = directory.path().join("cadence.sqlite3.backups");
        std::fs::write(&blocker, "keep").unwrap();
        let original = storage.load().recv_blocking().unwrap().unwrap();
        let (calendar, mut cx) = fixture(cx);
        calendar.update_in(&mut cx, |view, window, app| {
            view.storage = Some(storage.clone());
            view.apply_loaded(Ok(original), window, app);
            assert!(view.commit_plan(window, app, |repo| {
                repo.planning_mut().buffer_minutes = 20;
                Ok(())
            }));
        });
        let saved = storage.load().recv_blocking().unwrap().unwrap();
        assert_eq!(saved.planning.buffer_minutes, 20);
        cx.run_until_parked();
        calendar.read_with(&cx, |view, _| {
            assert_eq!(view.repository.snapshot().unwrap(), saved);
            assert!(view.history.can_undo());
            assert!(
                view.error
                    .as_deref()
                    .unwrap()
                    .contains("automatic backup failed")
            );
        });
        assert_eq!(std::fs::read_to_string(blocker).unwrap(), "keep");
    }

    #[gpui_kit::test]
    fn recovery_never_offers_to_archive_a_busy_or_unresolved_profile(cx: &mut TestAppContext) {
        let (calendar, mut cx) = fixture(cx);
        for (error, can_archive) in [
            (StorageError::Corrupt("unreadable".into()), true),
            (StorageError::InUse, false),
            (StorageError::NoDataDirectory, false),
        ] {
            calendar.update_in(&mut cx, |view, window, app| {
                view.apply_loaded(Err(error), window, app);
            });
            cx.run_until_parked();
            cx.update(|window, app| window.draw(app).clear(app));
            assert!(cx.debug_bounds("storage-retry").is_some());
            assert_eq!(cx.debug_bounds("storage-fresh").is_some(), can_archive);
        }
    }
}
