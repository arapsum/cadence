use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

use cadence_core::planning::ical::{CalendarImport, ImportStatus, export_to_path, review_import};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, StyledExt as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    checkbox::Checkbox,
    notification::Notification,
};
use gpui_kit::{Context, PathPromptOptions, Render, WeakEntity, Window, div, prelude::*, px};
use jiff::Timestamp;

use crate::store::{InMemoryRepository, PersistenceSnapshot, TimetableRepository as _};

use super::{presentation::local_timezone, state::CadenceView};

impl CadenceView {
    pub(in crate::app) fn import_ical(&self, window: &Window, cx: &Context<'_, Self>) {
        if !self.is_calendar_editable() {
            return;
        }
        let timezone = local_timezone(&self.settings);
        let picker = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Choose an iCalendar (.ics) file".into()),
        });
        let executor = cx.background_executor().clone();
        cx.spawn_in(window, async move |owner, cx| {
            let Ok(choice) = picker.await else {
                return;
            };
            let (path, result) = match choice {
                Ok(Some(paths)) => {
                    let Some(path) = paths.into_iter().next() else {
                        return;
                    };
                    let input = path.clone();
                    let result = executor
                        .spawn(async move { CalendarImport::read(&input, &timezone) })
                        .await;
                    (path, result)
                }
                Ok(None) => return,
                Err(error) => (PathBuf::new(), Err(error.to_string())),
            };
            let _ = owner.update_in(cx, |view, window, cx| match result {
                Ok(calendar) if view.is_calendar_editable() => {
                    view.preview_ical(calendar, &path, window, cx);
                }
                Ok(_) => view.show_error(
                    "Finish saving before opening an iCalendar file.",
                    window,
                    cx,
                ),
                Err(error) => view.show_error(
                    format!("Could not open the iCalendar file. {error}"),
                    window,
                    cx,
                ),
            });
        })
        .detach();
    }

    pub(in crate::app) fn export_ical(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if !self.is_interactive() {
            return;
        }
        let snapshot = match self.repository.snapshot() {
            Ok(snapshot) => snapshot,
            Err(error) => {
                self.show_error(format!("Could not read the timetable. {error}"), window, cx);
                return;
            }
        };
        let directory = self.storage_path.parent().unwrap_or_else(|| Path::new("."));
        let picker = cx.prompt_for_new_path(directory, Some("cadence.ics"));
        let executor = cx.background_executor().clone();
        cx.spawn_in(window, async move |owner, cx| {
            let Ok(choice) = picker.await else {
                return;
            };
            let result = match choice {
                Ok(Some(path)) => {
                    executor
                        .spawn(async move {
                            let path = with_calendar_extension(path);
                            export_to_path(&snapshot, &path, Timestamp::now())
                        })
                        .await
                }
                Ok(None) => return,
                Err(error) => Err(error.to_string()),
            };
            let _ = owner.update_in(cx, |view, window, cx| match result {
                Ok(()) => window.push_notification(Notification::success("Calendar exported"), cx),
                Err(error) => view.show_error(
                    format!("Could not export the iCalendar file. {error}"),
                    window,
                    cx,
                ),
            });
        })
        .detach();
    }

    fn preview_ical(
        &mut self,
        calendar: CalendarImport,
        path: &Path,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let snapshot = match self.repository.snapshot() {
            Ok(snapshot) => snapshot,
            Err(error) => {
                self.show_error(format!("Could not read the timetable. {error}"), window, cx);
                return;
            }
        };
        let all = (0..calendar.entries().len()).collect();
        let review = match review_import(&calendar, &snapshot, &all, Timestamp::now()) {
            Ok(review) => review,
            Err(error) => {
                self.show_error(error, window, cx);
                return;
            }
        };
        let owner = cx.entity().downgrade();
        let filename = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let preview = cx.new(|_| CalendarPreview {
            owner,
            filename,
            calendar,
            snapshot,
            included: review.included,
            statuses: review.statuses,
        });
        window.open_dialog(cx, move |dialog, _, _| {
            let preview = preview.clone();
            dialog
                .title("Import iCalendar")
                .w(px(560.0))
                .overlay_closable(false)
                .content(move |content, _, _| content.child(preview.clone()))
        });
    }
}

struct CalendarPreview {
    owner: WeakEntity<CadenceView>,
    filename: String,
    calendar: CalendarImport,
    snapshot: PersistenceSnapshot,
    included: BTreeSet<usize>,
    statuses: Vec<ImportStatus>,
}

impl CalendarPreview {
    fn toggle(
        &mut self,
        index: usize,
        checked: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let mut selected = self.included.clone();
        if checked {
            selected.insert(index);
        } else {
            selected.remove(&index);
        }
        match review_import(&self.calendar, &self.snapshot, &selected, Timestamp::now()) {
            Ok(review) => {
                self.statuses = review.statuses;
                self.included = review.included;
                cx.notify();
            }
            Err(error) => {
                window.push_notification(Notification::error(error), cx);
            }
        }
    }

