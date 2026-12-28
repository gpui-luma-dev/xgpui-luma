//! The Settings screen: rows of a title and a line of help on the left and the control on the right,
//! grouped under a section title. Every row here changes something the app really does.
use std::sync::Arc;

use gpui::{Context, Div, Entity, IntoElement, ParentElement, Render, Styled, WeakEntity, Window, div, prelude::*, px};
use xgpui_luma::controls::button::Button;
use xgpui_luma::controls::control_group::{ControlGroup, ControlGroupEvent, ControlGroupItem};
use xgpui_luma::controls::selector::{Selector, SelectorBuilder, SelectorItem};
use xgpui_luma::prelude::HasPresenter;
use xgpui_luma::theme::ThemeMode;
use xgpui_luma_l10n::{L10nExt, Localizer, Message};

use crate::app::LumaApp;
use crate::app::workspace::INPUT_ACTIONS;
use crate::color_stop::{InlineColorPicker, InlineColorPickerEvent};
use crate::language::{self, MessageFn, label, messages::*};
use crate::screen::TextRole;
use crate::theme::{ColorVizLookExt, DEFAULT_MODE, Look, Scale, hex};
use gpui::{Hsla, Subscription};
use xgpui_color::{GamutMapping, RgbSpace};

/// The settings screen: the Visual style section.
pub(crate) struct SettingsScreen {
    look: Arc<Look>,
    app: WeakEntity<LumaApp>,
    /// Light and dark preview cards.
    modes: [(ThemeMode, Entity<Button>); 2],
    size: ControlGroup<ControlGroupItem>,
    language: ControlGroup<ControlGroupItem>,
    accent: Entity<Selector>,
    font: Entity<Selector>,
    chips: [(Field, Entity<Button>); 3],
    /// The accent selector shows "Custom": the user chose it, or the accent matches no preset.
    accent_custom: bool,
    reset: Entity<Button>,
    /// The color whose picker is open, with the picker.
    open: Option<(Field, Entity<InlineColorPicker>, Subscription)>,
}

/// A color the user picks with the color picker.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    Accent,
    Background,
    Foreground,
}

/// Accent presets: id, name and color. "default" keeps the SDK's own accent.
const ACCENTS: [(&str, MessageFn, u32); 9] = [
    ("blue", msg_settings_accent_blue, 0x0090ff),
    ("cyan", msg_settings_accent_cyan, 0x00a2c7),
    ("teal", msg_settings_accent_teal, 0x12a594),
    ("green", msg_settings_accent_green, 0x30a46c),
    ("orange", msg_settings_accent_orange, 0xf76b15),
    ("red", msg_settings_accent_red, 0xe5484d),
    ("pink", msg_settings_accent_pink, 0xd6409f),
    ("violet", msg_settings_accent_violet, 0x8e4ec6),
    ("white", msg_settings_accent_white, 0xffffff),
];

/// Font families offered for interface text besides the default, IBM Plex Sans.
const FONTS: [(&str, &str); 5] = [
    ("helvetica", "Helvetica Neue"),
    ("avenir", "Avenir Next"),
    ("georgia", "Georgia"),
    ("newyork", "New York"),
    ("plexmono", "IBM Plex Mono"),
];

/// The preset whose color is `accent`, if any.
fn preset_id(accent: Option<Hsla>) -> Option<&'static str> {
    let color = accent?;
    ACCENTS.iter().find(|(_, _, rgb)| hex(gpui::rgb(*rgb).into()) == hex(color)).map(|(id, _, _)| *id)
}

/// The accent selector's choice: a preset, "custom", or "default".
fn accent_id(accent: Option<Hsla>, custom: bool) -> &'static str {
    match (accent, custom) {
        (None, _) => "default",
        (Some(_), true) => "custom",
        (Some(color), false) => preset_id(Some(color)).unwrap_or("custom"),
    }
}

fn font_id(font: Option<String>) -> &'static str {
    font.and_then(|family| FONTS.iter().find(|(_, name)| *name == family).map(|(id, _)| *id))
        .unwrap_or("default")
}

fn scale_id(scale: Scale) -> String {
    format!("scale-{}", scale.percent())
}

