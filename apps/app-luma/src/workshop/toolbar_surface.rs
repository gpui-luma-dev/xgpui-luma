//! The SDK toolbar on the design surface page (issue #376), shell only. The toolbar's `.lss`
//! (`toolbar`) styles its shell, whose one state is `:disabled`; the buttons, toggles, menus and
//! selectors inside it draw from their own `.lss`, in the stage's theme, and stay live, but aren't picked or
//! inspected here (states that belong to items are #302's to design). A language change updates the live controls in place.

use std::sync::Arc;

use gpui::{AnyElement, AnyView, App, Context, Entity, SharedString, Subscription, Window, div, prelude::*};
use lucide_svg_static::Icon as LucideIcon;
use xgpui_luma::controls::button::{Button, StyledButtonTemplate};
use xgpui_luma::controls::popup_menu::PopupMenu;
use xgpui_luma::controls::selector::Selector;
use xgpui_luma::controls::textfield::TextField;
use xgpui_luma::controls::toggle::{Toggle, ToggleData};
use xgpui_luma::prelude::UiText;
use xgpui_luma_l10n::L10nExt;
use super::choice_labels::{messages::*};
use xgpui_luma::controls::selector::SelectorItem;
use xgpui_luma::controls::toolbar::{
    StyledToolbarTheme, Toolbar, ToolbarBuilder, ToolbarEvent, ToolbarItem, ToolbarItemKind, ToolbarRenderModel,
    ToolbarRenderedItem, ToolbarTheme, ToolbarValue, ToolbarVariant, toolbar_template_with_theme,
};
use xgpui_luma::infra::menu_item::MenuItem;
use xgpui_luma::style::lss::{Resolved, Theme};
use xgpui_luma::style::{StyleBinding, ThemeSource};

use super::surface_control::{OnSurfaceEvent, StateSet, SurfaceControl, SurfaceEvent};
use super::surface_page::ControlSide;
use crate::theme::Look;

pub(super) struct ToolbarSurface {
    toolbar: Toolbar,
    items: ToolbarChildren,
}

/// The controls hosted in the toolbar, which draw from their own templates.
#[derive(Default)]
struct ToolbarChildren {
    menus: Vec<Entity<PopupMenu>>,
    selectors: Vec<Entity<Selector>>,
    toggles: Vec<Toggle>,
    buttons: Vec<Entity<Button<()>>>,
    fields: Vec<TextField>,
}

impl ToolbarChildren {
    fn bind(&self, theme: &Theme, cx: &mut App) {
        for menu in &self.menus {
            let template = super::menu_surface::popup_template(theme.clone(), None);
            menu.update(cx, |menu, cx| menu.set_template(template, cx));
        }
        for selector in &self.selectors {
            let template = super::selection_surface::selector_template(theme.clone(), None);
            selector.update(cx, |selector, cx| selector.set_template(template, cx));
        }
        for toggle in &self.toggles {
            let template = Arc::new(StyledButtonTemplate::<ToggleData>::new(theme.clone()));
            toggle.update(cx, |toggle, cx| toggle.set_template(template, cx));
        }
        for button in &self.buttons {
            let template = Arc::new(StyledButtonTemplate::<()>::new(theme.clone()));
            button.update(cx, |button, cx| button.set_template(template, cx));
        }
        for field in &self.fields {
            let template = Arc::new(super::textfield_surface::template(theme.clone()));
            field.update(cx, |field, cx| field.set_template(template, cx));
        }
    }
}

impl ToolbarSurface {
    pub(super) fn make(_: &Arc<Look>, cx: &mut Context<ControlSide>) -> Box<dyn SurfaceControl> {
        let mut items = ToolbarChildren::default();
        let toolbar = editing_toolbar(&mut items, cx);
        Box::new(Self { toolbar, items })
    }
}

/// The toolbar shell from a base theme, enabled as the toolbar is or as Design mode picks it.
struct PinnedToolbarTheme {
    base: Arc<dyn ToolbarTheme>,
    /// In Design mode, whether the shell draws enabled (`:disabled` not picked), whatever the live
    /// toolbar is.
    enabled: Option<bool>,
}

