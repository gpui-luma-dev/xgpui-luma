//! Canvas and Mandelbrot adapted from xgpui-ext-lab 74b8e4e; Luma controls and retained app lifecycle.
//! Both pages are `LabScreen`s (see `screen.rs`) around one canvas viewport.
mod editor;
mod interaction;
mod mandelbrot;
mod minimap;
mod overview_map;
mod palette;
mod profile;
mod screen;
mod tools;
use interaction::Gesture;
use xgpui_luma::interaction::surface::{EditorSurface, Navigation, Surface, SurfaceExt, SurfacePolicy, SurfaceTool};

use gpui::{prelude::*, *};
use std::{collections::BTreeSet, path::PathBuf, sync::Arc, time::Instant};
use xgpui_luma_look_radix::Look;

use crate::screen::TextRole;
use crate::theme::ColorVizLookExt;
use xgpui_canvas::{
    Camera2D, Canvas as SpatialCanvas, GridPainter, GridStyle, LevelOfDetail, Point as WorldPoint, Scene, SceneItem,
    WorldBounds,
};

pub struct Lab {
    look: Arc<Look>,
    controls: screen::Controls,
    active: bool,
    results: Option<[profile::Timings; 3]>,
    /// Sweep progress and errors, shown as a notice.
    status: Option<String>,
    fractal: mandelbrot::Mandelbrot,
    mandelbrot_input: Surface<Self>,
    profile: Option<profile::Profile>,
    smoke: Option<(PathBuf, usize, bool)>,
    grid: GridPainter,
    grid_style: GridStyle,
    scene: Scene<usize>,
    preview: minimap::Preview,
    overview: Arc<xgpui_canvas::Overview>,
    minimap_image: Arc<RenderImage>,
    overview_key: (usize, u64),
    map_thumbnail: bool,
    map_input: EditorSurface<Self, Point<Pixels>>,
    whole_scene_map: bool,
    map_bounds: Bounds<Pixels>,
    show_minimap: bool,
    focus: FocusHandle,
    camera: Camera2D,
    bounds: Bounds<Pixels>,
    spatial_input: EditorSurface<Self, usize>,
    selected: BTreeSet<usize>,
    gesture: Option<Gesture>,
    snap_guides: Vec<xgpui_canvas::AlignmentGuide>,
}

impl Lab {
    fn viewport(&self) -> WorldPoint {
        WorldPoint::new(f64::from(f32::from(self.bounds.size.width)), f64::from(f32::from(self.bounds.size.height)))
    }
}

impl Lab {
    fn set_tool(&mut self, tool: SurfaceTool) {
        Surface::set_tool_on(self, |lab| &lab.spatial_input, tool);
    }

    fn reset_view(&mut self) {
        self.cancel_interaction();
        self.camera = Camera2D::default();
        self.invalidate_preview();
    }
}

