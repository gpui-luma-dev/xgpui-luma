//! The Range design: two handles over a histogram, like a price filter.
//!
//! The histogram is a `DomainTrackRenderer` (the SDK's hook for painting a track), but the themed
//! template draws the track at a fixed few pixels tall, so a histogram also needs its own
//! `SliderTemplate`. That makes this design a full template that uses a domain track; the finding
//! is that the track's height belongs to the template, not to the renderer.
use std::sync::{
    Arc,
    atomic::{AtomicU32, Ordering},
};

use gpui::{App, Bounds, Corners, Div, Hsla, Pixels, Stateful, Window, div, fill, point, prelude::*, px, relative, size};
use xgpui_luma::controls::slider::{
    DomainTrackRenderer, SliderInteractionHandlers, SliderOrientation, SliderRenderModel, SliderTemplate,
    SliderTemplateHandlers, ThumbId, attach_linear_interaction, attach_thumb_drag, render_domain_track_layer,
    track_bounds_canvas,
};

/// How many histogram bars there are.
pub(crate) const BARS: usize = 24;
/// The item counts the bars show: a smooth bump with a tail, deterministic so captures are stable.
pub(crate) fn counts() -> [u32; BARS] {
    std::array::from_fn(|i| {
        let x = i as f32 / (BARS - 1) as f32;
        let bump = (-((x - 0.28) / 0.2).powi(2)).exp() + 0.45 * (-((x - 0.7) / 0.14).powi(2)).exp();
        (6. + 94. * bump) as u32
    })
}

const HEIGHT: f32 = 102.;
const HANDLE: f32 = 15.;

/// The selected range as two positions (0..1), shared between the page, which writes them from the
/// slider each frame, and the histogram, which colors the bars inside the range.
#[derive(Clone, Default)]
pub(crate) struct Selection {
    low: Arc<AtomicU32>,
    high: Arc<AtomicU32>,
}

impl Selection {
    pub(crate) fn set(&self, low: f32, high: f32) {
        self.low.store(low.to_bits(), Ordering::Relaxed);
        self.high.store(high.to_bits(), Ordering::Relaxed);
    }

    fn get(&self) -> (f32, f32) {
        (f32::from_bits(self.low.load(Ordering::Relaxed)), f32::from_bits(self.high.load(Ordering::Relaxed)))
    }
}

pub(crate) struct Histogram {
    pub selection: Selection,
    pub inside: Hsla,
    pub outside: Hsla,
}

impl DomainTrackRenderer for Histogram {
    fn paint(&self, bounds: Bounds<Pixels>, _: SliderOrientation, _: bool, window: &mut Window) {
        let counts = counts();
        let max = counts.iter().copied().max().unwrap_or(1) as f32;
        let (low, high) = self.selection.get();
        let gap = 3.;
        let width = (bounds.size.width.as_f32() - gap * (BARS as f32 - 1.)) / BARS as f32;
        for (i, count) in counts.iter().enumerate() {
            let center = (i as f32 + 0.5) / BARS as f32;
            let height = (bounds.size.height.as_f32() - 6.) * (*count as f32 / max);
            let origin = point(
                bounds.origin.x + px(i as f32 * (width + gap)),
                bounds.origin.y + bounds.size.height - px(height) - px(6.),
            );
            let mut bar = fill(
                Bounds { origin, size: size(px(width), px(height)) },
                if (low..=high).contains(&center) {
                    self.inside
                } else {
                    self.outside
                },
            );
            bar.corner_radii = Corners::all(px(2.));
            window.paint_quad(bar);
        }
    }
}

pub(crate) struct RangeTemplate {
    pub handle: Hsla,
    pub handle_border: Hsla,
    pub baseline: Hsla,
}

impl RangeTemplate {
    pub(crate) fn new(handle: Hsla, handle_border: Hsla, baseline: Hsla) -> Arc<dyn SliderTemplate> {
        Arc::new(Self { handle, handle_border, baseline })
    }
}

impl SliderTemplate for RangeTemplate {
    fn render(
        &self,
        model: &SliderRenderModel<'_>,
        handlers: SliderTemplateHandlers,
        _primary_thumb_id: ThumbId,
        _window: &mut Window,
        _cx: &mut App,
    ) -> Stateful<Div> {
        let SliderTemplateHandlers {
            track_bounds,
            hover,
            mouse_down,
            mouse_move,
            mouse_up,
            mouse_up_out,
            drag_move,
            thumb_mouse_down,
        } = handlers;
        let interaction = SliderInteractionHandlers {
            hover,
            mouse_down,
            mouse_move,
            mouse_up,
            mouse_up_out,
            drag_move: drag_move.clone(),
        };
        let model_id = model.id.clone();
        let enabled = model.enabled;
        let handle = self.handle;
        let border = self.handle_border;

        let handles = model.thumbs.iter().map(|thumb| {
            let node = div()
                .id(("custom-controls-range-handle", thumb.id.as_u64() as usize))
                .absolute()
                .left(relative(thumb.position.clamp(0., 1.)))
                .ml(px(-HANDLE / 2.))
                .bottom(px(-HANDLE / 2. + 3.))
                .size(px(HANDLE))
                .rounded_full()
                .bg(handle)
                .border_1()
                .border_color(border)
                .shadow_md();
            attach_thumb_drag(node, &model_id, thumb.id, thumb_mouse_down.clone(), drag_move.clone(), enabled)
        });

        // The inner box is the track: the handles' centers run from its left to its right edge.
        let track = div()
            .relative()
            .size_full()
            .children(render_domain_track_layer(model, px(0.)))
            .child(div().absolute().left_0().right_0().bottom(px(2.)).h(px(2.)).bg(self.baseline))
            .child(track_bounds_canvas(track_bounds))
            .children(handles);
        let root = div()
            .id(model.id.clone())
            .w_full()
            .h(px(HEIGHT + HANDLE / 2.))
            .px(px(HANDLE / 2.))
            .pb(px(HANDLE / 2.))
            .child(track);
        attach_linear_interaction(root, model, interaction)
    }
}
