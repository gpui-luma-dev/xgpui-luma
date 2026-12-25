//! The Workshop's catalog: its groups, the entries in each, and how each entry's page is built. It began as a copy
//! of Luma Studio's Controls popup; the two are separate apps now, and this one is the Lab's own.

use std::sync::Arc;

use gpui::{AppContext as _, Context};
use xgpui_luma_l10n::Message;

use super::{
    Sample, Workshop, badge_surface, button_surface, checkbox_surface, color_field_surface, color_multi_mixer,
    radial_color_surface, color_slider_surface, accordion_surface, dialog_surface, display_surface, layout_surface,
    listbox_surface, menu_surface, pager_surface, popover_surface, progress_surface, radio_button_surface,
    radio_group_surface, scrollbar_surface, selection_surface, shadow_button, sidebar_surface, slide_panel_surface,
    slider_surface, stepper_surface, surface_control, surface_page, switch_surface, table_surface, tabs_surface,
    textarea_surface, textfield_surface, toggle_group_surface, segmented_surface, toggle_surface, toolbar_surface,
    tree_view_surface,
};
use crate::language::messages::*;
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
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct ComponentCatalogEntry {
    pub(super) id: &'static str,
    /// The English name: the sort key and the page title it answers to. `title` is what shows.
    pub(super) label: &'static str,
    pub(super) title: fn() -> Message<'static>,
    pub(super) sample: SampleSource,
}

impl ComponentCatalogEntry {
    const fn surface(
        id: &'static str,
        label: &'static str,
        title: fn() -> Message<'static>,
        control: &'static str,
        make: surface_control::MakeSurfaceControl,
    ) -> Self {
        Self { id, label, title, sample: SampleSource::Surface { control, make } }
    }

    const fn custom(
        id: &'static str,
        label: &'static str,
        title: fn() -> Message<'static>,
        build: fn(&SampleLooks, &mut Context<Workshop>) -> Sample,
    ) -> Self {
        Self { id, label, title, sample: SampleSource::Custom(build) }
    }
}

#[derive(Clone, Copy)]
pub(super) struct ComponentCatalogGroup {
    pub(super) id: &'static str,
    /// The English name; tests check that `title` matches it.
    #[cfg_attr(not(all(test, feature = "test-support")), allow(dead_code))]
    pub(super) label: &'static str,
    pub(super) title: fn() -> Message<'static>,
    pub(super) entries: &'static [ComponentCatalogEntry],
}

/// The catalog entry for `id` and the group that holds it.
pub(super) fn entry(id: &str) -> Option<(&'static ComponentCatalogGroup, &'static ComponentCatalogEntry)> {
    COMPONENT_CATALOG
        .iter()
        .find_map(|group| group.entries.iter().find(|entry| entry.id == id).map(|e| (group, e)))
}

const COMMAND_ENTRIES: &[ComponentCatalogEntry] = &[
    ComponentCatalogEntry::surface(
        "button",
        "Button",
        msg_wsc_control_button,
        "button",
        button_surface::ButtonSurface::make,
    ),
    ComponentCatalogEntry::surface(
        "icon-button",
        "Icon Button",
        msg_wsc_control_icon_button,
        "button",
        button_surface::ButtonSurface::make_icon,
    ),
    ComponentCatalogEntry::surface(
        "toolbar",
        "Toolbar",
        msg_wsc_control_toolbar,
        "toolbar",
        toolbar_surface::ToolbarSurface::make,
    ),
];

