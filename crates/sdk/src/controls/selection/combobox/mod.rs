//! ComboBox now supports layered template customization:
//! - control template (`ComboBoxTemplate`)
//! - panel template (`ComboBoxPanelTemplate`)
//! - item template (`ComboBoxItemTemplate`)
//!
//! For new integrations, prefer `panel_template(...)` + `with_item_template(...)`
//! over the transitional `items_template(...)` hook.
//!
//! Configure the field, clear button and results independently. An omitted
//! clear button configuration keeps the default clear action.
//!
//! ```no_run
//! use xgpui_luma::controls::combobox;
//! # fn example(cx: &mut gpui::App) {
//! let search = combobox::new("search", [])
//!     .input(|input| input.aria_label("Language").placeholder("Type a language"))
//!     .clear_button(|button| button.aria_label("Clear language"))
//!     .popup_list(|list| list.no_matches_text("No matches").max_visible_rows(8))
//!     .spawn(cx);
//! let simple = combobox::new("simple", [])
//!     .input(|input| input.placeholder("Type a language"))
//!     .popup_list(|list| list.no_matches_text("No matches"))
//!     .spawn(cx);
//! # }
//! ```

mod behavior;
mod control;
mod item_template;
mod items_template;
mod model;
mod panel_template;
mod template;
mod text_selection;

pub use behavior::SelectionItem;
pub use control::{ComboBox, ComboBoxControl, ComboBoxEvent};
pub use model::{
    ComboBoxInputBuilder, ComboBoxClearButtonBuilder, ComboBoxPopupListBuilder, ComboBoxBuilder, ComboBoxModel,
    TypingPolicy, new,
};
pub use item_template::{
    ComboBoxItemRenderModel, ComboBoxItemTemplate, ComboBoxItemTemplateModifier, make_combobox_item_template,
};
pub use items_template::{
    ComboBoxItemsTemplateModifier, DefaultComboBoxItemsTemplate, combobox_items_template_with_modifier,
};
pub use panel_template::{
    ComboBoxPanelRenderModel, ComboBoxPanelTemplate, ComboBoxPanelTemplateModifier, default_combobox_panel_template,
};
pub use template::{
    ComboBoxItemsRenderModel, ComboBoxItemsTemplate, ComboBoxItemsTemplateHandlers, ComboBoxRenderModel,
    ComboBoxTemplate, ComboBoxTemplateHandlers, ComboBoxTemplateModifier, default_combobox_items_template,
    default_combobox_template,
};

mod callback;
pub use callback::ComboBoxEventExt;

pub use model::ComboBoxMotion;

crate::theme::stylesheet::geometry::lss_geometry!(
    /// The combobox's open affordance, from `combobox.lss`.
    ComboBoxGeometry,
    "combobox",
    [affordance_inset, affordance_width, affordance_icon_size, affordance_gap, trigger_extra_gap]
);
