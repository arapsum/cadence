use std::collections::BTreeSet;

use cadence_core::planning::filters::SavedFilter;
use gpui_kit::component::{
    ActiveTheme as _, IconName, Placement, Selectable as _, Sizable as _, StyledExt as _,
    WindowExt as _,
    button::{Button, ButtonVariants as _},
    input::{Input, InputState},
};
use gpui_kit::{Context, Entity, IntoElement, Render, WeakEntity, Window, div, prelude::*, px};

use super::state::CadenceView;
use crate::{
    domain::{Category, CategoryId},
    store::TimetableRepository as _,
};

struct FilterPanel {
    owner: WeakEntity<CadenceView>,
    name: Entity<InputState>,
    words: Entity<InputState>,
    selected: BTreeSet<CategoryId>,
    editing: Option<String>,
    categories: Vec<Category>,
    error: Option<String>,
}

impl CadenceView {
    pub(super) fn open_filters(&self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if !self.is_calendar_editable() {
            return;
        }
        let owner = cx.entity().downgrade();
        let name = cx.new(|cx| InputState::new(window, cx).placeholder("Filter name"));
        let words =
            cx.new(|cx| InputState::new(window, cx).placeholder("Words in the title or notes"));
        let categories = self.repository.categories().unwrap_or_default();
        let panel = cx.new(|_| FilterPanel {
            owner,
            name: name.clone(),
            words,
            selected: BTreeSet::new(),
            editing: None,
            categories,
            error: None,
        });
        window.open_sheet_at(Placement::Right, cx, move |sheet, _, _| {
            sheet
                .title("Saved filters")
                .size(px(410.))
                .child(panel.clone())
        });
        name.update(cx, |input, cx| input.focus(window, cx));
    }
}

pub(super) fn active_bar(view: &CadenceView, cx: &Context<'_, CadenceView>) -> impl IntoElement {
    let filters = &view.repository.planning().filters;
    div().when_some(filters.active.clone(), |this, name| {
        this.debug_selector(|| "active-filter".into())
            .flex()
            .items_center()
            .gap_2()
            .px_3()
            .py_1()
            .bg(cx.theme().secondary)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_sm()
                    .child(format!("Filtered by {name}")),
            )
            .child(
                Button::new("manage-filter")
                    .small()
                    .ghost()
                    .label("Manage")
                    .on_click(cx.listener(|view, _, window, cx| view.open_filters(window, cx))),
            )
            .child(
                Button::new("clear-filter")
                    .debug_selector(|| "clear-filter".into())
                    .small()
                    .ghost()
                    .label("Clear")
                    .on_click(cx.listener(|view, _, window, cx| {
                        view.commit_plan(window, cx, |repo| {
                            repo.planning_mut().filters.active = None;
                            Ok(())
                        });
                    })),
            )
    })
}

impl FilterPanel {
    fn save(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let name = self.name.read(cx).value().trim().to_owned();
        let query = self.words.read(cx).value().trim().to_owned();
        let editing = self.editing.clone();
        let selected = self.selected.clone();
        self.error = if name.is_empty() {
            Some("Give this filter a name.".into())
        } else if query.is_empty() && selected.is_empty() {
            Some("Select a category or enter a search term.".into())
        } else {
            None
        };
        if self.error.is_some() {
            cx.notify();
            return;
        }
        let saved = self
            .owner
            .update(cx, |view, cx| {
                view.commit_plan(window, cx, move |repo| {
                    let filters = &mut repo.planning_mut().filters;
                    if let Some(previous) = editing {
                        filters.entries.retain(|f| f.name != previous);
                    }
                    filters.active = Some(name.clone());
                    filters.entries.push(SavedFilter {
                        name,
                        categories: selected,
                        query,
                    });
                    Ok(())
                })
            })
            .unwrap_or(false);
        if saved {
            window.close_sheet(cx);
        } else {
            self.error = Some("Could not save. Check that the name is unique.".into());
            cx.notify();
        }
    }

