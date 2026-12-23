use std::cmp::Reverse;

use cadence_core::planning::DateSpan;
use gpui_kit::component::{
    ActiveTheme as _, IndexPath, Selectable as _, Sizable as _, StyledExt as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    date_picker::{DatePicker, DatePickerEvent, DatePickerState},
    dialog::{DialogAction, DialogButtonProps, DialogClose, DialogFooter},
    input::{Input, InputState, Textarea, TextareaState},
    select::{Select, SelectItem, SelectState},
    tooltip::Tooltip,
    window_paddings,
};
use gpui_kit::{
    AnyElement, App, ClickEvent, Context, Div, Entity, IntoElement, Render, Role, SharedString,
    StatefulInteractiveElement as _, Subscription, Window, div, prelude::*, px, relative,
};
use jiff::civil::Date;

use crate::{
    calendar::CategoryFilter,
    domain::{Category, CategoryColor, CategoryId, EventId, Settings},
    store::TimetableRepository as _,
};

use super::{
    presentation::local_timezone,
    state::CadenceView,
    style::{category_dot, category_palette, dialog_margin_top},
};

#[derive(Clone, Copy)]
struct SpanSegment<'a> {
    span: &'a DateSpan,
    start: usize,
    end: usize,
}

pub(super) struct SpanLayout<'a> {
    lanes: Vec<Vec<SpanSegment<'a>>>,
    pub(super) hidden: Vec<usize>,
}

impl<'a> SpanLayout<'a> {
    pub(super) fn for_view(view: &'a CadenceView, dates: &[Date], max_lanes: usize) -> Self {
        let bounds = dates.first().zip(dates.last());
        Self::new(
            view.repository.planning().spans.iter().filter(|span| {
                bounds.is_some_and(|(&first, &last)| span.start <= last && first < span.end)
                    && view.matches_record(span.category_id, &span.title, span.notes.as_deref())
            }),
            dates,
            max_lanes,
        )
    }

    fn new(spans: impl Iterator<Item = &'a DateSpan>, dates: &[Date], max_lanes: usize) -> Self {
        let mut segments = spans
            .filter_map(|span| {
                let start = dates.partition_point(|date| *date < span.start);
                let end = dates.partition_point(|date| *date < span.end);
                (start < end).then_some(SpanSegment { span, start, end })
            })
            .collect::<Vec<_>>();
        segments.sort_unstable_by_key(|segment| {
            (
                segment.span.start,
                Reverse(segment.span.end),
                segment.span.id,
            )
        });

        let mut lanes = Vec::<Vec<SpanSegment<'_>>>::new();
        let mut hidden = vec![0; dates.len()];
        for segment in segments {
            if let Some(lane) = lanes
                .iter_mut()
                .find(|lane| lane.last().is_some_and(|last| last.end <= segment.start))
            {
                lane.push(segment);
            } else if lanes.len() < max_lanes {
                lanes.push(vec![segment]);
            } else {
                for count in &mut hidden[segment.start..segment.end] {
                    *count += 1;
                }
            }
        }
        Self { lanes, hidden }
    }

    pub(super) fn height(&self, row_height: f32) -> f32 {
        f32::from(u8::try_from(self.lanes.len()).expect("visible all-day lanes fit in u8"))
            * row_height
    }

    pub(super) fn render_lanes(
        &self,
        view: &CadenceView,
        dates: &[Date],
        row_height: f32,
        cx: &Context<'_, CadenceView>,
    ) -> Div {
        div().v_flex().children(self.lanes.iter().map(|lane| {
            div()
                .relative()
                .h(px(row_height))
                .flex_shrink_0()
                .children(lane.iter().map(|segment| {
                    div()
                        .absolute()
                        .left(relative(column_fraction(segment.start, dates.len())))
                        .w(relative(column_fraction(
                            segment.end - segment.start,
                            dates.len(),
                        )))
                        .h_full()
                        .px(px(2.0))
                        .pb(px(2.0))
                        .child(span_button(
                            view,
                            segment.span,
                            dates[segment.start],
                            dates[segment.end - 1],
                            cx,
                        ))
                }))
        }))
    }
}

