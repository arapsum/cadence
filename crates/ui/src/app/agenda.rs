use std::collections::BTreeMap;

use gpui_kit::component::{
    ActiveTheme as _, IconName, Placement, StyledExt as _, WindowExt as _,
    input::{Input, InputEvent, InputState},
};
use gpui_kit::{
    App, Context, Entity, IntoElement, Render, Role, Subscription, WeakEntity, Window, div,
    prelude::*, px,
};
use jiff::civil::Date;

use crate::domain::{
    Category, CategoryColor, CategoryId, ClockFormat, EventOccurrence, OccurrenceId, format_time,
    minutes_since_midnight,
};

use super::{state::CadenceView, style::category_dot};

struct Agenda {
    owner: WeakEntity<CadenceView>,
    search: Entity<InputState>,
    _subscription: Subscription,
    range: String,
    entries: Vec<Entry>,
    categories: Vec<Category>,
}

struct Entry {
    id: OccurrenceId,
    date: Date,
    category: CategoryId,
    color: CategoryColor,
    title: String,
    details: String,
    minutes: u32,
    searchable: String,
}

impl Entry {
    fn new(event: &EventOccurrence, category: &Category, clock: ClockFormat) -> Self {
        let date = event.date();
        let details = format!(
            "{} · {} – {}",
            date.strftime("%a, %b %-d"),
            format_time(event.start_time(), clock),
            format_time(event.end_time(), clock)
        );
        let searchable = format!(
            "{} {} {} {date} {} {details}",
            event.title(),
            event.notes().unwrap_or_default(),
            category.name(),
            date.strftime("%A %B %-d %Y")
        )
        .to_lowercase();
        Self {
            id: event.id(),
            date,
            category: category.id(),
            color: category.color_token(),
            title: event.title().to_owned(),
            details,
            minutes: u32::from(
                minutes_since_midnight(event.end_time())
                    - minutes_since_midnight(event.start_time()),
            ),
            searchable,
        }
    }

    fn matches(&self, query: &str) -> bool {
        query
            .split_whitespace()
            .all(|word| self.searchable.contains(word))
    }
}

impl CadenceView {
    pub(super) fn open_agenda(&self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if !self.is_calendar_editable() {
            return;
        }
        let mode = self.state.view_mode();
        let (Some(snapshot), Some(range)) = (&self.snapshot, self.visible_surface_range(mode))
        else {
            return;
        };
        let last = range.end().yesterday().unwrap_or_else(|_| range.start());
        let label = if range.start() == last {
            last.strftime("%A, %B %-d, %Y").to_string()
        } else {
            format!(
                "{} – {}",
                range.start().strftime("%b %-d, %Y"),
                last.strftime("%b %-d, %Y")
            )
        };
        let categories = snapshot.categories.clone();
        let entries = self
            .visible_surface_events(mode)
            .iter()
            .filter_map(|event| {
                let category = categories
                    .iter()
                    .find(|category| category.id() == event.category_id())?;
                Some(Entry::new(event, category, self.settings.clock_format()))
            })
            .collect();
        let owner = cx.entity().downgrade();
        let search = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Search title, notes, category or date")
        });
        let agenda = cx.new(|cx| {
            let subscription = cx.subscribe_in(
                &search,
                window,
                |agenda: &mut Agenda, _, event: &InputEvent, window, cx| match event {
                    InputEvent::Change => cx.notify(),
                    InputEvent::PressEnter { .. } => {
                        let query = agenda.search.read(cx).value().to_lowercase();
                        if let Some(entry) =
                            agenda.entries.iter().find(|entry| entry.matches(&query))
                        {
                            agenda.inspect(entry.id, entry.date, window, cx);
                        }
                    }
                    _ => {}
                },
            );
            Agenda {
                owner,
                search: search.clone(),
                _subscription: subscription,
                range: label,
                entries,
                categories,
            }
        });
        window.open_sheet_at(Placement::Right, cx, move |sheet, _, _| {
            sheet.title("Agenda").size(px(432.0)).child(agenda.clone())
        });
        search.update(cx, |input, cx| input.focus(window, cx));
    }
}

impl Agenda {
    fn inspect(&self, id: OccurrenceId, date: Date, window: &mut Window, cx: &mut App) {
        window.close_sheet(cx);
        self.owner
            .update(cx, |view, cx| view.inspect_event(id, date, window, cx))
            .ok();
    }

