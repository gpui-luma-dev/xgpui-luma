//! Core framework APIs, independent of the extension-specific comparisons.
use std::sync::Arc;
use gpui::{prelude::*, *};
use xgpui_luma_look_radix::Look;
use crate::{
    lab_controls::{Choice, labels},
    mini_app::{Definition, Group, MiniApp, Mounted, PageSet, Presentation, Router, Services, Workspace},
    screen::{Hero, LabScreen, PanelShell, properties},
    theme::ColorVizLookExt,
};

const DISPLAY: &str = "Window & Display";
const INPUT: &str = "Input & Gestures";
const TEXT: &str = "Text System";
const PAINT: &str = "Custom Painting";
const GPU: &str = "Renderer Diagnostics";

pub(crate) const APP: Definition = Definition {
    id: Workspace::new("xgpui"),
    label: "xgpui",
    group: Group::Extension,
    pages: &[
        (DISPLAY, DISPLAY),
        ("Desktop Preferences", "Desktop Preferences"),
        (INPUT, INPUT),
        ("Cursor Gallery", "Cursor Gallery"),
        ("Native Views", "Native Views"),
        (TEXT, TEXT),
        (PAINT, PAINT),
        (GPU, GPU),
    ],
    warm: None,
    mount: |services, cx| Box::new(cx.new(|_| Router::<Slot>::new(services.clone()))),
};