fn column_fraction(columns: usize, total: usize) -> f32 {
    let columns = u16::try_from(columns).expect("calendar columns fit in u16");
    let total = u16::try_from(total).expect("calendar columns fit in u16");
    f32::from(columns) / f32::from(total)
}

fn span_button(
    view: &CadenceView,
    span: &DateSpan,
    segment_start: Date,
    segment_last: Date,
    cx: &Context<'_, CadenceView>,
) -> AnyElement {
    let theme = cx.theme();
    let category = view.snapshot.as_ref().and_then(|snapshot| {
        snapshot
            .categories
            .iter()
            .find(|category| category.id() == span.category_id)
    });
    let palette = category_palette(
        category.map_or(CategoryColor::Blue, Category::color_token),
        theme,
    );
    let id = span.id;
    let free = view.repository.planning().free_spans.contains(&id);
    let label = describe_span(span, free);
    let extends_left = span.start < segment_start;
    let extends_right = segment_last.tomorrow().is_ok_and(|next| next < span.end);
    let selector = format!("all-day-span-{id}-{segment_start}");
    div()
        .id(selector.clone())
        .debug_selector(move || selector)
        .role(Role::Button)
        .aria_label(label.clone())
        .flex()
        .items_center()
        .gap_1()
        .w_full()
        .h_full()
        .min_w_0()
        .overflow_hidden()
        .px_1()
        .when(!extends_left, gpui_kit::Styled::rounded_l_sm)
        .when(!extends_right, gpui_kit::Styled::rounded_r_sm)
        .border_1()
        .border_color(palette.indicator)
        .bg(if free {
            theme.background
        } else {
            palette.surface
        })
        .text_color(palette.foreground)
        .text_xs()
        .font_medium()
        .line_height(px(12.0))
        .tooltip(move |window, cx| Tooltip::new(label.clone()).build(window, cx))
        .when(view.is_calendar_editable(), |this| {
            this.tab_index(0)
                .cursor_pointer()
                .hover(|this| this.border_color(theme.foreground))
                .focus(|this| this.border_color(theme.foreground))
                .on_click(cx.listener(move |view, event: &ClickEvent, window, cx| {
                    if event.standard_click() {
                        cx.stop_propagation();
                        view.edit_span(id, window, cx);
                    }
                }))
        })
        .child(div().min_w_0().truncate().child(span.title.clone()))
        .into_any_element()
}

fn describe_span(span: &DateSpan, free: bool) -> String {
    let start = span.start.strftime("%A, %B %-d, %Y");
    let last = span.end.yesterday().unwrap_or(span.start);
    let status = if free { "Free" } else { "Busy" };
    if span.start == last {
        format!("{}, all day on {start} · {status}", span.title)
    } else {
        format!(
            "{}, all day from {start} to {} · {status}",
            span.title,
            last.strftime("%A, %B %-d, %Y")
        )
    }
}

pub(super) fn render_more_spans(
    view: &CadenceView,
    date: Date,
    hidden: usize,
    cx: &Context<'_, CadenceView>,
) -> AnyElement {
    let theme = cx.theme();
    div()
        .id(format!("more-all-day-events-{date}"))
        .role(Role::Button)
        .aria_label(format!(
            "Show all-day events on {}",
            date.strftime("%A, %B %-d, %Y")
        ))
        .flex()
        .items_center()
        .h_full()
        .min_w_0()
        .px_1()
        .text_xs()
        .text_color(theme.muted_foreground)
        .when(view.is_calendar_editable(), |this| {
            this.tab_index(0)
                .cursor_pointer()
                .hover(|this| this.bg(theme.muted))
                .focus(|this| this.bg(theme.accent))
                .on_click(cx.listener(move |view, event: &ClickEvent, window, cx| {
                    if event.standard_click() {
                        cx.stop_propagation();
                        view.list_spans(date, window, cx);
                    }
                }))
        })
        .child(div().truncate().child(format!("+{hidden} more")))
        .into_any_element()
}

#[derive(Clone)]
struct SpanCategory {
    id: CategoryId,
    category: Category,
}

impl SelectItem for SpanCategory {
    type Value = CategoryId;