    fn row(entry: &Entry, cx: &Context<'_, Self>) -> impl IntoElement {
        let id = entry.id;
        let date = entry.date;
        div()
            .id(format!("agenda-{id:?}"))
            .debug_selector(|| "agenda-event".into())
            .role(Role::Button)
            .aria_label(format!("{}, {}", entry.title, entry.details))
            .tab_index(0)
            .flex()
            .items_center()
            .gap_3()
            .py_2()
            .px_2()
            .rounded_md()
            .cursor_pointer()
            .hover(|this| this.bg(cx.theme().muted))
            .focus(|this| this.bg(cx.theme().secondary))
            .child(category_dot(Some(entry.color), cx.theme()))
            .child(
                div()
                    .v_flex()
                    .min_w_0()
                    .child(
                        div()
                            .text_sm()
                            .font_medium()
                            .truncate()
                            .child(entry.title.clone()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(entry.details.clone()),
                    ),
            )
            .on_click(cx.listener(move |this, _, window, cx| this.inspect(id, date, window, cx)))
    }
}

impl Render for Agenda {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let query = self.search.read(cx).value().to_lowercase();
        let matches: Vec<_> = self
            .entries
            .iter()
            .filter(|entry| entry.matches(&query))
            .collect();
        let mut totals = BTreeMap::<CategoryId, u32>::new();
        for entry in &matches {
            *totals.entry(entry.category).or_default() += entry.minutes;
        }
        let noun = if matches.len() == 1 {
            "event"
        } else {
            "events"
        };
        let count = format!(
            "{} {noun} · {}",
            matches.len(),
            duration(totals.values().sum())
        );
        let muted = cx.theme().muted_foreground;
        div()
            .id("agenda")
            .v_flex()
            .gap_3()
            .pb_4()
            .child(div().text_sm().text_color(muted).child(self.range.clone()))
            .child(
                Input::new(&self.search)
                    .prefix(IconName::Search)
                    .cleanable(true),
            )
            .when(matches.is_empty(), |this| {
                this.child(
                    div()
                        .debug_selector(|| "agenda-empty".into())
                        .py_4()
                        .text_sm()
                        .text_color(muted)
                        .child(if self.entries.is_empty() {
                            "No events in this date range."
                        } else {
                            "No matches. Try another word or date."
                        }),
                )
            })
            .when(!matches.is_empty(), |this| {
                this.child(
                    div()
                        .debug_selector(|| "agenda-totals".into())
                        .v_flex()
                        .gap_1()
                        .pb_3()
                        .border_b_1()
                        .border_color(cx.theme().border)
                        .child(div().text_sm().font_semibold().child(count))
                        .children(self.categories.iter().filter_map(|category| {
                            let minutes = totals.get(&category.id())?;
                            Some(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .text_xs()
                                    .text_color(muted)
                                    .child(category_dot(Some(category.color_token()), cx.theme()))
                                    .child(
                                        div()
                                            .min_w_0()
                                            .truncate()
                                            .child(category.name().to_owned()),
                                    )
                                    .child(div().ml_auto().child(duration(*minutes))),
                            )
                        })),
                )
                .child(
                    div()
                        .v_flex()
                        .children(matches.into_iter().map(|entry| Self::row(entry, cx))),
                )
            })
    }
}

fn duration(minutes: u32) -> String {
    match (minutes / 60, minutes % 60) {
        (0, m) => format!("{m}m"),
        (h, 0) => format!("{h}h"),
        (h, m) => format!("{h}h {m:02}m"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        domain::{Event, EventDraft, EventId},
        store::default_categories,
    };
    use jiff::{
        Timestamp,
        civil::{date, time},
    };

    #[test]
    fn agenda_matches_words_in_notes_category_and_displayed_date() {
        let category = &default_categories()[0];
        let event = Event::new(
            EventId::new(),
            EventDraft::new(
                "Studio work",
                date(2028, 2, 29),
                time(8, 5, 0, 0),
                time(9, 10, 0, 0),
                category.id(),
                Some("Review drawings".to_owned()),
            ),
            Timestamp::from_second(0).unwrap(),
        )
        .unwrap();
        let entry = Entry::new(
            &EventOccurrence::standalone(&event),
            category,
            ClockFormat::TwentyFourHour,
        );
        assert!(entry.matches("studio drawings 2028-02-29"));
        assert!(entry.matches("february routine 08:05"));
        assert!(!entry.matches("studio 2028-02-28"));
        assert_eq!(duration(entry.minutes), "1h 05m");
        assert_eq!(duration(125 * 60), "125h");
    }
}
