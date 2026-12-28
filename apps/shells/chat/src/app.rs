use std::{cell::Cell, rc::Rc, sync::Arc};

use gpui::{AnyElement, Context, FocusHandle, IntoElement, Pixels, Render, WeakEntity, Window, canvas, div, prelude::*, px};
use lucide_svg_static::Icon;
use luma_shell_common::{
    ShellThemeChoice,
    chrome::theme_toggle_icon,
    theme::{sync_color_control_theme, toggle_shell_theme},
    window::{ShellExample, TitleBarColors, title_drag_region},
};
use xgpui_luma::controls::{
    button::HasPresenter, button_family::ButtonFamilyRole, icon_button::IconButton,
    resizable_panels::ResizablePanelSpec,
};
use xgpui_luma::focus::LumaFocusScopeExt;
use xgpui_luma::theme::ThemeMode;
use xgpui_luma_look_shadcn::{self as shadcn, ShadcnLook, ShadcnSize};

mod panel;
mod sidebar;
#[cfg(test)]
mod tests;

use panel::{Side, SidePanel};

const TITLE_BUTTON_SIZE: Pixels = px(28.);
const TITLE_ICON_SIZE: f32 = 18.;

pub struct ChatShell {
    focus: FocusHandle,
    look: Arc<ShadcnLook>,
    left: SidePanel,
    right: SidePanel,
    default_theme: bool,
    theme_toggle: IconButton,
    back: IconButton,
    forward: IconButton,
    this: WeakEntity<Self>,
    /// Where the content starts, below the shell's title bar.
    content_top: Rc<Cell<Pixels>>,
}

impl ChatShell {
    pub fn new(window: &mut Window, cx: &mut Context<Self>, theme: ShellThemeChoice) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let default_theme = theme == ShellThemeChoice::Default;
        let look = theme.shadcn_look();
        look.set_mode(ThemeMode::Dark);
        sync_color_control_theme(&look);
        #[cfg(all(target_os = "macos", not(test)))]
        if let Err(error) = luma_shell_common::backdrop::configure_sidebar_blur(window) {
            eprintln!("failed to configure sidebar blur: {error:#}");
        }

        let theme_look = Arc::clone(&look);
        let theme_toggle = title_button("chat-theme", &look, move || theme_toggle_icon(theme_look.mode()))
            .on_activate(cx, |shell, cx| {
                toggle_shell_theme(&shell.look, cx);
                cx.notify();
            })
            .spawn(cx);
        theme_toggle.update(cx, |button, cx| button.set_aria_label(Some("Toggle light and dark mode".into()), cx));

        // ResizablePanels animates two-pane splits. Nest them so either edge
        // can animate while the other stays pinned.
        let workspace_look = Arc::clone(&look);
        let workspace = ResizablePanelSpec::new_render(move || {
            div()
                .debug_selector(|| "chat-workspace".into())
                .size_full()
                .bg(workspace_look.chrome().content_background)
        })
        .min(px(160.));
        let right = SidePanel::new(Side::Right, workspace, &look, window, cx);
        let inner = right.panels.clone();
        let content = ResizablePanelSpec::new_render(move || inner.clone()).min(px(380.));
        let left = SidePanel::new(Side::Left, content, &look, window, cx);
        Self {
            focus,
            left,
            right,
            default_theme,
            theme_toggle,
            back: title_button("chat-back", &look, || Icon::ChevronLeft).enabled(false).spawn(cx),
            forward: title_button("chat-forward", &look, || Icon::ChevronRight).enabled(false).spawn(cx),
            look,
            this: cx.weak_entity(),
            content_top: Rc::default(),
        }
    }

    fn dismiss_outside(&mut self, x: Pixels, window: &Window, cx: &mut Context<Self>) {
        if x >= self.left.expanded_width {
            self.left.dismiss(cx);
        }
        if window.viewport_size().width - x >= self.right.expanded_width {
            self.right.dismiss(cx);
        }
    }

    fn sidebar_tint(&self) -> gpui::Hsla {
        if self.default_theme && self.look.mode() == ThemeMode::Dark {
            gpui::rgb(0x272727).into()
        } else {
            self.look.token_color("sidebar").unwrap_or(self.look.chrome().panel_background)
        }
    }
}

impl ShellExample for ChatShell {
    fn title_bar_colors(&self) -> TitleBarColors {
        let background = self.sidebar_tint();
        TitleBarColors { background, text: self.look.chrome().title_text, border: background }
    }

    fn title_bar(&self, origin: Pixels, _: &Window) -> AnyElement {
        let this = self.this.clone();
        // Keep the toggle stationary while the history buttons follow the moving seam.
        let controls_width = (self.left.width - origin - px(8.)).max(TITLE_BUTTON_SIZE * 3.);
        div()
            .id("chat-title-bar")
            .size_full()
            .flex()
            .items_center()
            .pr_4()
            // The title bar is outside the content, so leaving a preview sideways is tracked here too.
            .on_mouse_move(move |event: &gpui::MouseMoveEvent, window, cx| {
                let _ = this.update(cx, |this, cx| this.dismiss_outside(event.position.x, window, cx));
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .w(controls_width)
                    .child(self.left.toggle.clone())
                    .child(div().flex_1())
                    .child(self.back.clone())
                    .child(self.forward.clone()),
            )
            .child(title_drag_region(""))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(self.theme_toggle.clone())
                    .child(self.right.toggle.clone()),
            )
            .into_any_element()
    }
}

fn title_button(
    id: &'static str,
    look: &ShadcnLook,
    icon: impl Fn() -> Icon + Send + Sync + 'static,
) -> shadcn::Button {
    shadcn::Button::new(id)
        .role(ButtonFamilyRole::Icon)
        .round(true)
        .look(look)
        .content_only()
        .size(ShadcnSize::Sm)
        .compact()
        // Keep the glyph independent of the small button's hit area.
        .content(move |face, _| {
            div()
                .flex_none()
                .debug_selector(|| format!("{}-icon", face.id))
                .child(xgpui_luma::infra::icon::lucide_icon(icon(), face.foreground(), TITLE_ICON_SIZE))
        })
        .face_height(TITLE_BUTTON_SIZE.as_f32())
        .with_template_modifier(move |root, _| root.debug_selector(move || id.into()))
}

impl Render for ChatShell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let chrome = self.look.chrome();
        let mut tint = self.sidebar_tint();
        if cfg!(target_os = "macos") && window.is_window_active() {
            tint.a = 0.90;
        }
        div()
            .id("chat-shell")
            // Keep the preview open as the pointer moves from the toggle to a row.
            .on_hover(cx.listener(|this, hovered: &bool, window, cx| {
                // Moving up into the title bar, to the toggle, is not leaving the preview.
                if !hovered && window.mouse_position().y >= this.content_top.get() {
                    this.left.dismiss(cx);
                    this.right.dismiss(cx);
                }
            }))
            .on_mouse_move(cx.listener(|this, event: &gpui::MouseMoveEvent, window, cx| {
                this.dismiss_outside(event.position.x, window, cx);
            }))
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(|this, event: &gpui::MouseDownEvent, window, cx| {
                    this.dismiss_outside(event.position.x, window, cx);
                }),
            )
            .luma_focus_scope(&self.focus)
            .size_full()
            .relative()
            .bg(tint)
            .font_family(self.look.mode_tokens().typography.font.sans.family.clone())
            .text_color(chrome.title_text)
            .child(
                canvas(
                    {
                        let content_top = Rc::clone(&self.content_top);
                        move |bounds, _, _| content_top.set(bounds.top())
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .child(self.left.panels.clone())
    }
}