impl PinnedToolbarTheme {
    /// The `toolbar` control in `theme`.
    fn new(theme: Theme, enabled: Option<bool>) -> Self {
        let base = StyledToolbarTheme::new(StyleBinding::new("toolbar", ThemeSource::Fixed(theme)));
        Self { base: Arc::new(base), enabled }
    }
}

impl ToolbarTheme for PinnedToolbarTheme {
    fn style(&self) -> StyleBinding {
        self.base.style()
    }

    fn resolve_style(&self, enabled: bool, variant: ToolbarVariant) -> Arc<Resolved> {
        self.base.resolve_style(self.enabled.unwrap_or(enabled), variant)
    }
}

impl SurfaceControl for ToolbarSurface {
    fn title(&self) -> &'static str {
        "Toolbar"
    }

    fn view(&self) -> AnyView {
        self.toolbar.clone().into()
    }

    fn bind(&self, theme: Theme, pinned: Option<&StateSet>, cx: &mut App) {
        self.items.bind(&theme, cx);
        let enabled = pinned.map(|states| !states.has("disabled"));
        let template = toolbar_template_with_theme(Arc::new(PinnedToolbarTheme::new(theme, enabled)));
        self.toolbar.update(cx, |toolbar, cx| toolbar.set_template(template, cx));
    }

    /// The toolbar stays enabled in Design mode too: disabling it disables its items, which would draw their
    /// own `:disabled` though only the shell is designed here; the shell's `:disabled` is picked (#397).
    fn set_enabled(&self, _enabled: bool, _cx: &mut App) {}

    /// The shell's one state.
    fn template_states(&self) -> Vec<&'static str> {
        vec!["disabled"]
    }

    /// The toolbar's events are its items' clicks and changes; none sets a shell state.
    fn subscribe(&self, cx: &mut Context<ControlSide>, on_event: OnSurfaceEvent) -> Subscription {
        cx.subscribe(&self.toolbar, move |side: &mut ControlSide, _, event: &ToolbarEvent, cx| {
            if let Some(line) = format_toolbar_event(event) {
                on_event(side, SurfaceEvent { line, state: None }, cx);
            }
        })
    }

    /// The shell drawn around placeholder items.
    fn cell(
        &self,
        theme: &Theme,
        id: SharedString,
        states: &StateSet,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let template = toolbar_template_with_theme(Arc::new(PinnedToolbarTheme::new(theme.clone(), None)));
        let model = ToolbarRenderModel {
            id: &id,
            items: Vec::new(),
            enabled: !states.has("disabled"),
            variant: ToolbarVariant::Outline,
        };
        let item = |text: SharedString| ToolbarRenderedItem {
            on_bounds: None,
            kind: ToolbarItemKind::Hosted,
            element: div().px_1().child(text).into_any_element(),
        };
        let separator = || ToolbarRenderedItem {
            on_bounds: None,
            kind: ToolbarItemKind::Separator,
            element: div().into_any_element(),
        };
        let items = vec![
            item(cx.tr_message(msg_toolbar_heading())),
            item(cx.tr_message(msg_toolbar_quote())),
            separator(),
            item(cx.tr_message(msg_tab_typography())),
        ];
        template.render(&model, items, window, cx).into_any_element()
    }

    #[cfg(all(test, feature = "test-support"))]
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

