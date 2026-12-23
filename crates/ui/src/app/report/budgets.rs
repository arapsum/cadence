use std::collections::BTreeMap;

use cadence_core::planning::report::WEEK_MINUTES;
use gpui_kit::component::{
    ActiveTheme as _, StyledExt as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    dialog::{DialogAction, DialogClose, DialogFooter},
    input::{Input, InputState},
};
use gpui_kit::{App, Context, Entity, IntoElement, Render, Window, div, prelude::*, px};

use super::ReportPanel;
use crate::{
    app::style::category_dot,
    domain::{Category, CategoryId},
};

struct BudgetForm {
    fields: Vec<(Category, Entity<InputState>)>,
    error: Option<String>,
}

impl ReportPanel {
    pub(super) fn edit_budgets(&self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let owner = self.owner.clone();
        let fields = self
            .report
            .categories
            .iter()
            .map(|row| {
                let value = row.budget_minutes.map_or_else(String::new, |minutes| {
                    format!("{}:{:02}", minutes / 60, minutes % 60)
                });
                let input = cx.new(|cx| {
                    InputState::new(window, cx)
                        .default_value(value)
                        .placeholder("No limit")
                });
                (row.category.clone(), input)
            })
            .collect();
        let form = cx.new(|_| BudgetForm {
            fields,
            error: None,
        });
        window.open_dialog(cx, move |dialog, _, _| {
            let content = form.clone();
            let save = form.clone();
            let owner = owner.clone();
            dialog
                .title("Weekly time budgets")
                .content(move |area, _, _| area.child(content.clone()))
                .footer(
                    DialogFooter::new()
                        .child(
                            DialogClose::new()
                                .child(Button::new("budgets-cancel").outline().label("Cancel")),
                        )
                        .child(
                            DialogAction::new()
                                .child(Button::new("budgets-save").primary().label("Save budgets")),
                        ),
                )
                .on_ok(move |_, window, app| {
                    let budgets = match save.read(app).values(app) {
                        Ok(values) => values,
                        Err(error) => {
                            save.update(app, |form, cx| {
                                form.error = Some(error);
                                cx.notify();
                            });
                            return false;
                        }
                    };
                    owner
                        .update(app, |view, cx| {
                            view.commit_plan(window, cx, |repo| {
                                repo.planning_mut().weekly_budgets = budgets;
                                Ok(())
                            })
                        })
                        .unwrap_or(false)
                })
        });
    }
}

impl BudgetForm {
    fn values(&self, app: &App) -> Result<BTreeMap<CategoryId, u16>, String> {
        let mut budgets = BTreeMap::new();
        for (category, field) in &self.fields {
            let input = field.read(app).value();
            if input.trim().is_empty() {
                continue;
            }
            let minutes = parse_hours(&input).ok_or_else(|| {
                format!(
                    "Choose a budget from 0:01 to 168:00 for {}.",
                    category.name()
                )
            })?;
            budgets.insert(category.id(), minutes);
        }
        Ok(budgets)
    }
}

impl Render for BudgetForm {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let help = "Enter hours (4) or hours and minutes (4:30). Leave a field blank to remove its limit. Budgets apply every week.";
        let fields = self
            .fields
            .iter()
            .enumerate()
            .map(|(index, (category, field))| {
                let name = category.name().to_owned();
                div()
                    .h_flex()
                    .gap_2()
                    .child(category_dot(Some(category.color_token()), cx.theme()))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_sm()
                            .child(name.clone()),
                    )
                    .child(
                        div().w(px(115.)).child(
                            Input::new(field)
                                .id(("weekly-allowance", index))
                                .aria_label(format!("Weekly budget for {name}")),
                        ),
                    )
            });
        div()
            .v_flex()
            .gap_3()
            .child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(help),
            )
            .when_some(self.error.clone(), |form, error| {
                form.child(
                    div()
                        .debug_selector(|| "budget-error".into())
                        .text_sm()
                        .text_color(cx.theme().danger)
                        .child(error),
                )
            })
            .child(
                div()
                    .id("budget-list")
                    .v_flex()
                    .gap_2()
                    .max_h(px(
                        (window.viewport_size().height.as_f32() - 285.0).max(105.0)
                    ))
                    .overflow_y_scroll()
                    .children(fields),
            )
    }
}

fn parse_hours(input: &str) -> Option<u16> {
    let trimmed = input.trim();
    let (hours, minutes) = trimmed.split_once(':').unwrap_or((trimmed, "00"));
    if hours.is_empty()
        || minutes.len() != 2
        || !hours
            .bytes()
            .chain(minutes.bytes())
            .all(|c| c.is_ascii_digit())
    {
        return None;
    }
    let minutes = minutes.parse::<u16>().ok()?;
    if minutes >= 60 {
        return None;
    }
    let total = hours
        .parse::<u16>()
        .ok()?
        .checked_mul(60)?
        .checked_add(minutes)?;
    (1..=WEEK_MINUTES).contains(&total).then_some(total)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whole_hours_and_minute_budgets_stay_within_a_week() {
        assert_eq!(parse_hours(" 4 "), Some(240));
        assert_eq!(parse_hours("2:05"), Some(125));
        assert_eq!(parse_hours("0:01"), Some(1));
        assert_eq!(parse_hours("168:00"), Some(WEEK_MINUTES));
        for invalid in [
            "", "0", "0:00", "168:01", "3:60", "2:1", "1:02:00", "1.5", "-1", "65535",
        ] {
            assert_eq!(parse_hours(invalid), None);
        }
    }
}