const CHOICE_ENTRIES: &[ComponentCatalogEntry] = &[
    ComponentCatalogEntry::surface(
        "accordion",
        "Accordion",
        msg_wsc_control_accordion,
        "accordion",
        accordion_surface::AccordionSurface::make,
    ),
    ComponentCatalogEntry::surface(
        "checkbox",
        "Checkbox",
        msg_wsc_control_checkbox,
        "checkbox",
        checkbox_surface::CheckboxSurface::make,
    ),
    ComponentCatalogEntry::surface("pager", "Pager", msg_wsc_control_pager, "pager", pager_surface::PagerSurface::make),
    ComponentCatalogEntry::surface(
        "radio-button",
        "Radio Button",
        msg_wsc_control_radio_button,
        "radio",
        radio_button_surface::RadioButtonSurface::make,
    ),
    ComponentCatalogEntry::surface(
        "radio-group",
        "Radio Group",
        msg_wsc_control_radio_group,
        "radio",
        radio_group_surface::RadioGroupSurface::make,
    ),
    ComponentCatalogEntry::surface(
        "segmented",
        "Segmented",
        msg_wsc_control_segmented,
        "segmented",
        segmented_surface::SegmentedSurface::make,
    ),
    ComponentCatalogEntry::surface(
        "switch",
        "Switch",
        msg_wsc_control_switch,
        "switch",
        switch_surface::SwitchSurface::make,
    ),
    ComponentCatalogEntry::surface(
        "toggle",
        "Toggle",
        msg_wsc_control_toggle,
        "toggle",
        toggle_surface::ToggleSurface::make,
    ),
    ComponentCatalogEntry::surface(
        "toggle-group",
        "Toggle Group",
        msg_wsc_control_toggle_group,
        "control_group",
        toggle_group_surface::ToggleGroupSurface::make,
    ),
];

const COLLECTION_ENTRIES: &[ComponentCatalogEntry] = &[
    ComponentCatalogEntry::surface(
        "listbox",
        "List Box",
        msg_wsc_control_listbox,
        "listbox",
        listbox_surface::ListBoxSurface::make,
    ),
    ComponentCatalogEntry::surface(
        "paging-table",
        "Paging Table",
        msg_wsc_control_paging_table,
        "table",
        table_surface::TableSurface::make_paging,
    ),
    ComponentCatalogEntry::surface(
        "scrolling-table",
        "Scrolling Table",
        msg_wsc_control_scrolling_table,
        "table",
        table_surface::TableSurface::make_scrolling,
    ),
    ComponentCatalogEntry::surface(
        "tree-view",
        "Tree View",
        msg_wsc_control_tree_view,
        "tree_view",
        tree_view_surface::TreeViewSurface::make,
    ),
];

const INPUT_ENTRIES: &[ComponentCatalogEntry] = &[
    ComponentCatalogEntry::surface(
        "scrollbar",
        "Scrollbar",
        msg_wsc_control_scrollbar,
        "scrollbar",
        scrollbar_surface::ScrollbarSurface::make,
    ),
    ComponentCatalogEntry::surface(
        "slider",
        "Slider",
        msg_wsc_control_slider,
        "slider",
        slider_surface::SliderSurface::make,
    ),
    ComponentCatalogEntry::surface(
        "textarea",
        "Text Area",
        msg_wsc_control_textarea,
        "textarea",
        textarea_surface::TextAreaSurface::make,
    ),
    ComponentCatalogEntry::surface(
        "textfield",
        "Text Field",
        msg_wsc_control_textfield,
        "textfield",
        textfield_surface::TextFieldSurface::make,
    ),
];

const COLOR_ENTRIES: &[ComponentCatalogEntry] = &[
    ComponentCatalogEntry::surface(
        "color-arc",
        "Color Arc",
        msg_wsc_control_color_arc,
        "color_arc",
        radial_color_surface::RadialColorSurface::<radial_color_surface::ArcColor>::make,
    ),
    ComponentCatalogEntry::surface(
        "color-field",
        "Color Field",
        msg_wsc_control_color_field,
        "color_field",
        color_field_surface::ColorFieldSurface::<color_field_surface::RectField>::make,
    ),
    ComponentCatalogEntry::surface(
        "color-ring",
        "Color Ring",
        msg_wsc_control_color_ring,
        "color_ring",
        radial_color_surface::RadialColorSurface::<radial_color_surface::RingColor>::make,
    ),
    ComponentCatalogEntry::surface(
        "color-slider",
        "Color Slider",
        msg_wsc_control_color_slider,
        "color_slider",
        color_slider_surface::ColorSliderSurface::make,
    ),
    ComponentCatalogEntry::surface(
        "color-triangle",
        "Color Triangle",
        msg_wsc_control_color_triangle,
        "color_field",
        color_field_surface::ColorFieldSurface::<color_field_surface::TriangleField>::make,
    ),
    ComponentCatalogEntry::surface(
        "color-wheel",
        "Color Wheel",
        msg_wsc_control_color_wheel,
        "color_field",
        color_field_surface::ColorFieldSurface::<color_field_surface::WheelField>::make,
    ),
    ComponentCatalogEntry::custom(
        "color-multi-mixer",
        "Multi Mixer",
        msg_wsc_control_color_multi_mixer,
        |looks, cx| {
            Sample::Mixer(
                cx.new(|cx| color_multi_mixer::ColorMultiMixerControlExposition::new(cx, looks.shell.clone())),
            )
        },
    ),
];

