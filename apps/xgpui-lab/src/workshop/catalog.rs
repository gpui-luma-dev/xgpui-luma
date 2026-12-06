//! Catalog copied from Luma Studio’s Controls popup. IDs, membership, and entry order match Studio,
//! except `LAB_ONLY` and `STUDIO_ONLY` (checked by the catalog test); folder labels use Explorer casing in the Lab.

/// Entries the Lab has and Studio doesn’t: SDK controls that get their own design surface page (the color
/// triangle and wheel are Studio's Color Field shapes, a page each here).
#[cfg(test)]
pub(super) const LAB_ONLY: &[&str] = &[
    "icon-button",
    "dialog",
    "avatar",
    "callout",
    "card",
    "popover",
    "tooltip",
    "color-triangle",
    "color-wheel",
];

/// Studio entries the Lab folds into one page: the four Dialog entries differ only in behavior, so the Lab
/// has one Dialog page.
#[cfg(test)]
pub(super) const STUDIO_ONLY: &[&str] = &["dialog-modal", "dialog-modeless", "dialog-positioning", "dialog-draggable"];

use std::sync::Arc;

use gpui::{AppContext as _, Context};

use super::{
    Sample, Workshop, badge_surface, button_surface, checkbox_surface, color_field_surface, color_multi_mixer,
    radial_color_surface, color_slider_revealed, color_slider_surface, custom_button, accordion_surface,
    dialog_surface, display_surface, layout_surface, listbox_surface, menu_surface, pager_surface, popover_surface,
    progress_surface, radio_button_surface, radio_group_surface, scrollbar_surface, selection_surface, shadow_button,
    sidebar_surface, slide_panel_surface, slider_surface, stepper_surface, surface_control, surface_page,
    switch_surface, table_surface, tabs_surface, textarea_surface, textfield_surface, toggle_surface, toolbar_surface,
    tree_view_surface,
};
use crate::theme::Look;

/// The looks a sample is built with: design surface pages follow the shell's, the older samples use
/// the Workshop's light page look.
pub(super) struct SampleLooks {
    pub(super) page: Arc<Look>,
    pub(super) shell: Arc<Look>,
}

