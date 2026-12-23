use cadence_core::planning::availability::{DayHours, WorkingHours};
use gpui_kit::component::{
    ActiveTheme as _, IndexPath, Sizable as _, StyledExt as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    dialog::{DialogAction, DialogClose, DialogFooter},
    select::{Select, SelectItem, SelectState},
    window_paddings,
};
use gpui_kit::{
    App, Context, Div, Entity, IntoElement, Render, Role, SharedString, Subscription, Window, div,
    prelude::*, px,
};
use jiff::civil::{Time, Weekday};

use crate::{
    domain::{Settings, format_time},
    editor::time_options,
};

use super::Finder;
use crate::app::style::dialog_margin_top;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum HoursMode {
    Calendar,
    Custom,
    Off,
}

impl HoursMode {
    const ALL: [Self; 3] = [Self::Calendar, Self::Custom, Self::Off];

    const fn index(self) -> usize {
        match self {
            Self::Calendar => 0,
            Self::Custom => 1,
            Self::Off => 2,
        }
    }
}

impl SelectItem for HoursMode {
    type Value = Self;

    fn title(&self) -> SharedString {
        match self {
            Self::Calendar => "Calendar hours",
            Self::Custom => "Custom hours",
            Self::Off => "Day off",
        }
        .into()
    }

    fn value(&self) -> &Self::Value {
        self
    }
}

#[derive(Clone)]
struct ClockOption {
    time: Time,
    label: SharedString,
}

impl SelectItem for ClockOption {
    type Value = Time;

    fn title(&self) -> SharedString {
        self.label.clone()
    }

    fn value(&self) -> &Self::Value {
        &self.time
    }
}

struct DayControls {
    day: Weekday,
    mode: Entity<SelectState<Vec<HoursMode>>>,
    start: Entity<SelectState<Vec<ClockOption>>>,
    end: Entity<SelectState<Vec<ClockOption>>>,
}

impl DayControls {
    fn new(
        day: Weekday,
        hours: DayHours,
        settings: &Settings,
        window: &mut Window,
        cx: &mut Context<'_, HoursEditor>,
    ) -> Self {
        let defaults = (settings.day_start(), settings.day_end());
        let (kind, (start, end)) = match hours {
            DayHours::Calendar => (HoursMode::Calendar, defaults),
            DayHours::Off => (HoursMode::Off, defaults),
            DayHours::Custom { start, end } => (HoursMode::Custom, (start, end)),
        };
        let mode = cx.new(|cx| {
            SelectState::new(
                HoursMode::ALL.to_vec(),
                Some(IndexPath::new(kind.index())),
                window,
                cx,
            )
        });
        let choices = time_options(
            settings.snap_interval().minutes(),
            Time::MIN,
            &[defaults.0, defaults.1, start, end],
        )
        .into_iter()
        .map(|time| ClockOption {
            time,
            label: format_time(time, settings.clock_format()).into(),
        })
        .collect::<Vec<_>>();
        let index_of = |time| {
            choices
                .iter()
                .position(|choice| choice.time == time)
                .map(IndexPath::new)
        };
        let start_index = index_of(start);
        let end_index = index_of(end);
        let start = cx.new(|cx| SelectState::new(choices.clone(), start_index, window, cx));
        let end = cx.new(|cx| SelectState::new(choices, end_index, window, cx));
        Self {
            day,
            mode,
            start,
            end,
        }
    }

    fn mode(&self, cx: &App) -> HoursMode {
        self.mode
            .read(cx)
            .selected_value()
            .copied()
            .unwrap_or(HoursMode::Calendar)
    }

    fn hours(&self, cx: &App) -> Result<DayHours, String> {
        match self.mode(cx) {
            HoursMode::Calendar => Ok(DayHours::Calendar),
            HoursMode::Off => Ok(DayHours::Off),
            HoursMode::Custom => {
                let start = self.start.read(cx).selected_value();
                let end = self.end.read(cx).selected_value();
                match (start, end) {
                    (Some(&start), Some(&end)) => Ok(DayHours::Custom { start, end }),
                    _ => Err(format!("Choose a start and end time for {:?}.", self.day)),
                }
            }
        }
    }

