//! The SDK pager on the design surface page (issue #383). Its `.lss` (`pager`) has one state,
//! `:disabled`; the page buttons inside keep the button's `.lss` and stay live. The pager's style
//! (Minimal · Edge · Numeric) and language can change without recreating the control.

use crate::language::MessageFn;
use std::sync::Arc;

use gpui::{AnyElement, AnyView, App, Context, SharedString, Subscription, Window, prelude::*};
use xgpui_luma::controls::button::{ButtonTemplate, StyledButtonTemplate};
use xgpui_luma::controls::control_group::{ControlGroup, ControlGroupEvent, ControlGroupItem};
use xgpui_luma::controls::pager::{
    self, Pager, PagerEvent, PagerIcons, PagerRenderModel, PagerStyle, PagerTemplate, PagerTemplateHandlers,
    PagerBuilder, StyledPagerTheme, ThemedPagerTemplate,
};
use xgpui_luma::style::lss::Theme;
use xgpui_luma::style::{StyleBinding, ThemeSource};

use super::surface_control::{OnSurfaceEvent, StateSet, SurfaceControl, SurfaceEvent};
use super::surface_page::ControlSide;
use crate::theme::Look;
use crate::lab_controls::{Choice, labels};
use super::choice_labels::{messages};
use xgpui_luma::infra::label::{IntegerFormatter, ReadingDirection, UiText};
use xgpui_luma::infra::popup_placement::LayoutDirection;
use xgpui_luma_l10n::{L10nExt, Localizer};

const PAGE_COUNT: usize = 12;
const PAGE_SIZE: usize = 10;
const PAGE_SIZE_OPTIONS: [usize; 3] = [10, 25, 50];

/// The style option's items.
const STYLES: [(&str, MessageFn, PagerStyle); 3] = [
    ("minimal", crate::language::messages::msg_wss_minimal, PagerStyle::Minimal),
    ("edge", crate::language::messages::msg_wss_edge, PagerStyle::MinimalEdge),
    ("numeric", crate::language::messages::msg_wss_numeric, PagerStyle::Numeric),
];

pub(super) struct PagerSurface {
    pager: Pager,
    navigation: Choice,
    /// Toggle group: Minimal · Edge · Numeric.
    style_picker: ControlGroup<ControlGroupItem>,
}

pub(super) fn page_position(page: usize, total: usize) -> UiText {
    UiText::localized(move |cx| {
        cx.tr_message(messages::msg_pager_position(
            IntegerFormatter::format(page, cx).as_ref(),
            IntegerFormatter::format(total, cx).as_ref(),
        ))
    })
}

pub(super) fn localized_pager(builder: PagerBuilder) -> PagerBuilder {
    use messages::*;
    builder
        .aria_label(msg_pager_navigation())
        .page_indicator(page_position)
        .navigation(|nav| {
            nav.first(msg_pager_first())
                .previous(msg_pager_previous())
                .next(msg_pager_next())
                .last(msg_pager_last())
                .numeric_slot_count(7)
                .show_labels(false)
        })
        .page_size(|size| size.label(msg_pager_size()))
}