    fn title(&self) -> SharedString {
        self.category.name().into()
    }

    fn value(&self) -> &Self::Value {
        &self.id
    }

    fn render(&self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(category_dot(Some(self.category.color_token()), cx.theme()))
            .child(self.title())
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct SpanForm {
    title: String,
    start: Date,
    last_day: Date,
    category_id: Option<CategoryId>,
    notes: String,
    free: bool,
}

impl SpanForm {
    fn into_span(self, id: EventId) -> Result<DateSpan, &'static str> {
        let title = self.title.trim();
        if title.is_empty() {
            return Err("Enter a title.");
        }
        if self.last_day < self.start {
            return Err("Choose a last day on or after the first day.");
        }
        let end = self
            .last_day
            .tomorrow()
            .map_err(|_| "Choose an earlier last day.")?;
        let category_id = self.category_id.ok_or("Choose a category.")?;
        let notes = self.notes.trim();
        Ok(DateSpan {
            id,
            start: self.start,
            end,
            title: title.to_owned(),
            category_id,
            notes: (!notes.is_empty()).then(|| notes.to_owned()),
        })
    }
}

struct SpanEditor {
    initial: SpanForm,
    previous_start: Date,
    title: Entity<InputState>,
    notes: Entity<TextareaState>,
    start: Entity<DatePickerState>,
    last_day: Entity<DatePickerState>,
    category: Entity<SelectState<Vec<SpanCategory>>>,
    error: Option<&'static str>,
    free: bool,
    focus_title: bool,
    _date_subscription: Subscription,
}

impl SpanEditor {
    fn new(
        initial: SpanForm,
        categories: Vec<Category>,
        settings: &Settings,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let title = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("e.g. Winter break")
                .default_value(initial.title.clone())
        });
        let notes = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder("Optional notes")
                .default_value(initial.notes.clone())
        });
        let start = cx.new(|cx| date_state(initial.start, settings, window, cx));
        let last_day = cx.new(|cx| date_state(initial.last_day, settings, window, cx));
        let date_subscription = cx.subscribe_in(
            &start,
            window,
            |editor, _, _: &DatePickerEvent, window, cx| {
                let Some(start) = editor.start.read(cx).date().start() else {
                    return;
                };
                let previous_start = std::mem::replace(&mut editor.previous_start, start);
                let last_day = editor.last_day.read(cx).date().start();
                if last_day.is_none_or(|last_day| last_day == previous_start || last_day < start) {
                    editor
                        .last_day
                        .update(cx, |picker, cx| picker.set_date(start, window, cx));
                }
                editor.error = None;
                cx.notify();
            },
        );
        let category = cx.new(|cx| {
            let index = initial
                .category_id
                .and_then(|id| categories.iter().position(|category| category.id() == id))
                .map(IndexPath::new);
            let options = categories
                .into_iter()
                .map(|category| SpanCategory {
                    id: category.id(),
                    category,
                })
                .collect();
            SelectState::new(options, index, window, cx)
        });
        Self {
            previous_start: initial.start,
            free: initial.free,
            initial,
            title,
            notes,
            start,
            last_day,
            category,
            error: None,
            focus_title: true,
            _date_subscription: date_subscription,
        }
    }

    fn draft(&self, cx: &App) -> SpanForm {
        SpanForm {
            title: self.title.read(cx).value().to_string(),
            notes: self.notes.read(cx).value().to_string(),
            start: self
                .start
                .read(cx)
                .date()
                .start()
                .unwrap_or(self.initial.start),
            last_day: self
                .last_day
                .read(cx)
                .date()
                .start()
                .unwrap_or(self.initial.last_day),
            category_id: self.category.read(cx).selected_value().copied(),
            free: self.free,
        }
    }

    fn availability_field(&self, cx: &Context<'_, Self>) -> Div {
        field(
            "Availability",
            div()
                .flex()
                .gap_1()
                .children([("Busy", false), ("Free", true)].map(|(label, free)| {
                    Button::new(if free { "all-day-free" } else { "all-day-busy" })
                        .outline()
                        .small()
                        .selected(self.free == free)
                        .toggled(self.free == free)
                        .label(label)
                        .tooltip(if free {
                            "Keep free-time suggestions available"
                        } else {
                            "Block free-time suggestions on these dates"
                        })
                        .on_click(cx.listener(move |editor, _, _, cx| {
                            editor.free = free;
                            cx.notify();
                        }))
                })),
        )
    }
}