impl SettingsScreen {
    pub(crate) fn new(look: Arc<Look>, app: WeakEntity<LumaApp>, cx: &mut Context<Self>) -> Self {
        // Follow a change made elsewhere: the title bar's theme button, size menu or language button.
        xgpui_luma::theme::observe_theme_revision(cx, |_, cx| cx.notify()).detach();
        cx.observe_global::<Localizer>(|this, cx| this.sync(cx)).detach();

        let modes = [ThemeMode::Light, ThemeMode::Dark].map(|mode| {
            let (card_look, selected_look) = (look.clone(), look.clone());
            let button = Button::new(if mode == ThemeMode::Light {
                "settings-mode-light"
            } else {
                "settings-mode-dark"
            })
            .template(Arc::new(look.ghost_button_template::<()>().with_modifier(move |root, _| {
                // The card is the control: a ring around the chosen mode.
                let ring = if selected_look.mode() == mode {
                    selected_look.accent(9)
                } else {
                    selected_look.chrome().border
                };
                root.p(px(3.)).rounded(px(10.)).border_2().border_color(ring).h_auto()
            })))
            .content(move |_, _| mode_preview(&card_look, mode).into_any_element())
            .aria_label(language::text(if mode == ThemeMode::Light {
                msg_settings_mode_light
            } else {
                msg_settings_mode_dark
            }))
            .on_activate(cx, move |this: &mut Self, cx| this.choose_mode(mode, cx))
            .spawn(cx);
            (mode, button)
        });

        let size = crate::lab_controls::toggle_group(&look, "settings-size")
            .horizontal()
            .single_required()
            .items(
                Scale::ALL.map(|scale| ControlGroupItem::new(scale_id(scale)).label(format!("{} %", scale.percent()))),
            )
            .selected(scale_id(look.ui_scale()))
            .aria_label(language::text(msg_settings_size))
            .spawn(cx);
        cx.subscribe(&size, |this: &mut Self, _, event: &ControlGroupEvent, cx| {
            if let ControlGroupEvent::SelectionChanged { item_id, selected: true, .. } = event
                && let Some(scale) = Scale::ALL.into_iter().find(|scale| scale_id(*scale) == item_id.as_ref())
            {
                this.app.update(cx, |app, cx| app.set_ui_scale(scale, cx)).ok();
            }
        })
        .detach();

        let language = crate::lab_controls::toggle_group(&look, "settings-language")
            .horizontal()
            .single_required()
            .items([
                ControlGroupItem::new("lang-0").label(msg_settings_language_en()),
                ControlGroupItem::new("lang-1").label(msg_settings_language_ar()),
                ControlGroupItem::new("lang-2").label(msg_settings_language_he()),
                ControlGroupItem::new("lang-3").label(msg_settings_language_fr()),
                ControlGroupItem::new("lang-4").label(msg_settings_language_zh()),
                ControlGroupItem::new("lang-5").label(msg_settings_language_de()),
            ])
            .selected("lang-0")
            .aria_label(language::text(msg_settings_language))
            .spawn(cx);
        cx.subscribe(&language, |_: &mut Self, _, event: &ControlGroupEvent, cx| {
            if let ControlGroupEvent::SelectionChanged { item_id, selected: true, .. } = event {
                let index = item_id.strip_prefix("lang-").and_then(|n| n.parse::<usize>().ok()).unwrap_or(0);
                if language::language_index(cx) != index {
                    language::set_language_index(index, cx);
                }
            }
        })
        .detach();

        let mut accent_items = vec![SelectorItem::new("default").label(language::text(msg_settings_accent_default))];
        accent_items.extend(ACCENTS.map(|(id, name, _)| SelectorItem::new(id).label(language::text(name))));
        accent_items.push(SelectorItem::new("custom").label(language::text(msg_settings_accent_custom)));
        let accent_is_custom = {
            let accent = look.customization().accent;
            accent.is_some() && preset_id(accent).is_none()
        };
        let accent = SelectorBuilder::new("settings-accent")
            .template(look.selector_template())
            .items(accent_items)
            .selected_id(accent_id(look.customization().accent, accent_is_custom))
            .aria_label(language::text(msg_settings_accent))
            .on_selection_changed(cx, |this: &mut Self, id, _, cx| {
                if id.as_ref() == "custom" {
                    // Keep the accent in use as the starting point, and open the picker on it.
                    this.accent_custom = true;
                    let current = this.look.colors().accent;
                    this.look.customize(|custom| custom.accent = Some(custom.accent.unwrap_or(current)));
                    this.refresh(cx);
                    this.open_picker(Field::Accent, cx);
                    return;
                }
                this.accent_custom = false;
                if this.open.as_ref().is_some_and(|(open, ..)| *open == Field::Accent) {
                    this.open = None;
                }
                let color =
                    ACCENTS.iter().find(|(key, _, _)| *key == id.as_ref()).map(|(_, _, rgb)| gpui::rgb(*rgb).into());
                this.look.customize(|custom| custom.accent = color);
                this.refresh(cx);
            })
            .spawn(cx);

        let mut font_items = vec![SelectorItem::new("default").label("IBM Plex Sans")];
        font_items.extend(FONTS.map(|(id, name)| SelectorItem::new(id).label(name)));
        let font = SelectorBuilder::new("settings-font")
            .template(look.selector_template())
            .items(font_items)
            .selected_id(font_id(look.font()))
            .aria_label(language::text(msg_settings_font))
            .on_selection_changed(cx, |this: &mut Self, id, _, cx| {
                let family = FONTS.iter().find(|(key, _)| *key == id.as_ref()).map(|(_, name)| (*name).to_owned());
                this.look.set_font(family);
                this.refresh(cx);
            })
            .spawn(cx);

        let chips = [Field::Accent, Field::Background, Field::Foreground].map(|field| {
            let chip_look = look.clone();
            let button = Button::new(match field {
                Field::Accent => "settings-chip-accent",
                Field::Background => "settings-chip-background",
                Field::Foreground => "settings-chip-foreground",
            })
            .template(Arc::new(look.ghost_button_template::<()>().with_modifier({
                let look = look.clone();
                move |root, _| root.rounded_full().border_1().border_color(look.chrome().border).px(px(10.))
            })))
            .content(move |_, _| color_chip(&chip_look, field).into_any_element())
            .aria_label(language::text(match field {
                Field::Accent => msg_settings_accent,
                Field::Background => msg_settings_background,
                Field::Foreground => msg_settings_foreground,
            }))
            .on_activate(cx, move |this: &mut Self, cx| this.toggle_picker(field, cx))
            .spawn(cx);
            (field, button)
        });

        let reset = look
            .button("settings-reset")
            .label(msg_settings_reset())
            .aria_label(language::text(msg_settings_reset))
            .on_activate(cx, |this: &mut Self, cx| this.reset_to_default(cx))
            .spawn(cx);

        let mut this = Self {
            look,
            app,
            modes,
            size,
            language,
            accent,
            font,
            chips,
            accent_custom: accent_is_custom,
            reset,
            open: None,
        };
        this.sync(cx);
        this
    }