/// An editing toolbar built only from SDK builders and their default themes.
fn editing_toolbar(children: &mut ToolbarChildren, cx: &mut Context<ControlSide>) -> Toolbar {
    ToolbarBuilder::new("workshop-sdk-toolbar")
        .aria_label(msg_toolbar_editor())
        .item(toolbar_menu(
            children,
            "assistant",
            msg_toolbar_assistant(),
            LucideIcon::WandSparkles,
            [
                MenuItem::new("rewrite").label(msg_toolbar_rewrite()),
                MenuItem::new("summarize").label(msg_toolbar_summarize()),
                MenuItem::new("continue").label(msg_toolbar_continue()),
            ],
            cx,
        ))
        .separator("assistant-separator")
        .item(toolbar_selector(
            children,
            "style",
            msg_toolbar_style(),
            [
                SelectorItem::new("paragraph").label(msg_toolbar_paragraph()).icon(LucideIcon::Pilcrow),
                SelectorItem::new("heading").label(msg_toolbar_heading()).icon(LucideIcon::TypeIcon),
                SelectorItem::new("quote").label(msg_toolbar_quote()).icon(LucideIcon::BookType),
            ],
            "paragraph",
            cx,
        ))
        .separator("style-separator")
        .item(toolbar_toggle(children, "bold", msg_toolbar_bold(), LucideIcon::Bold, cx))
        .item(toolbar_toggle(children, "italic", msg_toolbar_italic(), LucideIcon::Italic, cx))
        .item(toolbar_toggle(children, "underline", msg_toolbar_underline(), LucideIcon::Underline, cx))
        .item(toolbar_label_menu(
            children,
            "color",
            msg_toolbar_color_sample(),
            msg_toolbar_color(),
            [
                MenuItem::new("default").label(msg_toolbar_default()),
                MenuItem::new("muted").label(msg_toolbar_muted()),
                MenuItem::new("accent").label(msg_toolbar_accent()),
            ],
            cx,
        ))
        .separator("format-separator")
        .item(toolbar_menu(
            children,
            "alignment",
            msg_alignment(),
            LucideIcon::TextAlignStart,
            [
                MenuItem::new("left").label(msg_align_left()).icon(LucideIcon::TextAlignStart),
                MenuItem::new("center").label(msg_align_center()).icon(LucideIcon::TextAlignCenter),
                MenuItem::new("right").label(msg_align_right()).icon(LucideIcon::TextAlignEnd),
                MenuItem::new("justify").label(msg_toolbar_justify()).icon(LucideIcon::TextAlignJustify),
            ],
            cx,
        ))
        .separator("insert-separator")
        .item(toolbar_button(children, "link", msg_toolbar_link(), LucideIcon::Link, cx))
        .item(toolbar_button(children, "image", msg_toolbar_image(), LucideIcon::Image, cx))
        .item(toolbar_button(children, "video", msg_toolbar_video(), LucideIcon::Video, cx))
        .item(toolbar_menu(
            children,
            "more",
            msg_toolbar_more(),
            LucideIcon::Ellipsis,
            [
                MenuItem::new("clear").label(msg_toolbar_clear()),
                MenuItem::new("divider").label(msg_toolbar_divider()),
                MenuItem::new("comment").label(msg_toolbar_comment()),
            ],
            cx,
        ))
        .separator("code-separator")
        .item(toolbar_search(children, cx))
        .item(toolbar_button(children, "code", msg_toolbar_code(), LucideIcon::Code, cx))
        .spawn(cx)
}

fn format_toolbar_event(event: &ToolbarEvent) -> Option<String> {
    match event {
        ToolbarEvent::Activate { item_id: id } => Some(format!("ToolbarEvent::Activate {{ item_id: \"{id}\" }}")),
        ToolbarEvent::ItemValueChanged { item_id: id, value } => {
            let payload = match value {
                ToolbarValue::Bool(on) => format!("bool({on})"),
                ToolbarValue::String(value) => format!("string(\"{value}\")"),
            };
            Some(format!("ToolbarEvent::ItemValueChanged {{ item_id: \"{id}\", value: {payload} }}"))
        }
        _ => None,
    }
}

fn toolbar_menu<T: 'static>(
    children: &mut ToolbarChildren,
    id: &'static str,
    label: impl Into<UiText>,
    icon: LucideIcon,
    items: impl IntoIterator<Item = MenuItem>,
    cx: &mut Context<T>,
) -> ToolbarItem {
    let label = label.into();
    let menu = xgpui_luma::controls::popup_menu::PopupMenuBuilder::new(id)
        .label(label.clone())
        .icon(icon)
        .items(items)
        .spawn(cx);
    children.menus.push(menu.clone());
    ToolbarItem::menu_control(id, menu, cx).label(label)
}