fn date_state(
    date: Date,
    settings: &Settings,
    window: &mut Window,
    cx: &mut Context<'_, DatePickerState>,
) -> DatePickerState {
    let mut state = DatePickerState::new(window, cx)
        .first_day_of_week(settings.week_starts_on().weekday())
        .time_zone(local_timezone(settings))
        .date_format("%b %-d, %Y");
    state.set_date(date, window, cx);
    state
}

fn field(label: &'static str, child: impl IntoElement) -> Div {
    div()
        .v_flex()
        .flex_1()
        .min_w_0()
        .gap_1()
        .child(div().text_sm().child(label))
        .child(child)
}

impl Render for SpanEditor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        if self.focus_title {
            self.focus_title = false;
            let title = self.title.clone();
            window.defer(cx, move |window, cx| {
                title.update(cx, |title, cx| title.focus(window, cx));
            });
        }

        div()
            .id("all-day-event-form")
            .debug_selector(|| "all-day-event-form".into())
            .v_flex()
            .gap_3()
            .max_h(px(
                (window.viewport_size().height.as_f32() - 160.0).max(180.0)
            ))
            .overflow_y_scroll()
            .child(field(
                "Title",
                Input::new(&self.title)
                    .id("all-day-event-title")
                    .aria_label("All-day event title"),
            ))
            .child(
                div()
                    .flex()
                    .gap_3()
                    .child(field(
                        "First day",
                        DatePicker::new(&self.start)
                            .placeholder("First day")
                            .accessibility_label("First day"),
                    ))
                    .child(field(
                        "Last day",
                        div()
                            .id("all-day-last-day")
                            .debug_selector(|| "all-day-last-day".into())
                            .child(
                                DatePicker::new(&self.last_day)
                                    .placeholder("Last day")
                                    .accessibility_label("Last day"),
                            ),
                    )),
            )
            .child(field(
                "Category",
                Select::new(&self.category).placeholder("Choose a category"),
            ))
            .child(self.availability_field(cx))
            .child(field(
                "Notes",
                Textarea::new(&self.notes)
                    .h(px(70.0))
                    .aria_label("All-day event notes"),
            ))
            .when_some(self.error, |this, error| {
                this.child(div().text_sm().text_color(cx.theme().danger).child(error))
            })
    }
}

impl CadenceView {
    pub(in crate::app) fn open_span_editor(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let date = self.state.selected_date();
        self.open_span_form(
            None,
            SpanForm {
                title: String::new(),
                start: date,
                last_day: date,
                category_id: None,
                notes: String::new(),
                free: false,
            },
            window,
            cx,
        );
    }

    pub(in crate::app) fn edit_span(
        &mut self,
        id: EventId,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if !self.is_calendar_editable() {
            return;
        }
        let Some(span) = self
            .repository
            .planning()
            .spans
            .iter()
            .find(|span| span.id == id)
        else {
            self.show_error("That all-day event is no longer available.", window, cx);
            return;
        };
        let initial = SpanForm {
            title: span.title.clone(),
            start: span.start,
            last_day: span.end.yesterday().unwrap_or(span.start),
            category_id: Some(span.category_id),
            notes: span.notes.clone().unwrap_or_default(),
            free: self.repository.planning().free_spans.contains(&id),
        };
        self.open_span_form(Some(id), initial, window, cx);
    }

