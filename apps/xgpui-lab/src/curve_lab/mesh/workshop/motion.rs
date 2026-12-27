//! Playback for the gradient workshop. Like https://github.com/zoxilsi/studio,
//! drift is sampled per node, with smaller excursions along the boundary.
//! Only the displayed copy moves. Editing and stopping use the original lattice.
use super::*;
use std::hash::{DefaultHasher, Hash, Hasher};

const SPEEDS: [f64; 5] = [0.5, 1., 1.5, 2., 3.];
const DRIFT: [f64; 4] = [0.25, 0.5, 0.75, 1.];
const DEFAULT_SPEED: usize = 1;
const DEFAULT_DRIFT: usize = 2;

fn speed_labels() -> Vec<String> {
    SPEEDS.map(|v| format!("{v}×")).into()
}

fn drift_labels() -> Vec<String> {
    DRIFT.map(|v| format!("{}%", v * 100.)).into()
}

/// Interpolate between repeatable random targets with zero slope at each join.
/// Each coordinate has its own channel so the nodes don't move in lockstep.
fn noise(channel: usize, phase: f64) -> f64 {
    let target = |step: i64| {
        let mut hash = DefaultHasher::new();
        (channel, step).hash(&mut hash);
        hash.finish() as f64 / (u64::MAX as f64 * 0.5) - 1.
    };
    let t = phase + channel as f64 * 0.618_033_988_75;
    let step = t.floor() as i64;
    let f = t - t.floor();
    let a = target(step);
    a + (target(step + 1) - a) * f * f * (3. - 2. * f)
}

#[derive(Default)]
struct Motion {
    phase: f64,
    turns: f64,
    strength: f64,
}

impl Motion {
    fn advance(&mut self, elapsed: Duration, rate: f64, amount: f64, hue: bool) {
        // Avoid a large jump if the window has been off screen.
        let dt = elapsed.as_secs_f64().min(0.1);
        self.phase += dt * rate * 0.24;
        self.strength += (amount - self.strength) * (1. - (-5. * dt).exp());
        if hue {
            self.turns += dt * rate / 24.;
        } else {
            self.turns = 0.;
        }
    }

    fn apply(&self, frame: &mut Variation) {
        let radius = self.strength * 0.5 / (ROWS.max(COLS) - 1) as f64;
        for (i, color) in frame.colors.iter_mut().enumerate() {
            let (r, c) = (i / COLS, i % COLS);
            let edge = r == 0 || r == ROWS - 1 || c == 0 || c == COLS - 1;
            let distance = if edge { radius * 0.25 } else { radius };
            let offset = |origin: f64, channel| {
                // Limit travel symmetrically for nodes edited close to the edge.
                origin + distance.min(origin).min(1. - origin) * noise(channel, self.phase)
            };
            let rest = frame.lattice.point(r, c);
            let position = P::new(offset(rest.x, i * 2), offset(rest.y, i * 2 + 1));
            let _ = frame.lattice.set_point(r, c, position);
            if self.turns != 0. {
                // Rotate the encoded source channels without going through the sRGB preview.
                let p3 = matches!(*color, ColorValue::DisplayP3(_));
                let [r, g, b] = channels(*color, OutputSpace::wide(p3));
                let mut hsl: gpui::Hsla = gpui::Rgba { r, g, b, a: 1. }.into();
                let speed = 1. + 0.15 * noise(i, 0.);
                hsl.h = (f64::from(hsl.h) + self.turns * speed).rem_euclid(1.) as f32;
                let rgb = hsl.to_rgb();
                *color = if p3 {
                    ColorValue::display_p3(rgb.r, rgb.g, rgb.b, 1.)
                } else {
                    ColorValue::srgb(rgb.r, rgb.g, rgb.b, 1.)
                };
            }
        }
    }
}

pub(super) struct Playback {
    last: Option<Instant>,
    motion: Motion,
    speed: Choice,
    drift: Choice,
    rate: f64,
    amount: f64,
    reverse: Switch,
    hue: Switch,
    pub(super) player: crate::lab_controls::playback::Player,
}

impl Playback {
    pub(super) fn new(look: &Look, cx: &mut Context<LatticeWorkshop>) -> Self {
        let player = crate::lab_controls::playback::Player::new("lattice-animate", look, cx, |lab, cx| {
            lab.cancel_drag();
            lab.picker.open = false;
            lab.inspecting = false;
            lab.playback.play(!lab.playback.running());
            cx.notify();
        });
        let speed = Choice::new("lattice-speed", "Speed", look, speed_labels(), DEFAULT_SPEED, cx, |lab, i, cx| {
            lab.playback.rate = SPEEDS[i];
            cx.notify();
        });
        let drift = Choice::new("lattice-drift", "Drift", look, drift_labels(), DEFAULT_DRIFT, cx, |lab, i, cx| {
            lab.playback.amount = DRIFT[i];
            cx.notify();
        });
        let reverse = radix::Switch::new("lattice-reverse").look(look).lab_label("Reverse").spawn(cx);
        let hue = radix::Switch::new("lattice-hue-flow").look(look).lab_label("Hue flow").spawn(cx);
        Self {
            last: None,
            motion: Motion::default(),
            speed,
            drift,
            rate: SPEEDS[DEFAULT_SPEED],
            amount: DRIFT[DEFAULT_DRIFT],
            reverse,
            hue,
            player,
        }
    }

