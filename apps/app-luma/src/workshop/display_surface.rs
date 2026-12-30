//! SDK display workspaces. Tooltip uses a real attachment in Test mode and
//! the same open bubble in Design mode and the state matrix.

use std::sync::Arc;

use gpui::{AnyElement, AnyView, App, Context, Entity, SharedString, Subscription, Window, div, prelude::*, px};
use lucide_svg_static::Icon as LucideIcon;
use xgpui_luma::controls::avatar::{Avatar, StyledAvatar};
use xgpui_luma::controls::callout::{Callout, StyledCallout};
use xgpui_luma::controls::badge::{Badge, StyledBadge};
use xgpui_luma::controls::card::{self, Card, StyledCard};
use xgpui_luma::infra::{label::ReadingDirection, popup_placement::LayoutDirection};
use xgpui_luma_l10n::L10nExt;
use xgpui_luma::controls::button::{Button, StyledButtonTemplate};
use xgpui_luma::controls::tooltip::{StyledTooltipTheme, Tooltip, TooltipRenderModel, bubble, resolve_tooltip};
use xgpui_luma::prelude::TooltipEntityExt;
use xgpui_luma::style::lss::Theme;
use xgpui_luma::style::{StyleBinding, ThemeSource};

use super::choice_labels::{POSITIONS, localized_choice, messages::*, position_picker};
use crate::language;
use crate::lab_controls::{Choice, labels};
use super::surface_control::{OnSurfaceEvent, StateSet, SurfaceControl};
use super::surface_page::ControlSide;
use crate::theme::Look;

fn binding(control: &'static str, theme: &Theme) -> StyleBinding {
    StyleBinding::new(control, ThemeSource::Fixed(theme.clone()))
}

/// The app supplies its own body and a status badge in the shared footer layout.
fn card(theme: &Theme, title: bool, description: bool, cx: &App) -> AnyElement {
    let direction = ReadingDirection::of(cx);
    let style = StyledCard::new(binding("card", theme).reading_direction(direction));
    let status = div()
        .debug_selector(|| "workshop-card-status".into())
        .child(Badge::new(msg_card_status()).styled(StyledBadge::new(binding("badge", theme))));
    let footer = card::footer(&style.resolve(), status);
    let card = Card::new()
        .styled(style)
        .when(title, |card| card.title(msg_card_title()))
        .when(description, |card| card.description(msg_card_description()))
        .child(
            div()
                .debug_selector(|| "workshop-card-body".into())
                .flex()
                .when(direction == LayoutDirection::RightToLeft, |row| row.justify_end())
                .child(cx.tr_message(msg_card_day())),
        );
    // Keep both header fields wrapping in English and Arabic.
    div().w(px(216. * theme.length_scale())).child(card.into_element().child(footer)).into_any_element()
}

#[derive(Clone, Copy)]
enum Photo {
    Loaded,
    Loading,
    Unavailable,
}

impl Photo {
    fn source(self) -> gpui::ImageSource {
        // Reuse the lab's embedded photo and cache its bytes across renders.
        static FLOWERS: std::sync::LazyLock<Arc<gpui::Image>> = std::sync::LazyLock::new(|| {
            let bytes = include_bytes!("../../assets/color-labs/flowers/Flowers-sRGB.jpg");
            Arc::new(gpui::Image::from_bytes(gpui::ImageFormat::Jpeg, bytes.to_vec()))
        });
        match self {
            Self::Loaded => FLOWERS.clone().into(),
            Self::Loading => gpui::ImageSource::Custom(Arc::new(|_, _| None)),
            Self::Unavailable => {
                gpui::ImageSource::Custom(Arc::new(|_, _| Some(Err(gpui::ImageCacheError::Asset("flowers".into())))))
            }
        }
    }
}

fn avatars(theme: &Theme, photo: Photo) -> AnyElement {
    let styled = || StyledAvatar::new(binding("avatar", theme));
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .child(Avatar::new(msg_avatar_initial()).aria_label(msg_avatar_first_name()).styled(styled()))
        .child(Avatar::new(msg_avatar_initials()).aria_label(msg_avatar_full_name()).styled(styled()))
        .child(Avatar::new("").icon(LucideIcon::User).aria_label(msg_avatar_guest()).styled(styled()))
        .child(
            Avatar::new(msg_avatar_photo_initials())
                .aria_label(msg_avatar_photo_name())
                .image(photo.source())
                .styled(styled()),
        )
        .into_any_element()
}