impl Render for Lab {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.active {
            return div().into_any_element();
        }
        let started = Instant::now();
        self.check_mandelbrot(window, cx);
        let smoke_viewport = self.viewport();
        if let Some((directory, stored_tick, pending)) = &mut self.smoke
            && !*pending
            && !self.preview.capturing
        {
            *pending = true;
            let tick = *stored_tick + 1;
            let scenario = (tick - 1) / 8;
            if (tick - 1) % 8 == 0 {
                self.camera = Camera2D::default();
                match scenario {
                    1 => self.camera.zoom_at(WorldPoint::new(137., 247.), smoke_viewport, 1e-10),
                    2 => self.camera.zoom_at(WorldPoint::new(137., 247.), smoke_viewport, 1e10),
                    3 => self.camera.pan_by(WorldPoint::new(1e10 + 13., -1e10 + 7.)),
                    4 => window.resize(size(px(800.), px(600.))),
                    5 => self.camera.zoom_at(
                        WorldPoint::new(smoke_viewport.x / 2., smoke_viewport.y / 2.),
                        smoke_viewport,
                        0.1,
                    ),
                    _ => (),
                }
            }
            let capture = (tick % 8 == 0).then(|| directory.join(format!("{scenario}.png")));
            let preview = (tick % 8 == 3 && (6..=7).contains(&scenario)).then_some(scenario == 6);
            let done = tick >= 64;
            let overview_capture = directory.join("whole-canvas.png");
            let entity = cx.entity();
            window.on_next_frame(move |window, cx| {
                if let Some(marquee) = preview {
                    interaction::smoke_preview(&entity, window, cx, marquee);
                }
                if let Some(path) = capture {
                    smoke_click(&entity, window, cx);
                    if scenario == 0 || scenario == 5 {
                        interaction::smoke_marquee(&entity, window, cx);
                    }
                    window.render_to_image().expect("capture smoke frame").save(path).expect("save smoke frame");
                }
                if done {
                    entity.update(cx, |lab, _| {
                        lab.whole_scene_map = true;
                        lab.refresh_overview();
                    });
                    window.draw(cx).clear(cx);
                    overview_map::smoke_navigation(&entity, window, cx);
                    overview_map::smoke_invalidation_and_modes(&entity, window, cx);
                    window.draw(cx).clear(cx);
                    window.render_to_image().expect("capture minimap").save(overview_capture).expect("save minimap");
                    cx.quit();
                } else {
                    entity.update(cx, |this, cx| {
                        let smoke = this.smoke.as_mut().unwrap();
                        smoke.1 = tick;
                        smoke.2 = false;
                        cx.notify();
                    });
                }
            });
            window.request_animation_frame();
        }
        if let Some(profile) = &mut self.profile
            && !self.preview.capturing
        {
            let count = profile.begin(started);
            if self.scene.len() != count {
                self.scene = make_scene(count);
            }
            if profile.frame == 301 {
                self.camera = Camera2D::default();
                self.camera.zoom_at(
                    WorldPoint::new(smoke_viewport.x / 2., smoke_viewport.y / 2.),
                    smoke_viewport,
                    0.01,
                );
            }
            self.grid_style = if self.scene.len() == 10_000 {
                GridStyle::Lines
            } else {
                GridStyle::Dots
            };
            self.camera.pan_by(WorldPoint::new(1., 0.5));
        }
        let viewport = self.viewport();
        let zoom = self.camera.zoom() as f32;
        let mut cards = Vec::new();
        let mut proxies = Vec::new();
        let mut point_count = 0;
        for entry in self.scene.visible(self.camera, viewport).filter(|_| !self.fractal.enabled) {
            let id = entry.item.data;
            let screen = entry.screen_bounds.min;
            if entry.detail != LevelOfDetail::Full {
                let mut bounds = Bounds::new(
                    point(px(screen.x as f32), px(screen.y as f32)),
                    size(
                        px((entry.screen_bounds.max.x - screen.x) as f32),
                        px((entry.screen_bounds.max.y - screen.y) as f32),
                    ),
                );
                if entry.detail == LevelOfDetail::Point {
                    point_count += 1;
                    // A small filled proxy at the object's center, never a 1px border.
                    let center = bounds.center();
                    bounds.size = size(px(1.), px(1.));
                    bounds.origin = center - point(px(0.5), px(0.5));
                }
                proxies.push((bounds, self.selected.contains(&id)));
                continue;
            }
            cards.push(
                div()
                    .id(id)
                    .absolute()
                    .left(px(screen.x as f32))
                    .top(px(screen.y as f32))
                    .w(px(160. * zoom))
                    .h(px(80. * zoom))
                    .overflow_hidden()
                    .bg(rgb(if self.selected.contains(&id) {
                        palette::CARD_SELECTED
                    } else {
                        palette::CARD
                    }))
                    .border_1()
                    .border_color(rgb(palette::CARD_EDGE))
                    .text_size(px(16. * zoom))
                    .text_color(rgb(palette::CARD_TEXT))
                    .child(div().absolute().top_0().left_0().child(crate::language::display(format!("Card {id}")))),
            );
        }
        let full_count = cards.len();
        let proxy_count = proxies.len();
        if let Some(profile) = &mut self.profile
            && !self.preview.capturing
        {
            if let Some(results) = profile.record_build(started.elapsed().as_secs_f64() * 1000.) {
                self.results = Some(results);
                self.profile = None;
                self.status = None;
            } else {
                window.request_animation_frame();
            }
        }
        let entity = cx.entity();
        let marquee = self.marquee();
        let guides = self.snap_guides.clone();
        self.schedule_mandelbrot(window, cx);
        let fractal = self.fractal.enabled.then(|| self.fractal_element());
        if self.fractal.ready_for_capture()
            && let Some(path) = self.fractal.capture.take()
        {
            window.on_next_frame(move |window, cx| {
                window.render_to_image().expect("capture Mandelbrot").save(path).expect("save Mandelbrot");
                cx.quit();
            });
            window.request_animation_frame();
        }
        if self.show_minimap && self.whole_scene_map && self.overview_key != self.scene.cache_key() {
            self.refresh_overview();
        }
        minimap::schedule(self, window, cx);
        let minimap = (self.show_minimap && !self.preview.hidden).then(|| {
            if self.whole_scene_map {
                self.overview_map(cx)
            } else {
                self.minimap(cx)
            }
        });
        let wide = window.color_status().effective() == WindowColorMode::WideGamutSdr;
        let viewport = self.viewport_element(entity, cards, proxies, fractal, minimap, marquee, guides, cx);
        let drawn = screen::Drawn { cards: full_count, proxies: proxy_count, points: point_count };
        let screen = self.screen(viewport, drawn, wide, cx);
        // Keys act anywhere on the page, including while one of its controls has focus.
        div()
            .id("canvas-lab")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if !this.fractal.enabled
                    && let Some(tool) = tools::shortcut(event)
                {
                    this.set_tool(tool);
                    cx.stop_propagation();
                    cx.notify();
                    return;
                }
                if event.keystroke.key == "g" {
                    this.grid_style = match this.grid_style {
                        GridStyle::Lines => GridStyle::Dots,
                        GridStyle::Dots => GridStyle::Lines,
                    };
                    cx.notify();
                }
                // No page-swap key: Spatial Canvas and Mandelbrot each have a navigation entry,
                // and a key that swapped them would leave the navigation showing the wrong page.
                if event.keystroke.key == "t" && !this.fractal.enabled {
                    this.cancel_interaction();
                    this.whole_scene_map = !this.whole_scene_map;
                    cx.notify();
                }
                if event.keystroke.key == "m" {
                    this.cancel_interaction();
                    this.show_minimap = !this.show_minimap;
                    cx.notify();
                }
                if event.keystroke.key == "escape" {
                    this.cancel_interaction();
                    cx.notify();
                }
                if event.keystroke.key == "r" {
                    this.reset_view();
                    cx.notify();
                }
                if event.keystroke.key == "o" {
                    this.cancel_interaction();
                    this.overview_zoom();
                    cx.notify();
                }
                if event.keystroke.key == "b" {
                    this.cancel_interaction();
                    this.set_scene_size(if this.scene.len() == 10_000 { 100_000 } else { 10_000 });
                    cx.notify();
                }
            }))
            .size_full()
            .child(screen)
            .into_any_element()
    }
}

