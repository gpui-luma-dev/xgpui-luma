//! Animation is sampled from the editor's points. Preview, comparison and saved
//! variations use the same frame, and Stop returns to the unmodified field.
use super::*;
use crate::lab_controls::{Choice, labels};
use std::f32::consts::TAU;

const DEFAULT_SPEED: f32 = 0.25;
const DEFAULT_DISTANCE: f32 = 25.;
const MODES: [&str; 3] = ["Drift", "Transform", "Spread"];

#[derive(Clone, Copy, Default, PartialEq)]
enum Mode {
    #[default]
    Drift,
    Transform,
    Spread,
}

/// Offset the two axes by a quarter turn and stagger each point along the loop.
/// Near an edge blend toward a one-sided arc so even corner points can move.
fn drift(origin: f32, phase: f32, offset: f32, distance: f32) -> f32 {
    let wave = ((phase + offset).sin() - offset.sin()) * 0.5;
    let inward = (1. - phase.cos()) * 0.5;
    let edge = origin.min(1. - origin);
    let travel = distance.min(edge);
    let side = if origin < 0.5 { 1. } else { -1. };
    (origin + travel * wave + side * (distance - travel) * inward).clamp(0., 1.)
}

pub(in crate::gradient_builder::builder) struct Playback {
    last: Option<Instant>,
    phase: f32,
    mode: Mode,
    pub(super) speed: f32,
    distance: f32,
    pub(super) motion: Choice,
    pub(in crate::gradient_builder::builder) player: crate::lab_controls::playback::Player,
    pub(super) speed_slider: Entity<SliderControl>,
    distance_slider: Entity<SliderControl>,
}

impl Playback {
    pub(super) fn new(look: &Look, cx: &mut Context<GradientBuilder>) -> Self {
        let player = crate::lab_controls::playback::Player::new("freeform-animate", look, cx, |lab, cx| {
            lab.set_freeform_animation(!lab.freeform_page.playback.running(), cx);
        });
        let motion = Choice::new("freeform-motion", "Motion", look, labels(&MODES), 0, cx, |lab, i, cx| {
            lab.freeform_metrics = Default::default();
            let playback = &mut lab.freeform_page.playback;
            playback.mode = match i {
                1 => Mode::Transform,
                2 => Mode::Spread,
                _ => Mode::Drift,
            };
            playback.rewind(lab.spread_percent);
            cx.notify();
        });
        let speed_slider = radix::Slider::new("freeform-speed")
            .look(look)
            .range(0.1..2.)
            .step(0.05)
            .value(DEFAULT_SPEED)
            .spawn(cx);
        let distance_slider = radix::Slider::new("freeform-distance")
            .look(look)
            .range(1.0..50.)
            .step(1.)
            .value(DEFAULT_DISTANCE)
            .spawn(cx);
        cx.subscribe(&speed_slider, |lab, _, event: &SliderEvent, cx| {
            if let SliderEvent::ValueChanged { value, .. } | SliderEvent::Commit { value, .. } = event {
                lab.freeform_page.playback.speed = *value;
                cx.notify();
            }
        })
        .detach();
        cx.subscribe(&distance_slider, |lab, _, event: &SliderEvent, cx| {
            if let SliderEvent::ValueChanged { value, .. } | SliderEvent::Commit { value, .. } = event {
                lab.freeform_page.playback.distance = *value;
                cx.notify();
            }
        })
        .detach();
        Self {
            last: None,
            phase: 0.,
            mode: Mode::Drift,
            speed: DEFAULT_SPEED,
            distance: DEFAULT_DISTANCE,
            motion,
            player,
            speed_slider,
            distance_slider,
        }
    }

    pub(super) fn reset(&mut self, brush: bool, cx: &mut gpui::App) {
        self.mode = Mode::Drift;
        self.sync_modes(brush, cx);
        self.speed = DEFAULT_SPEED;
        self.distance = DEFAULT_DISTANCE;
        self.speed_slider.update(cx, |s, cx| s.set_value(self.speed, cx));
        self.distance_slider.update(cx, |s, cx| s.set_value(self.distance, cx));
    }

    pub(super) fn sync_modes(&mut self, brush: bool, cx: &mut gpui::App) {
        if brush && self.mode == Mode::Spread {
            self.mode = Mode::Drift;
            self.phase = 0.;
        }
        let options = if brush { &MODES[..2] } else { &MODES[..] };
        self.motion.sync(labels(options), self.mode as usize, cx);
    }

