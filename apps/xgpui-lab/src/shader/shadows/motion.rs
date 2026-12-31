//! Adapted from xgpui shader-examples/borders.rs for retained Luma controls.
use super::{ShadowPane, TextRole, text, palette};
use xgpui_shader::BoxStyles;
use gpui::{prelude::*, *};
use std::time::Instant;
use xgpui_curve::{
    func::{Easing, StepPosition},
    geom::{Affine, Rect, rounded_rect_path},
    gpui_paint::stroke_path,
    measure::{MeasuredPath, PathEffect},
};

pub(super) fn gallery(page: &ShadowPane, running: bool, fixed: bool) -> Div {
    let card = |label: &'static str, timing: &'static str, sample: AnyElement| {
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap_2()
            .w(px(212.))
            .py_3()
            .child(text(&page.sample_look, TextRole::Label, label))
            .child(div().flex().items_center().justify_center().h(px(72.)).child(sample))
            .child(text(&page.sample_look, TextRole::Caption, timing))
    };
    let sample = |id: &'static str, label: &'static str| {
        div()
            .id(id)
            .debug_selector(|| id.into())
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(12.))
            .w(px(160.))
            .h(px(48.))
            .bg(rgb(palette::BORDER_SURFACE))
            .child(text(&page.sample_look, TextRole::Label, label))
    };
    let reference = sample("border-reference", "Reference").rounded(px(999.));
    let reference = if fixed {
        reference.animated_border(page.border.layer(Default::default(), super::FIXED_PHASE).expect("fixed reference"))
    } else {
        reference.animated_border(page.travel.clone().paused(!running))
    };
    div()
        .debug_selector(|| "border-gallery".into())
        .w_full()
        .flex()
        .flex_wrap()
        .justify_center()
        .gap_3()
        .p_4()
        .bg(rgb(palette::BORDER_STAGE))
        .child(card("Continuous sweep", "Linear · 2.5 s", page.generate.clone().into_any_element()))
        .child(card("Reference sweep", "Linear · 2.5 s", reference.into_any_element()))
        .child(card("Hover or focus", "Ease-out · 150 ms", page.hold.clone().into_any_element()))
        .child(card("Frame reveal", "Ease-in-out · 200 ms", page.reveal.clone().into_any_element()))
        .child(card(
            "Marching dashes",
            "Linear · 400 ms per dash",
            sample("border-march", "Synchronizing")
                .paint_above(vec![Travel { kind: Pattern::Dashes, running }.into()])
                .into_any_element(),
        ))
        .child(card(
            "Segmented chase",
            "24 steps · 100 ms each",
            sample("border-chase", "Processing")
                .paint_above(vec![Travel { kind: Pattern::Chase, running }.into()])
                .into_any_element(),
        ))
}

// Preserve the current value when an interaction reverses mid-transition.
#[derive(Default)]
struct Tween {
    from: f32,
    target: bool,
    start: Option<Instant>,
}
impl Tween {
    fn value(&mut self, now: Instant, target: bool, ms: f32, easing: Easing, reduced: bool) -> f32 {
        let end = if self.target { 1. } else { 0. };
        let mut value = end;
        if let Some(start) = self.start {
            let t = now.duration_since(start).as_secs_f32() * 1000. / ms;
            if t >= 1. {
                self.start = None;
            } else {
                value = self.from + (end - self.from) * easing.eval(t as f64) as f32;
            }
        }
        if target != self.target {
            self.from = value;
            self.target = target;
            self.start = Some(now);
        }
        if reduced {
            self.start = None;
            return if target { 1. } else { 0. };
        }
        value
    }
}
pub(super) enum Transition {
    Hover(bool),
    Frame(bool),
}
impl BoxPainter for Transition {
    fn paint(&self, a: &PaintedBox, w: &mut Window, cx: &mut App) {
        let Some(id) = a.element_id else { return };
        let (target, ms, easing) = match *self {
            Self::Hover(on) => (on, 150., Easing::EASE_OUT),
            Self::Frame(on) => (on, 200., Easing::EASE_IN_OUT),
        };
        let t = w.with_element_state(id, |state: Option<Tween>, w| {
            let mut tween = state.unwrap_or_default();
            let t = tween.value(Instant::now(), target, ms, easing, cx.reduce_motion());
            if tween.start.is_some() {
                w.request_animation_frame();
            }
            (t, tween)
        });
        let ring = |w: &mut Window, grow: f32, width: f32, color: Hsla| {
            let mut path = PathBuilder::stroke(px(width));
            a.trace(px(grow), &mut path);
            if let Ok(path) = path.build() {
                w.paint_path(path, color);
            }
        };
        ring(w, -0.75, 1.5, rgb(0xc2cee1).into());
        if t > 0. {
            match self {
                Self::Hover(_) => {
                    ring(w, -1., 2., rgb(0x2864dc).opacity(t).into());
                    ring(w, 3., 5., rgb(0x659aff).opacity(0.32 * t).into());
                }
                Self::Frame(_) => ring(w, -4. + 11. * t, 1. + 2. * t, rgb(0x7844cc).opacity(t).into()),
            }
        }
    }
}