impl Lab {
    /// The canvas viewport: the hero of both pages. Pointer input here pans, zooms and edits the scene.
    #[allow(clippy::too_many_arguments)]
    fn viewport_element(
        &self,
        entity: Entity<Self>,
        cards: Vec<Stateful<Div>>,
        proxies: Vec<(Bounds<Pixels>, bool)>,
        fractal: Option<AnyElement>,
        minimap: Option<AnyElement>,
        marquee: Option<WorldBounds>,
        guides: Vec<xgpui_canvas::AlignmentGuide>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let camera = self.camera;
        let viewport = div()
            .id("viewport")
            .debug_selector(|| "canvas-viewport".into())
            .relative()
            .w_full()
            .h_full()
            .flex_shrink_0()
            .overflow_hidden()
            .bg(rgb(palette::STAGE))
            .border_1()
            .border_color(self.look.chrome().border);
        let viewport = if self.fractal.enabled {
            viewport.surface(&self.mandelbrot_input, |view| view, cx)
        } else {
            viewport.surface(&self.spatial_input, |lab| lab, cx)
        };
        viewport
            .child(
                SpatialCanvas::new(self.camera, &self.grid, self.grid_style)
                    .size_full()
                    .child(
                        canvas(
                            move |bounds, _, cx| {
                                entity.update(cx, |this, cx| {
                                    if this.bounds != bounds {
                                        this.bounds = bounds;
                                        cx.notify();
                                    }
                                });
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .size_full(),
                    )
                    .child(
                        canvas(
                            |_, _, _| (),
                            move |bounds, _, window, _| {
                                for (mut proxy, selected) in proxies {
                                    proxy.origin += bounds.origin;
                                    window.paint_quad(fill(
                                        proxy,
                                        rgb(if selected {
                                            palette::PROXY_SELECTED
                                        } else {
                                            palette::PROXY
                                        }),
                                    ));
                                }
                            },
                        )
                        .absolute()
                        .size_full(),
                    )
                    .children(cards)
                    .children(fractal)
                    .child(
                        canvas(
                            |_, _, _| (),
                            move |bounds, _, window, _| {
                                interaction::paint_overlay(window, bounds, camera, marquee, &guides)
                            },
                        )
                        .absolute()
                        .size_full(),
                    ),
            )
            .children(minimap)
            .into_any_element()
    }

    fn navigate_mandelbrot(&mut self, request: Navigation) -> bool {
        interaction::apply_navigation(&mut self.camera, self.bounds, request, interaction::MANDELBROT_LIMITS)
    }
}

// Dispatch real GPUI input against the rendered viewport in native smoke mode.
fn smoke_click(entity: &Entity<Lab>, window: &mut Window, cx: &mut App) {
    entity.update(cx, |lab, _| {
        lab.cancel_interaction();
        lab.set_tool(SurfaceTool::Select);
    });
    let target = {
        let lab = entity.read(cx);
        let viewport = lab.viewport();
        lab.scene.visible(lab.camera, viewport).next().map(|entry| {
            let rect = entry.screen_bounds;
            let local = WorldPoint::new(
                (rect.min.x.max(0.) + rect.max.x.min(viewport.x)) / 2.,
                (rect.min.y.max(0.) + rect.max.y.min(viewport.y)) / 2.,
            );
            let expected = lab.scene.hit_test(lab.camera.screen_to_world(local, viewport)).unwrap().data;
            (lab.bounds.origin + point(px(local.x as f32), px(local.y as f32)), expected)
        })
    };
    if let Some((position, expected)) = target {
        window.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position, ..Default::default() }), cx);
        window.dispatch_event(
            PlatformInput::MouseDown(MouseDownEvent {
                position,
                button: MouseButton::Left,
                click_count: 1,
                ..Default::default()
            }),
            cx,
        );
        window.dispatch_event(
            PlatformInput::MouseUp(MouseUpEvent { position, button: MouseButton::Left, ..Default::default() }),
            cx,
        );
        assert!(entity.read(cx).selected.contains(&expected), "native viewport selection");
    }
}