const MENU_ENTRIES: &[ComponentCatalogEntry] = &[
    ComponentCatalogEntry::surface(
        "context-menu",
        "Context Menu",
        msg_wsc_control_context_menu,
        "context_menu",
        menu_surface::ContextMenuSurface::make,
    ),
    ComponentCatalogEntry::surface(
        "floating-menu",
        "Floating Menu",
        msg_wsc_control_floating_menu,
        "floating_menu",
        menu_surface::FloatingMenuSurface::make,
    ),
    ComponentCatalogEntry::surface(
        "popup-menu",
        "Popup Menu",
        msg_wsc_control_popup_menu,
        "popup_menu",
        menu_surface::PopupMenuSurface::make,
    ),
];

const LAYOUT_ENTRIES: &[ComponentCatalogEntry] = &[
    ComponentCatalogEntry::surface(
        "dock-panel",
        "Dock Panel",
        msg_wsc_control_dock_panel,
        "dock_splitter",
        layout_surface::DockPanelSurface::make,
    ),
    ComponentCatalogEntry::surface(
        "resizable-panels",
        "Resizable Panels",
        msg_wsc_control_resizable_panels,
        "resizable_panels",
        layout_surface::ResizablePanelsSurface::make,
    ),
    ComponentCatalogEntry::surface(
        "split-view-unified",
        "Split View",
        msg_wsc_control_split_view,
        "split_view",
        layout_surface::SplitViewSurface::make,
    ),
    ComponentCatalogEntry::surface(
        "slide-panel",
        "Slide Panel",
        msg_wsc_control_slide_panel,
        "slide_panel",
        slide_panel_surface::SlidePanelSurface::make,
    ),
];

const NAVIGATION_ENTRIES: &[ComponentCatalogEntry] = &[
    ComponentCatalogEntry::surface(
        "sidebar",
        "Sidebar",
        msg_wsc_control_sidebar,
        "sidebar",
        sidebar_surface::SidebarSurface::make,
    ),
    ComponentCatalogEntry::surface(
        "tabs-navigation",
        "Tabs Navigation",
        msg_wsc_control_tabs_navigation,
        "tabs",
        tabs_surface::TabsSurface::make,
    ),
];

const FEEDBACK_ENTRIES: &[ComponentCatalogEntry] = &[
    ComponentCatalogEntry::surface(
        "avatar",
        "Avatar",
        msg_wsc_control_avatar,
        "avatar",
        display_surface::DecorationSurface::make_avatar,
    ),
    ComponentCatalogEntry::surface("badge", "Badge", msg_wsc_control_badge, "badge", badge_surface::BadgeSurface::make),
    ComponentCatalogEntry::surface(
        "callout",
        "Callout",
        msg_wsc_control_callout,
        "callout",
        display_surface::DecorationSurface::make_callout,
    ),
    ComponentCatalogEntry::surface(
        "card",
        "Card",
        msg_wsc_control_card,
        "card",
        display_surface::DecorationSurface::make_card,
    ),
    ComponentCatalogEntry::surface(
        "popover",
        "Popover",
        msg_wsc_control_popover,
        "popover",
        popover_surface::PopoverSurface::make,
    ),
    ComponentCatalogEntry::surface(
        "tooltip",
        "Tooltip",
        msg_wsc_control_tooltip,
        "tooltip",
        display_surface::DecorationSurface::make_tooltip,
    ),
    ComponentCatalogEntry::surface(
        "progress",
        "Progress",
        msg_wsc_control_progress,
        "progress",
        progress_surface::ProgressSurface::make,
    ),
    ComponentCatalogEntry::surface(
        "stepper",
        "Stepper",
        msg_wsc_control_stepper,
        "stepper",
        stepper_surface::StepperSurface::make,
    ),
    ComponentCatalogEntry::surface(
        "dialog",
        "Dialog",
        msg_wsc_control_dialog,
        "overlay_window",
        dialog_surface::DialogSurface::make,
    ),
];