    /// Apply a color or font change to the whole app.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.app.update(cx, |app, cx| app.refresh_theme(cx)).ok();
        cx.notify();
    }

    /// Open the picker for `field`, or close it when it is already open.
    fn toggle_picker(&mut self, field: Field, cx: &mut Context<Self>) {
        if self.open.as_ref().is_some_and(|(open, ..)| *open == field) {
            self.open = None;
            cx.notify();
        } else {
            self.open_picker(field, cx);
        }
    }

    fn open_picker(&mut self, field: Field, cx: &mut Context<Self>) {
        let colors = self.look.colors();
        let current = match field {
            Field::Accent => colors.accent,
            Field::Background => colors.background,
            Field::Foreground => colors.foreground,
        };
        let picker = InlineColorPicker::spawn(
            "settings-picker",
            &self.look,
            xgpui_luma::color::gpui_bridge::from_hsla(current),
            RgbSpace::Srgb,
            cx,
        );
        picker.update(cx, |picker, cx| picker.set_show_alpha(false, cx));
        let subscription = cx.subscribe(&picker, move |this: &mut Self, _, event: &InlineColorPickerEvent, cx| {
            let InlineColorPickerEvent::Change(color) = *event;
            if let Ok(mut color) = xgpui_luma::color::gpui_bridge::to_hsla(color, GamutMapping::CssLocalMinde) {
                color.a = 1.0;
                this.look.customize(|custom| match field {
                    Field::Accent => custom.accent = Some(color),
                    Field::Background => custom.background = Some(color),
                    Field::Foreground => custom.foreground = Some(color),
                });
                this.refresh(cx);
            }
        });
        self.open = Some((field, picker, subscription));
        cx.notify();
    }

    fn choose_mode(&mut self, mode: ThemeMode, cx: &mut Context<Self>) {
        if self.look.mode() != mode {
            self.app.update(cx, |app, cx| app.set_theme_mode(mode, cx)).ok();
        }
        cx.notify();
    }

    /// Put every setting on this screen back to what the app opens with: color mode, colors in both
    /// modes, font, size and language.
    fn reset_to_default(&mut self, cx: &mut Context<Self>) {
        self.look.reset_customization();
        self.accent_custom = false;
        self.open = None;
        language::set_language_index(0, cx);
        self.app
            .update(cx, |app, cx| {
                app.set_ui_scale(Scale::default(), cx);
                app.set_theme_mode(DEFAULT_MODE, cx);
            })
            .ok();
        cx.notify();
    }

    /// Show the app's current settings in the controls.
    pub(crate) fn sync(&mut self, cx: &mut Context<Self>) {
        let (scale, language) = (scale_id(self.look.ui_scale()), format!("lang-{}", language::language_index(cx)));
        self.size.update(cx, |group, cx| group.set_selected_ids([scale], cx));
        self.language.update(cx, |group, cx| group.set_selected_ids([language], cx));
        let (accent, font) =
            (accent_id(self.look.customization().accent, self.accent_custom), font_id(self.look.font()));
        self.accent.update(cx, |selector, cx| selector.set_selected_id(accent, cx));
        self.font.update(cx, |selector, cx| selector.set_selected_id(font, cx));
        for (_, button) in &self.modes {
            button.update(cx, |_, cx| cx.notify());
        }
        cx.notify();
    }

    fn chip(&self, field: Field) -> Entity<Button> {
        self.chips
            .iter()
            .find(|(chip, _)| *chip == field)
            .map(|(_, button)| button.clone())
            .expect("a chip per field")
    }

    /// A row with its color picker floating under it as a popup, above the rows below.
    fn with_popup(&self, row: Div, field: Field) -> Div {
        div().relative().child(row).children(self.picker_panel(field))
    }

    fn picker_panel(&self, field: Field) -> Option<impl IntoElement> {
        let (open, picker, _) = self.open.as_ref()?;
        if *open != field {
            return None;
        }
        let look = &*self.look;
        let colors = look.colors();
        Some(gpui::deferred(
            div()
                .absolute()
                .right_0()
                .top_full()
                .mt(px(2.))
                .w(px(260.))
                .p(px(look.space(14.)))
                .rounded(px(10.))
                .bg(colors.panel)
                .border_1()
                .border_color(colors.border)
                .shadow_lg()
                // The popup sits over the rows below it; they must not receive its clicks.
                .occlude()
                .child(picker.clone()),
        ))
    }

    /// One settings row: the title and its help on the left, the control on the right.
    fn row(&self, title: fn() -> Message<'static>, help: fn() -> Message<'static>, control: impl IntoElement) -> Div {
        let look = &*self.look;
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(look.space(24.)))
            .py(px(look.space(16.)))
            .border_b_1()
            .border_color(look.chrome().border)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(look.space(4.)))
                    .min_w_0()
                    .child(TextRole::Field.apply(look, div()).child(label(title)))
                    .child(TextRole::Caption.apply(look, div()).child(label(help))),
            )
            .child(div().flex_none().child(control))
    }
}

