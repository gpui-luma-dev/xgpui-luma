//! One method per styled SDK control. Each returns a template, theme or style that follows the look.

use std::sync::Arc;

use gpui::SharedString;

use super::SdkLook;
use crate::controls::accordion::{AccordionTemplate, AccordionTheme, StyledAccordionTheme, ThemedAccordionTemplate};
use crate::controls::autocomplete::{AutocompleteTheme, StyledAutocompleteTheme};
use crate::controls::avatar::StyledAvatar;
use crate::controls::badge::StyledBadge;
use crate::controls::button::{Button, ButtonBuilder, ButtonTemplate, StyledButtonTemplate};
use crate::controls::callout::StyledCallout;
use crate::controls::card::StyledCard;
use crate::controls::checkbox::{CheckboxData, StyledCheckboxTemplate};
use crate::controls::display::color_chrome::StyledColorChrome;
use crate::controls::context_menu::{
    ContextMenuTemplate, ContextMenuTheme, StyledContextMenuTheme, ThemedContextMenuTemplate,
};
use crate::controls::control_group::{
    ControlGroupItemLike, ControlGroupTemplate, ControlGroupTheme, StyledControlGroupTheme,
    control_group_template_with_theme,
};
use crate::controls::dock_splitter::{DockSplitterTheme, StyledDockSplitterTheme};
use crate::controls::floating_menu::{FloatingMenuTheme, StyledFloatingMenuTheme};
use crate::controls::listbox::{ListBoxTemplate, StyledListBox, ThemedListBoxTemplate};
use crate::controls::overlay_window::{
    OverlayWindowTemplate, OverlayWindowTheme, StyledOverlayWindowTheme, ThemedOverlayWindowTemplate,
};
use crate::controls::pager::{PagerTemplate, PagerTheme, StyledPagerTheme, ThemedPagerTemplate};
use crate::controls::popup_menu::{
    MenuSource, PopupMenuTemplate, PopupMenuTheme, StyledPopupMenuTheme, ThemedPopupMenuTemplate,
};
use crate::controls::progress::{
    CircularProgressTemplate, LinearProgressTemplate, ProgressTemplate, ProgressTheme, StyledProgressTheme,
};
use crate::controls::radio_button::{RadioButtonData, StyledRadioButtonTemplate};
use crate::controls::radio_group::radio_group_buttons_template_with;
use crate::controls::resizable_panels::{ResizablePanelsTheme, StyledResizablePanelsTheme};
use crate::controls::scrollbar::{ScrollbarTemplate, ScrollbarTheme, StyledScrollbarTheme, ThemedScrollbarTemplate};
use crate::controls::segmented::{StyledSegmented, segmented_template};
use crate::controls::selector::{
    SelectorItemLike, SelectorTemplate, SelectorTheme, StyledSelectorTheme, ThemedSelectorTemplate,
};
use crate::controls::selector_list::{default_selector_items_template, selector_items_panel_source};
use crate::controls::sidebar::{SidebarPanelTemplate, SidebarTheme, StyledSidebarTheme, ThemedSidebarPanelTemplate};
use crate::controls::slider::{SliderTemplate, SliderTheme, StyledSliderTheme, ThemedSliderTemplate};
use crate::controls::split_button::{SplitButtonTemplate, ThemedSplitButtonTemplate};
use crate::controls::split_view::{SplitViewTheme, StyledSplitViewTheme};
use crate::controls::stepper::{StepperTemplate, StepperTheme, StyledStepperTheme, ThemedStepperTemplate};
use crate::controls::switch::{StyledSwitchTemplate, SwitchData};
use crate::controls::table::{StyledTableTheme, TableTheme};
use crate::controls::tabs::{StyledTabsTheme, TabsTemplate, TabsTheme, ThemedTabsTemplate};
use crate::controls::text::{StyledTextAreaTheme, StyledTextFieldTheme};
use crate::controls::textarea::{TextAreaTemplate, TextAreaTheme, ThemedTextAreaTemplate};
use crate::controls::textfield::{TextFieldTemplate, TextFieldTheme, ThemedTextFieldTemplate};
use crate::controls::toggle::ToggleData;
use crate::controls::toolbar::{StyledToolbarTheme, ThemedToolbarTemplate, ToolbarTemplate, ToolbarTheme};
use crate::controls::tooltip::{StyledTooltipTheme, TooltipTheme};
use crate::controls::tree_view::{StyledTreeViewTheme, ThemedTreeViewTemplate, TreeViewTemplate, TreeViewTheme};
use crate::controls::trigger_button::TriggerData;
use crate::theme::MetricTokens;

