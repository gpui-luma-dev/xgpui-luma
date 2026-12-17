//! Same retained checkboxes across locale, argument and placement changes.
use std::sync::Arc;

use gpui::{App, Context, Render, Window, div, prelude::*, px};
use xgpui_luma::{controls::checkbox::Checkbox, infra::popup_placement::LayoutDirection, prelude::Label};
use xgpui_luma_l10n::{self as l10n, L10nExt, Localizer};
use xgpui_luma_look_radix::{self as radix, Look};
use xgpui_luma::controls::checkbox::{self, StyledCheckboxTemplate};
use xgpui_luma::theme::ThemeMode;

use crate::lab_controls::{Choice, labels};
use crate::screen::{ComparePane, Hero, LabScreen, PanelShell, TextRole, text};

mod messages {
    include!(concat!(env!("OUT_DIR"), "/messages.rs"));
}

use messages::{msg_digest, msg_notifications, msg_notifications_description, msg_select_all};

const CATALOGS: [(&str, &str); 3] = [
    ("en", include_str!("../locales/en.ftl")),
    ("fr", include_str!("../locales/fr.ftl")),
    ("ar", include_str!("../locales/ar.ftl")),
];
const COUNTS: [i32; 3] = [1, 2, 12];

fn install(cx: &mut App) -> Result<(), l10n::Error> {
    if cx.try_global::<Localizer>().is_none() {
        let mut localizer = Localizer::new("en".parse()?);
        for (tag, resource) in CATALOGS {
            localizer.add_resource(&tag.parse()?, resource)?;
        }
        l10n::install(localizer, cx)?;
    }
    Ok(())
}

fn notifications(count: i32, position: usize) -> Label {
    let label = Label::new(msg_notifications()).description(msg_notifications_description(count));
    match position {
        1 => label.before(),
        2 => label.left(),
        3 => label.right(),
        _ => label.after(),
    }
}

pub(super) struct CheckboxLabels {
    look: Arc<Look>,
    examples: [[Checkbox; 3]; 2],
    language: Choice,
    projects: Choice,
    placement: Choice,
    count: i32,
    position: usize,
    changes: usize,
}

impl CheckboxLabels {
    pub(super) fn new(look: Arc<Look>, cx: &mut Context<Self>) -> Self {
        install(cx).expect("the checked Lab catalogs load");
        // Read only the shell's light/dark preference. The SDK pane uses no look styles.
        let shell = look.clone();
        let sdk = Arc::new(StyledCheckboxTemplate::live(Arc::new(move || match shell.mode() {
            ThemeMode::Light => xgpui_luma::style::default_theme(),
            ThemeMode::Dark => xgpui_luma::style::dark_theme(),
        })));
        let selected = CATALOGS
            .iter()
            .position(|(tag, _)| cx.locale().is_some_and(|l| l.language_tag() == *tag))
            .unwrap_or(0);
        let language = Choice::new(
            "labels-language",
            "Language",
            &look,
            labels(&["English", "Français", "العربية"]),
            selected,
            cx,
            |this, index, cx| {
                l10n::set_locale(CATALOGS[index].0.parse().expect("catalog locale"), cx);
                this.sync_direction(cx);
            },
        );
        let projects =
            Choice::new("labels-count", "Projects", &look, labels(&["1", "2", "12"]), 2, cx, |this, index, cx| {
                this.count = COUNTS[index];
                this.update_labels(cx);
            });
        let placement = Choice::new(
            "labels-placement",
            "Placement",
            &look,
            labels(&["After", "Before", "Left", "Right"]),
            0,
            cx,
            |this, index, cx| {
                this.position = index;
                this.update_labels(cx);
            },
        );
        let examples = [
            [
                radix::Checkbox::new("radix-notifications")
                    .look(&look)
                    .label(notifications(12, 0))
                    .on_value_changed(cx, Self::changed)
                    .spawn(cx),
                radix::Checkbox::new("radix-digest")
                    .look(&look)
                    .label(msg_digest())
                    .enabled(false)
                    .checked(true)
                    .spawn(cx),
                radix::Checkbox::new("radix-all")
                    .look(&look)
                    .indicator_only()
                    .accessible_name(msg_select_all())
                    .on_value_changed(cx, Self::changed)
                    .spawn(cx),
            ],
            [
                checkbox::new("sdk-notifications")
                    .template(sdk.clone())
                    .label(notifications(12, 0))
                    .on_value_changed(cx, Self::changed)
                    .spawn(cx),
                checkbox::new("sdk-digest")
                    .template(sdk.clone())
                    .label(msg_digest())
                    .enabled(false)
                    .with_data(true)
                    .spawn(cx),
                checkbox::new("sdk-all")
                    .template(sdk)
                    .indicator_only()
                    .accessible_name(msg_select_all())
                    .on_value_changed(cx, Self::changed)
                    .spawn(cx),
            ],
        ];
        let page = Self { look, examples, language, projects, placement, count: 12, position: 0, changes: 0 };
        page.sync_direction(cx);
        page
    }

    fn changed(&mut self, _: bool, cx: &mut Context<Self>) {
        self.changes += 1;
        cx.notify();
    }

    fn update_labels(&self, cx: &mut Context<Self>) {
        for [control, ..] in &self.examples {
            control.update(cx, |checkbox, cx| checkbox.set_label(notifications(self.count, self.position), cx));
        }
        cx.notify();
    }