    fn entry(
        &self,
        filter: SavedFilter,
        index: usize,
        cx: &Context<'_, Self>,
    ) -> impl IntoElement + use<> {
        let apply = filter.name.clone();
        let remove = apply.clone();
        let description = filter
            .categories
            .iter()
            .filter_map(|id| self.categories.iter().find(|c| c.id() == *id))
            .map(|c| c.name().to_owned())
            .chain((!filter.query.is_empty()).then(|| format!("“{}”", filter.query)))
            .collect::<Vec<_>>()
            .join(" · ");
        div()
            .v_flex()
            .gap_1()
            .pb_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(
                        Button::new(("apply-filter", index))
                            .ghost()
                            .small()
                            .flex_1()
                            .min_w_0()
                            .label(filter.name.clone())
                            .tooltip("Apply filter")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                let saved = this
                                    .owner
                                    .update(cx, |view, cx| {
                                        view.commit_plan(window, cx, |repo| {
                                            repo.planning_mut().filters.active =
                                                Some(apply.clone());
                                            Ok(())
                                        })
                                    })
                                    .unwrap_or(false);
                                if saved {
                                    window.close_sheet(cx);
                                }
                            })),
                    )
                    .child(
                        Button::new(("edit-filter", index))
                            .ghost()
                            .small()
                            .label("Edit")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.editing = Some(filter.name.clone());
                                this.selected.clone_from(&filter.categories);
                                this.error = None;
                                this.name.update(cx, |input, cx| {
                                    input.set_value(filter.name.clone(), window, cx);
                                });
                                this.words.update(cx, |input, cx| {
                                    input.set_value(filter.query.clone(), window, cx);
                                });
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new(("delete-filter", index))
                            .ghost()
                            .small()
                            .icon(IconName::Close)
                            .tooltip("Delete saved filter")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                let removed = this
                                    .owner
                                    .update(cx, |view, cx| {
                                        view.commit_plan(window, cx, |repo| {
                                            let filters = &mut repo.planning_mut().filters;
                                            filters.entries.retain(|f| f.name != remove);
                                            if filters.active.as_ref() == Some(&remove) {
                                                filters.active = None;
                                            }
                                            Ok(())
                                        })
                                    })
                                    .unwrap_or(false);
                                if removed {
                                    window.close_sheet(cx);
                                }
                            })),
                    ),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(description),
            )
    }
}

impl Render for FilterPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let entries = self.owner.upgrade().map_or_else(Vec::new, |owner| {
            owner.read(cx).repository.planning().filters.entries.clone()
        });
        let muted = cx.theme().muted_foreground;
        div().v_flex().gap_3().pb_4()
            .child(div().text_sm().child("Match any selected category and every search word. The calendar’s category menu also applies."))
            .child(Input::new(&self.name).id("filter-name").cleanable(true))
            .child(Input::new(&self.words).id("filter-query").cleanable(true))
            .child(div().flex().flex_wrap().gap_1().children(self.categories.iter().enumerate().map(|(index,category)|{
                let id=category.id();
                Button::new(("filter-category",index)).small().outline()
                    .selected(self.selected.contains(&id)).label(category.name().to_owned())
                    .on_click(cx.listener(move |this,_,_,cx|{
                        if !this.selected.insert(id) { this.selected.remove(&id); }
                        this.error=None;
                        cx.notify();
                    }))
            })))
            .when_some(self.error.clone(),|this,error|this.child(div().text_sm().text_color(cx.theme().danger).child(error)))
            .child(Button::new("save-filter").debug_selector(||"save-filter".into()).primary()
                .label(if self.editing.is_some() {"Update and apply"} else {"Save and apply"})
                .on_click(cx.listener(|panel,_,window,cx|panel.save(window,cx))))
            .when(!entries.is_empty(),|this|this.child(div().text_xs().text_color(muted).child("Your filters")))
            .children(entries.into_iter().enumerate().map(|(i,filter)|self.entry(filter,i,cx)))
    }
}
