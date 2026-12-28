//! Declarative lab screen layout. A screen fills slots; this module decides where
//! they go and how they look. See `docs/lab-screen-api.md`.
//!
//! Slot order is fixed by [`LabScreen`], not by call order:
//! crumb, title, lede, hero, caption, controls, notices, cards, panels, sections, note, credits.
//! Empty slots render nothing. Each slot carries the debug selector `"{id}-{slot}"`.
use std::sync::Arc;

use gpui::{
    AnyElement, App, Div, InteractiveElement, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div,
};
use gpui::prelude::FluentBuilder;
use xgpui_luma::{hstack, theme::LumaTextStyle};
use xgpui_luma_look_radix::Look;

use crate::theme::{ColorVizLookExt, TypographyExt};

mod card;
mod card_button;
pub(crate) mod data;
mod hero;
mod metrics;
mod numeric;
pub(crate) use numeric::Number;
mod panel;
mod scroll;
pub(crate) use scroll::{scroll_container, popup_scroll, horizontal_scroll, scrolling_list};

pub(crate) use card::LabCard;
pub(crate) use card_button::{CardWidth, card_button};
pub(crate) use hero::{ComparePane, Hero, Legend, Mark};
pub(crate) use metrics::{LabMetrics, TextRole, mono_family, readout, text, value_field_overrides};
pub(crate) use panel::{
    ChainPanel, FormRow, Panel, PanelShell, Param, ParametersPanel, PreviewPanel, form_group, form_groups, properties,
};

enum Section {
    Element(AnyElement),
    Panel(Panel),
}

enum Notice {
    Text(SharedString),
    Element(AnyElement),
}

#[derive(IntoElement)]
pub(crate) struct LabScreen {
    id: &'static str,
    look: Arc<Look>,
    crumb: Option<SharedString>,
    title: Option<SharedString>,
    title_actions: Option<AnyElement>,
    lede: Option<SharedString>,
    prose_style: Option<LumaTextStyle>,
    hero: Option<Hero>,
    player: Option<crate::lab_controls::playback::PlayerBar>,
    caption: Option<Notice>,
    controls: Vec<AnyElement>,
    actions: Vec<AnyElement>,
    notices: Vec<Notice>,
    cards: Vec<LabCard>,
    card_elements: Vec<AnyElement>,
    panels: Option<(Panel, Panel)>,
    equal_panel_widths: bool,
    full_width: bool,
    sections: Vec<Section>,
    note: Option<SharedString>,
    credits: Option<SharedString>,
}

impl LabScreen {
    pub fn new(id: &'static str, look: Arc<Look>) -> Self {
        Self {
            id,
            look,
            crumb: None,
            title: None,
            title_actions: None,
            lede: None,
            prose_style: None,
            hero: None,
            player: None,
            caption: None,
            controls: Vec::new(),
            actions: Vec::new(),
            notices: Vec::new(),
            cards: Vec::new(),
            card_elements: Vec::new(),
            panels: None,
            equal_panel_widths: false,
            full_width: false,
            sections: Vec::new(),
            note: None,
            credits: None,
        }
    }

    /// Use all available page width for wide visuals instead of the standard column cap.
    pub fn full_width(mut self, full_width: bool) -> Self {
        self.full_width = full_width;
        self
    }

    /// Breadcrumb, e.g. `("xgpui-color", "Color Spaces")`. The separator is fixed.
    pub fn crumb(mut self, owner: &str, screen: &str) -> Self {
        self.crumb = Some(format!("{owner}  /  {screen}").into());
        self
    }

    /// Screen-wide actions alongside the title, independent of the hero's controls.
    pub fn title_actions(mut self, actions: impl IntoElement) -> Self {
        self.title_actions = Some(actions.into_any_element());
        self
    }

    pub fn title(mut self, text: impl Into<SharedString>) -> Self {
        self.title = Some(text.into());
        self
    }

    /// Override the introductory paragraph and closing note on text-heavy pages.
    pub fn prose_style(mut self, style: LumaTextStyle) -> Self {
        self.prose_style = Some(style);
        self
    }

