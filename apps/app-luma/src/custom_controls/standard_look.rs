//! Look → Standard look: the SDK's shared style files, the ones no Workshop control page is about, read-only.
use std::sync::Arc;

use gpui::{Context, Entity, InteractiveElement, IntoElement, ParentElement, Render, Styled, Window, div, px};
use xgpui_luma::controls::control_group::{ControlGroupControl, ControlGroupItem};
use xgpui_luma::style::lss::Source;
use xgpui_luma::theme::ThemeMode;
use xgpui_luma_l10n::L10nExt;

use crate::language::{self, messages::*};
use crate::screen::{LabMetrics, TextRole, text};
use crate::theme::{ColorVizLookExt, Look};
use crate::workshop::{LineMark, StyleFileView, line_colors};

/// The files shown, as paths in the SDK's style sources.
const FILES: [&str; 6] = [
    "sdk/theme/palette.lss",
    "sdk/theme/tokens.lss",
    "sdk/controls/layout/frame.lss",
    "sdk/infra/drag_drop/drag_preview.lss",
    "sdk/shell/title_bar.lss",
    "sdk/controls/display/color_chrome.lss",
];

fn file_name(path: &'static str) -> &'static str {
    path.rsplit('/').next().unwrap_or(path)
}

pub(crate) struct StandardLook {
    look: Arc<Look>,
    files: Vec<Source>,
    selected: usize,
    picker: Entity<ControlGroupControl<ControlGroupItem>>,
}

impl StandardLook {
    pub(crate) fn new(look: Arc<Look>, cx: &mut Context<Self>) -> Self {
        let sources = xgpui_luma::style::sources();
        let files: Vec<Source> = FILES
            .iter()
            .filter_map(|path| sources.iter().find(|source| &*source.name == *path).cloned())
            .collect();
        let picker = crate::lab_controls::toggle_group(&look, "standard-look-files")
            .vertical()
            .single_required()
            .items(FILES.map(|path| ControlGroupItem::new(file_name(path)).label(file_name(path))))
            .selected(file_name(FILES[0]))
            .aria_label(language::text(msg_cc_look_standard_files))
            .on_selection_changed(cx, |this: &mut Self, id, selected, _, cx| {
                if selected {
                    this.select(id, cx);
                }
            })
            .spawn(cx);
        Self { look, files, selected: 0, picker }
    }

    fn select(&mut self, name: &str, cx: &mut Context<Self>) {
        if let Some(index) = FILES.iter().position(|path| file_name(path) == name) {
            self.selected = index;
            cx.notify();
        }
    }
}

impl Render for StandardLook {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = &*self.look;
        let chrome = look.chrome();
        let metrics = LabMetrics::of(look);
        let title = cx.tr_message(msg_cc_page_look_standard());
        let crumb = format!("{}  /  {title}", cx.tr_message(msg_cc_crumb()));
        // The palette is the first file listed; references in the others take their colors from it.
        let dark = look.mode() == ThemeMode::Dark;
        let source = self.files.get(self.selected).zip(self.files.first()).map(|(file, palette)| {
            let marks = line_colors(palette, file, dark)
                .into_iter()
                .map(|(line, color)| (line, LineMark { swatch: Some(color), ..LineMark::default() }))
                .collect();
            // A scroll position of its own for each file.
            let id = file_name(FILES[self.selected]);
            div()
                .debug_selector(move || format!("standard-look-source-{id}"))
                .flex_1()
                .flex()
                .flex_col()
                .min_w_0()
                .min_h_0()
                .border_1()
                .border_color(chrome.border)
                .rounded(px(6.))
                .bg(chrome.panel_background)
                .text_color(chrome.body_text)
                .child(StyleFileView::new(id, self.look.clone(), file.clone()).marks(marks))
        });
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap(metrics.header_gap)
            .p(px(look.space(24.)))
            .child(text(look, TextRole::Crumb, crumb))
            .child(text(look, TextRole::Title, title))
            .child(text(look, TextRole::Lede, cx.tr_message(msg_cc_look_standard_lede())))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .gap(px(look.space(16.)))
                    .child(div().flex_shrink_0().child(self.picker.clone()))
                    .children(source),
            )
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use super::*;
    use gpui::TestAppContext;

    #[test]
    fn every_shared_file_can_be_shown() {
        let mut app = TestAppContext::single();
        app.update(|cx| {
            xgpui_luma::init(cx).unwrap();
            crate::language::install_messages(cx).unwrap();
        });
        let (page, cx) = app.add_window_view(|_, cx| StandardLook::new(crate::theme::default_look(), cx));
        cx.simulate_resize(gpui::size(px(1200.), px(800.)));
        cx.run_until_parked();
        page.update(cx, |page, _| assert_eq!(page.files.len(), FILES.len(), "a listed file is not in the SDK"));
        assert!(cx.debug_bounds("standard-look-source-palette.lss").is_some());
        for path in FILES {
            let name = file_name(path);
            page.update(cx, |page, cx| page.select(name, cx));
            cx.run_until_parked();
            let selector: &'static str = format!("standard-look-source-{name}").leak();
            assert!(cx.debug_bounds(selector).is_some(), "{name}");
        }
    }
}