    fn open_span_form(
        &mut self,
        id: Option<EventId>,
        mut initial: SpanForm,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if !self.is_calendar_editable() {
            return;
        }
        let categories = match self.repository.categories() {
            Ok(categories) => categories,
            Err(error) => {
                self.show_error(error.to_string(), window, cx);
                return;
            }
        };
        let selected_category = match self.state.category_filter() {
            CategoryFilter::All => self.last_category,
            CategoryFilter::Only(category) => Some(category),
        };
        initial.category_id = initial
            .category_id
            .or(selected_category)
            .filter(|id| categories.iter().any(|category| category.id() == *id))
            .or_else(|| categories.first().map(Category::id));
        let editor = cx.new(|cx| SpanEditor::new(initial, categories, &self.settings, window, cx));
        let owner = cx.entity().downgrade();
        let dialog_title = if id.is_some() {
            "Edit all-day event"
        } else {
            "New all-day event"
        };

        window.open_dialog(cx, move |dialog, window, _| {
            let form = editor.clone();
            let save_form = editor.clone();
            let cancel_form = editor.clone();
            let save_owner = owner.clone();
            let delete_owner = owner.clone();
            let padding = window_paddings(window);
            let height = window.viewport_size().height - padding.top - padding.bottom;
            dialog
                .title(dialog_title)
                .w(px(460.0))
                .margin_top(dialog_margin_top(height, px(400.0)))
                .overlay_closable(false)
                .content(move |content, _, _| content.child(form.clone()))
                .footer(
                    DialogFooter::new()
                        .when_some(id, |footer, id| {
                            footer.child(
                                Button::new("all-day-event-delete")
                                    .danger()
                                    .label("Delete")
                                    .on_click(move |_, window, app| {
                                        delete_owner
                                            .update(app, |_, cx| {
                                                Self::confirm_span_delete(id, window, cx);
                                            })
                                            .ok();
                                    }),
                            )
                        })
                        .child(
                            DialogClose::new().child(
                                Button::new("all-day-event-cancel")
                                    .outline()
                                    .label("Cancel"),
                            ),
                        )
                        .child(
                            DialogAction::new()
                                .child(Button::new("all-day-event-save").primary().label("Save")),
                        ),
                )
                .on_ok(move |_, window, app| {
                    save_owner
                        .update(app, |view, cx| view.save_span(id, &save_form, window, cx))
                        .unwrap_or(false)
                })
                .on_cancel(move |_, window, app| {
                    let editor = cancel_form.read(app);
                    if editor.draft(app) == editor.initial {
                        return true;
                    }
                    confirm_span_discard(window, app);
                    false
                })
        });
    }