    pub fn lede(mut self, text: impl Into<SharedString>) -> Self {
        self.lede = Some(text.into());
        self
    }

    pub fn hero(mut self, hero: Hero) -> Self {
        self.hero = Some(hero);
        self
    }

    /// Attach playback to the visualization, with an optional dock for synchronized panes.
    pub fn player(mut self, player: crate::lab_controls::playback::PlayerBar) -> Self {
        self.player = Some(player);
        self
    }

    /// Live state line under the hero.
    pub fn caption(mut self, text: impl Into<SharedString>) -> Self {
        self.caption = Some(Notice::Text(text.into()));
        self
    }

    /// Live state with separately laid out values in the caption slot.
    pub fn caption_element(mut self, element: impl IntoElement) -> Self {
        self.caption = Some(Notice::Element(element.into_any_element()));
        self
    }

    /// Append one item to the wrapping control row.
    pub fn control(mut self, element: impl IntoElement) -> Self {
        self.controls.push(element.into_any_element());
        self
    }

    /// Append one action (usually a button) to the right end of the control row.
    pub fn action(mut self, element: impl IntoElement) -> Self {
        self.actions.push(element.into_any_element());
        self
    }

    /// Errors and fallbacks, under the controls. `None` adds nothing; may be called repeatedly.
    pub fn notice(mut self, text: Option<impl Into<SharedString>>) -> Self {
        self.notices.extend(text.map(|text| Notice::Text(text.into())));
        self
    }

    /// A notice that needs more than text, e.g. run progress with a bar. Same place as text notices.
    pub fn notice_element(mut self, element: impl IntoElement) -> Self {
        self.notices.push(Notice::Element(element.into_any_element()));
        self
    }

    /// Append a card-like element (e.g. a `card_button`) to the card row, sized like a `LabCard`.
    pub fn card(mut self, element: impl IntoElement) -> Self {
        self.card_elements.push(element.into_any_element());
        self
    }

    pub fn cards(mut self, cards: impl IntoIterator<Item = LabCard>) -> Self {
        self.cards.extend(cards);
        self
    }

    /// The two-panel row. The wide/narrow ratio comes from [`LabMetrics`].
    pub fn panels(mut self, wide: impl Into<Panel>, narrow: impl Into<Panel>) -> Self {
        self.panels = Some((wide.into(), narrow.into()));
        self
    }

    /// Give both panels the same sizing profile, retaining responsive wrapping.
    pub fn equal_panel_widths(mut self) -> Self {
        self.equal_panel_widths = true;
        self
    }

    /// A full-width section after the panels, for content no slot covers (e.g. Italy's photo cards).
    pub fn section(mut self, element: impl IntoElement) -> Self {
        self.sections.push(Section::Element(element.into_any_element()));
        self
    }

    /// A full-width panel after the panels, e.g. a log or a long readout.
    pub fn section_panel(mut self, panel: impl Into<Panel>) -> Self {
        self.sections.push(Section::Panel(panel.into()));
        self
    }

    /// Closing explanation at the end of the content.
    pub fn note(mut self, text: impl Into<SharedString>) -> Self {
        self.note = Some(text.into());
        self
    }

    /// Sources, licenses and provenance, last on the page.
    pub fn credits(mut self, text: impl Into<SharedString>) -> Self {
        self.credits = Some(text.into());
        self
    }
}

impl RenderOnce for LabScreen {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let metrics = LabMetrics::STANDARD;
        let look = &*self.look;
        let id = self.id;
        let slot = move |element: Div, name: &'static str| element.debug_selector(move || format!("{id}-{name}"));
        let caption = |text: SharedString, name| slot(metrics::text(look, TextRole::Caption, text), name);

        let crumb = self.crumb.map(|crumb| slot(metrics::text(look, TextRole::Crumb, crumb), "crumb"));
        let title = self.title.map(|title| {
            let title = slot(metrics::text(look, TextRole::Title, title), "title");
            match self.title_actions {
                Some(actions) => control_row().justify_between().child(title).child(actions),
                None => title,
            }
        });
        let prose = |role, text| {
            metrics::text(look, role, text).when_some(self.prose_style, |row, style| row.typography_style(style))
        };
        let lede = self.lede.map(|lede| slot(prose(TextRole::Lede, lede), "lede"));
        let header = (title.is_some() || lede.is_some())
            .then(|| slot(div().flex().flex_col().gap(metrics.header_gap), "header").children(title).children(lede));