/// Use a message long enough to wrap in both languages.
fn callout(theme: &Theme, show_icon: bool) -> AnyElement {
    let message = Callout::new(msg_callout_shipping_delay()).styled(StyledCallout::new(binding("callout", theme)));
    let message = if show_icon {
        message.icon(LucideIcon::Info)
    } else {
        message
    };
    div().w(px(320. * theme.length_scale())).child(message).into_any_element()
}

fn tooltip_target(theme: &Theme, shortcut: bool, cx: &mut Context<DecorationHost>) -> Entity<Button> {
    let tip = Tooltip::new(msg_tooltip_help()).theme(Arc::new(StyledTooltipTheme::new(binding("tooltip", theme))));
    let tip = if shortcut {
        tip.shortcut(msg_tooltip_shortcut())
    } else {
        tip
    };
    Button::new("workshop-tooltip-target")
        .label(msg_tooltip_target())
        .icon(LucideIcon::Copy)
        .template(Arc::new(StyledButtonTemplate::new(theme.clone())))
        .spawn(cx)
        .tooltip(tip, cx)
}

fn tooltip_preview(theme: &Theme, shortcut: bool, cx: &App) -> AnyElement {
    let style = binding("tooltip", theme).reading_direction(ReadingDirection::of(cx));
    bubble(&TooltipRenderModel::from_resolved(
        &resolve_tooltip(&style),
        cx.tr_message(msg_tooltip_help()),
        shortcut.then(|| cx.tr_message(msg_tooltip_shortcut())),
    ))
}

#[derive(Clone, Copy)]
enum Decoration {
    Avatar(Photo),
    Card { title: bool, description: bool },
    Callout { icon: bool },
    Tooltip { shortcut: bool },
}

impl Decoration {
    fn draw(self, theme: &Theme, cx: &App) -> AnyElement {
        match self {
            Self::Avatar(photo) => avatars(theme, photo),
            Self::Card { title, description } => card(theme, title, description, cx),
            Self::Callout { icon } => callout(theme, icon),
            Self::Tooltip { shortcut } => tooltip_preview(theme, shortcut, cx),
        }
    }
}

/// Keep the tooltip target across renders, including a change of language.
struct DecorationHost {
    target: Option<Entity<Button>>,
    theme: Option<Theme>,
    example: Decoration,
    selector: &'static str,
}

impl Render for DecorationHost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let selector = self.selector;
        let root = div().debug_selector(move || selector.into());
        match &self.target {
            Some(target) => root.child(target.clone()),
            None => root.children(self.theme.as_ref().map(|theme| self.example.draw(theme, cx))),
        }
    }
}

/// A display page with no editable interaction states.
pub(super) struct DecorationSurface {
    title: &'static str,
    host: Entity<DecorationHost>,
    options: Option<DisplayOptions>,
}

struct DisplayOptions {
    content: Choice,
    position: Option<Choice>,
}

impl DecorationSurface {
    fn make(
        title: &'static str,
        selector: &'static str,
        example: Decoration,
        cx: &mut Context<ControlSide>,
    ) -> Box<Self> {
        let host = cx.new(|_| DecorationHost { theme: None, example, selector, target: None });
        Box::new(Self { title, host, options: None })
    }

    pub(super) fn make_card(look: &Arc<Look>, cx: &mut Context<ControlSide>) -> Box<dyn SurfaceControl> {
        let mut surface =
            Self::make("Card", "workshop-sdk-card", Decoration::Card { title: true, description: true }, cx);
        let position = position_picker(
            "card-footer-position",
            language::text(msg_wsc_footer_position),
            look,
            cx,
            |side, value, cx| {
                side.set_root_property("footer_position", value, cx);
            },
        );
        let host = surface.host.clone();
        let content = localized_choice(
            "card-header",
            msg_wsc_header,
            look,
            [msg_wsc_header_none, msg_wsc_header_title, msg_wsc_header_description, msg_wsc_header_both],
            3,
            cx,
            move |_, index, cx| {
                host.update(cx, |host, cx| {
                    host.example =
                        Decoration::Card { title: matches!(index, 1 | 3), description: matches!(index, 2 | 3) };
                    cx.notify();
                });
                cx.notify();
            },
        );
        surface.options = Some(DisplayOptions { content, position: Some(position) });
        surface
    }