    fn save_span(
        &mut self,
        id: Option<EventId>,
        editor: &Entity<SpanEditor>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> bool {
        let draft = editor.read(cx).draft(cx);
        let free = draft.free;
        let span = match draft.into_span(id.unwrap_or_default()) {
            Ok(span) => span,
            Err(error) => {
                editor.update(cx, |editor, cx| {
                    editor.error = Some(error);
                    cx.notify();
                });
                return false;
            }
        };
        let category = span.category_id;
        let span_id = span.id;
        let saved = self.commit_plan(window, cx, move |repository| {
            let planning = repository.planning_mut();
            let spans = &mut planning.spans;
            if let Some(id) = id {
                let current = spans
                    .iter_mut()
                    .find(|span| span.id == id)
                    .ok_or_else(|| "That all-day event is no longer available.".to_owned())?;
                *current = span;
            } else {
                spans.push(span);
            }
            if free {
                planning.free_spans.insert(span_id);
            } else {
                planning.free_spans.remove(&span_id);
            }
            Ok(())
        });
        if saved {
            self.last_category = Some(category);
        }
        saved
    }

    fn confirm_span_delete(id: EventId, window: &mut Window, cx: &mut Context<'_, Self>) {
        let owner = cx.entity().downgrade();
        window.open_alert_dialog(cx, move |alert, _, _| {
            let owner = owner.clone();
            alert
                .title("Delete all-day event?")
                .description("This event will be removed from every day it covers.")
                .button_props(
                    DialogButtonProps::default()
                        .ok_text("Delete")
                        .cancel_text("Cancel")
                        .show_cancel(true),
                )
                .on_ok(move |_, window, app| {
                    owner
                        .update(app, |view, cx| {
                            let deleted = view.commit_plan(window, cx, |repository| {
                                let planning = repository.planning_mut();
                                let spans = &mut planning.spans;
                                let index =
                                    spans.iter().position(|span| span.id == id).ok_or_else(
                                        || "That all-day event is no longer available.".to_owned(),
                                    )?;
                                spans.remove(index);
                                planning.free_spans.remove(&id);
                                Ok(())
                            });
                            if deleted {
                                window.close_all_dialogs(cx);
                            }
                            deleted
                        })
                        .unwrap_or(false)
                })
        });
    }

    fn list_spans(&self, date: Date, window: &mut Window, cx: &mut Context<'_, Self>) {
        let planning = self.repository.planning();
        let mut spans = planning
            .spans
            .iter()
            .filter(|span| {
                span.contains(date)
                    && self.matches_record(span.category_id, &span.title, span.notes.as_deref())
            })
            .map(|span| (span.clone(), planning.free_spans.contains(&span.id)))
            .collect::<Vec<_>>();
        spans.sort_unstable_by_key(|(span, _)| (span.start, Reverse(span.end), span.id));
        let owner = cx.entity().downgrade();
        window.open_dialog(cx, move |dialog, _, _| {
            let spans = spans.clone();
            let owner = owner.clone();
            dialog
                .title(format!("All-day events on {}", date.strftime("%B %-d")))
                .w(px(420.0))
                .content(move |content, dialog_window, _| {
                    content.child(
                        div()
                            .id("all-day-event-list")
                            .v_flex()
                            .gap_1()
                            .max_h(px(
                                (dialog_window.viewport_size().height.as_f32() - 180.0).max(120.0)
                            ))
                            .overflow_y_scroll()
                            .children(spans.iter().map(|(span, free)| {
                                let owner = owner.clone();
                                let id = span.id;
                                Button::new(format!("list-all-day-event-{id}"))
                                    .ghost()
                                    .w_full()
                                    .label(span.title.clone())
                                    .tooltip(describe_span(span, *free))
                                    .on_click(move |_, window, app| {
                                        window.close_dialog(app);
                                        owner
                                            .update(app, |view, cx| view.edit_span(id, window, cx))
                                            .ok();
                                    })
                            })),
                    )
                })
        });
    }
}

fn confirm_span_discard(window: &mut Window, cx: &mut App) {
    window.open_alert_dialog(cx, |alert, _, _| {
        alert
            .title("Discard changes?")
            .description("Your unsaved all-day event changes will be lost.")
            .button_props(
                DialogButtonProps::default()
                    .ok_text("Discard")
                    .cancel_text("Keep editing")
                    .show_cancel(true),
            )
            .on_ok(|_, window, app| {
                window.close_all_dialogs(app);
                true
            })
    });
}

#[cfg(test)]
mod tests {
    use super::{CadenceView, SpanForm, SpanLayout};
    use cadence_core::planning::DateSpan;
    use gpui_kit::test::TestWindowExt;
    use gpui_kit::{
        AppContext as _, Modifiers, TestAppContext, VisualTestContext, component::Root, px, size,
    };
    use jiff::civil::{Date, date};

    use crate::{
        app::{actions, workspace::WorkspaceMode},
        domain::{CategoryId, EventId},
    };

    fn span(start: Date, end: Date) -> DateSpan {
        DateSpan {
            id: EventId::default(),
            title: "Conference".into(),
            start,
            end,
            category_id: CategoryId::default(),
            notes: None,
        }
    }

    #[test]
    fn editor_treats_the_last_day_as_included_and_preserves_user_text() {
        let day = date(2026, 12, 31);
        let original = span(day, date(2027, 1, 1));
        let form = SpanForm {
            title: "  Conference  ".into(),
            start: day,
            last_day: day,
            category_id: Some(original.category_id),
            notes: "  Venue  ".into(),
            free: false,
        };

        let saved = form.clone().into_span(original.id).unwrap();
        assert_eq!(saved.start, day);
        assert_eq!(saved.end, date(2027, 1, 1));
        assert_eq!(saved.title, "Conference");
        assert_eq!(saved.notes.as_deref(), Some("Venue"));
        assert_eq!(
            SpanForm {
                last_day: date(2026, 12, 30),
                ..form
            }
            .into_span(original.id),
            Err("Choose a last day on or after the first day."),
        );
    }