        let mut content: Vec<Div> = Vec::new();
        // A fixed hero is a centered column: its caption sits under the visual and the control row centers.
        let responsive =
            matches!(self.hero, Some(Hero::Viewport { .. } | Hero::Photo { .. } | Hero::ViewportPanes(..)));
        let fixed = matches!(self.hero, Some(Hero::Fixed { .. }));
        let centered = fixed || matches!(self.hero, Some(Hero::Photo { .. }));
        let mut live = self.caption.map(|content| match content {
            Notice::Text(text) => caption(text, "caption"),
            Notice::Element(element) => slot(div().child(element), "caption"),
        });
        if let Some(hero) = self.hero {
            let attached = if fixed && self.player.is_none() {
                live.take()
            } else {
                None
            };
            let reserve = self.player.as_ref().map_or(gpui::px(0.), |player| player.dock_height());
            let mut stage = hero.render(look, &metrics, attached, reserve, window, cx);
            if let Some(player) = self.player {
                if player.expanded(cx) {
                    let view = div()
                        .w_full()
                        .min_h(gpui::relative(1.))
                        .flex()
                        .flex_col()
                        .justify_center()
                        .px_4()
                        .bg(look.chrome().content_background);
                    let view = player.focus_view(view, window, cx);
                    return scroll_container("player-expanded", look, window, cx)
                        .overlay(true)
                        .render(view.child(player.attach(stage.w_full())).into_any_element())
                        .bg(look.chrome().content_background)
                        .into_any_element();
                }
                stage = player.attach(stage);
            }
            content.push(slot(stage, "hero"));
        }
        content.extend(live.map(|caption| caption.when(centered, |el| el.w_full().max_w(gpui::px(600.)).mx_auto())));
        if !self.controls.is_empty() || !self.actions.is_empty() {
            // Actions stay together at the right end; the spacer pushes them there and lets the row wrap.
            let actions = (!self.actions.is_empty())
                .then(|| div().flex().items_center().gap(metrics.control_gap).children(self.actions));
            let spacer = actions.is_some().then(|| div().flex_1());
            let row = control_row().when(centered, |row| row.justify_center());
            content.push(slot(row, "controls").children(self.controls).children(spacer).children(actions));
        }
        content.extend(self.notices.into_iter().map(|notice| match notice {
            Notice::Text(text) => caption(text, "notice"),
            Notice::Element(element) => slot(div(), "notice").child(element),
        }));
        if !self.cards.is_empty() || !self.card_elements.is_empty() {
            let cards = self.cards.into_iter().map(|card| card.render(look, &metrics));
            // Hosted cards grow from the same basis as a `LabCard`, so the row stays even.
            let hosted = self.card_elements.into_iter().map(|card| {
                div().flex_1().min_w(metrics.card_min_width).flex_basis(metrics.card_min_width).child(card)
            });
            content
                .push(slot(hstack! {}.flex_wrap().gap(metrics.section_gap), "cards").children(cards).children(hosted));
        }
        if let Some((wide, narrow)) = self.panels {
            let wide_width = if self.equal_panel_widths {
                metrics.narrow_panel
            } else {
                metrics.wide_panel
            };
            let wide = sized(slot(wide.render(look, &metrics), "panel-wide"), wide_width);
            // `flex_1` keeps the narrow panel's shrink and grow at 1, as before.
            let narrow = sized(slot(narrow.render(look, &metrics).flex_1(), "panel-narrow"), metrics.narrow_panel);
            content.push(slot(hstack! { wide, narrow }.flex_wrap().gap(metrics.section_gap), "panels"));
        }
        content.extend(self.sections.into_iter().map(|section| match section {
            Section::Element(element) => slot(div(), "section").child(element),
            Section::Panel(panel) => slot(panel.render(look, &metrics), "section"),
        }));
        content.extend(self.note.map(|text| slot(prose(TextRole::Caption, text), "note")));
        content.extend(self.credits.map(|text| slot(metrics::text(look, TextRole::Fine, text), "credits")));
        let content = (!content.is_empty()).then(|| {
            slot(div().flex().flex_col().gap(metrics.section_gap).when(responsive, |el| el.flex_grow(1.)), "content")
                .children(content)
        });