/// A color chip's face: a dot in the color and its hex value.
fn color_chip(look: &Look, field: Field) -> Div {
    let colors = look.colors();
    let color = match field {
        Field::Accent => colors.accent,
        Field::Background => colors.background,
        Field::Foreground => colors.foreground,
    };
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .child(div().size(px(14.)).rounded_full().bg(color).border_1().border_color(look.chrome().border))
        .child(div().font_family(crate::screen::mono_family(look)).child(hex(color).to_uppercase()))
}

/// A small drawing of the app in `mode`: a sidebar and a few lines of text.
fn mode_preview(look: &Look, mode: ThemeMode) -> Div {
    let (page, side, line, text) = match mode {
        ThemeMode::Light => (0xf7f7f9, 0xe9eaee, 0x3b4fd1, 0x9aa0ad),
        ThemeMode::Dark => (0x17181c, 0x23252b, 0x7d8cff, 0x5d6270),
    };
    let bar = |width: f32, color: u32| div().h(px(4.)).w(px(width)).rounded_full().bg(gpui::rgb(color));
    div()
        .flex()
        .w(px(120.))
        .h(px(76.))
        .rounded(px(8.))
        .bg(gpui::rgb(page))
        .border_1()
        .border_color(look.chrome().border)
        // gpui's `overflow_hidden` clips to the rectangle, not the rounded outline, so the strip
        // that touches the card's left corners carries the inner radius itself.
        .child(div().w(px(34.)).h_full().rounded_tl(px(7.)).rounded_bl(px(7.)).bg(gpui::rgb(side)))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .p(px(10.))
                .child(bar(46., text))
                .child(bar(38., text))
                .child(bar(52., line))
                .child(bar(30., text)),
        )
}

