mod hours;

use cadence_core::planning::availability::{Opening, Schedule};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Placement, Selectable as _, Sizable as _, StyledExt as _,
    WindowExt as _,
    button::{Button, ButtonVariants as _},
};
use gpui_kit::{
    Context, IntoElement, Render, Subscription, WeakEntity, Window, div, prelude::*, px,
};
use jiff::SignedDuration;

use super::{presentation::local_date_time, state::CadenceView};
use crate::domain::{ClockFormat, DateRange, format_time};

struct Finder {
    owner: WeakEntity<CadenceView>,
    range: DateRange,
    schedule: Schedule,
    period: String,
    clock: ClockFormat,
    duration: u16,
    buffer: u16,
    saved_buffer: u16,
    _schedule_subscription: Subscription,
}

impl CadenceView {
    pub(super) fn open_finder(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if !self.is_calendar_editable() {
            return;
        }
        let Some(range) = self.visible_surface_range(self.state.view_mode()) else {
            return;
        };
        let now = local_date_time(self.now, &self.settings);
        let schedule = match Schedule::read(&self.repository, range, now) {
            Ok(schedule) => schedule,
            Err(error) => {
                self.show_error(error.to_string(), window, cx);
                return;
            }
        };
        let clock = self.settings.clock_format();
        let end = range.end().yesterday().unwrap_or_else(|_| range.start());
        let period = format!(
            "{} – {}",
            range.start().strftime("%b %-d"),
            end.strftime("%b %-d")
        );
        let buffer = self.repository.planning().buffer_minutes;
        let owner = cx.entity();
        let panel = cx.new(|cx| Finder {
            owner: owner.downgrade(),
            range,
            schedule,
            period,
            clock,
            duration: 30,
            buffer,
            saved_buffer: buffer,
            _schedule_subscription: cx.observe(&owner, |finder: &mut Finder, owner, cx| {
                let view = owner.read(cx);
                let now = local_date_time(view.now, &view.settings);
                if let Ok(schedule) = Schedule::read(&view.repository, finder.range, now) {
                    finder.schedule = schedule;
                    finder.clock = view.settings.clock_format();
                    finder.saved_buffer = view.repository.planning().buffer_minutes;
                    cx.notify();
                }
            }),
        });
        window.open_sheet_at(Placement::Right, cx, move |sheet, _, _| {
            sheet
                .title("Find free time")
                .size(px(430.))
                .child(panel.clone())
        });
    }
}

impl Finder {
    fn save_buffer(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let buffer = self.buffer;
        let saved = self
            .owner
            .update(cx, |view, cx| {
                view.commit_plan(window, cx, |repo| {
                    repo.planning_mut().buffer_minutes = buffer;
                    Ok(())
                })
            })
            .unwrap_or(false);
        if saved {
            self.saved_buffer = buffer;
            cx.notify();
        }
    }

    fn choices(&self, buffer: bool, cx: &Context<'_, Self>) -> impl IntoElement + use<> {
        let (id, selected, choices) = if buffer {
            ("buffer", self.buffer, [0, 5, 10, 15, 20, 30, 60])
        } else {
            ("length", self.duration, [15, 30, 45, 60, 90, 120, 180])
        };
        div()
            .flex()
            .flex_wrap()
            .gap_1()
            .children(choices.map(|minutes| {
                let label = if minutes == 0 {
                    "Off".to_owned()
                } else {
                    format!("{minutes}m")
                };
                Button::new(format!("finder-{id}-{minutes}"))
                    .debug_selector(move || format!("finder-{id}-{minutes}"))
                    .ghost()
                    .small()
                    .compact()
                    .label(label)
                    .selected(selected == minutes)
                    .on_click(cx.listener(move |finder, _, _, cx| {
                        if buffer {
                            finder.buffer = minutes;
                        } else {
                            finder.duration = minutes;
                        }
                        cx.notify();
                    }))
            }))
    }

    fn slot(
        &self,
        slot: Opening,
        index: usize,
        cx: &Context<'_, Self>,
    ) -> impl IntoElement + use<> {
        let end = slot
            .start
            .checked_add(SignedDuration::from_mins(i64::from(self.duration)))
            .unwrap_or(slot.end);
        let proposed = format!(
            "{} – {}",
            format_time(slot.start, self.clock),
            format_time(end, self.clock)
        );
        let details = format!(
            "{} · Free until {}",
            slot.date.strftime("%a, %b %-d"),
            format_time(slot.end, self.clock)
        );
        div()
            .flex()
            .gap_2()
            .items_center()
            .py_2()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .v_flex()
                    .min_w_0()
                    .flex_1()
                    .child(div().text_sm().font_medium().child(proposed))
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(details),
                    ),
            )
            .child(
                Button::new(("book-opening", index))
                    .debug_selector(move || format!("book-opening-{index}"))
                    .outline()
                    .small()
                    .label("New event")
                    .on_click(cx.listener(move |finder, _, window, cx| {
                        window.close_sheet(cx);
                        finder
                            .owner
                            .update(cx, |view, cx| {
                                view.new_event_between(slot.date, slot.start, end, window, cx);
                            })
                            .ok();
                    })),
            )
    }
}

impl Render for Finder {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let results = self.schedule.find(self.duration, self.buffer);
        let count = results.openings.len();
        let summary = match count {
            0 => "No upcoming openings. Try a shorter event or a later date.".into(),
            1 => "1 opening".into(),
            count => format!("{count} openings"),
        };
        let muted = cx.theme().muted_foreground;
        let status = match results.short_breaks {
            0 if self.buffer == 0 => "No buffer between events.".into(),
            0 => "Existing breaks meet this buffer.".into(),
            1 => "1 existing break is shorter than this.".into(),
            count => format!("{count} existing breaks are shorter than this."),
        };
        div().v_flex().gap_2().pb_4()
            .child(div().flex().gap_2().items_center().justify_between()
                .child(div().text_sm().font_medium().child(self.period.clone()))
                .child(Button::new("finder-working-hours").debug_selector(|| "finder-working-hours".into())
                    .outline().small().label("Working hours")
                    .on_click(cx.listener(|finder, _, window, cx| hours::open(finder, window, cx)))))
            .child(div().text_xs().text_color(muted).child("Uses working hours and includes busy events in hidden categories. Each suggestion starts at the beginning of a free interval."))
            .child(div().mt_2().text_sm().font_semibold().child("Event length"))
            .child(self.choices(false,cx))
            .child(div().mt_2().text_sm().font_semibold().child("Buffer between events"))
            .child(self.choices(true,cx))
            .child(div().text_xs().text_color(muted).child(status))
            .child(div().text_xs().text_color(muted).child("Saving a buffer sets the default here and warns you in the editor. Existing events stay in place."))
            .child(Button::new("save-buffer").debug_selector(||"save-buffer".into()).outline().small()
                .disabled(self.buffer==self.saved_buffer)
                .label(if self.buffer==self.saved_buffer {"Current default"}else{"Save buffer as default"})
                .on_click(cx.listener(|finder,_,window,cx|finder.save_buffer(window,cx))))
            .child(div().mt_2().text_sm().font_semibold().child(summary))
            .children(results.openings.into_iter().enumerate().map(|(i,slot)|self.slot(slot,i,cx)))
    }
}