    fn entry_row(&self, index: usize, cx: &Context<'_, Self>) -> impl IntoElement + use<> {
        let entry = &self.calendar.entries()[index];
        let status = &self.statuses[index];
        let reason = match status {
            ImportStatus::Ready => None,
            ImportStatus::Duplicate => {
                Some("Already in the timetable or selected for import.".to_owned())
            }
            ImportStatus::Conflict(reason) | ImportStatus::Unsupported(reason) => {
                Some(reason.clone())
            }
        };
        let muted = cx.theme().muted_foreground;
        let detail = |text: String| div().text_xs().text_color(muted).child(text);
        let checkbox = Checkbox::new(("ical-select-entry", index))
            .checked(self.included.contains(&index))
            .disabled(!matches!(status, ImportStatus::Ready))
            .accessibility_label(format!("Import {}", entry.title()))
            .on_click(cx.listener(move |preview, checked, window, cx| {
                preview.toggle(index, *checked, window, cx);
            }));
        div()
            .h_flex()
            .items_start()
            .gap_2()
            .p_2()
            .rounded_md()
            .bg(cx.theme().muted)
            .child(checkbox)
            .child(
                div()
                    .min_w_0()
                    .v_flex()
                    .gap_1()
                    .flex_1()
                    .child(
                        div()
                            .text_sm()
                            .font_medium()
                            .child(entry.title().to_owned()),
                    )
                    .children(entry.schedule_label().into_iter().chain(reason).map(detail)),
            )
    }

    fn commit(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        let source = match owner.read(cx).repository.snapshot() {
            Ok(source) => source,
            Err(error) => {
                window.push_notification(
                    Notification::error(format!("Could not read the timetable. {error}")),
                    cx,
                );
                return;
            }
        };
        let review = match review_import(&self.calendar, &source, &self.included, Timestamp::now())
        {
            Ok(review) => review,
            Err(error) => {
                window.push_notification(Notification::error(error), cx);
                return;
            }
        };
        if review.included != self.included {
            self.snapshot = source;
            self.statuses = review.statuses;
            self.included = review.included;
            window.push_notification(
                Notification::info("The timetable changed. Review the updated import selection."),
                cx,
            );
            cx.notify();
            return;
        }
        let count = review.included.len();
        if count == 0 {
            return;
        }
        let merged = review.into_snapshot();
        let committed = owner.update(cx, |view, cx| {
            view.commit_plan(window, cx, |repository| {
                *repository = InMemoryRepository::from_snapshot(&merged)
                    .map_err(|error| error.to_string())?;
                Ok(())
            })
        });
        if committed {
            window.close_dialog(cx);
            window.push_notification(
                Notification::success(format!(
                    "Added {count} calendar {}",
                    if count == 1 { "entry" } else { "entries" }
                )),
                cx,
            );
        } else if !owner.read(cx).is_calendar_editable() {
            window.push_notification(
                Notification::info("Finish saving before importing these entries."),
                cx,
            );
        }
    }
}

impl Render for CalendarPreview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = cx.theme();
        let duplicates = self
            .statuses
            .iter()
            .filter(|status| **status == ImportStatus::Duplicate)
            .count();
        let conflicts = self
            .statuses
            .iter()
            .filter(|status| matches!(status, ImportStatus::Conflict(_)))
            .count();
        let unsupported = self
            .statuses
            .iter()
            .filter(|status| matches!(status, ImportStatus::Unsupported(_)))
            .count();
        let count = self.included.len();
        let max_height = (window.viewport_size().height.as_f32() - 250.0).clamp(100.0, 410.0);
        let summary = if self.statuses.is_empty() {
            "This file contains no calendar events.".to_owned()
        } else {
            format!(
                "{count} to import · {duplicates} duplicates · {conflicts} overlaps · {unsupported} unsupported"
            )
        };
        let hint =
            "To choose a different event from this file, clear the overlapping selection first.";
        let cancel = Button::new("ical-import-cancel")
            .outline()
            .label("Cancel")
            .on_click(|_, window, cx| window.close_dialog(cx));
        let confirm = Button::new("ical-import-confirm")
            .primary()
            .label("Import selected")
            .disabled(count == 0)
            .on_click(cx.listener(|preview, _, window, cx| preview.commit(window, cx)));
        div()
            .v_flex()
            .gap_3()
            .pb_3()
            .child(
                div()
                    .text_sm()
                    .font_medium()
                    .truncate()
                    .child(self.filename.clone()),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(summary),
            )
            .when(conflicts > 0, |content| {
                content.child(
                    div()
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child(hint),
                )
            })
            .when(!self.statuses.is_empty(), |content| {
                content.child(
                    div()
                        .id("ical-preview-entries")
                        .max_h(px(max_height))
                        .overflow_y_scroll()
                        .v_flex()
                        .gap_1()
                        .children((0..self.statuses.len()).map(|index| self.entry_row(index, cx))),
                )
            })
            .child(
                div()
                    .h_flex()
                    .justify_end()
                    .gap_2()
                    .child(cancel)
                    .child(confirm),
            )
    }
}

fn with_calendar_extension(mut path: PathBuf) -> PathBuf {
    if path.extension().is_none() {
        path.set_extension("ics");
    }
    path
}