const SELECTION_ENTRIES: &[ComponentCatalogEntry] = &[
    ComponentCatalogEntry::surface(
        "autocomplete-textfield",
        "Autocomplete Text Field",
        msg_wsc_control_autocomplete_textfield,
        "autocomplete",
        selection_surface::AutocompleteSurface::make,
    ),
    ComponentCatalogEntry::surface(
        "combobox",
        "Combo Box",
        msg_wsc_control_combobox,
        "combobox",
        selection_surface::ComboBoxSurface::make,
    ),
    ComponentCatalogEntry::surface(
        "search-selector",
        "Search Selector",
        msg_wsc_control_search_selector,
        "search_selector",
        selection_surface::SearchSelectorSurface::make,
    ),
    ComponentCatalogEntry::surface(
        "popup-selector",
        "Selector",
        msg_wsc_control_popup_selector,
        "selector",
        selection_surface::SelectorSurface::make,
    ),
    ComponentCatalogEntry::surface(
        "selection-panel",
        "Selection Panel",
        msg_wsc_control_selection_panel,
        "selection_panel",
        selection_surface::SelectionPanelSurface::make,
    ),
    ComponentCatalogEntry::surface(
        "split-button",
        "Split Button",
        msg_wsc_control_split_button,
        "popup_menu",
        selection_surface::SplitButtonSurface::make,
    ),
];

const PROTOTYPES_ENTRIES: &[ComponentCatalogEntry] = &[ComponentCatalogEntry::custom(
    "shadow-button",
    "Shadow Button",
    msg_wsc_control_shadow_button,
    |looks, cx| Sample::ShadowButton(cx.new(|cx| shadow_button::ShadowButtonSample::new(looks.page.clone(), cx))),
)];

/// The localized name of the page a control titles `english` (see `SurfaceControl::title`).
pub(super) fn title_message(english: &str) -> Option<fn() -> Message<'static>> {
    COMPONENT_CATALOG
        .iter()
        .flat_map(|group| group.entries)
        .find(|entry| entry.label == english)
        .map(|e| e.title)
}

/// Control catalog for the Controls tab (grouped SDK families and exposition ids).
pub(super) const COMPONENT_CATALOG: &[ComponentCatalogGroup] = &[
    ComponentCatalogGroup {
        id: "command",
        label: "Command",
        title: msg_wsc_control_group_command,
        entries: COMMAND_ENTRIES,
    },
    ComponentCatalogGroup {
        id: "choice",
        label: "Choice",
        title: msg_wsc_control_group_choice,
        entries: CHOICE_ENTRIES,
    },
    ComponentCatalogGroup {
        id: "collection",
        label: "Collection",
        title: msg_wsc_control_group_collection,
        entries: COLLECTION_ENTRIES,
    },
    ComponentCatalogGroup { id: "input", label: "Input", title: msg_wsc_control_group_input, entries: INPUT_ENTRIES },
    ComponentCatalogGroup { id: "color", label: "Color", title: msg_wsc_control_group_color, entries: COLOR_ENTRIES },
    ComponentCatalogGroup { id: "menu", label: "Menu", title: msg_wsc_control_group_menu, entries: MENU_ENTRIES },
    ComponentCatalogGroup {
        id: "layout",
        label: "Layout",
        title: msg_wsc_control_group_layout,
        entries: LAYOUT_ENTRIES,
    },
    ComponentCatalogGroup {
        id: "navigation",
        label: "Navigation",
        title: msg_wsc_control_group_navigation,
        entries: NAVIGATION_ENTRIES,
    },
    ComponentCatalogGroup {
        id: "feedback",
        label: "Feedback",
        title: msg_wsc_control_group_feedback,
        entries: FEEDBACK_ENTRIES,
    },
    ComponentCatalogGroup {
        id: "selection",
        label: "Selection",
        title: msg_wsc_control_group_selection,
        entries: SELECTION_ENTRIES,
    },
    ComponentCatalogGroup {
        id: "prototypes",
        label: "Prototypes",
        title: msg_wsc_control_group_prototypes,
        entries: PROTOTYPES_ENTRIES,
    },
];