fn make_scene(count: usize) -> Scene<usize> {
    Scene::new((0..count).map(|id| {
        let min = WorldPoint::new((id % 100) as f64 * 200. - 10000., (id / 100) as f64 * 120. - 6000.);
        SceneItem { bounds: WorldBounds { min, max: WorldPoint::new(min.x + 160., min.y + 80.) }, data: id }
    }))
}

impl Lab {
    pub fn new(look: Arc<Look>, cx: &mut Context<Self>) -> Self {
        let controls = screen::Controls::new(&look, cx);
        let scene = make_scene(10_000);
        let overview = Arc::new(xgpui_canvas::Overview::new(&scene));
        let minimap_image = overview_map::thumbnail(&scene, &overview);
        Self {
            look,
            controls,
            active: true,
            results: None,
            status: None,
            mandelbrot_input: SurfacePolicy::viewer().on_navigate(Self::navigate_mandelbrot).bind(cx),
            fractal: mandelbrot::Mandelbrot::new(false, None, false, None),
            preview: minimap::Preview::default(),
            overview,
            minimap_image,
            overview_key: scene.cache_key(),
            map_thumbnail: true,
            map_input: SurfacePolicy::editor()
                .hit_test(|lab: &Self, at| lab.map_bounds.contains(&at).then_some(at))
                .on_select(|lab, at, _| {
                    if let Some(at) = at {
                        lab.navigate_map(at);
                    }
                })
                .on_drag(|lab, at, _| lab.navigate_map(at))
                .on_release(|lab, at, _| lab.navigate_map(at))
                .bind(cx),
            whole_scene_map: true,
            map_bounds: Bounds::default(),
            show_minimap: true,
            profile: None,
            smoke: None,
            grid: GridPainter::new().expect("canvas grid"),
            grid_style: GridStyle::Lines,
            scene,
            focus: cx.focus_handle(),
            camera: Camera2D::default(),
            bounds: Bounds::default(),
            spatial_input: SurfacePolicy::editor()
                .initial_tool(SurfaceTool::Pan)
                .background_marquee()
                .marquee_when(|keys| keys.shift)
                .hit_test(|lab: &Self, at| lab.scene.hit_test(lab.world_at(at)).map(|item| item.data))
                .on_navigate(Self::navigate_cards)
                .on_select(Self::select_card)
                .on_move_start(Self::begin_card_move)
                .on_marquee_start(Self::begin_marquee)
                .on_drag(Self::update_selection)
                .on_release(Self::finish_selection)
                .on_cancel(Self::cancel_selection)
                .bind(cx),
            selected: BTreeSet::new(),
            gesture: None,
            snap_guides: Vec::new(),
        }
    }
    pub fn activate(&mut self, fractal: bool, cx: &mut Context<Self>) {
        self.active = true;
        if self.profile.is_none() {
            self.status = None;
        }
        if self.fractal.enabled != fractal {
            self.fractal.toggle();
            self.reset_view();
            self.show_minimap = !fractal;
            self.whole_scene_map = !fractal;
        }
        cx.notify();
    }
    pub fn ready_for_capture(&self) -> bool {
        !self.fractal.enabled || self.fractal.ready_for_capture()
    }
    pub fn suspend(&mut self) {
        self.active = false;
        self.cancel_interaction();
        if self.profile.take().is_some() {
            self.status = Some("Sweep cancelled when leaving the pane.".into());
        }
        self.fractal.suspend();
    }
}