fn toolbar_label_menu<T: 'static>(
    children: &mut ToolbarChildren,
    id: &'static str,
    label: impl Into<UiText>,
    name: impl Into<UiText>,
    items: impl IntoIterator<Item = MenuItem>,
    cx: &mut Context<T>,
) -> ToolbarItem {
    let menu = xgpui_luma::controls::popup_menu::PopupMenuBuilder::new(id).label(label).items(items).spawn(cx);
    children.menus.push(menu.clone());
    ToolbarItem::menu_control(id, menu, cx).label(name)
}

fn toolbar_selector<T: 'static>(
    children: &mut ToolbarChildren,
    id: &'static str,
    label: impl Into<UiText>,
    items: impl IntoIterator<Item = SelectorItem>,
    selected: &'static str,
    cx: &mut Context<T>,
) -> ToolbarItem {
    let label = label.into();
    let selector = xgpui_luma::controls::selector::SelectorBuilder::new(id)
        .placeholder(label.clone())
        .items(items)
        .selected_id(selected)
        .spawn(cx);
    children.selectors.push(selector.clone());
    ToolbarItem::selector_control(id, selector, cx).label(label)
}

fn toolbar_toggle<T: 'static>(
    children: &mut ToolbarChildren,
    id: &'static str,
    name: impl Into<UiText>,
    icon: LucideIcon,
    cx: &mut Context<T>,
) -> ToolbarItem {
    let toggle = xgpui_luma::controls::toggle::new(id).icon(icon).compact().spawn(cx);
    children.toggles.push(toggle.clone());
    ToolbarItem::toggle_button(id, toggle, cx).label(name)
}

fn toolbar_button<T: 'static>(
    children: &mut ToolbarChildren,
    id: &'static str,
    name: impl Into<UiText>,
    icon: LucideIcon,
    cx: &mut Context<T>,
) -> ToolbarItem {
    let button = Button::new(id)
        .role(xgpui_luma::controls::button_family::ButtonFamilyRole::Icon)
        .icon(icon)
        .compact()
        .spawn(cx);
    children.buttons.push(button.clone());
    ToolbarItem::command_button(id, button, cx).label(name)
}

