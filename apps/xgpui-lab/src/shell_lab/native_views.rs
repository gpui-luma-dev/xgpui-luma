//! The host Lab uses wide SDR. AppKit views require their own default SDR window.
use super::{Hero, LabScreen, Look, PanelShell, ShellPage, TextRole, screen};
use gpui::{Context, Entity, ParentElement};
use std::sync::Arc;
use xgpui_luma::controls::button::Button;
use crate::language::ui;

#[cfg(target_os = "macos")]
mod appkit;
#[cfg(target_os = "macos")]
mod diagnostic;
#[cfg(target_os = "macos")]
pub(crate) use diagnostic::bind_keys;

pub(super) struct Launcher {
    open: Entity<Button>,
    error: Option<String>,
}

impl Launcher {
    pub fn new(look: &Look, cx: &mut Context<ShellPage>) -> Self {
        let open = xgpui_luma_look_radix::Button::new("open-native-views")
            .look(look)
            .solid()
            .enabled(cfg!(target_os = "macos"));
        #[cfg(target_os = "macos")]
        let open = open.on_activate(cx, |page: &mut ShellPage, cx| {
            page.native_views.error = diagnostic::open(page.look.clone(), cx).err().map(|e| format!("{e:#}"));
            cx.notify();
        });
        let open = open.spawn(cx);
        open.update(cx, |button, cx| button.set_label(ui("Open AppKit window"), cx));
        Self { open, error: None }
    }

    pub fn screen(&self, look: &Arc<Look>) -> LabScreen {
        let caption = if cfg!(target_os = "macos") {
            "Opens a separate SDR window. The main Lab keeps its current color mode."
        } else {
            "Native view compositing requires macOS. This platform cannot embed AppKit controls."
        };
        LabScreen::new("native-views", look.clone())
            .crumb("xgpui", "Native Views")
            .title("Native Views")
            .lede("Compare how AppKit and GPUI share keyboard focus, pointer input and drawing in one window.")
            .hero(Hero::full(gpui::div().child(self.open.clone())))
            .caption(caption)
            .notice(self.error.clone())
            .panels(
                PanelShell::new("Keyboard and focus")
                    .child(screen::text(look, TextRole::Caption, "Use Tab and Shift-Tab to move between two GPUI inputs and an AppKit text field. Try Command-K, F3 and the Edit menu."))
                    .child(screen::text(look, TextRole::Caption, "Command-Shift-P opens a GPUI overlay above the native field. Escape restores focus.")),
                PanelShell::new("Clipping and compositing")
                    .child(screen::text(look, TextRole::Caption, "Scroll the native checkbox and slider under the viewport edge. Drag the divider and click the GPUI badge over the box.")),
            )
            .section_panel(PanelShell::new("Attachment and color")
                .child(screen::text(look, TextRole::Caption, "Hiding a native view keeps it attached. Wide SDR requires both views to be detached. Restore default SDR before recreating them.")))
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use super::*;
    use gpui::{TestAppContext, px, size};

    #[test]
    fn navigation_only_opens_the_launcher_and_preserves_host_color() {
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).unwrap());
        let (page, cx) = app.add_window_view(|_, cx| ShellPage::new(crate::theme::default_look(), cx));
        let before = cx.update(|window, cx| (cx.windows(), window.color_status().requested()));
        page.update(cx, |page, cx| page.activate("Native Views".into(), cx));
        cx.simulate_resize(size(px(720.), px(1000.)));
        cx.run_until_parked();
        assert!(cx.debug_bounds("native-views-hero").is_some());
        cx.update(|window, cx| {
            assert_eq!((cx.windows(), window.color_status().requested()), before);
            assert_eq!(page.read(cx).native_views.open.read(cx).is_enabled(), cfg!(target_os = "macos"));
        });
    }
}