pub(crate) fn was_shell_page(page: &str) -> bool {
    ["Desktop Preferences", "Cursor Gallery", "Native Views"]
        .iter()
        .any(|name| name.eq_ignore_ascii_case(page))
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Slot {
    Platform,
    Diagnostic(&'static str),
}

impl PageSet for Slot {
    fn for_page(page: &'static str) -> Self {
        if was_shell_page(page) {
            Self::Platform
        } else {
            Self::Diagnostic(page)
        }
    }

    fn build(self, services: &Services, cx: &mut App) -> Box<dyn Mounted> {
        let look = services.look.clone();
        match self {
            Self::Platform => Box::new(cx.new(|cx| crate::shell_lab::ShellPage::new(look, cx))),
            Self::Diagnostic(page) => Box::new(cx.new(|cx| Diagnostic::new(page, look, cx))),
        }
    }
}

// Ask the actual paint backend, since some platforms omit Window::gpu_specs.
#[derive(Debug)]
struct Probe {
    color: xgpui_shader::SolidColor,
    backend: std::sync::OnceLock<String>,
}

impl CustomContent for Probe {
    fn prepare(&self, backend: &dyn std::any::Any, size: Size<DevicePixels>) -> anyhow::Result<Box<dyn std::any::Any>> {
        self.backend.get_or_init(|| {
            #[cfg(target_os = "macos")]
            if let Some(context) = backend.downcast_ref::<gpui_apple::custom_draw::MetalCustomContext>() {
                use gpui_apple::metal::MTLDevice as _;
                return format!("Metal / {}", context.device.name());
            }
            #[cfg(target_os = "windows")]
            if backend.is::<gpui_windows::custom_draw::Dx11CustomContext>() {
                return "Direct3D 11".into();
            }
            #[cfg(target_os = "linux")]
            if backend.is::<gpui_wgpu::custom_draw::WgpuCustomContext>() {
                return "wgpu".into();
            }
            "Not reported".into()
        });
        self.color.prepare(backend, size)
    }
}

struct Diagnostic {
    look: Arc<Look>,
    page: &'static str,
    choice: Option<Choice>,
    selected: usize,
    zoom: f32,
    hovered: bool,
    last_event: String,
    paint: Option<Arc<Probe>>,
    lost: Option<SharedString>,
    _observer: Option<Subscription>,
}

impl Diagnostic {
    fn new(page: &'static str, look: Arc<Look>, cx: &mut Context<Self>) -> Self {
        let control: Option<(&str, &[&str])> = match page {
            DISPLAY => Some(("Output mode", &["Automatic", "sRGB", "Wide-gamut SDR"])),
            INPUT if cfg!(target_os = "macos") => Some(("Zoom gesture", &["Pinch", "Three-finger drag"])),
            TEXT => Some(("Font weight", &["Regular", "Bold"])),
            PAINT => Some(("Coverage", &["Rounded rectangle", "Border"])),
            _ => None,
        };
        let choice = control.map(|(label, options)| {
            Choice::new(format!("core-{page}"), label, &look, labels(options), 0, cx, |this: &mut Self, index, cx| {
                this.selected = index;
                cx.notify();
            })
        });
        let observer = (page == GPU).then(|| {
            let view = cx.weak_entity();
            cx.on_gpu_device_lost(move |event, cx| {
                // Drawing may have stopped by the time recovery fails.
                log::error!("GPU device lost: {}", event.reason);
                let _ = view.update(cx, |this, cx| {
                    this.lost = Some(event.reason.clone());
                    cx.notify();
                });
            })
        });
        Self {
            look,
            page,
            choice,
            selected: 0,
            zoom: 1.,
            hovered: false,
            last_event: String::new(),
            paint: matches!(page, PAINT | GPU).then(|| {
                Arc::new(Probe {
                    color: xgpui_shader::SolidColor::new([0.14, 0.59, 0.86, 1.]).expect("valid sRGB sample"),
                    backend: Default::default(),
                })
            }),
            lost: None,
            _observer: observer,
        }
    }

    fn paint_sample(&self, border: bool, height: Pixels) -> impl IntoElement + use<> {
        let paint = self.paint.as_ref().expect("paint sample").clone();
        canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                let geometry = if border {
                    CustomGeometry::Border(
                        fill(bounds, transparent_black()).corner_radii(px(36.)).border_widths(px(12.)),
                    )
                } else {
                    CustomGeometry::RoundedRect { bounds, corner_radii: px(36.).into() }
                };
                window.paint_custom(geometry, paint);
            },
        )
        .w_full()
        .h(height)
    }

    fn input(&self, screen: LabScreen, cx: &Context<Self>) -> LabScreen {
        let pad = div()
            .id("core-input")
            .debug_selector(|| "core-input".into())
            .w_full()
            .h(px(216.))
            .rounded_lg()
            .bg(self.look.chrome().panel_background)
            .flex()
            .items_center()
            .justify_center()
            .child(div().size(px(76. * self.zoom)).rounded_full().bg(rgb(0x3789df)))
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                this.hovered = *hovered;
                cx.notify();
            }))
            .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
                let delta = event.delta.pixel_delta(px(24.));
                this.zoom = (this.zoom * (f32::from(delta.y) * 0.01).clamp(-1., 1.).exp()).clamp(0.25, 2.5);
                this.last_event = format!("Scroll  {:+.1}, {:+.1} px", f32::from(delta.x), f32::from(delta.y));
                cx.stop_propagation();
                cx.notify();
            }))
            .on_pinch(cx.listener(|this, event: &PinchEvent, _, cx| {
                this.zoom = (this.zoom * (1. + event.delta)).clamp(0.25, 2.5);
                this.last_event = format!("PinchEvent  {:+.3}", event.delta);
                cx.stop_propagation();
                cx.notify();
            }));
        screen
            .lede("Hover over the pad and scroll or pinch to resize the circle.")
            .hero(Hero::full(pad))
            .section(properties(
                &self.look,
                [
                    ("Hover", self.hovered.to_string()),
                    ("Zoom", format!("{:.0}%", self.zoom * 100.)),
                    ("Last event", self.last_event.clone()),
                ],
            ))
    }

    fn text(&self, screen: LabScreen, window: &Window, cx: &App) -> LabScreen {
        let mut style = window.text_style();
        style.font_weight = if self.selected == 0 {
            FontWeight::NORMAL
        } else {
            FontWeight::BOLD
        };
        let font = style.font();
        let system = cx.text_system();
        let id = system.resolve_font(&font);
        let axes = match system.font_axes(id) {
            Ok(FontQuery::Supported(axes)) if axes.is_empty() => "—".to_owned(),
            Ok(FontQuery::Supported(axes)) => axes
                .iter()
                .map(|axis| format!("{} {}–{}", axis.tag, axis.min_value, axis.max_value))
                .collect::<Vec<_>>()
                .join(", "),
            Ok(FontQuery::Unsupported) => "Unsupported".to_owned(),
            Err(error) => error.to_string(),
        };
        let size = px(32.);
        let sample = "Hamburgefonts 0123  العربية";
        let line = window.text_system().shape_line(sample.into(), size, &[style.to_run(sample.len())], None);
        let backend = if crate::parley_lab::paragraph_api::typeset_installed(cx) {
            "Parley"
        } else {
            "Native"
        };
        let metrics = properties(
            &self.look,
            [
                ("Text backend", backend.to_owned()),
                ("Font", font.family.to_string()),
                ("Line width", format!("{:.1} px", f32::from(line.width))),
                ("Variable Axes", axes),
                ("Units per em", system.units_per_em(id).to_string()),
                ("Cap height", format!("{:.2} px", f32::from(system.cap_height(id, size)))),
                ("x-height", format!("{:.2} px", f32::from(system.x_height(id, size)))),
                ("Static variations", system.font_capabilities().static_variations.to_string()),
            ],
        );
        screen
            .lede("Compare metrics for the active text backend at 32 px.")
            .hero(Hero::full(div().font(font).text_size(size).child(sample)))
            .section(metrics)
    }

    fn renderer(&self, screen: LabScreen, window: &mut Window, cx: &Context<Self>) -> LabScreen {
        let probe = self.paint.as_ref().expect("renderer probe");
        if probe.backend.get().is_none() {
            // A headless window may never prepare content. Only refresh on a result.
            cx.on_next_frame(window, |this, _, cx| {
                if this.paint.as_ref().is_some_and(|probe| probe.backend.get().is_some()) {
                    cx.notify();
                }
            });
        }
        let mut rows = vec![
            ("Renderer", probe.backend.get().cloned().unwrap_or_else(|| "—".into())),
            ("Platform", format!("{:?}", cx.platform_info().os)),
            ("Wide-gamut SDR", window.color_status().supports_wide_gamut_sdr().to_string()),
            ("Device loss", self.lost.as_ref().map_or_else(|| "—".into(), ToString::to_string)),
        ];
        if let Some(specs) = window.gpu_specs() {
            rows.extend([
                ("Device", specs.device_name),
                ("Driver", specs.driver_name),
                ("Driver info", specs.driver_info),
                ("Software emulation", specs.is_software_emulated.to_string()),
            ]);
        } else {
            rows.push(("Device", "Not reported".into()));
        }
        screen.lede("Inspect the graphics device reported by this window.")
            .section(self.paint_sample(false, px(8.)))
            .section_panel(PanelShell::new("GPU").child(properties(&self.look, rows)))
            .note("Device loss is logged if the backend reports failed recovery after this page first opens. Drawing may stop before the page updates.")
    }
}