impl PagerSurface {
    pub(super) fn make(look: &Arc<Look>, cx: &mut Context<ControlSide>) -> Box<dyn SurfaceControl> {
        let pager = localized_pager(pager::new("workshop-sdk-pager"))
            .page_count(PAGE_COUNT)
            .page_size(|size| size.value(PAGE_SIZE).options(PAGE_SIZE_OPTIONS))
            .spawn(cx);
        let target = pager.clone();
        let navigation = Choice::new(
            "pager-navigation",
            crate::language::messages::msg_wss_navigation(),
            look,
            labels(&["Icon only", "Icon + label"]),
            0,
            cx,
            move |_, index, cx| {
                target.update(cx, |pager, cx| {
                    let show = index == 1;
                    // Leave room for all four labels in either language.
                    let params = pager
                        .template_parameters()
                        .clone()
                        .show_navigation_labels(show)
                        .numeric_slot_count(if show { 5 } else { 7 });
                    pager.set_template_parameters(params, cx);
                });
                cx.notify();
            },
        );
        super::group_surface::localize_options(
            &navigation,
            &[crate::language::messages::msg_wss_icon_only, crate::language::messages::msg_wss_icon_label],
            cx,
        );
        let target = pager.clone();
        cx.observe_global::<Localizer>(move |_, cx| target.update(cx, |_, cx| cx.notify())).detach();
        let current = pager.read(cx).style();
        let selected = STYLES.iter().find(|(_, _, style)| *style == current).map_or("edge", |(id, _, _)| *id);
        let style_picker = crate::lab_controls::toggle_group(look.as_ref(), "workshop-surface-pager-style")
            .horizontal()
            .single_required()
            .items(STYLES.map(|(id, label, _)| ControlGroupItem::new(id).label(label())))
            .selected_ids([selected])
            .spawn(cx);
        let target = pager.clone();
        cx.subscribe(&style_picker, move |_: &mut ControlSide, _, event: &ControlGroupEvent, cx| {
            if let ControlGroupEvent::SelectionChanged { selected_ids, .. } = event
                && let Some((_, _, style)) =
                    selected_ids.first().and_then(|id| STYLES.iter().find(|(item, _, _)| *item == id.as_ref()))
            {
                let style = *style;
                target.update(cx, |pager, cx| pager.set_style(style, cx));
            }
        })
        .detach();
        Box::new(Self { pager, style_picker, navigation })
    }

    /// The SDK pager, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn pager(&self) -> Pager {
        self.pager.clone()
    }

    /// The style option, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn style_picker(&self) -> ControlGroup<ControlGroupItem> {
        self.style_picker.clone()
    }
}

/// The pager template for the `pager` control in `theme`, with the SDK's page buttons in the same theme.
fn template(theme: Theme) -> ThemedPagerTemplate {
    let binding = StyleBinding::new("pager", ThemeSource::Fixed(theme.clone()));
    let buttons: Arc<dyn ButtonTemplate<()>> = Arc::new(StyledButtonTemplate::new(theme));
    ThemedPagerTemplate::new(Arc::new(StyledPagerTheme::new(binding, Arc::new(move |_| buttons.clone()))))
}

/// Draws the base template enabled as Design mode picks it, or as the pager is.
struct PinnedPagerTemplate {
    base: ThemedPagerTemplate,
    enabled: Option<bool>,
}

impl PagerTemplate for PinnedPagerTemplate {
    fn render(
        &self,
        model: &PagerRenderModel<'_>,
        handlers: PagerTemplateHandlers,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let Some(enabled) = self.enabled else {
            return self.base.render(model, handlers, window, cx);
        };
        let pinned = PagerRenderModel { enabled, ..*model };
        self.base.render(&pinned, handlers, window, cx)
    }
}

/// Handlers that do nothing, for a State matrix cell.
fn inert_handlers() -> PagerTemplateHandlers {
    PagerTemplateHandlers {
        outside_mouse_down: Arc::new(|_, _, _| {}),
        toggle_page_size: Arc::new(|_, _, _| {}),
        set_page: Arc::new(|_, _, _, _| {}),
        set_page_size: Arc::new(|_, _, _, _| {}),
    }
}