/// How a catalog entry's page is built. Every entry names one, so adding a control to the catalog
/// without saying how to demonstrate it does not compile.
#[derive(Clone, Copy)]
pub(super) enum SampleSource {
    /// A design surface page for an SDK control: its `.lss` control name and its surface factory.
    Surface { control: &'static str, make: surface_control::MakeSurfaceControl },
    /// A hand-built sample.
    Custom(fn(&SampleLooks, &mut Context<Workshop>) -> Sample),
    /// The SDK has no such control; the reason is shown on the page instead.
    Unavailable(&'static str),
}

impl SampleSource {
    /// Build the page, or `None` when there is nothing to show.
    pub(super) fn build(self, looks: &SampleLooks, cx: &mut Context<Workshop>) -> Option<Sample> {
        match self {
            Self::Surface { control, make } => {
                let (look, theme) = (looks.shell.clone(), xgpui_luma::style::default_theme());
                theme.stylesheet().control(control).map(|control| {
                    Sample::Surface(cx.new(|cx| surface_page::SurfacePage::new(look, theme.clone(), control, make, cx)))
                })
            }
            Self::Custom(build) => Some(build(looks, cx)),
            Self::Unavailable(_) => None,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct ComponentCatalogEntry {
    pub(super) id: &'static str,
    pub(super) label: &'static str,
    pub(super) sample: SampleSource,
}

impl ComponentCatalogEntry {
    const fn surface(
        id: &'static str,
        label: &'static str,
        control: &'static str,
        make: surface_control::MakeSurfaceControl,
    ) -> Self {
        Self { id, label, sample: SampleSource::Surface { control, make } }
    }

    const fn custom(
        id: &'static str,
        label: &'static str,
        build: fn(&SampleLooks, &mut Context<Workshop>) -> Sample,
    ) -> Self {
        Self { id, label, sample: SampleSource::Custom(build) }
    }

    const fn unavailable(id: &'static str, label: &'static str, reason: &'static str) -> Self {
        Self { id, label, sample: SampleSource::Unavailable(reason) }
    }
}

#[derive(Clone, Copy)]
pub(super) struct ComponentCatalogGroup {
    pub(super) id: &'static str,
    pub(super) label: &'static str,
    pub(super) entries: &'static [ComponentCatalogEntry],
}

/// The catalog entry for `id` and the group that holds it.
pub(super) fn entry(id: &str) -> Option<(&'static ComponentCatalogGroup, &'static ComponentCatalogEntry)> {
    COMPONENT_CATALOG
        .iter()
        .find_map(|group| group.entries.iter().find(|entry| entry.id == id).map(|e| (group, e)))
}

const COMMAND_ENTRIES: &[ComponentCatalogEntry] = &[
    ComponentCatalogEntry::surface("button", "Button", "button", button_surface::ButtonSurface::make),
    ComponentCatalogEntry::custom("custom-button", "Custom Button", |looks, cx| {
        Sample::CustomButton(cx.new(|cx| custom_button::CustomButtonControlExposition::new(cx, looks.shell.clone())))
    }),
    ComponentCatalogEntry::surface("icon-button", "Icon Button", "button", button_surface::ButtonSurface::make_icon),
    ComponentCatalogEntry::surface("toolbar", "Toolbar", "toolbar", toolbar_surface::ToolbarSurface::make),
];

const CHOICE_ENTRIES: &[ComponentCatalogEntry] = &[
    ComponentCatalogEntry::surface("accordion", "Accordion", "accordion", accordion_surface::AccordionSurface::make),
    ComponentCatalogEntry::surface("checkbox", "Checkbox", "checkbox", checkbox_surface::CheckboxSurface::make),
    ComponentCatalogEntry::surface("pager", "Pager", "pager", pager_surface::PagerSurface::make),
    ComponentCatalogEntry::surface(
        "radio-button",
        "Radio Button",
        "radio",
        radio_button_surface::RadioButtonSurface::make,
    ),
    ComponentCatalogEntry::surface("radio-group", "Radio Group", "radio", radio_group_surface::RadioGroupSurface::make),
    ComponentCatalogEntry::surface("switch", "Switch", "switch", switch_surface::SwitchSurface::make),
    ComponentCatalogEntry::surface("toggle", "Toggle", "toggle", toggle_surface::ToggleSurface::make),
    ComponentCatalogEntry::unavailable(
        "toggle-group",
        "Toggle Group",
        "The SDK does not provide a dedicated Toggle Group control.",
    ),
];

const COLLECTION_ENTRIES: &[ComponentCatalogEntry] = &[
    ComponentCatalogEntry::surface("listbox", "ListBox", "listbox", listbox_surface::ListBoxSurface::make),
    ComponentCatalogEntry::surface("paging-table", "Paging Table", "table", table_surface::TableSurface::make_paging),
    ComponentCatalogEntry::surface(
        "scrolling-table",
        "Scrolling Table",
        "table",
        table_surface::TableSurface::make_scrolling,
    ),
    ComponentCatalogEntry::surface("tree-view", "Tree View", "tree_view", tree_view_surface::TreeViewSurface::make),
];

const INPUT_ENTRIES: &[ComponentCatalogEntry] = &[
    ComponentCatalogEntry::surface("scrollbar", "Scrollbar", "scrollbar", scrollbar_surface::ScrollbarSurface::make),
    ComponentCatalogEntry::surface("slider", "Slider", "slider", slider_surface::SliderSurface::make),
    ComponentCatalogEntry::surface("textarea", "Text Area", "textarea", textarea_surface::TextAreaSurface::make),
    ComponentCatalogEntry::surface("textfield", "Text Field", "textfield", textfield_surface::TextFieldSurface::make),
];

const COLOR_ENTRIES: &[ComponentCatalogEntry] = &[
    ComponentCatalogEntry::surface(
        "color-arc",
        "Color Arc",
        "color_arc",
        radial_color_surface::RadialColorSurface::<radial_color_surface::ArcColor>::make,
    ),
    ComponentCatalogEntry::surface(
        "color-field",
        "Color Field",
        "color_field",
        color_field_surface::ColorFieldSurface::<color_field_surface::RectField>::make,
    ),
    ComponentCatalogEntry::surface(
        "color-ring",
        "Color Ring",
        "color_ring",
        radial_color_surface::RadialColorSurface::<radial_color_surface::RingColor>::make,
    ),
    ComponentCatalogEntry::surface(
        "color-slider",
        "Color Slider",
        "color_slider",
        color_slider_surface::ColorSliderSurface::make,
    ),
    ComponentCatalogEntry::surface(
        "color-triangle",
        "Color Triangle",
        "color_field",
        color_field_surface::ColorFieldSurface::<color_field_surface::TriangleField>::make,
    ),
    ComponentCatalogEntry::surface(
        "color-wheel",
        "Color Wheel",
        "color_field",
        color_field_surface::ColorFieldSurface::<color_field_surface::WheelField>::make,
    ),
    ComponentCatalogEntry::custom("color-slider-revealed", "Color Slider Revealed", |looks, cx| {
        Sample::Revealed(cx.new(|cx| color_slider_revealed::ColorSliderRevealedPane::new(cx, looks.page.clone())))
    }),
    ComponentCatalogEntry::custom("color-multi-mixer", "Multi Mixer", |looks, cx| {
        Sample::Mixer(cx.new(|cx| color_multi_mixer::ColorMultiMixerControlExposition::new(cx, looks.page.clone())))
    }),
];

const MENU_ENTRIES: &[ComponentCatalogEntry] = &[
    ComponentCatalogEntry::surface(
        "context-menu",
        "Context Menu",
        "context_menu",
        menu_surface::ContextMenuSurface::make,
    ),
    ComponentCatalogEntry::surface(
        "floating-menu",
        "Floating Menu",
        "floating_menu",
        menu_surface::FloatingMenuSurface::make,
    ),
    ComponentCatalogEntry::surface("popup-menu", "Popup Menu", "popup_menu", menu_surface::PopupMenuSurface::make),
];

const LAYOUT_ENTRIES: &[ComponentCatalogEntry] = &[
    ComponentCatalogEntry::surface("dock-panel", "DockPanel", "dock_splitter", layout_surface::DockPanelSurface::make),
    ComponentCatalogEntry::surface(
        "resizable-panels",
        "Resizable Panels",
        "resizable_panels",
        layout_surface::ResizablePanelsSurface::make,
    ),
    ComponentCatalogEntry::unavailable(
        "split-view-inset",
        "Split View: Inset",
        "The SDK provides one SplitView control with no Inset variant. Its default template is demonstrated on the Split View: Unified screen.",
    ),
    ComponentCatalogEntry::surface(
        "split-view-unified",
        "Split View: Unified",
        "split_view",
        layout_surface::SplitViewSurface::make,
    ),
    ComponentCatalogEntry::surface(
        "slide-panel",
        "Slide Panel",
        "slide_panel",
        slide_panel_surface::SlidePanelSurface::make,
    ),
];

const NAVIGATION_ENTRIES: &[ComponentCatalogEntry] = &[
    ComponentCatalogEntry::surface("sidebar", "Sidebar", "sidebar", sidebar_surface::SidebarSurface::make),
    ComponentCatalogEntry::surface("tabs-navigation", "Tabs Navigation", "tabs", tabs_surface::TabsSurface::make),
];

const FEEDBACK_ENTRIES: &[ComponentCatalogEntry] = &[
    ComponentCatalogEntry::surface("avatar", "Avatar", "avatar", display_surface::DecorationSurface::make_avatar),
    ComponentCatalogEntry::surface("badge", "Badge", "badge", badge_surface::BadgeSurface::make),
    ComponentCatalogEntry::surface("callout", "Callout", "callout", display_surface::DecorationSurface::make_callout),
    ComponentCatalogEntry::surface("card", "Card", "card", display_surface::DecorationSurface::make_card),
    ComponentCatalogEntry::surface("popover", "Popover", "popover", popover_surface::PopoverSurface::make),
    ComponentCatalogEntry::surface("tooltip", "Tooltip", "tooltip", display_surface::DecorationSurface::make_tooltip),
    ComponentCatalogEntry::surface("progress", "Progress", "progress", progress_surface::ProgressSurface::make),
    ComponentCatalogEntry::surface("stepper", "Stepper", "stepper", stepper_surface::StepperSurface::make),
    ComponentCatalogEntry::surface("dialog", "Dialog", "overlay_window", dialog_surface::DialogSurface::make),
];

const SELECTION_ENTRIES: &[ComponentCatalogEntry] = &[
    ComponentCatalogEntry::surface(
        "autocomplete-textfield",
        "Autocomplete TextBox",
        "autocomplete",
        selection_surface::AutocompleteSurface::make,
    ),
    ComponentCatalogEntry::surface("combobox", "ComboBox", "combobox", selection_surface::ComboBoxSurface::make),
    ComponentCatalogEntry::surface(
        "search-selector",
        "SearchSelector",
        "search_selector",
        selection_surface::SearchSelectorSurface::make,
    ),
    ComponentCatalogEntry::surface("popup-selector", "Selector", "selector", selection_surface::SelectorSurface::make),
    ComponentCatalogEntry::surface(
        "selection-panel",
        "Selection Panel",
        "selection_panel",
        selection_surface::SelectionPanelSurface::make,
    ),
    ComponentCatalogEntry::surface(
        "split-button",
        "Split Button",
        "popup_menu",
        selection_surface::SplitButtonSurface::make,
    ),
];

const PROTOTYPES_ENTRIES: &[ComponentCatalogEntry] =
    &[ComponentCatalogEntry::custom("shadow-button", "Shadow Button", |looks, cx| {
        Sample::ShadowButton(cx.new(|cx| shadow_button::ShadowButtonSample::new(looks.page.clone(), cx)))
    })];

/// Control catalog for the Controls tab (grouped SDK families and exposition ids).
pub(super) const COMPONENT_CATALOG: &[ComponentCatalogGroup] = &[
    ComponentCatalogGroup { id: "command", label: "Command", entries: COMMAND_ENTRIES },
    ComponentCatalogGroup { id: "choice", label: "Choice", entries: CHOICE_ENTRIES },
    ComponentCatalogGroup { id: "collection", label: "Collection", entries: COLLECTION_ENTRIES },
    ComponentCatalogGroup { id: "input", label: "Input", entries: INPUT_ENTRIES },
    ComponentCatalogGroup { id: "color", label: "Color", entries: COLOR_ENTRIES },
    ComponentCatalogGroup { id: "menu", label: "Menu", entries: MENU_ENTRIES },
    ComponentCatalogGroup { id: "layout", label: "Layout", entries: LAYOUT_ENTRIES },
    ComponentCatalogGroup { id: "navigation", label: "Navigation", entries: NAVIGATION_ENTRIES },
    ComponentCatalogGroup { id: "feedback", label: "Feedback", entries: FEEDBACK_ENTRIES },
    ComponentCatalogGroup { id: "selection", label: "Selection", entries: SELECTION_ENTRIES },
    ComponentCatalogGroup { id: "prototypes", label: "Prototypes", entries: PROTOTYPES_ENTRIES },
];
