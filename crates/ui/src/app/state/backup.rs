use std::path::Path;

use gpui_kit::component::{
    ActiveTheme as _, StyledExt as _, WindowExt as _, button::ButtonVariant,
    dialog::DialogButtonProps, notification::Notification,
};
use gpui_kit::{Context, PathPromptOptions, Window, div, prelude::*};

use crate::store::{RestoreResult, StorageError, ValidatedBackup};

use super::{CadenceView, CalendarHistory, PersistenceState};

#[derive(Clone, Copy, Default, Eq, PartialEq)]
pub(in crate::app) enum BackupOperation {
    #[default]
    Idle,
    Reading,
    Exporting,
    Restoring,
}

impl BackupOperation {
    pub(in crate::app) const fn status(self) -> Option<&'static str> {
        match self {
            Self::Idle => None,
            Self::Reading => Some("Opening backup…"),
            Self::Exporting => Some("Exporting backup…"),
            Self::Restoring => Some("Restoring backup…"),
        }
    }
}

impl CadenceView {
    pub(in crate::app) fn export_directory(&self) -> &Path {
        self.storage
            .as_ref()
            .and_then(|storage| storage.path().parent())
            .unwrap_or_else(|| Path::new("."))
    }

    pub(in crate::app) fn export_backup(&mut self, window: &Window, cx: &mut Context<'_, Self>) {
        if !self.is_interactive() || self.backup_operation != BackupOperation::Idle {
            return;
        }
        let Some(storage) = self.storage.clone() else {
            return;
        };
        let receiver = cx.prompt_for_new_path(self.export_directory(), Some("cadence-backup.json"));
        self.backup_operation = BackupOperation::Exporting;
        self.backup_task = Some(cx.spawn_in(window, async move |view, cx| {
            let selected = receiver.await.ok().and_then(Result::ok).flatten();
            let result = if let Some(path) = selected {
                Some(
                    storage
                        .export_to_path(path)
                        .recv()
                        .await
                        .unwrap_or_else(|_| Err(worker_stopped())),
                )
            } else {
                None
            };
            let _ = view.update_in(cx, |view, window, cx| {
                view.backup_operation = BackupOperation::Idle;
                match result {
                    Some(Ok(())) => {
                        window.push_notification(Notification::success("Backup exported"), cx);
                    }
                    Some(Err(error)) => view.backup_error("export", &error, window, cx),
                    None => {}
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(in crate::app) fn import_backup(&mut self, window: &Window, cx: &mut Context<'_, Self>) {
        if !self.is_interactive() || self.backup_operation != BackupOperation::Idle {
            return;
        }
        let Some(storage) = self.storage.clone() else {
            return;
        };
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Choose a Cadence JSON backup".into()),
        });
        self.backup_operation = BackupOperation::Reading;
        self.backup_task = Some(cx.spawn_in(window, async move |view, cx| {
            let selected = receiver
                .await
                .ok()
                .and_then(Result::ok)
                .flatten()
                .and_then(|paths| paths.into_iter().next());
            let result = if let Some(path) = selected {
                Some((
                    storage
                        .preview_backup(&path)
                        .recv()
                        .await
                        .unwrap_or_else(|_| Err(worker_stopped())),
                    path,
                ))
            } else {
                None
            };
            let _ = view.update_in(cx, |view, window, cx| {
                view.backup_operation = BackupOperation::Idle;
                match result {
                    Some((Ok(backup), path)) if view.is_interactive() => {
                        Self::confirm_restore(backup, &path, window, cx);
                    }
                    Some((Ok(_), _)) => window.push_notification(
                        Notification::info(
                            "A save is in progress. Open the backup again when it finishes.",
                        ),
                        cx,
                    ),
                    Some((Err(error), _)) => view.backup_error("open", &error, window, cx),
                    None => {}
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn confirm_restore(
        backup: ValidatedBackup,
        path: &Path,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let filename = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let owner = cx.entity().downgrade();
        window.open_alert_dialog(cx, move |alert, _, cx| {
            let owner = owner.clone();
            let backup = backup.clone();
            let data = backup.snapshot();
            alert.title("Restore this backup?")
                .description(div().v_flex().gap_3()
                    .child(div().font_medium().child(filename.clone()))
                    .child(div().text_sm().text_color(cx.theme().muted_foreground).child(format!(
                        "Exported {} · Cadence {}", backup.exported_at().strftime("%b %-d, %Y at %H:%M UTC"), backup.application_version()
                    )))
                    .child(div().p_3().rounded_md().bg(cx.theme().muted).text_sm().child(format!(
                        "{} events · {} routines · {} exceptions · {} categories", data.events.len(), data.recurrence_series.len(), data.recurrence_exceptions.len(), data.categories.len()
                    )))
                    .child("This replaces your current timetable, categories, and settings. Session undo history will be cleared.")
                    .child(div().text_sm().text_color(cx.theme().muted_foreground).child("Cadence will first save a backup of your current timetable in the data folder.")))
                .button_props(DialogButtonProps::default().ok_text("Restore backup").ok_variant(ButtonVariant::Danger).cancel_text("Keep current timetable").show_cancel(true))
                .on_ok(move |_, window, app| {
                    owner.update(app, |view, cx| view.start_restore(backup.clone(), window, cx)).unwrap_or(false)
                })
        });
    }

    fn start_restore(
        &mut self,
        backup: ValidatedBackup,
        window: &Window,
        cx: &mut Context<'_, Self>,
    ) -> bool {
        if !self.is_interactive() || self.backup_operation != BackupOperation::Idle {
            return false;
        }
        let Some(storage) = self.storage.clone() else {
            return false;
        };
        self.persistence_state = PersistenceState::Writing;
        self.backup_operation = BackupOperation::Restoring;
        self.error = None;
        self.backup_task = Some(cx.spawn_in(window, async move |view, cx| {
            let result = storage
                .restore_backup(backup)
                .recv()
                .await
                .unwrap_or_else(|_| Err(worker_stopped()));
            let _ = view.update_in(cx, |view, window, cx| {
                view.finish_restore(result, window, cx);
            });
        }));
        cx.notify();
        true
    }

    pub(in crate::app) fn finish_restore(
        &mut self,
        result: Result<RestoreResult, StorageError>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.backup_operation = BackupOperation::Idle;
        match result {
            Ok(restored) => {
                window.close_sheet(cx);
                self.day_plan_open = false;
                self.manipulation = None;
                self.manipulation_rollback = None;
                self.last_category = None;
                self.history = CalendarHistory::new();
                self.apply_loaded(Ok(restored.snapshot), window, cx);
                self.week_viewport_focus.focus(window, cx);
                window.push_notification(
                    Notification::success(
                        "Backup restored. Your previous timetable is saved in the data folder.",
                    ),
                    cx,
                );
            }
            Err(error) => {
                self.persistence_state = PersistenceState::Ready;
                self.backup_error("restore", &error, window, cx);
            }
        }
        cx.notify();
    }

    fn backup_error(
        &mut self,
        action: &str,
        error: &StorageError,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let message = format!("Could not {action} backup: {error}");
        self.error = Some(message.clone());
        window.push_notification(Notification::error(message), cx);
    }
}

fn worker_stopped() -> StorageError {
    StorageError::Io("storage worker stopped unexpectedly".to_owned())
}
