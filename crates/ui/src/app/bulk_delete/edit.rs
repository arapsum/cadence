use gpui_kit::component::{
    ActiveTheme as _, StyledExt as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    date_picker::{DatePicker, DatePickerState},
    dialog::{DialogAction, DialogClose, DialogFooter},
    select::{Select, SelectItem, SelectState},
};
use gpui_kit::{App, Context, IntoElement, SharedString, Window, div, prelude::*, px};
use jiff::{Timestamp, civil::Date};

use crate::{
    domain::{Category, CategoryColor, CategoryId, OccurrenceId},
    store::TimetableRepository as _,
};

use super::super::{
    history::ChangeKind, presentation::local_timezone, state::CadenceView, style::category_dot,
};

#[derive(Clone)]
struct CategoryChoice {
    id: CategoryId,
    name: SharedString,
    color: CategoryColor,
}

impl From<Category> for CategoryChoice {
    fn from(category: Category) -> Self {
        let name = if category.is_visible() {
            category.name().to_owned()
        } else {
            format!("{} (hidden)", category.name())
        };
        Self {
            id: category.id(),
            name: name.into(),
            color: category.color_token(),
        }
    }
}

impl SelectItem for CategoryChoice {
    type Value = CategoryId;

    fn title(&self) -> SharedString {
        self.name.clone()
    }

    fn value(&self) -> &Self::Value {
        &self.id
    }

    fn render(&self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        div()
            .h_flex()
            .gap_2()
            .child(category_dot(Some(self.color), cx.theme()))
            .child(self.name.clone())
    }
}

#[derive(Clone, Copy)]
enum BulkEdit {
    Category(CategoryId),
    Copy(Date),
}

impl CadenceView {
    pub(in crate::app) fn open_bulk_category(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(selected) = self.selection_for_edit() else {
            return;
        };
        let options = match self.repository.categories() {
            Ok(categories) => categories
                .into_iter()
                .map(CategoryChoice::from)
                .collect::<Vec<_>>(),
            Err(error) => {
                self.show_error(error.to_string(), window, cx);
                return;
            }
        };
        let count = selected.len();
        let picker = cx.new(|cx| SelectState::new(options, None, window, cx).searchable(true));
        let owner = cx.entity().downgrade();
        window.open_dialog(cx, move |dialog, _, _| {
            let field = picker.clone();
            let picker = picker.clone();
            let owner = owner.clone();
            let selected = selected.clone();
            dialog
                .title("Change category")
                .w(px(380.0))
                .overlay_closable(false)
                .content(move |content, _, cx| {
                    content.child(
                        div()
                            .v_flex()
                            .gap_3()
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(format!(
                                        "Choose a category for {count} selected {}.",
                                        event_label(count)
                                    )),
                            )
                            .child(
                                Select::new(&field)
                                    .placeholder("Choose a category")
                                    .accessibility_label("Category for selected events"),
                            ),
                    )
                })
                .footer(bulk_footer("bulk-apply-category", "Apply category"))
                .on_ok(move |_, window, app| {
                    let category = picker.read(app).selected_value().copied();
                    owner
                        .update(app, |view, cx| {
                            let Some(category) = category else {
                                view.show_error("Choose a category first.", window, cx);
                                return false;
                            };
                            view.apply_bulk_edit(
                                &selected,
                                BulkEdit::Category(category),
                                window,
                                cx,
                            )
                        })
                        .unwrap_or(false)
                })
        });
    }

    pub(in crate::app) fn open_copy_schedule(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(selected) = self.selection_for_edit() else {
            return;
        };
        let first = selected.iter().try_fold(Date::MAX, |first, &id| {
            self.repository
                .occurrence(id)?
                .map(|occurrence| first.min(occurrence.date()))
                .ok_or_else(|| {
                    crate::domain::RepositoryError::InvalidEntity(
                        "One or more selected events are no longer available.".to_owned(),
                    )
                })
        });
        let first = match first {
            Ok(date) => date,
            Err(error) => {
                self.show_error(error.to_string(), window, cx);
                return;
            }
        };
        let count = selected.len();
        let destination = first.tomorrow().unwrap_or(first);
        let picker = cx.new(|cx| {
            let mut picker = DatePickerState::new(window, cx)
                .first_day_of_week(self.settings.week_starts_on().weekday())
                .time_zone(local_timezone(&self.settings))
                .date_format("%b %-d, %Y");
            picker.set_date(destination, window, cx);
            picker
        });
        let owner = cx.entity().downgrade();
        window.open_dialog(cx, move |dialog, _, _| {
            let field = picker.clone();
            let picker = picker.clone();
            let owner = owner.clone();
            let selected = selected.clone();
            dialog.title("Copy schedule")
                .w(px(400.0))
                .overlay_closable(false)
                .content(move |content, _, cx| {
                    content.child(div().v_flex().gap_3()
                        .child(div().text_sm().text_color(cx.theme().muted_foreground)
                            .child(format!("Copy {count} {} starting {}. Event times and the gaps between dates stay the same.", event_label(count), first.strftime("%b %-d, %Y"))))
                        .child(div().text_sm().child("New first date"))
                        .child(DatePicker::new(&field).accessibility_label("New first date")))
                })
                .footer(bulk_footer("bulk-confirm-copy", "Copy schedule"))
                .on_ok(move |_, window, app| {
                    let date = picker.read(app).date().start();
                    owner.update(app, |view, cx| {
                        let Some(date) = date else {
                            view.show_error("Choose the first date for the copies.", window, cx);
                            return false;
                        };
                        view.apply_bulk_edit(&selected, BulkEdit::Copy(date), window, cx)
                    }).unwrap_or(false)
                })
        });
    }

    fn selection_for_edit(&self) -> Option<Vec<OccurrenceId>> {
        if !self.is_interactive() || !self.is_bulk_selecting() {
            return None;
        }
        let selected = self.selected_occurrences();
        (!selected.is_empty()).then_some(selected)
    }

    fn apply_bulk_edit(
        &mut self,
        selected: &[OccurrenceId],
        edit: BulkEdit,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> bool {
        if !self.is_interactive() || selected.is_empty() {
            return false;
        }
        if self.selected_occurrences() != selected {
            self.show_error(
                "The selection changed. Close this dialog and select the events again.",
                window,
                cx,
            );
            return false;
        }
        let kind = match edit {
            BulkEdit::Category(_) => ChangeKind::ReclassifyMany,
            BulkEdit::Copy(_) => ChangeKind::CopySchedule,
        };
        let now = Timestamp::now();
        let saved = self.commit_calendar_change(kind, window, cx, |repo| {
            match edit {
                BulkEdit::Category(category) => {
                    repo.reclassify_occurrences(selected, category, now)
                }
                BulkEdit::Copy(date) => repo.copy_schedule(selected, date, now),
            }
            .map_err(|error| error.to_string())
        });
        if saved {
            self.cancel_event_selection(cx);
        }
        saved
    }
}

fn bulk_footer(id: &'static str, label: &'static str) -> DialogFooter {
    DialogFooter::new()
        .child(DialogClose::new().child(Button::new("bulk-edit-cancel").outline().label("Cancel")))
        .child(DialogAction::new().child(Button::new(id).primary().label(label)))
}

const fn event_label(count: usize) -> &'static str {
    if count == 1 { "event" } else { "events" }
}

#[cfg(test)]
mod tests;