    pub(super) fn make_avatar(look: &Arc<Look>, cx: &mut Context<ControlSide>) -> Box<dyn SurfaceControl> {
        let mut surface = Self::make("Avatar", "workshop-sdk-avatar", Decoration::Avatar(Photo::Loaded), cx);
        let host = surface.host.clone();
        let content = localized_choice(
            "avatar-photo",
            msg_wsc_photo,
            look,
            [msg_wsc_photo_loaded, msg_wsc_photo_loading, msg_wsc_photo_unavailable],
            0,
            cx,
            move |_, index, cx| {
                host.update(cx, |host, cx| {
                    host.example = Decoration::Avatar([Photo::Loaded, Photo::Loading, Photo::Unavailable][index]);
                    cx.notify();
                });
                cx.notify();
            },
        );
        surface.options = Some(DisplayOptions { content, position: None });
        surface
    }

    pub(super) fn make_tooltip(look: &Arc<Look>, cx: &mut Context<ControlSide>) -> Box<dyn SurfaceControl> {
        let mut surface = Self::make("Tooltip", "workshop-sdk-tooltip", Decoration::Tooltip { shortcut: true }, cx);
        let position = position_picker(
            "tooltip-shortcut-position",
            language::text(msg_wsc_shortcut_position),
            look,
            cx,
            |side, value, cx| {
                side.set_root_property("shortcut_position", value, cx);
            },
        );
        let picker = position.selector.clone();
        let host = surface.host.clone();
        let content = localized_choice(
            "tooltip-content",
            msg_wsc_content,
            look,
            [msg_wsc_message, msg_wsc_message_shortcut],
            1,
            cx,
            move |_, index, cx| {
                let shortcut = index == 1;
                picker.update(cx, |picker, cx| picker.set_enabled(shortcut, cx));
                host.update(cx, |host, cx| {
                    host.example = Decoration::Tooltip { shortcut };
                    cx.notify();
                });
                cx.notify();
            },
        );
        surface.options = Some(DisplayOptions { content, position: Some(position) });
        surface
    }

    pub(super) fn make_callout(look: &Arc<Look>, cx: &mut Context<ControlSide>) -> Box<dyn SurfaceControl> {
        let mut surface = Self::make("Callout", "workshop-sdk-callout", Decoration::Callout { icon: true }, cx);
        let position = Choice::new(
            "callout-icon-position",
            language::text(msg_wsc_icon_position),
            look,
            labels(&POSITIONS),
            1,
            cx,
            |side, index, cx| side.set_root_property("icon_position", POSITIONS[index], cx),
        );
        let position_picker = position.selector.clone();
        let host = surface.host.clone();
        let content = localized_choice(
            "callout-content",
            msg_wsc_content,
            look,
            [msg_wsc_message, msg_wsc_message_icon],
            1,
            cx,
            move |_, index, cx| {
                let show_icon = index == 1;
                position_picker.update(cx, |picker, cx| picker.set_enabled(show_icon, cx));
                host.update(cx, |host, cx| {
                    host.example = Decoration::Callout { icon: show_icon };
                    cx.notify();
                });
                cx.notify();
            },
        );
        surface.options = Some(DisplayOptions { content, position: Some(position) });
        surface
    }
}

