//! Named views over local events, all-day entries, tasks and milestones.
use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::domain::{Category, CategoryId};

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct SavedFilters {
    pub entries: Vec<SavedFilter>,
    pub active: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct SavedFilter {
    pub name: String,
    /// No category restriction when empty.
    pub categories: BTreeSet<CategoryId>,
    pub query: String,
}

impl SavedFilters {
    #[must_use]
    pub fn matches(&self, category: CategoryId, title: &str, notes: Option<&str>) -> bool {
        let Some(name) = &self.active else {
            return true;
        };
        let Some(filter) = self.entries.iter().find(|f| &f.name == name) else {
            return true;
        };
        if !filter.categories.is_empty() && !filter.categories.contains(&category) {
            return false;
        }
        if filter.query.is_empty() {
            return true;
        }
        let text = format!("{title} {}", notes.unwrap_or_default()).to_lowercase();
        filter
            .query
            .to_lowercase()
            .split_whitespace()
            .all(|term| text.contains(term))
    }

    pub(super) fn validate(&self, categories: &[Category]) -> Result<(), String> {
        let mut names = BTreeSet::new();
        for filter in &self.entries {
            if filter.name.trim().is_empty() || !names.insert(filter.name.trim().to_lowercase()) {
                return Err("Choose a unique filter name.".into());
            }
            if filter.categories.is_empty() && filter.query.trim().is_empty() {
                return Err("Select a category or enter a search term.".into());
            }
            if filter
                .categories
                .iter()
                .any(|id| !categories.iter().any(|c| c.id() == *id))
            {
                return Err("A saved filter references an unknown category.".into());
            }
        }
        if let Some(active) = &self.active
            && !self.entries.iter().any(|f| &f.name == active)
        {
            return Err("The saved filter is unavailable.".into());
        }
        Ok(())
    }

    pub(super) fn category_usage(&self, id: CategoryId) -> usize {
        self.entries
            .iter()
            .filter(|f| f.categories.contains(&id))
            .count()
    }

    pub(super) fn replace_category(&mut self, from: CategoryId, to: CategoryId) {
        for filter in &mut self.entries {
            if filter.categories.remove(&from) {
                filter.categories.insert(to);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::default_categories;

    #[test]
    fn a_named_query_combines_any_selected_category_and_all_words() {
        let cats = default_categories();
        let (a, b, c) = (cats[0].id(), cats[1].id(), cats[2].id());
        let filter = SavedFilter {
            name: "Launch".into(),
            categories: [a, b].into(),
            query: "PLAN deck".into(),
        };
        let mut filters = SavedFilters {
            active: Some(filter.name.clone()),
            entries: vec![filter],
        };
        assert!(filters.matches(a, "Plan", Some("Update DECK")));
        assert!(filters.matches(b, "Planning deck", None));
        assert!(!filters.matches(c, "Planning deck", None));
        assert!(!filters.matches(b, "Deck", None));
        filters.replace_category(a, c);
        assert!(filters.matches(c, "Planning deck", None));
        assert!(!filters.matches(a, "Planning deck", None));
        filters.validate(&cats).unwrap();
        filters.entries.push(filters.entries[0].clone());
        assert!(filters.validate(&cats).is_err());
    }
}
