//! Control Workshop. Its catalog and sample compositions began as a copy of Luma Studio's and are now the Lab's
//! own; inspector and documentation hosts intentionally stay out of this application.
pub(crate) mod catalog;
mod floating_panel;
mod accordion_surface;
mod pager_surface;
mod popover_surface;
mod radio_group_surface;
mod table_surface;
mod tree_view_surface;
// The Look section's broken tree view shares the Workshop's files and drop logic.
pub(crate) use tree_view_surface::{drop_nodes as drop_tree_nodes, display_label as tree_label, nodes as tree_nodes};
mod textfield_surface;
mod textarea_surface;
mod slider_surface;
mod scrollbar_surface;
mod menu_surface;
mod layout_surface;
mod listbox_surface;
mod sidebar_surface;
mod slide_panel_surface;
mod tabs_surface;
mod badge_surface;
mod progress_surface;
mod stepper_surface;
mod dialog_surface;
mod display_surface;
mod selection_surface;
mod shadow_button;
mod color_field_surface;
mod length_overrides;
mod radial_color_surface;
mod color_slider_surface;
mod color_multi_mixer;
mod color_exposition_common;
mod event_stream;
mod sample_layout;
mod stage_rulers;
mod sdk_sample;
mod event_log_view;
mod lss_inspector;
mod style_file_view;
pub(crate) use style_file_view::{LineMark, StyleFileView, line_colors};
mod surface_page;
mod choice_labels;
mod checkbox_surface;
mod switch_surface;
mod radio_button_surface;
mod toggle_surface;
mod toggle_group_surface;
mod group_surface;
mod segmented_surface;
mod button_surface;
mod toolbar_surface;
mod surface_control;
mod pinned_template;
mod state_icons;
mod box_model;
mod pane_type;

use std::{collections::HashMap, sync::Arc};
use gpui::{Context, Entity, Render, Window, div, prelude::*, px};
use xgpui_luma::theme::ThemeMode;
use crate::language::{self, messages::msg_wsc_sample_coming_soon};
use crate::theme::{ColorVizLookExt, Look};
use catalog::COMPONENT_CATALOG;

// Keep routing independent of sample implementation, with typed retained entities.
enum Sample {
    ShadowButton(Entity<shadow_button::ShadowButtonSample>),
    /// A design surface page (see `surface_control`).
    Surface(Entity<surface_page::SurfacePage>),
    Mixer(Entity<color_multi_mixer::ColorMultiMixerControlExposition>),
}

impl Sample {
    fn view(&self) -> gpui::AnyView {
        match self {
            Self::ShadowButton(v) => v.clone().into(),
            Self::Surface(v) => v.clone().into(),
            Self::Mixer(v) => v.clone().into(),
        }
    }

    fn sync_look(&self, look: Arc<Look>, cx: &mut gpui::App) {
        match self {
            Self::ShadowButton(v) => v.update(cx, |v, cx| v.sync_look(look, cx)),
            Self::Surface(v) => v.update(cx, |v, cx| v.sync_look(look, cx)),
            Self::Mixer(v) => v.update(cx, |v, cx| v.sync_look(look, cx)),
        }
    }

    /// Converted pages: their chrome is the app's look and follows its light/dark, and they paint
    /// their own background.
    fn uses_shell_look(&self) -> bool {
        matches!(self, Self::Surface(_) | Self::Mixer(_) | Self::ShadowButton(_))
    }
}