impl SurfaceControl for DecorationSurface {
    fn title(&self) -> &'static str {
        self.title
    }

    fn view(&self) -> AnyView {
        self.host.clone().into()
    }

    fn design_options(&self) -> Option<AnyElement> {
        let options = self.options.as_ref()?;
        Some(
            div()
                .flex()
                .items_center()
                .gap(px(16.))
                .child(options.content.clone())
                .children(options.position.clone())
                .into_any_element(),
        )
    }

    fn bind(&self, theme: Theme, pinned: Option<&StateSet>, cx: &mut App) {
        self.host.update(cx, |host, cx| {
            host.target = match host.example {
                Decoration::Tooltip { shortcut } if pinned.is_none() => Some(tooltip_target(&theme, shortcut, cx)),
                _ => None,
            };
            host.theme = Some(theme);
            cx.notify();
        });
    }

    /// Binding the Design preview removes the live target.
    fn set_enabled(&self, _enabled: bool, _cx: &mut App) {}

    fn template_states(&self) -> Vec<&'static str> {
        Vec::new()
    }

    /// A decoration emits no events.
    fn subscribe(&self, cx: &mut Context<ControlSide>, _on_event: OnSurfaceEvent) -> Subscription {
        cx.observe(&self.host, |_, _, _| {})
    }

    fn cell(&self, theme: &Theme, _id: SharedString, _states: &StateSet, _: &mut Window, cx: &mut App) -> AnyElement {
        self.host.read(cx).example.draw(theme, cx)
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
    use crate::workshop::tests_support::open_surface;

    #[test]
    fn the_decoration_pages_draw_and_draw_a_matrix_cell() {
        for (id, selector) in [
            ("card", "workshop-sdk-card"),
            ("avatar", "workshop-sdk-avatar"),
            ("callout", "workshop-sdk-callout"),
            ("tooltip", "workshop-sdk-tooltip"),
        ] {
            let mut app = TestAppContext::single();
            let (page, cx) = open_surface(&mut app, id);
            let side = cx.update(|_, cx| page.read(cx).side());
            assert!(cx.update(|_, cx| side.read(cx).control_as::<DecorationSurface>().is_some()), "{id}");
            let drawn = cx.debug_bounds(selector).expect("drawn");
            assert!(drawn.size.width > px(0.) && drawn.size.height > px(0.), "{id} has size: {drawn:?}");

            side.update(cx, |side, cx| side.show_matrix(cx));
            cx.run_until_parked();
            assert!(cx.debug_bounds("workshop-surface-matrix-cell-0-0").is_some(), "{id}'s matrix draws");
        }
    }

    #[test]
    fn card_header_and_footer_follow_the_live_and_matrix_settings() {
        use crate::workshop::surface_page::WorkMode;
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "card");
        let side = cx.update(|_, cx| page.read(cx).side());
        let (header, position) = cx.update(|_, cx| {
            let options = side.read(cx).control_as::<DecorationSurface>().unwrap().options.as_ref().unwrap();
            (options.content.clone(), options.position.clone().unwrap())
        });
        let footer_left = |cx: &mut gpui::VisualTestContext| {
            let row = cx.debug_bounds("card-footer").unwrap();
            let badge = cx.debug_bounds("workshop-card-status").unwrap();
            badge.center().x < row.center().x
        };
        assert!(cx.debug_bounds("workshop-surface-design-options").is_none());
        assert!(!footer_left(cx));
        cx.update(|_, cx| crate::language::set_language(1, cx));
        cx.run_until_parked();
        assert!(footer_left(cx));

        side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("workshop-surface-design-options").is_some());
        for (index, title, description) in [(0, false, false), (1, true, false), (2, false, true), (3, true, true)] {
            cx.update(|_, cx| header.select(index, cx));
            cx.run_until_parked();
            assert_eq!(cx.debug_bounds("card-header").is_some(), title || description);
            assert_eq!(cx.debug_bounds("card-title").is_some(), title);
            assert_eq!(cx.debug_bounds("card-description").is_some(), description);
            assert!(cx.debug_bounds("workshop-card-body").is_some());
        }
        for (index, rtl_left, ltr_left) in [(1, false, true), (2, true, true), (0, true, false), (3, false, false)] {
            cx.update(|_, cx| position.select(index, cx));
            cx.run_until_parked();
            assert_eq!(footer_left(cx), rtl_left, "RTL {}", POSITIONS[index]);
            cx.update(|_, cx| crate::language::set_language(0, cx));
            cx.run_until_parked();
            assert_eq!(footer_left(cx), ltr_left, "LTR {}", POSITIONS[index]);
            cx.update(|_, cx| crate::language::set_language(1, cx));
            cx.run_until_parked();
        }
        side.update(cx, |side, cx| side.show_matrix(cx));
        cx.update(|_, cx| header.select(2, cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("card-title").is_none());
        assert!(cx.debug_bounds("card-description").is_some());
        assert!(!footer_left(cx));
    }

    #[test]
    fn callout_wraps_in_both_languages_and_shares_design_choices_with_the_matrix() {
        use crate::workshop::surface_page::WorkMode;
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "callout");
        let side = cx.update(|_, cx| page.read(cx).side());
        let (content, position) = cx.update(|_, cx| {
            let surface = side.read(cx).control_as::<DecorationSurface>().unwrap();
            let options = surface.options.as_ref().unwrap();
            (options.content.clone(), options.position.clone().unwrap())
        });
        let icon_left = |cx: &mut gpui::VisualTestContext| {
            let icon = cx.debug_bounds("callout-icon").unwrap();
            let text = cx.debug_bounds("callout-text").unwrap();
            assert!(icon.center().y < text.center().y, "icon stays beside the first line");
            icon.left() < text.left()
        };
        assert!(cx.debug_bounds("workshop-surface-design-options").is_none());
        assert!(icon_left(cx));
        cx.update(|_, cx| crate::language::set_language(1, cx));
        cx.run_until_parked();
        assert!(!icon_left(cx));

        side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("workshop-surface-design-options").is_some());
        for (index, rtl_left, ltr_left) in [(2, true, true), (3, false, false), (0, true, false), (1, false, true)] {
            cx.update(|_, cx| position.select(index, cx));
            cx.run_until_parked();
            assert_eq!(icon_left(cx), rtl_left, "RTL {}", POSITIONS[index]);
            cx.update(|_, cx| crate::language::set_language(0, cx));
            cx.run_until_parked();
            assert_eq!(icon_left(cx), ltr_left, "LTR {}", POSITIONS[index]);
            cx.update(|_, cx| crate::language::set_language(1, cx));
            cx.run_until_parked();
        }
        let with_icon = cx.debug_bounds("callout-text").unwrap();
        cx.update(|_, cx| content.select(0, cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("callout-icon").is_none());
        assert!(cx.debug_bounds("callout-text").unwrap().size.width > with_icon.size.width);
        assert!(!cx.update(|_, cx| position.selector.read(cx).is_enabled()));
        side.update(cx, |side, cx| side.show_matrix(cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("callout-icon").is_none());
        cx.update(|_, cx| content.select(1, cx));
        cx.run_until_parked();
        assert!(cx.update(|_, cx| position.selector.read(cx).is_enabled()));
        assert!(!icon_left(cx));
    }

    #[test]
    fn tooltip_tracks_language_while_open_and_uses_the_design_settings_in_test_and_matrix() {
        use crate::workshop::surface_page::WorkMode;
        use gpui::Focusable;
        use std::time::Duration;
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "tooltip");
        let side = cx.update(|_, cx| page.read(cx).side());
        let (host, content, position) = cx.update(|_, cx| {
            let surface = side.read(cx).control_as::<DecorationSurface>().unwrap();
            let options = surface.options.as_ref().unwrap();
            (surface.host.clone(), options.content.clone(), options.position.clone().unwrap())
        });
        let shortcut_left = |cx: &mut gpui::VisualTestContext| {
            let text = cx.debug_bounds("tooltip-text").expect("tooltip message");
            let shortcut = cx.debug_bounds("tooltip-shortcut").expect("shortcut");
            let bubble = cx.debug_bounds("tooltip-bubble").unwrap();
            assert!(text.size.height > shortcut.size.height, "long help wraps: {text:?}, {shortcut:?}");
            assert!((bubble.size.width - px(260.)).abs() <= px(1.), "long help uses max_width: {bubble:?}");
            shortcut.left() < text.left()
        };
        assert!(cx.debug_bounds("workshop-surface-design-options").is_none());
        assert!(cx.debug_bounds("tooltip-bubble").is_none());
        let center = cx.debug_bounds("workshop-sdk-tooltip").unwrap().center();
        cx.simulate_mouse_move(center, None, gpui::Modifiers::default());
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_millis(500));
        cx.run_until_parked();
        assert!(cx.debug_bounds("tooltip-text").is_some(), "hover at {center:?} opens the attached tooltip");
        assert!(!shortcut_left(cx));
        let before = cx.debug_bounds("workshop-sdk-tooltip");
        cx.update(|_, cx| crate::language::set_language(1, cx));
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_millis(250));
        cx.run_until_parked();
        assert!(
            cx.debug_bounds("tooltip-text").is_some(),
            "changing locale keeps help visible, owner {before:?} -> {:?}",
            cx.debug_bounds("workshop-sdk-tooltip")
        );
        assert!(shortcut_left(cx));
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(cx.debug_bounds("tooltip-bubble").is_none());

        side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("workshop-surface-design-options").is_some());
        for (index, rtl_left, ltr_left) in [(0, true, false), (1, false, true), (2, true, true), (3, false, false)] {
            cx.update(|_, cx| position.select(index, cx));
            cx.run_until_parked();
            assert_eq!(shortcut_left(cx), rtl_left);
            cx.update(|_, cx| crate::language::set_language(0, cx));
            cx.run_until_parked();
            assert_eq!(shortcut_left(cx), ltr_left);
            cx.update(|_, cx| crate::language::set_language(1, cx));
            cx.run_until_parked();
        }
        cx.update(|_, cx| content.select(0, cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("tooltip-shortcut").is_none());
        assert!(!cx.update(|_, cx| position.selector.read(cx).is_enabled()));
        side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Test, cx));
        cx.run_until_parked();
        cx.simulate_mouse_move(gpui::point(px(2.), px(2.)), None, gpui::Modifiers::default());
        cx.simulate_keystrokes("right");
        cx.update(|window, cx| {
            let button = host.read(cx).target.as_ref().unwrap();
            button.read(cx).focus_handle(cx).focus(window, cx);
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("tooltip-text").is_some());
        assert!(cx.debug_bounds("tooltip-shortcut").is_none());
        side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
        cx.update(|_, cx| content.select(1, cx));
        side.update(cx, |side, cx| side.show_matrix(cx));
        cx.run_until_parked();
        assert!(!shortcut_left(cx), "fixed right in Arabic");
    }

    #[test]
    fn avatar_language_and_photo_states_follow_the_live_and_matrix_settings() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "avatar");
        let row = cx.debug_bounds("workshop-sdk-avatar").expect("the avatars are drawn");
        let diameter = {
            use xgpui_luma::style::PartRead;
            StyledAvatar::sdk().resolve().root().number("height")
        };
        assert_eq!(row.size.height, px(diameter), "a row of SDK avatars, one diameter tall");

        let side = cx.update(|_, cx| page.read(cx).side());
        let photo = cx.update(|_, cx| {
            let options = side.read(cx).control_as::<DecorationSurface>().unwrap().options.as_ref().unwrap();
            options.content.clone()
        });
        assert!(cx.debug_bounds("workshop-surface-design-options").is_none());
        assert!(cx.debug_bounds("avatar-image-unavailable").is_none());
        side.update(cx, |side, cx| side.choose_work_mode(crate::workshop::surface_page::WorkMode::Design, cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("workshop-surface-design-options").is_some());
        cx.update(|_, cx| photo.select(1, cx));
        cx.run_until_parked();
        // GPUI times image loading with Instant, then schedules its redraw on the executor.
        let delay = gpui::LOADING_DELAY + std::time::Duration::from_millis(1);
        std::thread::sleep(delay);
        cx.executor().advance_clock(delay);
        cx.run_until_parked();
        assert_eq!(cx.debug_bounds("avatar-image-loading").unwrap().size.width, px(diameter));
        cx.update(|_, cx| crate::language::set_language(1, cx));
        cx.run_until_parked();
        assert_eq!(cx.update(|_, cx| cx.tr_message(msg_avatar_initials())), "جَخ");
        assert!(cx.debug_bounds("avatar-image-loading").is_some());
        cx.update(|_, cx| photo.select(2, cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("avatar-image-loading").is_none());
        assert_eq!(cx.debug_bounds("avatar-image-unavailable").unwrap().size.width, px(diameter));
        side.update(cx, |side, cx| side.show_matrix(cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("avatar-image-unavailable").is_some());
        cx.update(|_, cx| crate::language::set_language(0, cx));
        cx.run_until_parked();
        assert_eq!(cx.update(|_, cx| cx.tr_message(msg_avatar_initials())), "JG");
        cx.update(|_, cx| photo.select(0, cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("avatar-image-unavailable").is_none());
    }

    #[test]
    fn the_callout_page_draws_the_sdk_element() {
        let mut app = TestAppContext::single();
        let (_, cx) = open_surface(&mut app, "callout");
        assert!(cx.debug_bounds("callout-text").is_some(), "the SDK callout's text is drawn");
    }
}