/// Buttons and choices.
impl SdkLook {
    pub fn button_template<D: Clone + 'static>(&self) -> StyledButtonTemplate<D> {
        StyledButtonTemplate::<D>::live(self.theme_provider())
    }

    /// A button builder that already uses [`Self::button_template`].
    pub fn button(&self, id: impl Into<SharedString>) -> ButtonBuilder {
        Button::new(id).template(Arc::new(self.button_template()))
    }

    pub fn trigger_button_template(&self) -> Arc<dyn ButtonTemplate<TriggerData>> {
        Arc::new(self.button_template::<TriggerData>().control("trigger_button"))
    }

    pub fn toggle_template(&self) -> Arc<dyn ButtonTemplate<ToggleData>> {
        Arc::new(self.button_template::<ToggleData>())
    }

    pub fn switch_template(&self) -> Arc<dyn ButtonTemplate<SwitchData>> {
        Arc::new(StyledSwitchTemplate::live(self.theme_provider()))
    }

    pub fn checkbox_template(&self) -> Arc<dyn ButtonTemplate<CheckboxData>> {
        Arc::new(StyledCheckboxTemplate::live(self.theme_provider()))
    }

    pub fn radio_button_template(&self) -> Arc<dyn ButtonTemplate<RadioButtonData>> {
        Arc::new(StyledRadioButtonTemplate::live(self.theme_provider()))
    }

    pub fn radio_group_template<T: ControlGroupItemLike + 'static>(&self) -> ControlGroupTemplate<T> {
        radio_group_buttons_template_with(self.binding("radio_group"), self.radio_button_template())
    }

    /// Group rows and frame, measured with `metrics`.
    pub fn control_group_theme(
        &self,
        metrics: impl Fn() -> MetricTokens + Send + Sync + 'static,
    ) -> Arc<dyn ControlGroupTheme> {
        Arc::new(StyledControlGroupTheme::new(
            self.binding("control_group"),
            self.button_template::<()>(),
            Arc::new(metrics),
        ))
    }

    pub fn control_group_template<T: ControlGroupItemLike + 'static>(&self) -> ControlGroupTemplate<T> {
        control_group_template_with_theme(self.control_group_theme(MetricTokens::default))
    }

    pub fn segmented(&self) -> StyledSegmented {
        StyledSegmented::new(self.binding("segmented"))
    }

    pub fn segmented_template<T: ControlGroupItemLike + 'static>(&self) -> ControlGroupTemplate<T> {
        segmented_template(self.segmented())
    }

    pub fn toolbar_theme(&self) -> Arc<dyn ToolbarTheme> {
        Arc::new(StyledToolbarTheme::new(self.binding("toolbar")))
    }

    pub fn toolbar_template(&self) -> Arc<dyn ToolbarTemplate> {
        Arc::new(ThemedToolbarTemplate::new(self.toolbar_theme()))
    }
}

/// Navigation.
impl SdkLook {
    pub fn tabs_theme(&self) -> Arc<dyn TabsTheme> {
        Arc::new(StyledTabsTheme::new(self.binding("tabs")))
    }

    pub fn tabs_template(&self) -> Arc<dyn TabsTemplate> {
        Arc::new(ThemedTabsTemplate::new(self.tabs_theme()))
    }

    pub fn accordion_theme(&self) -> Arc<dyn AccordionTheme> {
        Arc::new(StyledAccordionTheme::new(self.binding("accordion")))
    }

    pub fn accordion_template(&self) -> Arc<dyn AccordionTemplate> {
        Arc::new(ThemedAccordionTemplate::new(self.accordion_theme()))
    }

