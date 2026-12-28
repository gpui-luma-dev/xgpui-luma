//! Settings groups visual preferences and a read-only guide to canvas navigation.
use std::sync::Arc;

use gpui::{
    Context, Div, Entity, IntoElement, ParentElement, Render, Role, Styled, WeakEntity, Window, div, prelude::*, px,
};
use xgpui_luma::controls::button::Button;
use xgpui_luma::controls::control_group::{ControlGroup, ControlGroupEvent, ControlGroupItem};
use xgpui_luma::controls::selector::{Selector, SelectorBuilder, SelectorItem};
use xgpui_luma::prelude::HasPresenter;
use xgpui_luma::theme::ThemeMode;
use xgpui_luma_l10n::{L10nExt, Localizer};

use crate::app::XgpuiLabApp;
use crate::color_stop::{InlineColorPicker, InlineColorPickerEvent};
use crate::language::{self, MessageFn, label, messages::*};
use crate::screen::TextRole;
use crate::theme::{ColorVizLookExt, Look};
use gpui::{Hsla, Subscription, rems};
use xgpui_luma_look_radix::{self as radix, Accent, Gray, CustomColors, Paint, ButtonVariant, RadixSize};
use xgpui_luma::color::gpui_bridge;

use xgpui_color::RgbSpace;

/// Retained controls for the Visual style section.
pub(crate) struct SettingsScreen {
    look: Arc<Look>,
    app: WeakEntity<XgpuiLabApp>,
    /// Light and dark preview cards.
    modes: [(ThemeMode, Entity<Button>); 2],
    size: ControlGroup<ControlGroupItem>,
    language: ControlGroup<ControlGroupItem>,
    accent: Entity<Selector>,
    font: Entity<Selector>,
    chips: [(Field, Entity<Button>); 3],
    /// Named palettes cover both appearances. Picker edits belong to the active mode.
    accent_choice: [Option<Accent>; 2],
    neutral_edits: [Option<CustomColors>; 2],
    percent: u32,
    mode: ThemeMode,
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

const SIZES: [u32; 4] = [90, 100, 115, 130];

fn accent_label(accent: Accent) -> MessageFn {
    match accent {
        Accent::Gray => msg_settings_accent_gray,
        Accent::Gold => msg_settings_accent_gold,
        Accent::Bronze => msg_settings_accent_bronze,
        Accent::Brown => msg_settings_accent_brown,
        Accent::Yellow => msg_settings_accent_yellow,
        Accent::Amber => msg_settings_accent_amber,
        Accent::Orange => msg_settings_accent_orange,
        Accent::Tomato => msg_settings_accent_tomato,
        Accent::Red => msg_settings_accent_red,
        Accent::Ruby => msg_settings_accent_ruby,
        Accent::Crimson => msg_settings_accent_crimson,
        Accent::Pink => msg_settings_accent_pink,
        Accent::Plum => msg_settings_accent_plum,
        Accent::Purple => msg_settings_accent_purple,
        Accent::Violet => msg_settings_accent_violet,
        Accent::Iris => msg_settings_accent_iris,
        Accent::Indigo => msg_settings_accent_indigo,
        Accent::Blue => msg_settings_accent_blue,
        Accent::Cyan => msg_settings_accent_cyan,
        Accent::Teal => msg_settings_accent_teal,
        Accent::Jade => msg_settings_accent_jade,
        Accent::Green => msg_settings_accent_green,
        Accent::Grass => msg_settings_accent_grass,
        Accent::Lime => msg_settings_accent_lime,
        Accent::Mint => msg_settings_accent_mint,
        Accent::Sky => msg_settings_accent_sky,
    }
}

const FONTS: [(&str, &str); 5] = [
    ("helvetica", "Helvetica Neue"),
    ("avenir", "Avenir Next"),
    ("georgia", "Georgia"),
    ("newyork", "New York"),
    ("plexmono", "IBM Plex Mono"),
];

fn font_id(look: &Look) -> &'static str {
    let family = look.typography().font.sans.family;
    FONTS.iter().find(|(_, name)| *name == family).map_or("default", |(id, _)| *id)
}

fn set_font(look: &Look, family: &str) {
    let mut fonts = look.typography().font;
    fonts.sans.family = family.into();
    look.set_fonts(fonts);
}

fn mode_index(mode: ThemeMode) -> usize {
    usize::from(mode == ThemeMode::Dark)
}

fn accent_color(look: &Look) -> Hsla {
    look.scales().color.step(9)
}

fn field_color(look: &Look, field: Field) -> Hsla {
    match field {
        Field::Accent => accent_color(look),
        Field::Background => look.chrome().content_background,
        Field::Foreground => look.chrome().body_text,
    }
}