#[cfg(all(test, feature = "test-support"))]
mod luma_tests {
    use super::*;
    use xgpui_luma::controls::button::ButtonEvent;
    #[::core::prelude::v1::test]
    fn luma_canvas_controls_change_scene_and_suspend_pending_work() {
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).unwrap());
        let (page, cx) = app.add_window_view(|_, cx| Lab::new(crate::theme::default_look(), cx));
        cx.run_until_parked();
        let (scene, reset) =
            cx.update(|_, cx| (page.read(cx).controls.scene.clone(), page.read(cx).controls.reset.clone()));
        cx.update(|_, cx| scene.select(1, cx));
        page.update(cx, |page, _| assert_eq!(page.scene.len(), 100_000));
        page.update(cx, |page, cx| {
            page.activate(true, cx);
            assert!(page.fractal.enabled);
            page.suspend();
            assert!(!page.active);
            assert!(page.gesture.is_none());
        });
        reset.update(cx, |_, cx| cx.emit(ButtonEvent::Activate));
        page.update(cx, |page, _| assert_eq!(page.camera.zoom(), 1.));
    }

    #[::core::prelude::v1::test]
    fn sweep_shows_timing_cards_in_the_pane() {
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).unwrap());
        let (page, cx) = app.add_window_view(|_, cx| Lab::new(crate::theme::default_look(), cx));
        cx.simulate_resize(size(px(1200.), px(1200.)));
        cx.run_until_parked();
        let selected = cx.debug_bounds("canvas-caption-selected").unwrap();
        let play = cx.debug_bounds("canvas-run-sweep").unwrap().center();
        cx.simulate_click(play, Default::default());
        cx.run_until_parked();
        // Exercise the former capture frames and completion without drawing all 450 frames.
        for frame in [20, 170, 301, 320, 450] {
            page.update(cx, |lab, cx| {
                let profile = lab.profile.as_mut().unwrap();
                while profile.frame < frame - 1 {
                    profile.begin(Instant::now());
                    profile.record_build(1.);
                }
                cx.notify();
            });
            cx.run_until_parked();
            assert_eq!(cx.debug_bounds("canvas-caption-selected").unwrap().origin.x, selected.origin.x);
            cx.update(|window, cx| window.simulate_next_frame(cx));
            cx.run_until_parked();
        }
        page.update(cx, |lab, _| assert!(lab.profile.is_none() && lab.results.is_some()));
        for selector in ["canvas-timing-0", "canvas-timing-1", "canvas-timing-2"] {
            assert!(cx.debug_bounds(selector).is_some());
        }
    }

    #[::core::prelude::v1::test]
    fn spatial_pan_protects_cards_and_select_supports_movement_and_additive_selection() {
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).unwrap());
        let (page, cx) = app.add_window_view(|_, cx| Lab::new(crate::theme::default_look(), cx));
        cx.simulate_resize(size(px(1100.), px(1000.)));
        cx.run_until_parked();
        let center = cx.update(|_, cx| page.read(cx).bounds.center());
        let card = center + point(px(20.), px(20.));
        let background = center + point(px(180.), px(100.));
        let delta = point(px(32.), px(16.));
        let original = cx.update(|_, cx| page.read(cx).scene.items()[5050].bounds.min);
        let camera = cx.update(|_, cx| page.read(cx).camera.center());
        cx.simulate_mouse_down(card, MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_up(card + delta, MouseButton::Left, Modifiers::none());
        cx.update(|_, cx| {
            let lab = page.read(cx);
            assert_eq!(lab.spatial_input.tool(), Some(SurfaceTool::Pan));
            assert_ne!(lab.camera.center(), camera);
            assert_eq!(lab.scene.items()[5050].bounds.min, original);
            assert!(lab.selected.is_empty());
        });
        cx.simulate_keystrokes("r v");
        cx.run_until_parked();
        cx.update(|_, cx| {
            let lab = page.read(cx);
            assert_eq!(lab.camera.center(), camera);
            assert_eq!(lab.controls.tools.read(cx).selected_id().unwrap(), "select");
        });
        for keys in [Modifiers::shift(), Modifiers::none()] {
            cx.simulate_mouse_down(card, MouseButton::Left, keys);
            cx.simulate_mouse_move(card + delta, MouseButton::Left, Modifiers::alt());
            cx.update(|_, cx| {
                let lab = page.read(cx);
                assert_eq!(lab.marquee().is_some(), keys.shift);
                assert_eq!(lab.scene.items()[5050].bounds.min == original, keys.shift);
                assert!(lab.selected.contains(&5050));
            });
            cx.simulate_keystrokes("escape");
            cx.simulate_mouse_up(card + delta, MouseButton::Left, Modifiers::none());
            cx.update(|_, cx| assert_eq!(page.read(cx).scene.items()[5050].bounds.min, original));
        }
        let next_card = card + point(px(200.), px(0.));
        cx.simulate_mouse_down(background, MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_up(next_card, MouseButton::Left, Modifiers::none());
        cx.update(|_, cx| assert_eq!(page.read(cx).selected, BTreeSet::from([5051])));
        cx.simulate_mouse_down(background, MouseButton::Left, Modifiers::shift());
        cx.simulate_mouse_up(card, MouseButton::Left, Modifiers::shift());
        cx.update(|_, cx| assert_eq!(page.read(cx).selected, BTreeSet::from([5050, 5051])));
        cx.simulate_click(next_card, Modifiers::shift());
        cx.update(|_, cx| {
            let lab = page.read(cx);
            assert_eq!(lab.selected, BTreeSet::from([5050]));
            assert_eq!(lab.camera.center(), camera);
            assert!(!lab.spatial_input.is_active());
        });
        let toolbar = cx.debug_bounds("canvas-tools").unwrap();
        cx.simulate_click(point(toolbar.left() + px(20.), toolbar.center().y), Modifiers::none());
        cx.run_until_parked();
        cx.update(|_, cx| assert_eq!(page.read(cx).spatial_input.tool(), Some(SurfaceTool::Pan)));
        cx.simulate_keystrokes("v");
        cx.update(|_, cx| assert_eq!(page.read(cx).spatial_input.tool(), Some(SurfaceTool::Select)));
    }

    #[::core::prelude::v1::test]
    fn both_pages_render_as_lab_screens() {
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).unwrap());
        let (page, cx) = app.add_window_view(|_, cx| Lab::new(crate::theme::default_look(), cx));
        cx.run_until_parked();
        for slot in [
            "spatial-canvas-crumb",
            "spatial-canvas-title",
            "spatial-canvas-hero",
            "spatial-canvas-caption",
            "spatial-canvas-controls",
            "spatial-canvas-cards",
            "spatial-canvas-note",
            "spatial-canvas-credits",
        ] {
            assert!(cx.debug_bounds(slot).is_some(), "{slot}");
        }
        cx.simulate_resize(size(px(900.), px(600.)));
        cx.run_until_parked();
        let hero = cx.debug_bounds("spatial-canvas-hero").unwrap();
        let viewport = cx.debug_bounds("canvas-viewport").unwrap();
        let tools = cx.debug_bounds("canvas-tools").unwrap();
        assert!(tools.bottom() <= viewport.top());
        assert_eq!(viewport.size.height, px(400.));
        let zoom = cx.update(|_, cx| page.read(cx).camera.zoom());
        let center = cx.update(|_, cx| page.read(cx).camera.center());
        let wheel = |position| ScrollEvent {
            position,
            delta: ScrollDelta::Pixels(point(px(0.), px(-40.))),
            ..Default::default()
        };
        cx.simulate_event(wheel(hero.center()));
        cx.run_until_parked();
        assert_ne!(cx.update(|_, cx| page.read(cx).camera.center()), center);
        assert_eq!(cx.update(|_, cx| page.read(cx).camera.zoom()), zoom, "two-finger scrolling pans");
        cx.simulate_event(ScrollEvent { delta: ScrollDelta::Lines(point(0., -1.)), ..wheel(hero.center()) });
        cx.run_until_parked();
        assert!(cx.update(|_, cx| page.read(cx).camera.zoom()) < zoom);
        assert_eq!(cx.debug_bounds("spatial-canvas-hero").unwrap(), hero);
        cx.simulate_event(wheel(point(px(20.), px(20.))));
        cx.run_until_parked();
        assert!(cx.debug_bounds("spatial-canvas-hero").unwrap().top() < hero.top());
        for id in ["spatial-canvas-hero", "mandelbrot-hero"] {
            page.update(cx, |page, cx| page.activate(id == "mandelbrot-hero", cx));
            let mut heights = Vec::new();
            for height in [600., 1150., 1350., 2200., 600.] {
                cx.simulate_resize(size(px(1050.), px(height)));
                cx.run_until_parked();
                let bounds = cx.debug_bounds("canvas-viewport").unwrap();
                heights.push(bounds.size.height);
                if height == 2200. {
                    assert_eq!(bounds.size.height, bounds.size.width, "{id}");
                }
            }
            assert_eq!(heights[0], px(400.));
            assert!(heights[1] > heights[0] && heights[2] > heights[1], "{id} {heights:?}");
            assert_eq!(heights[4], heights[0]);
        }
        for slot in [
            "mandelbrot-title",
            "mandelbrot-hero",
            "mandelbrot-caption",
            "mandelbrot-controls",
            "mandelbrot-cards",
        ] {
            assert!(cx.debug_bounds(slot).is_some(), "{slot}");
        }
        assert!(cx.debug_bounds("spatial-canvas-hero").is_none());
        assert!(cx.debug_bounds("canvas-tools").is_none());

        let (at, center, zoom) = cx.update(|_, cx| {
            let lab = page.read(cx);
            (lab.bounds.center(), lab.camera.center(), lab.camera.zoom())
        });
        let to = at + point(px(24.), px(16.));
        cx.simulate_mouse_down(at, MouseButton::Left, Default::default());
        cx.simulate_mouse_move(to, MouseButton::Left, Default::default());
        cx.simulate_mouse_up(to, MouseButton::Left, Default::default());
        cx.update(|_, cx| {
            let lab = page.read(cx);
            assert_ne!(lab.camera.center(), center);
            assert_eq!(lab.camera.zoom(), zoom);
            assert!(!lab.mandelbrot_input.is_active());
            assert!(lab.gesture.is_none());
        });
        cx.simulate_event(ScrollEvent { delta: ScrollDelta::Lines(point(0., 1.)), ..wheel(at) });
        assert!(cx.update(|_, cx| page.read(cx).camera.zoom()) > zoom);
    }
}