    /// The pager's theme; its buttons are this look's, in the `pager` variant, so a `button { variant pager }`
    /// rule styles them apart from other buttons.
    pub fn pager_theme(&self) -> Arc<dyn PagerTheme> {
        let buttons = self.clone();
        Arc::new(StyledPagerTheme::new(
            self.binding("pager"),
            Arc::new(move |_| Arc::new(buttons.button_template::<()>().variant("pager"))),
        ))
    }

    pub fn pager_template(&self) -> Arc<dyn PagerTemplate> {
        Arc::new(ThemedPagerTemplate::new(self.pager_theme()))
    }

    pub fn stepper_theme(&self) -> Arc<dyn StepperTheme> {
        Arc::new(StyledStepperTheme::new(self.binding("stepper")))
    }

    pub fn stepper_template(&self) -> Arc<dyn StepperTemplate> {
        Arc::new(ThemedStepperTemplate::new(self.stepper_theme()))
    }

    pub fn sidebar_theme(&self) -> Arc<dyn SidebarTheme> {
        Arc::new(StyledSidebarTheme::new(self.binding("sidebar")))
    }

    pub fn sidebar_template(&self) -> Arc<dyn SidebarPanelTemplate> {
        Arc::new(ThemedSidebarPanelTemplate::new_with_floating_menu_theme(
            self.sidebar_theme(),
            self.floating_menu_theme(),
        ))
    }
}

/// Collections and selection.
impl SdkLook {
    pub fn table_theme(&self) -> Arc<dyn TableTheme> {
        Arc::new(StyledTableTheme::new(self.binding("table")))
    }

    pub fn tree_view_theme(&self) -> Arc<dyn TreeViewTheme> {
        Arc::new(StyledTreeViewTheme::new(self.binding("tree_view")))
    }

    pub fn tree_view_template<T: Send + Sync + 'static>(&self) -> Arc<dyn TreeViewTemplate<T>> {
        Arc::new(ThemedTreeViewTemplate::new(self.tree_view_theme()))
    }

    pub fn listbox_template(&self) -> Arc<dyn ListBoxTemplate> {
        Arc::new(ThemedListBoxTemplate::new(StyledListBox::new(self.binding("listbox"))))
    }

    pub fn selector_theme(&self) -> Arc<dyn SelectorTheme> {
        let panel = selector_items_panel_source(self.style_source());
        Arc::new(StyledSelectorTheme::new(self.style_source(), panel))
    }

    pub fn selector_template<T: SelectorItemLike + 'static>(&self) -> Arc<dyn SelectorTemplate<T>> {
        Arc::new(ThemedSelectorTemplate::new(self.selector_theme(), default_selector_items_template::<T>()))
    }

    pub fn autocomplete_theme(&self) -> Arc<dyn AutocompleteTheme> {
        Arc::new(StyledAutocompleteTheme::new(self.binding("autocomplete"), self.menu_source()))
    }
}

/// Menus, popups and overlays.
impl SdkLook {
    /// The floating menu style for `popup_menu(..)` on the autocomplete, combobox and search selector
    /// builders.
    pub fn menu_source(&self) -> MenuSource {
        let binding = self.binding("floating_menu");
        Arc::new(move || binding.clone())
    }

    /// The style for the selection panel builder's `menu(..)`.
    pub fn selection_panel_menu_source(&self) -> MenuSource {
        let binding = self.binding("selection_panel");
        Arc::new(move || binding.clone())
    }

    pub fn floating_menu_theme(&self) -> Arc<dyn FloatingMenuTheme> {
        Arc::new(StyledFloatingMenuTheme::new(self.binding("floating_menu")))
    }

    pub fn popup_menu_theme(&self) -> Arc<dyn PopupMenuTheme> {
        Arc::new(StyledPopupMenuTheme::new(self.style_source(), self.menu_source()))
    }

    pub fn popup_menu_template(&self) -> Arc<dyn PopupMenuTemplate> {
        Arc::new(ThemedPopupMenuTemplate::new(self.popup_menu_theme()))
    }

    pub fn split_button_template(&self) -> Arc<dyn SplitButtonTemplate> {
        Arc::new(ThemedSplitButtonTemplate::new(self.popup_menu_theme()))
    }