impl SurfaceControl for PagerSurface {
    fn title(&self) -> &'static str {
        "Pager"
    }

    fn view(&self) -> AnyView {
        self.pager.clone().into()
    }

    fn bind(&self, theme: Theme, pinned: Option<&StateSet>, cx: &mut App) {
        let enabled = pinned.map(|states| !states.has("disabled"));
        let template = PinnedPagerTemplate { base: template(theme), enabled };
        self.pager.update(cx, |pager, cx| pager.set_template(Arc::new(template), cx));
    }

    fn set_enabled(&self, enabled: bool, cx: &mut App) {
        self.pager.update(cx, |pager, cx| pager.set_enabled(enabled, cx));
    }

    /// The pager's one state.
    fn template_states(&self) -> Vec<&'static str> {
        vec!["disabled"]
    }

    /// Page and page-size changes; none sets a pager state.
    fn subscribe(&self, cx: &mut Context<ControlSide>, on_event: OnSurfaceEvent) -> Subscription {
        cx.subscribe(&self.pager, move |side: &mut ControlSide, _, event: &PagerEvent, cx| {
            on_event(side, SurfaceEvent { line: format!("{event:?}"), state: None }, cx);
        })
    }

    /// The pager in the live pager's style, on its first page.
    fn cell(
        &self,
        theme: &Theme,
        id: SharedString,
        states: &StateSet,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let style = self.pager.read(cx).style();
        let parameters = self.pager.read(cx).template_parameters().clone();
        let mut icons = PagerIcons::default();
        if ReadingDirection::of(cx) == LayoutDirection::RightToLeft {
            icons.mirror();
        }
        let model = PagerRenderModel {
            id: &id,
            current_page: 0,
            page_count: PAGE_COUNT,
            page_size: PAGE_SIZE,
            page_size_options: &PAGE_SIZE_OPTIONS,
            page_size_open: false,
            page_size_active: None,
            focus_visible: false,
            enabled: !states.has("disabled"),
            style,
            info_text: None,
            info_slot: None,
            template_parameters: &parameters,
            icons: &icons,
        };
        template(theme.clone()).render(&model, inert_handlers(), window, cx)
    }

    fn options(&self) -> Option<AnyElement> {
        Some(
            gpui::div()
                .flex()
                .items_center()
                .gap(gpui::px(16.))
                .child(self.style_picker.clone())
                .into_any_element(),
        )
    }

    fn design_options(&self) -> Option<AnyElement> {
        Some(self.navigation.clone().into_any_element())
    }

    #[cfg(all(test, feature = "test-support"))]
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use gpui::TestAppContext;

    use super::*;
    use crate::workshop::surface_page::WorkMode;
    use crate::workshop::tests_support::open_surface;

    #[test]
    fn pager_mirrors_navigation_and_preserves_page_and_size_across_languages() {
        use gpui::Focusable;
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "pager");
        let side = cx.update(|_, cx| page.read(cx).side());
        let (pager, navigation) = cx.update(|_, cx| {
            let surface = side.read(cx).control_as::<PagerSurface>().unwrap();
            (surface.pager(), surface.navigation.clone())
        });
        let next = cx.debug_bounds("pager-nav-next-1").unwrap();
        assert!(next.left() > cx.debug_bounds("pager-nav-prev-0").unwrap().left());
        cx.simulate_click(next.center(), Default::default());
        cx.run_until_parked();
        cx.update(|window, cx| {
            assert_eq!(pager.read(cx).current_page(), 1);
            assert!(pager.read(cx).focus_handle(cx).is_focused(window));
        });
        cx.simulate_keystrokes("right");
        cx.run_until_parked();
        cx.update(|_, cx| {
            assert_eq!(pager.read(cx).current_page(), 2);
            crate::language::set_language(1, cx);
        });
        cx.run_until_parked();
        let next = cx.debug_bounds("pager-nav-next-3").unwrap();
        assert!(next.left() < cx.debug_bounds("pager-nav-prev-1").unwrap().left());
        cx.simulate_click(next.center(), Default::default());
        cx.run_until_parked();
        cx.update(|_, cx| assert_eq!(pager.read(cx).current_page(), 3));
        for (keys, index) in [
            ("left", 4),
            ("right", 3),
            ("end", 11),
            ("left", 11),
            ("home", 0),
            ("right", 0),
            ("pagedown", 1),
            ("pageup", 0),
        ] {
            cx.simulate_keystrokes(keys);
            cx.run_until_parked();
            cx.update(|_, cx| assert_eq!(pager.read(cx).current_page(), index, "{keys}"));
        }
        cx.simulate_keystrokes("down down escape");
        cx.run_until_parked();
        assert!(cx.debug_bounds("pager-size-1").is_none());
        cx.update(|_, cx| assert_eq!(pager.read(cx).page_size(), 10));
        cx.simulate_keystrokes("space down enter");
        cx.run_until_parked();
        cx.update(|_, cx| assert_eq!(pager.read(cx).page_size(), 25));
        cx.simulate_keystrokes("down");
        cx.run_until_parked();
        assert!(cx.debug_bounds("pager-size-1").is_some());
        let size = cx.debug_bounds("pager-size").unwrap();
        cx.simulate_click(gpui::point(size.right() + gpui::px(12.), size.center().y), Default::default());
        cx.run_until_parked();
        assert!(cx.debug_bounds("pager-size-1").is_none());
        let trigger = cx.debug_bounds("pager-size").unwrap();
        cx.simulate_click(trigger.center(), Default::default());
        cx.run_until_parked();
        let last = cx.debug_bounds("pager-size-2").unwrap();
        cx.simulate_click(last.center(), Default::default());
        cx.run_until_parked();
        cx.update(|_, cx| assert_eq!(pager.read(cx).page_size(), 50));

        pager.update(cx, |pager, cx| pager.set_style(PagerStyle::Numeric, cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("pager-page-0").unwrap().left() > cx.debug_bounds("pager-page-1").unwrap().left());
        let gap = cx.debug_bounds("pager-gap-5").unwrap();
        cx.simulate_click(gap.center(), Default::default());
        cx.run_until_parked();
        cx.update(|_, cx| {
            assert_eq!(pager.read(cx).current_page(), 5);
            crate::language::set_language(0, cx);
        });
        cx.run_until_parked();
        cx.update(|_, cx| {
            assert_eq!(pager.read(cx).current_page(), 5);
            assert_eq!(pager.read(cx).page_size(), 50);
        });
        assert!(cx.debug_bounds("pager-page-4").unwrap().left() < cx.debug_bounds("pager-page-5").unwrap().left());
        pager.update(cx, |pager, cx| pager.set_style(PagerStyle::Minimal, cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("pager-nav-first-0").is_none());
        let icon = cx.debug_bounds("pager-nav-next-6").unwrap();
        side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
        cx.update(|_, cx| navigation.select(1, cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("pager-nav-next-6").unwrap().size.width > icon.size.width);
    }

    #[test]
    fn the_pager_page_pages_and_pins_disabled_and_offers_its_styles() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "pager");
        let side = cx.update(|_, cx| page.read(cx).side());
        let (pager, picker) = cx.update(|_, cx| {
            let surface = side.read(cx).control_as::<PagerSurface>().expect("a pager");
            (surface.pager(), surface.style_picker())
        });
        assert!(cx.debug_bounds("workshop-surface-options").is_some(), "the style option is shown");

        let bounds = cx.debug_bounds("workshop-surface-control").expect("control");
        cx.simulate_click(gpui::point(bounds.right() - gpui::px(12.), bounds.center().y), Default::default());
        cx.run_until_parked();
        let text = cx.update(|_, cx| side.read(cx).events_text(cx));
        assert!(text.contains("PageChanged"), "page changes are logged: {text}");

        picker.update(cx, |_, cx| {
            cx.emit(ControlGroupEvent::SelectionChanged {
                item_id: "numeric".into(),
                selected: true,
                selected_ids: vec!["numeric".into()],
            })
        });
        cx.run_until_parked();
        cx.update(|_, cx| assert_eq!(pager.read(cx).style(), PagerStyle::Numeric));

        side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
        side.update(cx, |side, cx| side.choose_interaction("disabled", cx));
        cx.run_until_parked();
        let pinned = cx.update(|_, cx| side.read(cx).pinned()).expect("Design draws picked states");
        assert_eq!(pinned, StateSet::new(["disabled"]));

        side.update(cx, |side, cx| side.show_matrix(cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("workshop-surface-matrix-cell-0-0").is_some(), "matrix cells draw pagers");
    }

    #[test]
    fn the_page_buttons_follow_the_preview_theme() {
        use xgpui_luma::controls::button_family::ButtonFamilyRole;
        use xgpui_luma::style::PartRead;
        use xgpui_luma::theme::InteractionState;

        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "pager");
        let side = cx.update(|_, cx| page.read(cx).side());
        let dark = xgpui_luma::style::dark_theme();
        side.update(cx, |side, cx| side.control_as::<PagerSurface>().unwrap().bind(dark.clone(), None, cx));
        cx.run_until_parked();

        let button = cx.debug_bounds("pager-nav-next-1").expect("next button");
        let face = StyledButtonTemplate::<()>::new(dark).resolve_face(
            ButtonFamilyRole::Icon,
            InteractionState::default(),
            1.0,
        );
        let background = gpui::Background::from(face.root().color("background"));
        cx.update(|window, _| {
            // The button's face may sit inside its bounds, so look anywhere within them.
            let area = button.scale(window.scale_factor());
            assert!(
                window
                    .painted_quads()
                    .iter()
                    .any(|quad| area.contains(&quad.bounds.origin) && quad.background == background),
                "the next button is not painted in the preview's theme"
            );
        });
    }
}