/// Spatial Canvas and Mandelbrot share one `Lab`, so their camera, selection and capture readiness
/// stay within Canvas. The Shape Editor is an entity of its own.
pub(crate) const APP: crate::mini_app::Definition = crate::mini_app::Definition {
    id: crate::mini_app::Workspace::new("xgpui-canvas"),
    label: "xgpui-canvas",
    group: crate::mini_app::Group::Extension,
    pages: &[("Spatial Canvas", "Spatial Canvas"), ("Mandelbrot", "Mandelbrot"), ("Shape Editor", "Shape Editor")],
    warm: None,
    mount: |services, cx| {
        use gpui::AppContext as _;
        Box::new(cx.new(|_| crate::mini_app::Router::<Slot>::new(services.clone())))
    },
};

/// The workspace's page entities: Spatial Canvas and Mandelbrot share `Lab`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Slot {
    Lab,
    ShapeEditor,
}

impl crate::mini_app::PageSet for Slot {
    fn for_page(page: &'static str) -> Self {
        match page {
            "Shape Editor" => Self::ShapeEditor,
            _ => Self::Lab,
        }
    }

    fn build(self, services: &crate::mini_app::Services, cx: &mut App) -> Box<dyn crate::mini_app::Mounted> {
        let look = services.look.clone();
        match self {
            Self::Lab => Box::new(cx.new(|cx| Lab::new(look, cx))),
            Self::ShapeEditor => Box::new(cx.new(|cx| editor::ShapeEditor::new(look, cx))),
        }
    }
}

impl crate::mini_app::MiniApp for Lab {
    fn enter(&mut self, page: &'static str, cx: &mut Context<Self>) {
        self.activate(page == "Mandelbrot", cx);
    }

    fn leave(&mut self, cx: &mut Context<Self>) {
        self.controls.sweep.leave(cx);
        self.suspend();
    }

    fn ready_for_capture(&self, _cx: &App) -> bool {
        Lab::ready_for_capture(self)
    }
}
