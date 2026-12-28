//! Core framework APIs, independent of the extension-specific comparisons.
use std::sync::Arc;
use gpui::{prelude::*, *};
use xgpui_luma_look_radix::Look;
use xgpui_luma::interaction::surface::{
    Navigation, NavigationContext, NavigationSource, Surface, SurfaceExt, SurfacePolicy,
};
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
    pan: Point<Pixels>,
    surface: Surface<Self>,
    hovered: bool,
    last_event: String,
    paint: Option<Arc<Probe>>,
    lost: Option<SharedString>,
    _observer: Option<Subscription>,
}

impl Diagnostic {
    fn new(page: &'static str, look: Arc<Look>, cx: &mut Context<Self>) -> Self {
        // Parley registers Inter at startup. The native backend needs the same specimen.
        if page == TEXT
            && !crate::parley_lab::paragraph_api::typeset_installed(cx)
            && let Err(error) = cx.text_system().add_fonts(vec![crate::parley_lab::INTER.into()])
        {
            log::warn!("Inter Variable registration failed: {error:#}");
        }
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
            pan: Point::default(),
            surface: SurfacePolicy::viewer()
                .on_navigate_in(Self::navigate)
                .on_double_click(|page, _| {
                    page.pan = Point::default();
                    page.zoom = 1.;
                    page.last_event.clear();
                })
                .bind(cx),
            hovered: false,
            last_event: String::new(),
            paint: matches!(page, PAINT | GPU).then(|| {
                Arc::new(Probe {
                    // The diagnostic only needs a preparation callback. Keep its pixels transparent.
                    color: xgpui_shader::SolidColor::new(if page == GPU { [0.; 4] } else { [0.14, 0.59, 0.86, 1.] })
                        .expect("valid sRGB sample"),
                    backend: Default::default(),
                })
            }),
            lost: None,
            _observer: observer,
        }
    }

    fn paint_sample(&self, border: bool) -> impl IntoElement + use<> {
        let paint = self.paint.as_ref().expect("paint sample").clone();
        let probe = self.page == GPU;
        canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                let geometry = if border {
                    CustomGeometry::Border(
                        fill(bounds, transparent_black()).corner_radii(px(36.)).border_widths(px(12.)),
                    )
                } else {
                    CustomGeometry::RoundedRect { bounds, corner_radii: px(if probe { 0. } else { 36. }).into() }
                };
                window.paint_custom(geometry, paint);
            },
        )
        .size_full()
    }

    fn navigate(&mut self, request: Navigation, input: NavigationContext<'_>) -> bool {
        let source = match input.source {
            NavigationSource::Drag => "Drag",
            NavigationSource::Scroll => "Scroll",
            NavigationSource::Pinch if self.selected == 1 => "Three-finger drag",
            NavigationSource::Pinch => "Pinch",
        };
        match request {
            Navigation::Pan(delta) => {
                self.pan.x = (self.pan.x + delta.x).clamp(px(-120.), px(120.));
                self.pan.y = (self.pan.y + delta.y).clamp(px(-90.), px(90.));
                self.last_event = format!("{source}  {:+.1}, {:+.1} px", delta.x.as_f32(), delta.y.as_f32());
            }
            Navigation::Zoom { factor, .. } => {
                self.zoom = (self.zoom * factor as f32).clamp(0.25, 2.5);
                self.last_event = if input.source == NavigationSource::Pinch {
                    format!("{source} · PinchEvent  {:+.3}", factor - 1.)
                } else {
                    format!("{source} · Zoom  {factor:.3}×")
                };
            }
        }
        true
    }

    fn input(&self, screen: LabScreen, cx: &Context<Self>) -> LabScreen {
        let radius = px(38. * self.zoom);
        let pan = self.pan;
        let pad = div()
            .id("core-input")
            .debug_selector(|| "core-input".into())
            .w_full()
            .h(px(216.))
            .rounded_lg()
            .bg(self.look.chrome().panel_background)
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, _| {
                        let center = bounds.center() + pan;
                        let diameter = radius * 2.;
                        window.paint_quad(
                            fill(Bounds::new(center - point(radius, radius), size(diameter, diameter)), rgb(0x3789df))
                                .corner_radii(radius),
                        );
                    },
                )
                .size_full(),
            )
            .overflow_hidden()
            .surface(&self.surface, |page| page, cx)
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                this.hovered = *hovered;
                cx.notify();
            }));
        screen
            .lede(if self.selected == 1 {
                "Scroll with two fingers or drag to pan. Slide three fingers vertically or use the mouse wheel to zoom. Double-click to reset."
            } else {
                "Scroll with two fingers or drag to pan. Pinch or use the mouse wheel to zoom. Double-click to reset."
            })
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
        style.font_family = "Inter Variable".into();
        // Inter has no Arabic glyphs. Use the bundled variable face for both weights.
        style.font_fallbacks = Some(FontFallbacks::from_fonts(vec!["Noto Sans Arabic".into()]));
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
                (
                    "Font",
                    system.get_font_for_id(id).map_or_else(|| "Not reported".into(), |face| face.family.to_string()),
                ),
                ("Requested weight", style.font_weight.0.to_string()),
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
            .hero(Hero::full(
                div()
                    .flex()
                    .child(div().debug_selector(|| "core-specimen".into()).font(font).text_size(size).child(sample)),
            ))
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
        }
        let probe_pixel = div()
            .absolute()
            .top_0()
            .left_0()
            .size(px(1.))
            .debug_selector(|| "backend-probe".into())
            .child(self.paint_sample(false));
        let details = div().relative().child(probe_pixel).child(properties(&self.look, rows));
        screen.lede("Inspect the graphics device reported by this window.")
            .section_panel(PanelShell::new("GPU").child(details))
            .note("Device loss is logged if the backend reports failed recovery after this page first opens. Drawing may stop before the page updates.")
    }
}