    pub(super) fn reset(&mut self, cx: &mut App) {
        self.play(false);
        self.rate = SPEEDS[DEFAULT_SPEED];
        self.amount = DRIFT[DEFAULT_DRIFT];
        self.speed.sync(speed_labels(), DEFAULT_SPEED, cx);
        self.drift.sync(drift_labels(), DEFAULT_DRIFT, cx);
        for switch in [&self.reverse, &self.hue] {
            switch.update(cx, |s, cx| s.set_data(false, cx));
        }
    }

    pub(super) fn running(&self) -> bool {
        self.last.is_some()
    }

    pub(super) fn play(&mut self, playing: bool) {
        if playing == self.running() {
            return;
        }
        self.last = playing.then(Instant::now);
        self.motion = Motion::default();
    }

    pub(super) fn tick(&mut self, now: Instant, cx: &App) {
        if let Some(last) = &mut self.last {
            let elapsed = now.saturating_duration_since(*last);
            *last = now;
            let rate = if *self.reverse.read(cx).data() {
                -self.rate
            } else {
                self.rate
            };
            self.motion.advance(elapsed, rate, self.amount, *self.hue.read(cx).data());
        }
    }

    pub(super) fn frame(&self, mut snapshot: Variation) -> Variation {
        if self.running() {
            self.motion.apply(&mut snapshot);
        }
        snapshot
    }

    pub(super) fn toolbar(&self, look: &Look, wires: &Switch, saturation: Div) -> Div {
        control_row()
            .justify_between()
            .gap_2()
            .child(
                control_row()
                    .gap_2()
                    .child(labeled_control(look, self.speed.clone().into_element()))
                    .child(labeled_control(look, self.drift.clone().into_element())),
            )
            .child(saturation)
            .child(control_row().gap_3().child(self.reverse.clone()).child(self.hue.clone()).child(wires.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drift_is_bounded_reversible_and_independent_of_frame_rate() {
        let mut original = Variation::presets()[0].1.clone();
        original.colors[0] = ColorValue::display_p3(1., 0., 0., 1.);
        let mut motion = Motion::default();
        let mut fast = Motion::default();
        for _ in 0..100 {
            motion.advance(Duration::from_millis(50), 1., 1., true);
            for _ in 0..5 {
                fast.advance(Duration::from_millis(10), 1., 1., true);
            }
        }
        assert!((motion.phase - fast.phase).abs() < 1e-10);
        assert!((motion.strength - fast.strength).abs() < 1e-10);
        assert!((motion.turns - fast.turns).abs() < 1e-10);
        let mut frame = original.clone();
        motion.apply(&mut frame);
        assert_ne!(frame.colors, original.colors);
        assert!(matches!(frame.colors[0], ColorValue::DisplayP3(_)));
        assert!(matches!(frame.colors[1], ColorValue::Srgb(_)));
        assert_ne!(frame.colors[0], original.colors[0]);
        assert_ne!(frame.lattice.point(1, 1), original.lattice.point(1, 1));
        for r in 0..ROWS {
            for c in 0..COLS {
                let p = frame.lattice.point(r, c);
                let d = p - original.lattice.point(r, c);
                let bound = if r == 1 && (1..=2).contains(&c) {
                    1. / 6.
                } else {
                    1. / 24.
                };
                assert!(d.x.abs() <= bound && d.y.abs() <= bound);
                assert!((0. ..=1.).contains(&p.x) && (0. ..=1.).contains(&p.y));
            }
        }
        for _ in 0..50 {
            motion.advance(Duration::from_millis(50), -2., 1., true);
        }
        assert!(motion.phase.abs() < 1e-10 && motion.turns.abs() < 1e-10);
    }

    #[cfg(feature = "test-support")]
    #[test]
    fn playback_saves_the_displayed_frame_and_preserves_the_editor() {
        let mut app = gpui::TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).expect("initialize SDK"));
        let (lab, cx) = app.add_window_view(|_, cx| LatticeWorkshop::new(crate::theme::default_look(), cx));
        cx.run_until_parked();
        let original = lab.update(cx, |lab, _| lab.snapshot());
        for playing in [true, false, true] {
            let button = cx.debug_bounds("lattice-animate").unwrap().center();
            cx.simulate_click(button, Default::default());
            cx.run_until_parked();
            lab.update(cx, |lab, cx| {
                assert_eq!(lab.playback.running(), playing);
                assert!(lab.snapshot() == original);
                if !playing {
                    assert_eq!(lab.gradient.as_ref().unwrap().grid(), &original.grid(lab.space).unwrap());
                    return;
                }
                let now = lab.playback.last.unwrap() + Duration::from_millis(80);
                lab.playback.tick(now, cx);
                let frame = lab.playback.frame(lab.snapshot());
                assert!(frame.lattice != original.lattice);
                assert_eq!(frame.colors, original.colors);
                lab.save(cx);
                assert!(lab.variations.last().unwrap().snapshot == frame);
                lab.playback.hue.update(cx, |s, cx| s.set_data(true, cx));
                lab.playback.tick(now + Duration::from_millis(80), cx);
                assert_ne!(lab.playback.frame(lab.snapshot()).colors, original.colors);
                lab.playback.hue.update(cx, |s, cx| s.set_data(false, cx));
            });
        }
        lab.update(cx, |lab, cx| {
            lab.leave(cx);
            assert!(!lab.playback.running());
            assert!(lab.playback.frame(lab.snapshot()) == original);
        });
    }
}