    // Keep the Lab shell's menus and popups in their own direction.
    fn sync_direction(&self, cx: &mut Context<Self>) {
        let direction = match cx.layout_direction() {
            l10n::LayoutDirection::Ltr => LayoutDirection::LeftToRight,
            l10n::LayoutDirection::Rtl => LayoutDirection::RightToLeft,
        };
        for control in self.examples.iter().flatten() {
            control.update(cx, |checkbox, cx| checkbox.set_direction(Some(direction), cx));
        }
        cx.notify();
    }

    pub(super) fn leave(&self, cx: &mut Context<Self>) {
        for choice in [&self.language, &self.projects, &self.placement] {
            choice.selector.update(cx, |selector, cx| selector.dismiss(cx));
        }
    }
}

impl Render for CheckboxLabels {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pane = |title, [control, disabled, all]: &[Checkbox; 3]| {
            let rows = div()
                .flex()
                .flex_col()
                .items_start()
                .gap_5()
                .p_5()
                .min_w_0()
                .child(div().max_w(px(290.)).w_full().child(control.clone()))
                .child(disabled.clone())
                .child(div().flex().items_center().gap_2().child(all.clone()).child(text(
                    &self.look,
                    TextRole::Caption,
                    "Indicator only",
                )));
            ComparePane::new(title, rows)
        };
        let example = format!(
            "Checkbox::new(\"notifications\")\n    .label(Label::new(msg_notifications())\n        .description(msg_notifications_description({}))\n        .{}())\n    .spawn(cx)",
            self.count,
            ["after", "before", "left", "right"][self.position]
        );
        LabScreen::new("checkbox-labels", self.look.clone())
            .crumb("Localization", "Checkbox Labels")
            .title("Checkbox Labels")
            .lede("Click a title or description, then change the language. Each checkbox keeps its own state.")
            .hero(Hero::compare(pane("Radix", &self.examples[0]), pane("SDK", &self.examples[1])))
            .caption(format!("{} value changes · Indicator accessible name “{}”", self.changes, cx.tr_message(msg_select_all())))
            .control(self.language.clone())
            .control(self.projects.clone())
            .control(self.placement.clone())
            .section_panel(PanelShell::new("Notification label").child(text(&self.look, TextRole::Value, example)))
            .note("Before and After follow the reading direction. Left and Right stay fixed. The weekly summary is disabled.")
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use super::*;
    use gpui::{Focusable, TestAppContext, TestDispatcher, size};

    #[test]
    fn radix_and_sdk_update_live_and_the_description_activates_once() {
        let backend = crate::parley_lab::application_text_system().unwrap();
        let mut app = TestAppContext::build_with_text_system(TestDispatcher::new(0), None, backend.clone());
        app.update(|cx| {
            xgpui_luma::init(cx).unwrap();
            xgpui_parley::install_text_layout(backend, cx);
        });
        let (page, cx) = app.add_window_view(|window, cx| {
            window.activate_window();
            CheckboxLabels::new(crate::theme::default_look(), cx)
        });
        cx.simulate_resize(size(px(1100.), px(900.)));
        cx.run_until_parked();
        let (language, projects, placement, examples) = cx.update(|_, cx| {
            let view = page.read(cx);
            (view.language.clone(), view.projects.clone(), view.placement.clone(), view.examples.clone())
        });
        for selector in [
            "radix-notifications-description",
            "sdk-notifications-description",
            "radix-digest-label",
            "sdk-digest-label",
        ] {
            let center = cx.debug_bounds(selector).unwrap().center();
            cx.simulate_click(center, Default::default());
            cx.run_until_parked();
        }
        let before = cx.debug_bounds("radix-digest-label").unwrap();
        cx.update(|_, cx| language.select(1, cx));
        cx.run_until_parked();
        assert_ne!(
            cx.debug_bounds("radix-digest-label").unwrap().size,
            before.size,
            "a locale change alone reflows the retained message"
        );
        let focused = cx.update(|window, cx| {
            let handle = examples[0][0].read(cx).focus_handle(cx);
            handle.focus(window, cx);
            handle
        });
        for (lang, count, side, left) in [(1, 0, 0, false), (2, 2, 0, true), (2, 1, 3, false), (0, 2, 1, true)] {
            cx.update(|_, cx| {
                language.select(lang, cx);
                projects.select(count, cx);
                placement.select(side, cx);
            });
            cx.run_until_parked();
            for (label, indicator) in [
                ("radix-notifications-label", "radix-notifications-indicator"),
                ("sdk-notifications-label", "sdk-notifications-indicator"),
            ] {
                let label = cx.debug_bounds(label).unwrap();
                let indicator = cx.debug_bounds(indicator).unwrap();
                assert_eq!(label.left() < indicator.left(), left);
                assert!((label.top() - indicator.top()).abs() < px(8.));
            }
            cx.update(|window, cx| {
                assert!(focused.is_focused(window));
                assert_eq!(page.read(cx).changes, 2);
                assert_eq!(cx.locale().unwrap().language_tag(), CATALOGS[lang].0);
                for [checkbox, disabled, ..] in &examples {
                    assert!(*checkbox.read(cx).data());
                    assert!(*disabled.read(cx).data());
                }
            });
        }
    }
}