impl MiniApp for Diagnostic {
    fn enter(&mut self, _: &'static str, _: &mut Context<Self>) {}
    fn leave(&mut self, _: &mut Context<Self>) {
        self.hovered = false;
        Surface::cancel_on(self, |page| &page.surface);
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
                    .hero(Hero::full(div().w_full().h(px(180.)).child(self.paint_sample(border))))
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
    use gpui::{
        AppContext, MouseButton, PinchEvent, ScrollDelta, ScrollEvent, TestAppContext, TestDispatcher, TouchPhase,
        point, px,
    };

    #[test]
    fn regular_and_bold_change_the_rendered_specimen() {
        let backend = crate::parley_lab::application_text_system().unwrap();
        backend.set_layout_error_handler(std::sync::Arc::new(|error| panic!("Rejected specimen: {error:#}")));
        let mut app = TestAppContext::build_with_text_system(TestDispatcher::new(0), None, backend.clone());
        app.update(|cx| {
            crate::parley_lab::paragraph_api::install_typeset(backend.clone(), cx);
            xgpui_parley::install_text_layout(backend, cx);
            xgpui_luma::init(cx).unwrap();
        });
        let (page, cx) = app.add_window_view(|_, cx| Diagnostic::new(super::TEXT, crate::theme::default_look(), cx));
        cx.run_until_parked();
        let regular = cx.debug_bounds("core-specimen").unwrap().size.width;
        let choice = cx.update(|_, cx| page.read(cx).choice.clone().unwrap());
        for index in [1, 0] {
            cx.update(|_, cx| choice.select(index, cx));
            cx.run_until_parked();
            let width = cx.debug_bounds("core-specimen").unwrap().size.width;
            assert!(width > px(0.));
            assert_eq!(width == regular, index == 0, "specimen width at weight choice {index}");
        }
    }

    #[test]
    fn backend_probe_submits_one_pixel_without_a_full_width_bar() {
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).unwrap());
        let (_, cx) = app.add_window_view(|_, cx| Diagnostic::new(super::GPU, crate::theme::default_look(), cx));
        cx.run_until_parked();
        assert_eq!(cx.debug_bounds("backend-probe").unwrap().size, gpui::size(px(1.), px(1.)));
    }

    #[test]
    fn gesture_pad_receives_pinch_and_display_choices_request_window_modes() {
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).unwrap());
        let (input, cx) = app.add_window_view(|_, cx| Diagnostic::new(INPUT, crate::theme::default_look(), cx));
        cx.run_until_parked();
        let position = cx.debug_bounds("core-input").unwrap().center();
        cx.simulate_event(PinchEvent { position, delta: 0.5, modifiers: Default::default(), phase: TouchPhase::Moved });
        cx.update(|_, cx| {
            assert_eq!(input.read(cx).zoom, 1.5);
            assert!(input.read(cx).last_event.contains("PinchEvent"));
        });
        cx.simulate_event(ScrollEvent {
            position,
            delta: ScrollDelta::Pixels(point(px(12.), px(-8.))),
            ..Default::default()
        });
        cx.simulate_mouse_down(position, MouseButton::Left, Default::default());
        let end = position + point(px(20.), px(14.));
        cx.simulate_mouse_move(end, MouseButton::Left, Default::default());
        cx.simulate_mouse_up(end, MouseButton::Left, Default::default());
        cx.update(|_, cx| {
            let page = input.read(cx);
            assert_eq!(page.zoom, 1.5);
            assert_eq!(page.pan, point(px(32.), px(6.)));
            assert!(page.last_event.starts_with("Drag"));
            assert!(!page.surface.is_active());
        });
        cx.simulate_event(gpui::MouseDownEvent {
            position,
            button: MouseButton::Left,
            click_count: 2,
            modifiers: Default::default(),
            first_mouse: false,
        });
        cx.simulate_mouse_up(position, MouseButton::Left, Default::default());
        cx.update(|_, cx| {
            let page = input.read(cx);
            assert_eq!((page.zoom, page.pan), (1., Default::default()));
        });
        #[cfg(target_os = "macos")]
        for (index, mode) in [(1, Presentation::THREE_FINGER_ZOOM), (0, Presentation::default())] {
            let control = cx.update(|_, cx| input.read(cx).choice.clone().unwrap());
            cx.update(|_, cx| control.select(index, cx));
            cx.run_until_parked();
            cx.update(|_, cx| assert_eq!(input.read(cx).presentation(cx), mode));
        }
        let display = cx.update(|_, cx| cx.new(|cx| Diagnostic::new(DISPLAY, crate::theme::default_look(), cx)));
        for (index, mode) in [(1, Presentation::SDR), (2, Presentation::WIDE_GAMUT), (0, Presentation::default())] {
            let control = cx.update(|_, cx| display.read(cx).choice.clone().unwrap());
            cx.update(|_, cx| control.select(index, cx));
            cx.run_until_parked();
            cx.update(|_, cx| assert_eq!(display.read(cx).presentation(cx), mode));
        }
    }
}