fn toolbar_search(children: &mut ToolbarChildren, cx: &mut Context<ControlSide>) -> ToolbarItem {
    let field = xgpui_luma::controls::textfield::TextFieldBuilder::new("search")
        .placeholder(msg_toolbar_search())
        .spawn(cx);
    children.fields.push(field.clone());
    ToolbarItem::textfield_control("search", field, cx).label(msg_toolbar_search())
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use gpui::{Entity, TestAppContext, VisualTestContext};

    use super::*;
    use xgpui_luma::controls::toolbar::resolve_toolbar;
    use xgpui_luma::style::PartRead;
    use xgpui_luma::style::lss::{Overrides, PartId, Prop};
    use crate::workshop::surface_page::{SurfacePage, WorkMode};
    use crate::workshop::{Sample, Workshop};

    fn open(app: &mut TestAppContext) -> (Entity<Workshop>, Entity<SurfacePage>, &mut VisualTestContext) {
        app.update(|cx| {
            xgpui_luma::init(cx).unwrap();
            xgpui_luma::key_handling::bind_default_control_keys(cx);
        });
        let (workshop, cx) = app.add_window_view(|window, cx| {
            window.activate_window();
            Workshop::new(crate::theme::default_look(), cx)
        });
        workshop.update(cx, |v, cx| v.select("toolbar", cx));
        cx.run_until_parked();
        let page = cx.update(|_, cx| match &workshop.read(cx).samples["toolbar"] {
            Sample::Surface(v) => v.clone(),
            _ => panic!("the toolbar page is a design surface page"),
        });
        (workshop, page, cx)
    }

    #[test]
    fn the_toolbar_mirrors_in_place_and_design_pins_only_the_shell() {
        let mut app = TestAppContext::single();
        let (_, page, cx) = open(&mut app);
        for id in ["workshop-surface-pane", "workshop-surface-control", "style-inspector"] {
            assert!(cx.debug_bounds(id).is_some(), "{id} rendered");
        }
        assert!(cx.debug_bounds("workshop-style-column").is_none(), "no old inspector column");
        assert!(cx.debug_bounds("workshop-surface-options").is_none());
        let side = cx.update(|_, cx| page.read(cx).side());
        let toolbar = cx.update(|_, cx| {
            let surface = side.read(cx).control_as::<ToolbarSurface>().unwrap();
            surface.toolbar.clone()
        });
        let x = |cx: &mut VisualTestContext, id: &'static str| cx.debug_bounds(id).unwrap().center().x;
        assert!(x(cx, "link-icon") < x(cx, "image-icon"));
        let link = cx.debug_bounds("link-icon").unwrap().center();
        cx.simulate_click(link, Default::default());
        cx.run_until_parked();
        cx.simulate_keystrokes("right");
        cx.run_until_parked();
        cx.update(|_, cx| {
            assert_eq!(toolbar.read(cx).active_id(cx).as_deref(), Some("image"));
            crate::language::set_language(1, cx);
        });
        cx.run_until_parked();
        assert!(x(cx, "link-icon") > x(cx, "image-icon"));
        cx.update(|_, cx| assert_eq!(toolbar.read(cx).active_id(cx).as_deref(), Some("image")));
        cx.simulate_keystrokes("left space");
        cx.run_until_parked();
        cx.update(|_, cx| {
            assert_eq!(toolbar.read(cx).active_id(cx).as_deref(), Some("video"));
            assert!(side.read(cx).events_text(cx).contains("video"));
        });

        // Closed menus and selectors participate in the row. The open selector keeps focus.
        for (keys, expected) in [
            ("home", "assistant"),
            ("left", "style"),
            ("space left", "style"),
            ("down enter", "style"),
            ("left", "bold"),
            ("right", "style"),
        ] {
            cx.simulate_keystrokes(keys);
            cx.run_until_parked();
            cx.update(|_, cx| assert_eq!(toolbar.read(cx).active_id(cx).as_deref(), Some(expected), "{keys}"));
        }
        cx.update(|_, cx| assert!(side.read(cx).events_text(cx).contains("heading")));

        // Shell only: one state, :disabled, picked in Design.
        side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
        side.update(cx, |side, cx| side.choose_interaction("disabled", cx));
        cx.run_until_parked();
        assert_eq!(cx.update(|_, cx| side.read(cx).pinned()), Some(StateSet::new(["disabled"])));
        let (columns, rows) = cx.update(|_, cx| side.read(cx).matrix_labels());
        assert_eq!(columns, ["—", ":disabled"]);
        assert_eq!(rows, ["base"]);
        side.update(cx, |side, cx| side.show_matrix(cx));
        cx.run_until_parked();
        assert!(
            cx.update(|_, cx| toolbar.read(cx).is_enabled()),
            "Design keeps the items enabled, not drawn :disabled"
        );
        assert!(cx.debug_bounds("workshop-surface-matrix-cell-0-1").is_some(), "matrix cells draw the shell");
        crate::workshop::surface_page::assert_matrix_controls_apart(cx);
    }

    #[test]
    fn a_picked_state_decides_the_shell_whatever_the_live_toolbar_is() {
        // A base whose enabled and disabled shells differ (the SDK palette's happen to share a fill).
        struct Marked;
        impl ToolbarTheme for Marked {
            fn resolve_style(&self, enabled: bool, variant: ToolbarVariant) -> Arc<Resolved> {
                let radius = if enabled { 1. } else { 0. };
                let overrides = Overrides::new().set(PartId::ROOT, Prop::<f32>::new("radius"), radius);
                resolve_toolbar(&self.style().with_overrides(&overrides), true, variant)
            }
        }
        let shell = |enabled: Option<bool>, live: bool| {
            PinnedToolbarTheme { base: Arc::new(Marked), enabled }
                .resolve_style(live, ToolbarVariant::Outline)
                .root()
                .number("radius")
        };
        assert_eq!((shell(None, true), shell(None, false)), (1., 0.), "Test: drawn as the toolbar is");
        assert_eq!(shell(Some(true), false), 1., "Design without :disabled draws enabled though input is off");
        assert_eq!(shell(Some(false), true), 0., "Design with :disabled draws disabled");
    }
}