impl Render for SettingsScreen {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = &*self.look;
        let cards = div().flex().gap(px(look.space(12.))).children(self.modes.iter().map(|(mode, button)| {
            div().flex().flex_col().items_center().gap(px(look.space(6.))).child(button.clone()).child(
                TextRole::Caption.apply(
                    look,
                    div().child(cx.tr_message(if *mode == ThemeMode::Light {
                        msg_settings_mode_light()
                    } else {
                        msg_settings_mode_dark()
                    })),
                ),
            )
        }));
        // The accent selector, with a dot showing the accent in use.
        let accent = div()
            .flex()
            .items_center()
            .gap(px(look.space(10.)))
            .child(div().size(px(14.)).rounded_full().bg(look.colors().accent))
            // A custom accent shows its value; the chip opens the picker again.
            .children(self.accent_custom.then(|| self.chip(Field::Accent)))
            .child(div().w(px(150.)).child(self.accent.clone()));
        div()
            .debug_selector(|| "visual-style".into())
            .id("settings-scroll")
            .size_full()
            .overflow_y_scroll()
            .child(
                div()
                    .w_full()
                    .max_w(px(760.))
                    .mx_auto()
                    .p(px(look.space(32.)))
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .pb(px(look.space(12.)))
                            .border_b_1()
                            .border_color(look.chrome().border)
                            .child(TextRole::Title.apply(look, div()).child(label(msg_settings_section_visual))),
                    )
                    .child(self.row(msg_settings_color_mode, msg_settings_color_mode_desc, cards))
                    .child(
                        self.with_popup(self.row(msg_settings_accent, msg_settings_accent_desc, accent), Field::Accent),
                    )
                    .child(self.with_popup(
                        self.row(msg_settings_background, msg_settings_background_desc, self.chip(Field::Background)),
                        Field::Background,
                    ))
                    .child(self.with_popup(
                        self.row(msg_settings_foreground, msg_settings_foreground_desc, self.chip(Field::Foreground)),
                        Field::Foreground,
                    ))
                    .child(self.row(
                        msg_settings_font,
                        msg_settings_font_desc,
                        div().w(px(180.)).child(self.font.clone()),
                    ))
                    .child(self.row(msg_settings_size, msg_settings_size_desc, self.size.clone()))
                    .child(self.row(msg_settings_language, msg_settings_language_desc, self.language.clone()))
                    .child(div().flex().justify_end().pt(px(look.space(16.))).child(self.reset.clone()))
                    .child(
                        div()
                            .debug_selector(|| "settings-input".into())
                            .pt(px(look.space(24.)))
                            .pb(px(look.space(12.)))
                            .border_b_1()
                            .border_color(look.chrome().border)
                            .child(TextRole::Title.apply(look, div()).child(label(msg_settings_section_input))),
                    )
                    .children(INPUT_ACTIONS.iter().map(|input| {
                        let gesture = TextRole::Caption.apply(look, div()).max_w(px(360.)).child(label(input.gesture));
                        self.row(input.action, input.place, gesture)
                    })),
            )
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use super::*;
    use gpui::TestAppContext;

    #[test]
    fn reset_restores_every_setting() {
        let mut app = TestAppContext::single();
        app.update(|cx| {
            xgpui_luma::init(cx).unwrap();
            language::install_messages(cx).unwrap();
        });
        let (view, cx) = app.add_window_view(LumaApp::new);
        let settings = cx.update(|_, cx| view.update(cx, |app, cx| app.settings(cx)));
        let look = cx.update(|_, cx| settings.read(cx).look.clone());
        cx.run_until_parked();

        cx.update(|_, cx| {
            view.update(cx, |app, cx| {
                app.set_theme_mode(ThemeMode::Light, cx);
                app.set_ui_scale(Scale::ALL[3], cx);
            });
            look.customize(|custom| custom.accent = Some(gpui::rgb(0xf76b15).into()));
            look.set_font(Some("Georgia".into()));
            language::set_language_index(2, cx);
        });
        cx.run_until_parked();

        cx.update(|_, cx| settings.update(cx, |settings, cx| settings.reset_to_default(cx)));
        cx.run_until_parked();

        cx.update(|_, cx| {
            assert!(look.mode() == DEFAULT_MODE);
            assert!(look.ui_scale() == Scale::default());
            assert!(look.customization().is_default());
            assert_eq!(look.font(), None);
            assert_eq!(language::language_index(cx), 0);
        });
    }
}