enum Pattern {
    Dashes,
    Chase,
}
struct Travel {
    kind: Pattern,
    running: bool,
}
#[derive(Default)]
struct Clock {
    last: Option<Instant>,
    phase: f64,
}
const STEPS: u32 = 24;

fn chase_head(phase: f64) -> f64 {
    Easing::steps(STEPS, StepPosition::JumpEnd).unwrap().eval(phase)
}

impl BoxPainter for Travel {
    fn paint(&self, a: &PaintedBox, w: &mut Window, cx: &mut App) {
        let Some(id) = a.element_id else { return };
        let running = self.running
            && !cx.reduce_motion()
            && w.element_opacity() > 0.
            && !a.bounds.intersect(&w.content_mask().bounds).is_empty();
        let (count, period) = match self.kind {
            Pattern::Dashes => (20, 0.4),
            Pattern::Chase => (STEPS, 2.4),
        };
        let phase = w.with_element_state(id, |state: Option<Clock>, w| {
            let mut clock = state.unwrap_or_default();
            let now = Instant::now();
            if running {
                if let Some(last) = clock.last {
                    clock.phase = (clock.phase + now.duration_since(last).as_secs_f64() / period).fract();
                }
                w.request_animation_frame();
            }
            clock.last = running.then_some(now);
            (clock.phase, clock)
        });
        // Fit a whole number of repeats to the measured outline to avoid a seam.
        let b = a.bounds.inset(px(1.5));
        if b.is_empty() {
            return;
        }
        let f = |p: Pixels| f64::from(f32::from(p));
        let rect = Rect::new(f(b.left()), f(b.top()), f(b.right()), f(b.bottom()));
        let path = rounded_rect_path(rect, (f(a.corner_radii.top_left) - 1.5).max(0.), 0.05);
        let outline = MeasuredPath::new(&path, 0.01).expect("finite lab outline");
        let pitch = outline.length() / f64::from(count);
        let paint = |w: &mut Window, effect: PathEffect, color: u32| {
            let pieces = outline.apply(&effect).expect("bounded lab pattern");
            if let Some(stroke) = stroke_path(&pieces, Affine::IDENTITY, 3.) {
                w.paint_path(stroke, rgb(color));
            }
        };
        match self.kind {
            Pattern::Dashes => {
                let dash = PathEffect::new().dash(&[pitch * 0.6, pitch * 0.4], -phase * pitch).unwrap();
                paint(w, dash, 0x087d83);
            }
            Pattern::Chase => {
                let base = PathEffect::new().dash(&[pitch * 0.74, pitch * 0.26], 0.).unwrap();
                paint(w, base, 0xd4ddeb);
                let n = f64::from(STEPS);
                let head = chase_head(phase);
                for (i, color) in [0x2546ca, 0x5576ec, 0x8ba5ff, 0xb5c6ff].into_iter().enumerate() {
                    let start = (head - i as f64 / n).rem_euclid(1.);
                    let piece = PathEffect::new().trim(start..start + 0.74 / n).unwrap();
                    paint(w, piece, color);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{STEPS, Tween, chase_head};
    use std::time::{Duration, Instant};
    use xgpui_curve::func::Easing;

    #[test]
    fn box_hook_transition_reverses_without_jumping_and_respects_reduced_motion() {
        let mut tween = Tween::default();
        let start = Instant::now();
        let mut at =
            |ms, on, reduced| tween.value(start + Duration::from_millis(ms), on, 200., Easing::EASE_IN_OUT, reduced);
        assert_eq!(at(0, true, false), 0.);
        let mid = at(100, true, false);
        assert!((mid - 0.5).abs() < 0.001);
        assert_eq!(at(100, false, false), mid);
        assert_eq!(at(300, false, false), 0.);
        assert_eq!(at(310, true, true), 1.);
        assert!(tween.start.is_none());
    }

    #[test]
    fn box_hook_chase_holds_each_segment_until_the_next_step() {
        for i in 0..STEPS {
            let n = f64::from(STEPS);
            let start = f64::from(i) / n;
            assert_eq!(chase_head(start), start);
            assert_eq!(chase_head(start + 0.999 / n), start);
        }
    }
}
