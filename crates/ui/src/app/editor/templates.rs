use cadence_core::planning::templates::EventTemplate;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Placement, Sizable as _, StyledExt as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    dialog::{DialogAction, DialogClose, DialogFooter},
    input::{Input, InputState},
    notification::Notification,
};
use gpui_kit::{App, Context, IntoElement, WeakEntity, Window, div, prelude::*, px};

use crate::{
    domain::{OccurrenceId, format_time},
    editor::EditorMode,
    store::TimetableRepository,
};

use super::super::{state::CadenceView, style::category_dot};

impl CadenceView {
    pub(super) fn capture_template(
        &mut self,
        id: OccurrenceId,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if !self.is_calendar_editable() {
            return;
        }
        let Ok(Some(event)) = self.repository.occurrence(id) else {
            self.show_error("That event is no longer available.", window, cx);
            return;
        };
        let name = cx.new(|cx| InputState::new(window, cx).default_value(event.title().to_owned()));
        let owner = cx.entity().downgrade();
        let field = name.clone();
        window.open_dialog(cx, move |dialog, _, _| {
            let owner = owner.clone();
            let input = field.clone();
            let value = field.clone();
            dialog
                .title("Save as template")
                .content(move |content, _, _| {
                    content.child(
                        div()
                            .v_flex()
                            .gap_2()
                            .child(div().text_sm().font_medium().child("Template name"))
                            .child(Input::new(&input).id("template-name").aria_label("Template name"))
                            .child(div().text_sm().child("Reuse the title, times, category, notes and reminder on a new date. Each use starts as a single event.")),
                    )
                })
                .footer(
                    DialogFooter::new()
                        .child(DialogClose::new().child(Button::new("template-cancel").outline().label("Cancel")))
                        .child(DialogAction::new().child(Button::new("template-save").primary().label("Save template"))),
                )
                .on_ok({
                    let event = event.clone();
                    move |_, window, app| {
                        let template = EventTemplate::capture(&value.read(app).value(), &event);
                        owner.update(app, |view, cx| {
                            let saved = view.commit_plan(window, cx, move |repository| {
                                repository.planning_mut().templates.push(template);
                                Ok(())
                            });
                            if saved {
                                window.push_notification(Notification::success("Saved in Plan → Event templates"), cx);
                            }
                            saved
                        }).unwrap_or(false)
                    }
                })
        });
        name.update(cx, |input, cx| input.focus(window, cx));
    }

    pub(in crate::app) fn open_templates(&self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if !self.is_calendar_editable() {
            return;
        }
        let owner = cx.entity().downgrade();
        window.open_sheet_at(Placement::Right, cx, move |sheet, _, app| {
            let sheet = sheet.title("Event templates").size(px(442.0));
            let Some(view) = owner.upgrade() else {
                return sheet;
            };
            let view = view.read(app);
            let templates = &view.repository.planning().templates;
            let date = view.state.selected_date();
            let hint = if templates.is_empty() {
                "Open a timed event and choose Save as template to keep its details here."
                    .to_owned()
            } else {
                format!(
                    "Start a new event on {}. You can change its date and details before saving.",
                    date.strftime("%a, %b %-d, %Y")
                )
            };
            sheet.child(
                div()
                    .v_flex()
                    .gap_2()
                    .child(
                        div()
                            .text_sm()
                            .text_color(app.theme().muted_foreground)
                            .child(hint),
                    )
                    .children(
                        templates.iter().enumerate().map(|(index, template)| {
                            view.template_row(index, template, &owner, app)
                        }),
                    ),
            )
        });
    }

    fn template_row(
        &self,
        index: usize,
        template: &EventTemplate,
        owner: &WeakEntity<Self>,
        app: &App,
    ) -> impl IntoElement + use<> {
        let draft = template.for_date(self.state.selected_date());
        let clock = self.settings.clock_format();
        let category = self
            .repository
            .category(template.category_id)
            .ok()
            .flatten();
        let time = format!(
            "{} – {} · {}",
            format_time(template.start, clock),
            format_time(template.end, clock),
            category.as_ref().map_or("", |c| c.name())
        );
        let create = owner.clone();
        let remove = owner.clone();
        let name = template.name.clone();
        let disabled = !self.is_calendar_editable();
        let use_template = Button::new(("template-use", index))
            .primary()
            .small()
            .disabled(disabled)
            .label("Use")
            .on_click(move |_, window, app| {
                create
                    .update(app, |view, cx| {
                        window.close_sheet(cx);
                        view.open_editor(EditorMode::Create, &draft, window, cx);
                    })
                    .ok();
            });
        let delete = Button::new(("template-remove", index))
            .ghost()
            .small()
            .disabled(disabled)
            .label("Remove")
            .on_click(move |_, window, app| {
                remove
                    .update(app, |view, cx| {
                        view.commit_plan(window, cx, |repo| {
                            repo.planning_mut().templates.retain(|t| t.name != name);
                            Ok(())
                        });
                    })
                    .ok();
            });
        div()
            .v_flex()
            .gap_1()
            .py_2()
            .border_t_1()
            .border_color(app.theme().border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(category_dot(
                        category.as_ref().map(crate::domain::Category::color_token),
                        app.theme(),
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_semibold()
                            .text_sm()
                            .child(template.name.clone()),
                    )
                    .child(delete)
                    .child(use_template),
            )
            .when(template.title != template.name, |row| {
                row.child(div().truncate().text_sm().child(template.title.clone()))
            })
            .child(
                div()
                    .text_xs()
                    .text_color(app.theme().muted_foreground)
                    .child(time),
            )
    }
}