fn hex(color: Hsla) -> String {
    let c = color.to_rgb();
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{:02x}{:02x}{:02x}", byte(c.r), byte(c.g), byte(c.b))
}

impl SettingsScreen {
    pub(crate) fn new(look: Arc<Look>, app: WeakEntity<XgpuiLabApp>, cx: &mut Context<Self>) -> Self {
        // The title bar and retained examples can change these while Settings is hidden.
        xgpui_luma::theme::observe_theme_revision(cx, |this, cx| this.sync(cx)).detach();
        cx.observe_global::<Localizer>(|this, cx| this.sync(cx)).detach();

        let modes = [ThemeMode::Light, ThemeMode::Dark].map(|mode| {
            let (card_look, selected_look) = (look.clone(), look.clone());
            let button = Button::new(if mode == ThemeMode::Light {
                "settings-mode-light"
            } else {
                "settings-mode-dark"
            })
            .template(Arc::new(
                radix::button_template_for::<()>(&look, ButtonVariant::Ghost, Paint::gray()).with_modifier(
                    move |root, _| {
                        // The card is the control: a ring around the chosen mode.
                        let ring = if selected_look.mode() == mode {
                            accent_color(&selected_look)
                        } else {
                            selected_look.chrome().border
                        };
                        root.p(px(3.)).rounded(px(10.)).border_2().border_color(ring).h_auto()
                    },
                ),
            ))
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

        let size = crate::lab_controls::toggle_group(&look, "settings-size", RadixSize::One)
            .horizontal()
            .single_required()
            .items(SIZES.map(|n| ControlGroupItem::new(n.to_string()).label(format!("{n} %"))))
            .selected("100")
            .aria_label(language::text(msg_settings_size))
            .spawn(cx);
        cx.subscribe(&size, |this: &mut Self, _, event: &ControlGroupEvent, cx| {
            if let ControlGroupEvent::SelectionChanged { item_id, selected: true, .. } = event
                && let Some(percent) = SIZES.into_iter().find(|n| n.to_string() == item_id.as_ref())
                && this.percent != percent
            {
                this.percent = percent;
                this.app.update(cx, |app, cx| app.set_ui_scale(percent, cx)).ok();
            }
        })
        .detach();

        let language = crate::lab_controls::toggle_group(&look, "settings-language", RadixSize::One)
            .horizontal()
            .single_required()
            .items([
                ControlGroupItem::new("lang-0").label(msg_settings_language_en()),
                ControlGroupItem::new("lang-1").label(msg_settings_language_ar()),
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

        let mut accent_items: Vec<_> = Accent::ALL
            .into_iter()
            .map(|accent| SelectorItem::new(accent.as_str()).label(language::text(accent_label(accent))))
            .collect();
        accent_items.push(SelectorItem::new("custom").label(language::text(msg_settings_accent_custom)));
        let accent = SelectorBuilder::new("settings-accent")
            .template(radix::selector_template(&look))
            .items(accent_items)
            .selected_id(Accent::Orange.as_str())
            .aria_label(language::text(msg_settings_accent))
            .on_selection_changed(cx, |this: &mut Self, id, _, cx| {
                this.open = None;
                if let Some(accent) = Accent::ALL.into_iter().find(|a| a.as_str() == id.as_ref()) {
                    this.choose_accent(accent);
                    this.refresh(cx);
                } else {
                    this.accent_choice[mode_index(this.mode)] = None;
                    this.open_picker(Field::Accent, cx);
                }
            })
            .spawn(cx);

        let mut font_items = vec![SelectorItem::new("default").label(crate::language::ui("System UI"))];
        font_items.extend(FONTS.map(|(id, name)| SelectorItem::new(id).label(name)));
        let font = SelectorBuilder::new("settings-font")
            .template(radix::selector_template(&look))
            .items(font_items)
            .selected_id(font_id(&look))
            .aria_label(language::text(msg_settings_font))
            .on_selection_changed(cx, |this: &mut Self, id, _, cx| {
                let family = FONTS.iter().find(|(key, _)| *key == id.as_ref()).map(|(_, name)| *name);
                set_font(&this.look, family.unwrap_or("System UI"));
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
            .template(Arc::new(
                radix::button_template_for::<()>(&look, ButtonVariant::Ghost, Paint::gray()).with_modifier({
                    let look = look.clone();
                    move |root, _| root.rounded_full().border_1().border_color(look.chrome().border).px(px(10.))
                }),
            ))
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

        let reset = Button::new("settings-reset")
            .template(radix::button_template(&look, ButtonVariant::Solid, Paint::accent()))
            .label(msg_settings_reset())
            .aria_label(language::text(msg_settings_reset))
            .on_activate(cx, |this: &mut Self, cx| this.reset_to_default(cx))
            .spawn(cx);

        let mut this = Self {
            mode: look.mode(),
            percent: 100,
            look,
            app,
            modes,
            size,
            language,
            accent,
            font,
            chips,
            accent_choice: [Some(Accent::Orange); 2],
            neutral_edits: [None; 2],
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
        let current = field_color(&self.look, field);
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
            let mut inputs = this.look.custom_inputs().unwrap_or_else(|| CustomColors {
                accent: gpui_bridge::from_hsla(accent_color(&this.look)),
                gray: gpui_bridge::from_hsla(this.look.chrome().body_text),
                background: gpui_bridge::from_hsla(this.look.chrome().content_background),
            });
            match field {
                Field::Accent => inputs.accent = color,
                Field::Background => inputs.background = color,
                Field::Foreground => inputs.gray = color,
            }
            if let Err(error) = this.look.set_custom_colors(inputs) {
                log::warn!("Could not apply Radix colors: {error}");
                return;
            }
            if field != Field::Accent {
                this.neutral_edits[mode_index(this.mode)] = Some(inputs);
            }
            this.refresh(cx);
        });
        self.open = Some((field, picker, subscription));
        cx.notify();
    }

    fn choose_accent(&mut self, accent: Accent) {
        // set_palettes replaces both scales. Restore any user-edited neutrals in each mode.
        self.look.set_palettes(accent, Gray::Sand);
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            if let Some(mut inputs) = self.neutral_edits[mode_index(mode)] {
                self.look.set_mode(mode);
                inputs.accent = self.look.scales().color.source_step(9);
                if let Err(error) = self.look.set_custom_colors(inputs) {
                    log::warn!("Could not restore custom neutral colors: {error}");
                }
            }
        }
        self.look.set_mode(self.mode);
        self.accent_choice = [Some(accent); 2];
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
        self.look.set_palettes(Accent::Orange, Gray::Sand);
        self.accent_choice = [Some(Accent::Orange); 2];
        self.neutral_edits = [None; 2];
        self.percent = 100;
        set_font(&self.look, "System UI");
        self.open = None;
        language::set_language_index(0, cx);
        self.app
            .update(cx, |app, cx| {
                app.set_ui_scale(100, cx);
                app.set_theme_mode(ThemeMode::Dark, cx);
            })
            .ok();
        cx.notify();
    }

    /// Show the app's current settings in the controls.
    fn sync(&mut self, cx: &mut Context<Self>) {
        let (scale, language) = (self.percent.to_string(), format!("lang-{}", language::language_index(cx)));
        self.size.update(cx, |group, cx| group.set_selected_ids([scale], cx));
        self.language.update(cx, |group, cx| group.set_selected_ids([language], cx));
        if self.mode != self.look.mode() {
            self.mode = self.look.mode();
            self.open = None;
        }
        let accent = self.accent_choice[mode_index(self.mode)].map_or("custom", Accent::as_str);
        let font = font_id(&self.look);
        self.accent.update(cx, |selector, cx| selector.set_selected_id(accent, cx));
        self.font.update(cx, |selector, cx| selector.set_selected_id(font, cx));
        for button in self.modes.iter().map(|(_, b)| b).chain(self.chips.iter().map(|(_, b)| b)) {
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
        let colors = look.chrome();
        Some(gpui::deferred(
            div()
                .absolute()
                .right_0()
                .top_full()
                .mt(px(2.))
                .w(px(260.))
                .p(rems(14. / 16.))
                .rounded(px(10.))
                .bg(colors.panel_background)
                .border_1()
                .border_color(colors.border)
                .shadow_lg()
                // The popup sits over the rows below it; they must not receive its clicks.
                .occlude()
                .child(picker.clone()),
        ))
    }

    /// One settings row: the title and its help on the left, the control on the right.
    fn row(&self, title: MessageFn, help: MessageFn, control: impl IntoElement) -> Div {
        let look = &*self.look;
        div()
            .flex()
            .items_center()
            .justify_between()
            .flex_wrap()
            .gap_x(rems(1.5))
            .gap_y(rems(0.5))
            .py(rems(1.))
            .border_b_1()
            .border_color(look.chrome().border)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(rems(0.25))
                    .min_w_0()
                    .child(TextRole::Field.apply(look, div()).child(label(title)))
                    .child(TextRole::Caption.apply(look, div()).child(label(help))),
            )
            .child(div().flex_none().child(control))
    }
}

fn section_title(look: &Look, title: MessageFn) -> Div {
    div()
        .pb(rems(0.75))
        .border_b_1()
        .border_color(look.chrome().border)
        .child(TextRole::Title.apply(look, div()).child(label(title)))
}

fn navigation_guide(look: &Look, cx: &gpui::App) -> Div {
    let rows: [(MessageFn, MessageFn); 7] = [
        (msg_settings_two_finger_scroll, msg_settings_pan),
        (msg_settings_pinch, msg_settings_zoom_pointer),
        (msg_settings_mouse_wheel, msg_settings_zoom_pointer),
        (msg_settings_modified_wheel, msg_settings_zoom),
        (msg_settings_middle_drag, msg_settings_pan),
        (msg_settings_space_drag, msg_settings_pan),
        (msg_settings_object_drag, msg_settings_move_edit),
    ];
    let row = |index: usize, gesture: MessageFn, action: MessageFn| {
        let (role, style) = if index == 0 {
            (Role::ColumnHeader, TextRole::Label)
        } else {
            (Role::Cell, TextRole::Field)
        };
        let cell = |id: &'static str, message| {
            style.apply(look, div().id(id).role(role).flex_1().min_w_0()).child(label(message))
        };
        div()
            .id(("settings-gesture", index))
            .role(Role::Row)
            .debug_selector(move || format!("settings-gesture-{index}"))
            .flex()
            .items_start()
            .gap(rems(1.))
            .py(rems(0.625))
            .border_b_1()
            .border_color(look.chrome().border)
            .child(cell("gesture", gesture))
            .child(cell("action", action))
    };
    div().mt(rems(2.)).child(section_title(look, msg_settings_section_navigation)).child(
        div()
            .id("settings-navigation")
            .role(Role::Table)
            .aria_label(cx.tr_message(msg_settings_section_navigation()))
            .flex()
            .flex_col()
            .child(row(0, msg_settings_gesture, msg_settings_action))
            .children(rows.into_iter().enumerate().map(|(i, (gesture, action))| row(i + 1, gesture, action))),
    )
}

/// A color chip's face: a dot in the color and its hex value.
fn color_chip(look: &Look, field: Field) -> Div {
    let color = field_color(look, field);
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .child(div().size(px(14.)).rounded_full().bg(color).border_1().border_color(look.chrome().border))
        .child(div().font_family(crate::screen::mono_family(look)).child(hex(color).to_uppercase()))
}

/// A small drawing of the app in `mode`: a sidebar and a few lines of text.
fn mode_preview(look: &Look, mode: ThemeMode) -> Div {
    let preview = look.fork();
    preview.set_mode(mode);
    let chrome = preview.chrome();
    let (page, side, line, text) =
        (chrome.content_background, chrome.panel_background, accent_color(&preview), chrome.muted_text);
    let bar = |width: f32, color: Hsla| div().h(px(4.)).w(px(width)).rounded_full().bg(color);
    div()
        .flex()
        .w(px(120.))
        .h(px(76.))
        .rounded(px(8.))
        .bg(page)
        .border_1()
        .border_color(look.chrome().border)
        // gpui's `overflow_hidden` clips to the rectangle, not the rounded outline, so the strip
        // that touches the card's left corners carries the inner radius itself.
        .child(div().w(px(34.)).h_full().rounded_tl(px(7.)).rounded_bl(px(7.)).bg(side))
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
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = &*self.look;
        let cards = div().flex().gap(rems(0.75)).children(self.modes.iter().map(|(mode, button)| {
            div().flex().flex_col().items_center().gap(rems(6. / 16.)).child(button.clone()).child(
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
            .gap(rems(10. / 16.))
            .child(div().size(px(14.)).rounded_full().bg(accent_color(look)))
            // A custom accent shows its value; the chip opens the picker again.
            .children(self.accent_choice[mode_index(self.mode)].is_none().then(|| self.chip(Field::Accent)))
            .child(div().w(px(150.)).child(self.accent.clone()));
        crate::screen::scroll_container("settings-scroll", look, window, cx)
            .render(
                div()
                    .w_full()
                    .max_w(px(760.))
                    .mx_auto()
                    .p(rems(2.))
                    .flex()
                    .flex_col()
                    .child(section_title(look, msg_settings_section_visual))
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
                    .child(div().flex().justify_end().pt(rems(1.)).child(self.reset.clone()))
                    .child(navigation_guide(look, cx))
                    .into_any_element(),
            )
            .debug_selector(|| "visual-style".into())
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use super::*;
    use gpui::TestAppContext;

    fn check_navigation_table(cx: &mut gpui::VisualTestContext) {
        // Some Lab fonts lack the Mac Command symbol. Keep both modifier names readable.
        let shortcut = cx.update(|_, cx| cx.tr_message(msg_settings_modified_wheel()));
        assert!(shortcut.contains("Ctrl") && shortcut.contains("Command"), "{shortcut}");
        let rows = [
            "settings-gesture-0",
            "settings-gesture-1",
            "settings-gesture-2",
            "settings-gesture-3",
            "settings-gesture-4",
            "settings-gesture-5",
            "settings-gesture-6",
            "settings-gesture-7",
        ]
        .map(|id| cx.debug_bounds(id).unwrap_or_else(|| panic!("missing {id}")));
        let page = cx.debug_bounds("visual-style").unwrap();
        assert!(
            rows.iter()
                .all(|row| row.size.height > px(0.) && row.left() >= page.left() && row.right() <= page.right())
        );
        assert!(rows.windows(2).all(|pair| pair[0].bottom() <= pair[1].top()));
    }

    #[test]
    fn settings_and_toolbar_share_language_and_reset_radix_style() {
        let app = TestAppContext::single();
        // The toolbar lives in the shell window's title bar.
        let (view, mut visual) = crate::app::tests::shell_test_window(&app);
        let cx = &mut visual;
        let click = |id: &'static str, cx: &mut gpui::VisualTestContext| {
            let bounds = cx.debug_bounds(id).unwrap();
            cx.simulate_click(bounds.center(), Default::default());
            cx.run_until_parked();
        };
        click("sidebar-row-lab-settings", cx);
        cx.simulate_resize(gpui::size(px(1280.), px(2200.)));
        cx.run_until_parked();
        check_navigation_table(cx);
        click("lab-language", cx);
        let sidebar_heights = |cx: &mut gpui::VisualTestContext| {
            ["sidebar-row-Compositions", "sidebar-label-Compositions", "sidebar-row-lab-settings"]
                .map(|id| cx.debug_bounds(id).unwrap().size.height)
        };
        let initial = sidebar_heights(cx);
        let settings = cx.update(|_, cx| view.read(cx).settings.clone().unwrap());
        let look = cx.update(|_, cx| {
            assert_eq!(language::language_index(cx), 1);
            let settings = settings.read(cx);
            assert_eq!(settings.language.read(cx).selected_id().unwrap().as_str(), "lang-1");
            settings.look.clone()
        });
        let picker = settings.update(cx, |s, cx| {
            s.open_picker(Field::Background, cx);
            s.open.as_ref().unwrap().1.clone()
        });
        picker.update(cx, |_, cx| {
            cx.emit(InlineColorPickerEvent::Change(gpui_bridge::from_hsla(gpui::rgb(0x132334).into())))
        });
        cx.run_until_parked();
        settings.update(cx, |s, cx| {
            s.choose_accent(Accent::Blue);
            set_font(&s.look, "Georgia");
            s.refresh(cx);
        });
        for percent in SIZES {
            settings.update(cx, |s, cx| {
                s.size.update(cx, |_, cx| {
                    cx.emit(ControlGroupEvent::SelectionChanged {
                        item_id: percent.to_string().into(),
                        selected: true,
                        selected_ids: vec![percent.to_string().into()],
                    })
                });
            });
            cx.run_until_parked();
            let scale = percent as f32 / 100.;
            cx.update(|window, _| assert_eq!(window.rem_size(), px(16. * scale)));
            for (actual, base) in sidebar_heights(cx).into_iter().zip(initial) {
                assert!((actual - base * scale).abs() <= px(1.), "{percent}%: {base:?} -> {actual:?}");
            }
        }
        cx.simulate_resize(gpui::size(px(800.), px(2600.)));
        cx.run_until_parked();
        check_navigation_table(cx);
        assert_eq!(hex(look.chrome().content_background), "#132334");
        click("lab-theme", cx);
        assert_eq!(look.mode(), ThemeMode::Light);
        assert_eq!(look.palettes(), radix::ThemePalettes::named(Accent::Blue, Gray::Sand));
        settings.update(cx, |s, cx| s.reset_to_default(cx));
        cx.run_until_parked();
        assert_eq!(sidebar_heights(cx), initial);
        assert_eq!(look.mode(), ThemeMode::Dark);
        assert_eq!(look.palettes(), radix::ThemePalettes::named(Accent::Orange, Gray::Sand));
        assert_eq!(font_id(&look), "default");
        cx.update(|window, cx| {
            assert_eq!(window.rem_size(), px(16.));
            assert_eq!(language::language_index(cx), 0);
        });
    }
}