    #[test]
    fn clipped_spans_keep_exclusive_ends_and_reuse_adjacent_lanes() {
        let dates = [
            date(2026, 12, 28),
            date(2026, 12, 29),
            date(2026, 12, 30),
            date(2026, 12, 31),
            date(2027, 1, 1),
        ];
        let older = span(date(2026, 12, 25), dates[2]);
        let adjacent = span(dates[2], date(2027, 1, 3));
        let overlaps = span(dates[1], dates[3]);
        let outside = span(date(2027, 1, 2), date(2027, 1, 3));
        let layout = SpanLayout::new(
            [&overlaps, &adjacent, &older, &outside].into_iter(),
            &dates,
            1,
        );
        assert_eq!(layout.lanes.len(), 1);
        assert_eq!((layout.lanes[0][0].start, layout.lanes[0][0].end), (0, 2));
        assert_eq!((layout.lanes[0][1].start, layout.lanes[0][1].end), (2, 5));
        assert_eq!(layout.hidden, [0, 1, 1, 0, 0]);
    }

    #[gpui_kit::test]
    fn all_day_event_can_cross_weeks_and_be_deleted_and_restored(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        cx.update(actions::bind);
        let first = date(2026, 12, 26);
        let last = date(2026, 12, 29);
        let mut captured = None;
        let window = cx.open_window(size(px(1200.), px(800.)), |window, cx| {
            let calendar = cx.new(|cx| CadenceView::new(window, cx));
            captured = Some(calendar.clone());
            Root::new(calendar, window, cx)
        });
        let calendar = captured.unwrap();
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        calendar.update_in(&mut cx, |view, window, cx| {
            view.go_to_date(first, cx);
            view.switch_workspace(WorkspaceMode::Month, window, cx);
            view.open_span_editor(window, cx);
        });
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(1));
        cx.run_until_parked();
        cx.update(|window, app| {
            window.render_frame(app);
            window.click("all-day-event-title", app);
            window.input("Winter break", app);
        });
        let last_picker = cx.debug_bounds("all-day-last-day").unwrap();
        cx.simulate_click(last_picker.center(), Modifiers::none());
        cx.update(|window, app| {
            window.render_frame(app);
            window.click(format!("calendar-{last}-0-4"), app);
        });
        cx.run_until_parked();
        cx.update(|window, app| {
            window.click("all-day-free", app);
            window.click("all-day-event-save", app);
        });
        let saved = calendar.read_with(&cx, |view, _| {
            let [saved] = view.repository.planning().spans.as_slice() else {
                panic!("the all-day editor should save one event");
            };
            assert_eq!(saved.title, "Winter break");
            assert_eq!((saved.start, saved.end), (first, last.tomorrow().unwrap()));
            assert!(view.repository.planning().free_spans.contains(&saved.id));
            saved.clone()
        });

        let first_segment = format!("all-day-span-{}-{first}", saved.id).leak();
        let second_segment =
            format!("all-day-span-{}-{}", saved.id, first.tomorrow().unwrap()).leak();
        cx.update(TestWindowExt::render_frame);
        assert!(cx.debug_bounds(first_segment).is_some());
        let continuation = cx.debug_bounds(second_segment).unwrap();
        cx.simulate_click(continuation.center(), Modifiers::none());
        cx.update(|window, app| {
            window.render_frame(app);
            window.click("all-day-event-delete", app);
            assert_eq!(window.find("ok").label(), Some("Delete"));
            window.click("ok", app);
        });
        calendar.read_with(&cx, |view, _| {
            assert_eq!(view.repository.planning().spans, []);
            assert_eq!(
                view.repository.planning().free_spans,
                std::collections::BTreeSet::new()
            );
        });
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(1));
        cx.run_until_parked();
        cx.update(TestWindowExt::render_frame);
        assert!(cx.debug_bounds(first_segment).is_none());
        cx.update(|window, app| window.click("undo", app));
        calendar.read_with(&cx, |view, _| {
            assert!(view.repository.planning().free_spans.contains(&saved.id));
            assert_eq!(view.repository.planning().spans, [saved]);
        });
        cx.update(TestWindowExt::render_frame);
        assert!(cx.debug_bounds(first_segment).is_some());
        assert!(cx.debug_bounds(second_segment).is_some());
    }
}