/// Sidebar entries in catalog order, with the main control list sorted by English name.
pub(crate) fn navigation() -> [Vec<(&'static str, language::MessageFn)>; 3] {
    let mut controls = Vec::new();
    let mut other = Vec::new();
    let mut colors = Vec::new();
    for group in COMPONENT_CATALOG {
        for entry in group.entries {
            match group.id {
                "color" => colors.push((entry.id, entry.title)),
                "prototypes" => other.push((entry.id, entry.title)),
                _ => controls.push(entry),
            }
        }
    }
    controls.sort_by_key(|entry| entry.label.to_lowercase());
    [controls.into_iter().map(|entry| (entry.id, entry.title)).collect(), other, colors]
}

pub(crate) struct Workshop {
    selected: &'static str,
    samples: HashMap<&'static str, Sample>,
    shell_look: Arc<Look>,
    page_look: Arc<Look>,
}

/// The control shown at startup: the first of the Luma controls in the sidebar.
pub(crate) const START_CONTROL: &str = "accordion";

impl Workshop {
    pub(crate) fn new(shell_look: Arc<Look>, cx: &mut Context<Self>) -> Self {
        language::install_messages(cx).expect("validated messages");
        let page_look = Arc::new(crate::theme::default_look().studio());
        page_look.set_mode(ThemeMode::Light);
        let mut this = Self { selected: START_CONTROL, samples: HashMap::new(), shell_look, page_look };
        this.select(START_CONTROL, cx);
        this
    }

    pub(crate) fn select(&mut self, id: &'static str, cx: &mut Context<Self>) {
        let Some((_, entry)) = catalog::entry(id) else {
            return;
        };
        self.selected = id;
        if !self.samples.contains_key(id) {
            let looks = catalog::SampleLooks { shell: self.shell_look.clone() };
            // A design surface page's own chrome follows the app's light/dark; only its control
            // and State matrix render with the SDK theme.
            if let Some(sample) = sdk_sample::with_sdk_defaults(|| entry.sample.build(&looks, cx)) {
                // The app's light/dark may have changed before this page existed.
                sample.sync_look(self.shell_look.clone(), cx);
                self.samples.insert(id, sample);
            }
        }
        cx.notify();
    }

    pub(crate) fn on_stage(&self) -> bool {
        matches!(self.samples.get(self.selected), Some(Sample::Surface(_) | Sample::ShadowButton(_)))
    }

    pub(crate) fn reset_view(&mut self, cx: &mut Context<Self>) {
        match self.samples.get(self.selected) {
            Some(Sample::Surface(page)) => page.update(cx, |page, cx| page.reset_view(cx)),
            Some(Sample::ShadowButton(page)) => page.update(cx, |page, cx| page.reset_view(cx)),
            _ => {}
        }
    }

    pub(crate) fn zoom_by(&mut self, factor: f32, cx: &mut Context<Self>) {
        match self.samples.get(self.selected) {
            Some(Sample::Surface(page)) => page.update(cx, |page, cx| page.zoom_by(factor, cx)),
            Some(Sample::ShadowButton(page)) => page.update(cx, |page, cx| page.zoom_by(factor, cx)),
            _ => {}
        }
    }

    pub(crate) fn sync_theme(&mut self, mode: ThemeMode, cx: &mut Context<Self>) {
        self.shell_look.set_mode(mode);
        for sample in self.samples.values() {
            let look = if sample.uses_shell_look() {
                self.shell_look.clone()
            } else {
                self.page_look.clone()
            };
            sample.sync_look(look, cx);
        }
        cx.notify();
    }
}

impl Render for Workshop {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        // Converted pages paint their own background, so the page shows none behind them.
        let converted = self.samples.get(self.selected).is_some_and(Sample::uses_shell_look);
        let chrome = if converted {
            self.shell_look.chrome()
        } else {
            self.page_look.chrome()
        };
        let mut root = div()
            .id("control-workshop-content")
            .relative()
            .size_full()
            .min_w_0()
            .min_h_0()
            .bg(if converted {
                chrome.content_background
            } else {
                gpui::hsla(68. / 360., 1., 0.95, 1.)
            })
            .text_color(chrome.body_text);
        if !converted {
            root = root.child(sample_layout::ruled_background());
        }
        if let Some(sample) = self.samples.get(self.selected) {
            let content = if converted {
                sample.view().into_any_element()
            } else {
                sdk_sample::isolated(sample.view()).into_any_element()
            };
            root = root.child(content);
        } else if let Some((group, entry)) = catalog::entry(self.selected) {
            root = root.child(
                div()
                    .text_color(gpui::rgb(0x202020))
                    .p_6()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(div().text_size(px(22.)).child(language::label(entry.title)))
                    .child(div().text_color(gpui::rgb(0x666666)).child(language::label(group.title)))
                    .child(language::label(msg_wsc_sample_coming_soon)),
            );
        }
        root
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use super::*;
    use gpui::TestAppContext;

    #[test]
    fn workshop_catalog_has_unique_routes() {
        let all: Vec<_> = COMPONENT_CATALOG.iter().flat_map(|g| g.entries.iter().map(|e| (e.id, e.label))).collect();
        assert_eq!(
            COMPONENT_CATALOG.iter().map(|g| g.label).collect::<Vec<_>>(),
            [
                "Command",
                "Choice",
                "Collection",
                "Input",
                "Color",
                "Menu",
                "Layout",
                "Navigation",
                "Feedback",
                "Selection",
                "Prototypes"
            ]
        );
        assert_eq!(all.len(), 52);
        assert_eq!(
            COMPONENT_CATALOG.iter().map(|g| g.entries.len()).collect::<Vec<_>>(),
            [3, 9, 4, 4, 7, 3, 4, 2, 9, 6, 1]
        );
        assert_eq!(all.iter().map(|(id, _)| id).collect::<std::collections::HashSet<_>>().len(), all.len());
        assert_eq!(
            COMPONENT_CATALOG.iter().map(|g| g.id).collect::<Vec<_>>(),
            [
                "command",
                "choice",
                "collection",
                "input",
                "color",
                "menu",
                "layout",
                "navigation",
                "feedback",
                "selection",
                "prototypes"
            ]
        );
    }

    /// `label` orders the sidebar and finds a page's title, so it has to stay the English name.
    #[test]
    fn catalog_labels_are_the_english_names() {
        use xgpui_luma_l10n::L10nExt;
        let app = TestAppContext::single();
        app.update(|cx| {
            language::install_messages(cx).unwrap();
            for group in COMPONENT_CATALOG {
                assert_eq!(cx.tr_message((group.title)()).as_ref(), group.label);
                for entry in group.entries {
                    assert_eq!(cx.tr_message((entry.title)()).as_ref(), entry.label);
                }
            }
        });
    }

    #[test]
    fn workshop_every_route_is_intentional_and_samples_are_retained() {
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).unwrap());
        let (view, cx) = app.add_window_view(|_, cx| Workshop::new(crate::theme::default_look(), cx));
        cx.update(|_, cx| {
            let workshop = view.read(cx);
            assert_eq!(workshop.selected, START_CONTROL);
            let [controls, other, colors] = navigation();
            assert_eq!(controls[0].0, START_CONTROL);
            assert_eq!(workshop.page_look.mode(), ThemeMode::Light);
            assert_eq!((controls.len(), other.len(), colors.len()), (44, 1, 7));
        });
        let first = cx.update(|_, cx| view.read(cx).samples[START_CONTROL].view().entity_id());
        for group in COMPONENT_CATALOG {
            for entry in group.entries {
                view.update(cx, |workshop, cx| workshop.select(entry.id, cx));
                cx.run_until_parked();
                cx.update(|_, cx| {
                    let workshop = view.read(cx);
                    assert_eq!(workshop.selected, entry.id);
                    assert!(workshop.samples.contains_key(entry.id), "{} has a sample", entry.id);
                });
            }
        }
        view.update(cx, |v, cx| {
            v.select(START_CONTROL, cx);
            v.sync_theme(ThemeMode::Dark, cx);
            assert_eq!(v.page_look.mode(), ThemeMode::Light);
            v.sync_theme(ThemeMode::Light, cx);
        });
        cx.update(|_, cx| {
            assert_eq!(view.read(cx).page_look.mode(), ThemeMode::Light);
            assert_eq!(view.read(cx).samples.len(), 52);
            assert_eq!(view.read(cx).samples[START_CONTROL].view().entity_id(), first);
            assert_eq!(view.read(cx).shell_look.mode(), ThemeMode::Light);
        });
    }

    #[test]
    fn design_surface_pages_name_sdk_lss_controls_and_open_as_surface_pages() {
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).unwrap());
        let (view, cx) = app.add_window_view(|_, cx| Workshop::new(crate::theme::default_look(), cx));
        let theme = xgpui_luma::style::default_theme();
        for group in COMPONENT_CATALOG {
            for entry in group.entries {
                let catalog::SampleSource::Surface { control: name, .. } = entry.sample else {
                    continue;
                };
                assert!(theme.stylesheet().control(name).is_some(), "{name} is an SDK .lss control");
                view.update(cx, |v, cx| v.select(entry.id, cx));
                cx.run_until_parked();
                cx.update(|_, cx| {
                    assert!(matches!(view.read(cx).samples[entry.id], Sample::Surface(_)), "{}", entry.id)
                });
                assert!(cx.debug_bounds("workshop-surface-control").is_some(), "{} draws its control", entry.id);
            }
        }
    }

    #[test]
    fn split_view_has_one_working_navigation_entry() {
        let [controls, _, _] = navigation();
        let routes: Vec<_> =
            controls.iter().filter(|(id, _)| id.starts_with("split-view")).map(|(id, _)| *id).collect();
        assert_eq!(routes, ["split-view-unified"]);
        let mut app = TestAppContext::single();
        let (_, cx) = super::tests_support::open_surface(&mut app, routes[0]);
        assert!(cx.debug_bounds("workshop-layout-sidebar").is_some());
        assert!(cx.debug_bounds("workshop-layout-content").is_some());
    }
}

/// Opening a design surface page in tests.
#[cfg(all(test, feature = "test-support"))]
pub(super) mod tests_support {
    use gpui::{Entity, TestAppContext, VisualTestContext};

    use super::{Sample, Workshop};
    use crate::workshop::surface_page::SurfacePage;

    /// A Workshop window showing page `id`, a design surface page.
    pub(in crate::workshop) fn open_surface<'a>(
        app: &'a mut TestAppContext,
        id: &'static str,
    ) -> (Entity<SurfacePage>, &'a mut VisualTestContext) {
        app.update(|cx| {
            xgpui_luma::init(cx).unwrap();
            xgpui_luma::key_handling::bind_default_control_keys(cx);
        });
        let (workshop, cx) = app.add_window_view(|window, cx| {
            window.activate_window();
            Workshop::new(crate::theme::default_look(), cx)
        });
        workshop.update(cx, |v, cx| v.select(id, cx));
        cx.run_until_parked();
        let page = cx.update(|_, cx| match &workshop.read(cx).samples[id] {
            Sample::Surface(v) => v.clone(),
            _ => panic!("{id} is a design surface page"),
        });
        (page, cx)
    }
}