        let chrome = look.chrome();
        // The existing page padding accommodates the bar without shifting centered heroes.
        scroll_container(id, look, window, cx)
            .overlay(true)
            .render(
                container()
                    .when(responsive, |el| el.min_h(gpui::relative(1.)))
                    .when(self.full_width, |container| container.max_w_full())
                    .children(crumb)
                    .children(header)
                    .children(content)
                    .into_any_element(),
            )
            .bg(chrome.content_background)
            .text_color(chrome.body_text)
            .into_any_element()
    }
}

fn sized(panel: Div, width: metrics::PanelWidth) -> Div {
    panel.flex_grow(width.grow).flex_basis(width.basis).min_w(width.min)
}

/// Rows of panels for content inside a section (e.g. one tab of a tabbed section). Panels in a row
/// share its width equally and wrap below the panel minimum. Each row's selector is `"{id}-row-{n}"`.
pub(crate) fn panel_rows(id: &'static str, look: &Look, rows: Vec<Vec<Panel>>) -> Div {
    let metrics = LabMetrics::STANDARD;
    div()
        .flex()
        .flex_col()
        .gap(metrics.section_gap)
        .children(rows.into_iter().enumerate().map(|(n, row)| {
            hstack! {}
                .flex_wrap()
                .gap(metrics.section_gap)
                .debug_selector(move || format!("{id}-row-{n}"))
                .children(row.into_iter().map(|panel| sized(panel.render(look, &metrics), metrics.narrow_panel)))
        }))
}

// Page chrome. `card_surface` and `control_row` are also used directly, e.g. by Italy's photo cards.

/// Centered content column.
pub(crate) fn container() -> Div {
    let metrics = LabMetrics::STANDARD;
    div()
        .flex()
        .flex_col()
        .w_full()
        .max_w(metrics.max_width)
        .mx_auto()
        .p(metrics.page_padding)
        .gap(metrics.part_gap)
}

/// Wrapping, vertically centered control row.
pub(crate) fn control_row() -> Div {
    div().flex().flex_wrap().items_center().gap(LabMetrics::STANDARD.control_gap)
}

/// Apply the reference switch label typography (the Radix `.lss` switch label) to a labeled control.
pub(crate) fn labeled_control(look: &Look, element: Div) -> Div {
    use xgpui_luma::style::lss::{AttrValue, ControlId, PartId, StyleKey, Value};
    let theme = look.style_theme();
    let mut key = StyleKey::new(ControlId::new("switch"));
    if let Some(size) = theme.stylesheet().config().attribute("size") {
        key = key.attr(size, AttrValue::named(look.size().key()));
    }
    let resolved = theme.resolve(&key);
    let label = resolved.part(PartId::new("label"));
    let typography = xgpui_luma::theme::LumaTextStyle {
        size: label.font_size().unwrap_or(14.0),
        line_height: label.line_height().unwrap_or(20.0),
        weight: gpui::FontWeight(label.value("font_weight").and_then(Value::as_number).unwrap_or(400.0)),
    };
    element
        .typography_style(typography)
        .font_family(gpui::SharedString::from(label.font_family().unwrap_or("").to_string()))
        .text_color(label.foreground().map(gpui::Hsla::from).unwrap_or_else(|| look.chrome().body_text))
}

/// Supporting panel surface.
pub(crate) fn panel_surface(look: &Look) -> Div {
    let chrome = look.chrome();
    div()
        .flex()
        .flex_col()
        .gap_3()
        .p_4()
        .rounded_lg()
        .bg(chrome.panel_background)
        .border_1()
        .border_color(chrome.border)
}

