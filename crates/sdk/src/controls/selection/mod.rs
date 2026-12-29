//! Selection family: spawnable pickers plus shared list chrome.
//!
//! Three roles (do not collapse these names):
//! - [`selector`] — popup dropdown control (trigger + anchored list)
//! - [`selection_panel`] — listbox-in-a-panel control (always-visible option list)
//! - [`selector_list`] — shared item-list template/chrome used by selector, combobox,
//!   and autocomplete; **not** a spawnable control
//!
//! Related spawnables in this family: [`combobox`], [`autocomplete`], [`search_selector`].
//! Record-oriented lists and tables belong to [`super::collection`].

static EMPTY_LABEL: gpui::SharedString = gpui::SharedString::new_static("");

mod accessibility;
mod behavior;
mod filtered_list;
mod item;
mod text_selection;

pub mod autocomplete;
pub mod combobox;
pub mod search_selector;
pub mod selection_panel;
pub mod selector;
pub mod selector_list;

/// Compatibility exports; collection controls now live in [`super::collection`].
pub use super::collection::{listbox, table};

#[cfg(all(test, feature = "test-support"))]
mod zoom_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::SharedString;
    use selection_panel::{SelectionPanelItem, SelectionPanelItemLike};
    use selector::{SelectorItem, SelectorItemLike};

    struct Custom(SharedString);

    impl SelectorItemLike for Custom {
        fn id(&self) -> &SharedString {
            &self.0
        }
    }

    impl SelectionPanelItemLike for Custom {
        fn id(&self) -> &SharedString {
            &self.0
        }
    }

    #[test]
    fn omitted_text_does_not_expose_ids_or_english_prompts() {
        let custom = Custom("private-key".into());
        assert!(SelectorItemLike::label(&custom).is_empty());
        assert!(SelectionPanelItemLike::label(&custom).is_empty());
        assert!(SelectorItem::new("key").label_text().is_empty());
        assert!(SelectionPanelItem::new("key").label_text().is_empty());
    }

    #[cfg(feature = "test-support")]
    #[test]
    fn search_hints_are_independent_of_each_other_and_the_items() {
        let app = gpui::TestAppContext::single();
        let suggestions = autocomplete::new("key", []).model;
        app.read(|cx| {
            assert!(suggestions.placeholder.resolve(cx).is_empty());
            assert!(suggestions.no_matches_text.resolve(cx).is_empty());
        });
        let combo = combobox::new("key", []).model;
        app.read(|cx| {
            assert!(combo.placeholder.resolve(cx).is_empty());
            assert!(combo.no_matches_text.resolve(cx).is_empty());
        });
        let search = search_selector::new("key", []).model;
        app.read(|cx| {
            assert!(search.placeholder.resolve(cx).is_empty());
            assert!(search.search_placeholder.resolve(cx).is_empty());
            assert!(search.no_matches_text.resolve(cx).is_empty());
        });
        let search = search_selector::new("key", [search_selector::SelectionItem::new("item", "")])
            .no_matches_text("Nothing found")
            .search_placeholder("Filter")
            .placeholder("Choose")
            .model;
        app.read(|cx| {
            assert_eq!(search.placeholder.resolve(cx).as_ref(), "Choose");
            assert_eq!(search.search_placeholder.resolve(cx).as_ref(), "Filter");
            assert_eq!(search.no_matches_text.resolve(cx).as_ref(), "Nothing found");
        });
        assert!(search.items[0].label_text().is_empty());
    }
}