    pub fn context_menu_theme(&self) -> Arc<dyn ContextMenuTheme> {
        Arc::new(StyledContextMenuTheme::new(self.style_source(), self.menu_source()))
    }

    pub fn context_menu_template(&self) -> Arc<dyn ContextMenuTemplate> {
        Arc::new(ThemedContextMenuTemplate::new(self.context_menu_theme()))
    }

    pub fn tooltip_theme(&self) -> Arc<dyn TooltipTheme> {
        Arc::new(StyledTooltipTheme::new(self.binding("tooltip")))
    }

    pub fn overlay_window_theme(&self) -> Arc<dyn OverlayWindowTheme> {
        Arc::new(StyledOverlayWindowTheme::new(self.binding("overlay_window")))
    }

    pub fn overlay_window_template(&self) -> Arc<dyn OverlayWindowTemplate> {
        Arc::new(ThemedOverlayWindowTemplate::new(self.overlay_window_theme()))
    }
}

/// Text and ranges.
impl SdkLook {
    pub fn textfield_theme(&self) -> Arc<dyn TextFieldTheme> {
        Arc::new(StyledTextFieldTheme::new(self.style_source()))
    }

    pub fn textfield_template(&self) -> Arc<dyn TextFieldTemplate> {
        Arc::new(ThemedTextFieldTemplate::new(self.textfield_theme()))
    }

    pub fn textarea_theme(&self) -> Arc<dyn TextAreaTheme> {
        Arc::new(StyledTextAreaTheme::new(self.style_source()))
    }

    pub fn textarea_template(&self) -> Arc<dyn TextAreaTemplate> {
        Arc::new(ThemedTextAreaTemplate::new(self.textarea_theme()))
    }

    pub fn slider_theme(&self) -> Arc<dyn SliderTheme> {
        Arc::new(StyledSliderTheme::new(self.binding("slider")))
    }

    pub fn slider_template(&self) -> Arc<dyn SliderTemplate> {
        Arc::new(ThemedSliderTemplate::new(self.slider_theme()))
    }

    pub fn progress_theme(&self) -> Arc<dyn ProgressTheme> {
        Arc::new(StyledProgressTheme::new(self.binding("progress")))
    }

    pub fn linear_progress_template(&self) -> Arc<dyn ProgressTemplate> {
        Arc::new(LinearProgressTemplate::new(self.progress_theme()))
    }

    pub fn circular_progress_template(&self) -> Arc<dyn ProgressTemplate> {
        Arc::new(CircularProgressTemplate::new(self.progress_theme()))
    }
}

/// Layout.
impl SdkLook {
    pub fn scrollbar_theme(&self) -> Arc<dyn ScrollbarTheme> {
        Arc::new(StyledScrollbarTheme::new(self.binding("scrollbar"), MetricTokens::default()))
    }

    pub fn scrollbar_template(&self) -> Arc<dyn ScrollbarTemplate> {
        Arc::new(ThemedScrollbarTemplate::new(self.scrollbar_theme()))
    }

    pub fn dock_splitter_theme(&self) -> Arc<dyn DockSplitterTheme> {
        Arc::new(StyledDockSplitterTheme::new(self.binding("dock_splitter")))
    }

    pub fn resizable_panels_theme(&self) -> Arc<dyn ResizablePanelsTheme> {
        Arc::new(StyledResizablePanelsTheme::new(self.binding("resizable_panels")))
    }

    pub fn split_view_theme(&self) -> Arc<dyn SplitViewTheme> {
        Arc::new(StyledSplitViewTheme::new(self.binding("split_view")))
    }
}

/// Display elements: pass these to the element's `styled(..)`.
impl SdkLook {
    pub fn avatar(&self) -> StyledAvatar {
        StyledAvatar::new(self.binding("avatar"))
    }

    pub fn badge(&self) -> StyledBadge {
        StyledBadge::new(self.binding("badge"))
    }

    pub fn callout(&self) -> StyledCallout {
        StyledCallout::new(self.binding("callout"))
    }

    pub fn card(&self) -> StyledCard {
        StyledCard::new(self.binding("card"))
    }

    pub fn color_chrome(&self) -> StyledColorChrome {
        StyledColorChrome::new(self.binding("color_chrome"))
    }
}