    fn render(&self, defaults: &str, cx: &Context<'_, HoursEditor>) -> Div {
        let day = format!("{:?}", self.day);
        let mode_id = format!("working-hours-mode-{day}");
        let mode = self.mode(cx);
        let muted = cx.theme().muted_foreground;
        let separator = cx.theme().border;
        div()
            .flex()
            .items_center()
            .min_h(px(40.0))
            .gap_2()
            .border_t_1()
            .border_color(separator)
            .child(
                div()
                    .w(px(84.0))
                    .flex_shrink_0()
                    .text_sm()
                    .child(day.clone()),
            )
            .child(
                div()
                    .id(mode_id.clone())
                    .debug_selector(move || mode_id)
                    .w(px(138.0))
                    .flex_shrink_0()
                    .child(
                        Select::new(&self.mode)
                            .small()
                            .accessibility_label(format!("{day} working hours")),
                    ),
            )
            .when(mode == HoursMode::Custom, |row| {
                row.child(
                    div().flex_1().min_w_0().child(
                        Select::new(&self.start)
                            .small()
                            .accessibility_label(format!("{day} start time")),
                    ),
                )
                .child(
                    div().flex_1().min_w_0().child(
                        Select::new(&self.end)
                            .small()
                            .accessibility_label(format!("{day} end time")),
                    ),
                )
            })
            .when(mode == HoursMode::Calendar, |row| {
                row.child(
                    div()
                        .min_w_0()
                        .text_xs()
                        .text_color(muted)
                        .child(defaults.to_owned()),
                )
            })
    }
}

struct HoursEditor {
    days: Vec<DayControls>,
    defaults: String,
    error: Option<String>,
    _mode_subscriptions: Vec<Subscription>,
}

impl HoursEditor {
    fn new(
        hours: &WorkingHours,
        settings: &Settings,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let mut day = settings.week_starts_on().weekday();
        let days = (0..7)
            .map(|_| {
                let row = DayControls::new(day, hours.get(day), settings, window, cx);
                day = day.next();
                row
            })
            .collect::<Vec<_>>();
        let mode_subscriptions = days
            .iter()
            .map(|row| {
                cx.observe(&row.mode, |editor, _, cx| {
                    editor.error = None;
                    cx.notify();
                })
            })
            .collect();
        let clock = settings.clock_format();
        Self {
            days,
            defaults: format!(
                "{} – {}",
                format_time(settings.day_start(), clock),
                format_time(settings.day_end(), clock)
            ),
            error: None,
            _mode_subscriptions: mode_subscriptions,
        }
    }

    fn hours(&self, cx: &App) -> Result<WorkingHours, String> {
        let mut hours = WorkingHours::default();
        for row in &self.days {
            hours.set(row.day, row.hours(cx)?);
        }
        hours.validate()?;
        Ok(hours)
    }
}

impl Render for HoursEditor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        div()
            .id("working-hours-form")
            .debug_selector(|| "working-hours-form".into())
            .v_flex()
            .gap_1()
            .max_h(px((window.viewport_size().height.as_f32() - 160.0).max(170.0)))
            .overflow_y_scroll()
            .child(div().pb_2().text_sm().text_color(cx.theme().muted_foreground)
                .child("The finder suggests time within these hours. Existing events stay in place."))
            .when_some(self.error.clone(), |form, error| {
                form.child(div().id("working-hours-error").role(Role::Alert).text_sm().text_color(cx.theme().danger).child(error))
            })
            .children(self.days.iter().map(|row| row.render(&self.defaults, cx)))
    }
}