    fn rewind(&mut self, spread: f32) {
        self.phase = match self.mode {
            Mode::Drift | Mode::Transform => 0.,
            Mode::Spread => ((spread.clamp(50., 100.) - 75.) / 25.).acos(),
        };
    }

    pub(in crate::gradient_builder::builder) fn running(&self) -> bool {
        self.last.is_some()
    }

    pub(in crate::gradient_builder::builder) fn tick(&mut self, now: Instant) {
        if let Some(last) = &mut self.last {
            let elapsed = now.saturating_duration_since(*last).as_secs_f32().min(0.1);
            self.phase = (self.phase + elapsed * TAU * self.speed).rem_euclid(TAU);
            *last = now;
        }
    }

    pub(super) fn controls(&self, look: &Look) -> Div {
        control_row().gap_3().child(self.motion.clone()).when(self.mode == Mode::Drift, |row| {
            row.child(toolbar::slider(
                look,
                "Travel",
                &self.distance_slider,
                format!("{:.0}%", self.distance),
                "freeform-travel",
            ))
        })
    }
}

impl GradientBuilder {
    pub(in crate::gradient_builder::builder) fn set_freeform_animation(
        &mut self,
        running: bool,
        cx: &mut Context<Self>,
    ) {
        if self.freeform_page.playback.running() == running {
            return;
        }
        if running {
            self.active_mesh_drag = None;
            self.active_field_drag = None;
            self.dismiss_point_popup(cx);
        }
        let playback = &mut self.freeform_page.playback;
        playback.last = running.then(Instant::now);
        playback.rewind(self.spread_percent);
        self.preview_image_cache = None;
        cx.notify();
    }

    pub(in crate::gradient_builder::builder) fn frame_points(&self) -> impl Iterator<Item = ControlPoint> + '_ {
        let playback = &self.freeform_page.playback;
        let moving = self.selected_tab == BuilderTab::Freeform && playback.running() && playback.mode == Mode::Drift;
        self.points.iter().copied().enumerate().map(move |(i, mut point)| {
            if moving {
                let angle = i as f32 * 2.399_963_1; // Golden angle separates neighboring paths.
                let phase = if i % 2 == 0 { playback.phase } else { -playback.phase };
                let distance = playback.distance / 100.;
                point.u = drift(point.u, phase, angle, distance);
                point.v = drift(point.v, phase, angle + TAU * 0.25, distance);
            }
            point
        })
    }

    /// A repeatable single-handle sweep. Keep positions and colors fixed so
    /// point specialization does not dominate comparisons with the field renderer.
    pub(in crate::gradient_builder::builder) fn frame_transforms(&self) -> std::borrow::Cow<'_, [[f32; 2]]> {
        let playback = &self.freeform_page.playback;
        let mut transforms = std::borrow::Cow::Borrowed(self.point_transforms.as_slice());
        if playback.running() && playback.mode == Mode::Transform && !transforms.is_empty() {
            let first = &mut transforms.to_mut()[0];
            first[0] = (first[0] + playback.phase.to_degrees()).rem_euclid(360.);
            first[1] = 5. - 3. * playback.phase.cos();
        }
        transforms
    }

    pub(in crate::gradient_builder::builder) fn frame_spread(&self) -> f32 {
        let playback = &self.freeform_page.playback;
        if playback.running() && playback.mode == Mode::Spread {
            freeform::animated_spread(playback.phase)
        } else {
            self.spread_percent
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drift_loops_without_crossing_edges_or_exceeding_travel() {
        for origin in [0., 0.01, 0.25, 0.5, 0.82, 0.99, 1.] {
            for distance in [0.01, 0.25, 0.5] {
                for offset in [0., 1.1, 2.4, 4.8] {
                    assert_eq!(drift(origin, 0., offset, distance), origin);
                    assert!((drift(origin, TAU, offset, distance) - origin).abs() < 1e-6);
                    for step in -100..=100 {
                        let value = drift(origin, step as f32 * TAU / 100., offset, distance);
                        assert!((0. ..=1.).contains(&value));
                        assert!((value - origin).abs() <= distance + 1e-6);
                    }
                }
            }
        }
    }
}