/// Card surface; also applied to Luma button template rows.
pub(crate) fn card_surface<V: Styled>(view: V, look: &Look) -> V {
    let chrome = look.chrome();
    view.p_3().gap_3().rounded_lg().bg(chrome.panel_background).border_1().border_color(chrome.border)
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use super::{Hero, LabScreen};
    use gpui::{Context, IntoElement, Render, TestAppContext, Window, div, prelude::*, px};

    struct Probe(bool);
    impl Render for Probe {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let screen = LabScreen::new("probe", crate::theme::default_look());
            if !self.0 {
                return screen;
            }
            screen
                .crumb("xgpui-color", "Probe")
                .title("Probe")
                .hero(Hero::full(div().w_full().h(px(120.))))
                .caption("State")
        }
    }

    struct ScrollProbe(bool);

    impl Render for ScrollProbe {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let screen = LabScreen::new("scroll-probe", crate::theme::default_look())
                .section(div().h(px(if self.0 { 900. } else { 30. })).w_full().debug_selector(|| "sheet".into()));
            div().w(px(400.)).h(px(240.)).child(screen)
        }
    }

    #[test]
    fn overflowing_page_supports_track_click_and_thumb_drag_without_a_wheel() {
        use gpui::{MouseButton, point};
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).unwrap());
        app.update(xgpui_luma::key_handling::bind_default_control_keys);
        let (probe, cx) = app.add_window_view(|window, _| {
            window.activate_window();
            ScrollProbe(true)
        });
        cx.run_until_parked();
        let initial = cx.debug_bounds("sheet").unwrap();
        cx.simulate_click(point(px(394.), px(220.)), Default::default());
        cx.run_until_parked();
        assert!(cx.debug_bounds("sheet").unwrap().top() < initial.top());
        cx.simulate_keystrokes("home");
        cx.run_until_parked();
        assert_eq!(cx.debug_bounds("sheet").unwrap().top(), initial.top());
        let start = point(px(394.), px(12.));
        let end = point(px(394.), px(145.));
        cx.simulate_mouse_down(start, MouseButton::Left, Default::default());
        cx.simulate_mouse_move(start + point(px(0.), px(8.)), MouseButton::Left, Default::default());
        cx.simulate_mouse_move(end, MouseButton::Left, Default::default());
        cx.simulate_mouse_up(end, MouseButton::Left, Default::default());
        cx.run_until_parked();
        assert!(cx.debug_bounds("sheet").unwrap().top() < initial.top() - px(240.));
        probe.update(cx, |probe, cx| {
            probe.0 = false;
            cx.notify();
        });
        cx.run_until_parked();
        let short = cx.debug_bounds("sheet").unwrap();
        assert_eq!(short.top(), initial.top());
        assert_eq!(short.size.width, initial.size.width);
        cx.simulate_click(point(px(394.), px(12.)), Default::default());
        cx.run_until_parked();
        cx.update(|window, cx| assert!(window.focused(cx).is_none(), "no scrollbar when content fits"));
    }

    #[test]
    fn filled_slots_render_and_empty_slots_do_not() {
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).unwrap());
        let (probe, cx) = app.add_window_view(|_, _| Probe(true));
        cx.run_until_parked();
        let filled = ["probe-crumb", "probe-title", "probe-hero", "probe-caption"];
        let tops = filled.map(|slot| cx.debug_bounds(slot).unwrap_or_else(|| panic!("{slot} is rendered")).top());
        assert!(tops.windows(2).all(|pair| pair[0] < pair[1]), "slots follow the fixed order");
        assert_eq!(cx.debug_bounds("probe-hero").unwrap().size.height, px(120.));
        for slot in ["probe-lede", "probe-controls", "probe-notice", "probe-cards", "probe-panels", "probe-note"] {
            assert!(cx.debug_bounds(slot).is_none(), "{slot} is empty");
        }

        probe.update(cx, |probe, cx| {
            probe.0 = false;
            cx.notify();
        });
        cx.run_until_parked();
        for slot in ["probe-crumb", "probe-header", "probe-content"] {
            assert!(cx.debug_bounds(slot).is_none(), "empty {slot} leaves nothing behind");
        }
    }
}