pub(super) fn open(finder: &Finder, window: &mut Window, cx: &mut Context<'_, Finder>) {
    let Some(owner) = finder.owner.upgrade() else {
        return;
    };
    let view = owner.read(cx);
    let hours = view.repository.planning().working_hours.clone();
    let settings = view.settings.clone();
    let form = cx.new(|cx| HoursEditor::new(&hours, &settings, window, cx));
    let owner = owner.downgrade();
    window.open_dialog(cx, move |dialog, window, _| {
        let editor = form.clone();
        let owner = owner.clone();
        let padding = window_paddings(window);
        let height = window.viewport_size().height - padding.top - padding.bottom;
        dialog
            .title("Weekly working hours")
            .w(px(520.0))
            .margin_top(dialog_margin_top(height, px(450.0)))
            .overlay_closable(false)
            .content({
                let form = editor.clone();
                move |content, _, _| content.child(form.clone())
            })
            .footer(
                DialogFooter::new()
                    .child(
                        DialogClose::new().child(
                            Button::new("cancel-working-hours")
                                .outline()
                                .label("Cancel"),
                        ),
                    )
                    .child(
                        DialogAction::new().child(
                            Button::new("save-working-hours")
                                .primary()
                                .label("Save hours"),
                        ),
                    ),
            )
            .on_ok(move |_, window, app| {
                let hours = match editor.read(app).hours(app) {
                    Ok(hours) => hours,
                    Err(error) => {
                        editor.update(app, |editor, cx| {
                            editor.error = Some(error);
                            cx.notify();
                        });
                        return false;
                    }
                };
                owner
                    .update(app, |view, cx| {
                        view.commit_plan(window, cx, |repo| {
                            repo.planning_mut().working_hours = hours;
                            Ok(())
                        })
                    })
                    .unwrap_or(false)
            })
    });
}

#[cfg(test)]
mod tests {
    use cadence_core::planning::availability::DayHours;
    use gpui_kit::component::Root;
    use gpui_kit::test::TestWindowExt;
    use gpui_kit::{AppContext as _, Modifiers, TestAppContext, VisualTestContext, px, size};
    use jiff::civil::{Weekday, date};

    use crate::app::state::CadenceView;

    #[gpui_kit::test]
    fn editing_working_hours_refreshes_the_open_finder(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let mut owner = None;
        let window = cx.open_window(size(px(1100.0), px(820.0)), |window, cx| {
            let calendar = cx.new(|cx| CadenceView::new(window, cx));
            owner = Some(calendar.clone());
            Root::new(calendar, window, cx)
        });
        let calendar = owner.unwrap();
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        calendar.update_in(&mut cx, |view, window, cx| {
            view.now = "2027-01-09T00:00:00Z".parse().unwrap();
            view.go_to_date(date(2027, 1, 10), cx);
            let hours = &mut view.repository.planning_mut().working_hours;
            for day in [
                Weekday::Monday,
                Weekday::Tuesday,
                Weekday::Wednesday,
                Weekday::Thursday,
                Weekday::Friday,
                Weekday::Saturday,
            ] {
                hours.set(day, DayHours::Off);
            }
            view.open_finder(window, cx);
        });

        settle(&mut cx);
        assert!(cx.debug_bounds("book-opening-0").is_some());
        cx.update(|window, app| window.click("finder-working-hours", app));
        settle(&mut cx);
        assert!(cx.debug_bounds("working-hours-form").is_some());

        let sunday = cx.debug_bounds("working-hours-mode-Sunday").unwrap();
        cx.simulate_click(sunday.center(), Modifiers::none());
        cx.update(|window, app| {
            window.press("down", app);
            window.press("down", app);
            window.press("enter", app);
        });
        settle(&mut cx);
        cx.update(|window, app| window.click("save-working-hours", app));
        settle(&mut cx);

        calendar.read_with(&cx, |view, _| {
            assert_eq!(
                view.repository
                    .planning()
                    .working_hours
                    .get(Weekday::Sunday),
                DayHours::Off,
            );
        });
        assert!(cx.debug_bounds("working-hours-form").is_none());
        assert!(cx.debug_bounds("finder-working-hours").is_some());
        assert!(cx.debug_bounds("book-opening-0").is_none());
    }

    fn settle(cx: &mut VisualTestContext) {
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(350));
        cx.run_until_parked();
        cx.update(TestWindowExt::render_frame);
    }
}