impl MiniApp for Diagnostic {
    fn enter(&mut self, _: &'static str, _: &mut Context<Self>) {}
    fn leave(&mut self, _: &mut Context<Self>) {
        self.hovered = false;
    }
    fn presentation(&self, _: &App) -> Presentation {
        match (self.page, self.selected) {
            (DISPLAY, 1) => Presentation::SDR,
            (DISPLAY, 2) => Presentation::WIDE_GAMUT,
            (INPUT, 1) => Presentation::THREE_FINGER_ZOOM,
            _ => Presentation::default(),
        }
    }
}

impl Render for Diagnostic {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut screen = LabScreen::new(self.page, self.look.clone()).crumb("xgpui", self.page).title(self.page);
        if let Some(choice) = &self.choice {
            screen = screen.control(choice.clone());
        }
        match self.page {
            DISPLAY => {
                let size = window.viewport_size();
                screen
                    .lede("Change the requested color mode or move the window between displays.")
                    .section(crate::display_output::panel(&self.look, &window.color_status()))
                    .section(properties(
                        &self.look,
                        [
                            ("Viewport", format!("{} × {} px", f32::from(size.width), f32::from(size.height))),
                            ("Scale factor", format!("{}×", window.scale_factor())),
                            ("Displays", cx.displays().len().to_string()),
                        ],
                    ))
            }
            INPUT => self.input(screen, cx),
            TEXT => self.text(screen, window, cx),
            GPU => self.renderer(screen, window, cx),
            PAINT => {
                let border = self.selected == 1;
                screen
                    .lede("Switch the geometry passed to Window::paint_custom while keeping the same solid color.")
                    .hero(Hero::full(self.paint_sample(border, px(180.))))
                    .caption(if border {
                        "CustomGeometry::Border"
                    } else {
                        "CustomGeometry::RoundedRect"
                    })
            }
            _ => unreachable!("registered core diagnostic"),
        }
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use super::{Diagnostic, INPUT, DISPLAY, Presentation, MiniApp};
    use gpui::{AppContext, PinchEvent, TestAppContext, TouchPhase};

    #[test]
    fn gesture_pad_receives_pinch_and_display_choices_request_window_modes() {
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).unwrap());
        let (input, cx) = app.add_window_view(|_, cx| Diagnostic::new(INPUT, crate::theme::default_look(), cx));
        cx.run_until_parked();
        let position = cx.debug_bounds("core-input").unwrap().center();
        cx.simulate_event(PinchEvent { position, delta: 0.5, modifiers: Default::default(), phase: TouchPhase::Moved });
        cx.update(|_, cx| assert_eq!(input.read(cx).zoom, 1.5));
        let display = cx.update(|_, cx| cx.new(|cx| Diagnostic::new(DISPLAY, crate::theme::default_look(), cx)));
        for (index, mode) in [(1, Presentation::SDR), (2, Presentation::WIDE_GAMUT), (0, Presentation::default())] {
            let control = cx.update(|_, cx| display.read(cx).choice.clone().unwrap());
            cx.update(|_, cx| control.select(index, cx));
            cx.run_until_parked();
            cx.update(|_, cx| assert_eq!(display.read(cx).presentation(cx), mode));
        }
    }
}
