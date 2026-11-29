//! The Riemann zeta experiment's model: a lab-local Euler–Maclaurin evaluator, the cached deforming
//! grid, the critical-line trace with its fitted Béziers, and zero detection. Nothing here touches
//! the window; `graph.rs` paints it and `mod.rs` drives it.
use xgpui_curve::{
    fit::{ParameterizedFit, ParameterizedFitOptions, fit_parameterized, rdp},
    geom::{BezPath, PathSeg, Point as P, Affine},
    measure::MeasuredPath,
};

// Complex arithmetic stays local to this experiment: no extension API changes.
#[derive(Clone, Copy, Debug)]
pub(super) struct C(pub(super) f64, pub(super) f64);
impl C {
    fn add(self, b: Self) -> Self {
        Self(self.0 + b.0, self.1 + b.1)
    }
    fn mul(self, b: Self) -> Self {
        Self(self.0 * b.0 - self.1 * b.1, self.0 * b.1 + self.1 * b.0)
    }
    fn scale(self, b: f64) -> Self {
        Self(self.0 * b, self.1 * b)
    }
    fn div(self, b: Self) -> Self {
        self.mul(Self(b.0, -b.1)).scale(1. / (b.0 * b.0 + b.1 * b.1))
    }
    fn power(n: f64, s: Self) -> Self {
        let r = (s.0 * n.ln()).exp();
        let a = s.1 * n.ln();
        Self(r * a.cos(), r * a.sin())
    }
}
pub(super) fn zeta(s: C) -> C {
    // Euler–Maclaurin with six Bernoulli corrections. Bounded demo domain:
    // -3 <= Re(s) <= 5, |Im(s)| <= 3, excluding |s-1| < .12.
    let terms = if s.1.abs() <= 4. {
        24
    } else {
        64.max(s.1.abs().ceil() as usize + 32)
    };
    let n = terms as f64;
    let mut sum = C(0., 0.);
    for k in 1..terms {
        sum = sum.add(C::power(k as f64, s.scale(-1.)));
    }
    sum = sum
        .add(C::power(n, C(1. - s.0, -s.1)).div(C(s.0 - 1., s.1)))
        .add(C::power(n, s.scale(-1.)).scale(0.5));
    let coefficients = [1. / 12., -1. / 720., 1. / 30240., -1. / 1209600., 1. / 47900160., -691. / 1307674368000.];
    let mut rising = s;
    for (j, b) in coefficients.into_iter().enumerate() {
        if j > 0 {
            rising = rising.mul(s.add(C((2 * j - 1) as f64, 0.))).mul(s.add(C((2 * j) as f64, 0.)));
        }
        sum = sum.add(rising.mul(C::power(n, C(-s.0 - (2 * j + 1) as f64, -s.1))).scale(b));
    }
    sum
}
pub(super) struct Wire {
    pub(super) samples: Vec<Option<(P, P)>>,
    pub(super) hue: f32,
}
pub(super) fn grid() -> Vec<Wire> {
    let mut wires = Vec::new();
    for vertical in [false, true] {
        let count = if vertical { 32 } else { 24 };
        for j in 0..=count {
            let fixed = -3. + j as f64 * 0.25;
            let samples = (0..=512)
                .map(|i| {
                    let u = i as f64 / 512.;
                    let p = if vertical {
                        P::new(fixed, -3. + 6. * u)
                    } else {
                        P::new(-3. + 8. * u, fixed)
                    };
                    if (p.x - 1.).hypot(p.y) < 0.12 {
                        return None;
                    }
                    let q = zeta(C(p.x, p.y));
                    Some((p, P::new(q.0, q.1)))
                })
                .collect();
            wires.push(Wire { samples, hue: if vertical { 0.97 } else { 0.15 } });
        }
    }
    wires
}
pub(super) const TRACE_MAX: f64 = 120.;
pub(super) const TRACE_STEPS: usize = 12288;
pub(super) fn sample_trace(sigma: f64) -> Vec<P> {
    (0..=TRACE_STEPS)
        .map(|i| {
            let q = zeta(C(sigma, TRACE_MAX * i as f64 / TRACE_STEPS as f64));
            P::new(q.0, q.1)
        })
        .collect()
}

pub(super) const FIT_TOLERANCE: f64 = 0.002;
pub(super) struct FittedSpan {
    pub(super) path: BezPath,
    pub(super) measured: MeasuredPath,
    pub(super) start: f64,
    pub(super) end: f64,
}
pub(super) struct FittedTrace {
    pub(super) fit: ParameterizedFit,
    pub(super) spans: Vec<FittedSpan>,
    pub(super) measured: MeasuredPath,
}
impl FittedTrace {
    pub(super) fn new(points: &[P]) -> Self {
        let parameters: Vec<_> = (0..points.len()).map(|i| TRACE_MAX * i as f64 / TRACE_STEPS as f64).collect();
        let mut options = ParameterizedFitOptions::default();
        options.tolerance = FIT_TOLERANCE;
        options.max_segments = 4096;
        let fit = fit_parameterized(points, &parameters, options).expect("finite bounded lab samples");
        Self::from_fit(fit)
    }
    pub(super) fn from_fit(fit: ParameterizedFit) -> Self {
        let mut spans = Vec::new();
        let mut total = 0.;
        for segment in fit.segments() {
            let b = segment.curve;
            let mut path = BezPath::new();
            path.move_to(b.p0);
            path.curve_to(b.p1, b.p2, b.p3);
            let measured = MeasuredPath::new(&path, 1e-9).expect("bounded fitted segment");
            let length = measured.length();
            spans.push(FittedSpan { path, measured, start: total, end: total + length });
            total += length;
        }
        let measured = MeasuredPath::new(fit.path(), 1e-9).expect("bounded fitted trace");
        Self { fit, spans, measured }
    }
    pub(super) fn s_at_t(&self, t: f64) -> f64 {
        let (segment, u) = self.fit.segment_at(t).expect("finite source parameter");
        self.spans[segment].start
            + xgpui_curve::measure::arclen(PathSeg::Cubic(self.fit.segments()[segment].curve), 0., u, 1e-9)
    }
    pub(super) fn t_at_s(&self, s: f64) -> f64 {
        let location = self.measured.locate(s).expect("nonempty trace");
        self.fit.parameter_at(location.segment, location.t).expect("measured fit location")
    }
}
pub(super) struct Trace {
    pub(super) points: Vec<P>,
    pub(super) zeros: Vec<f64>,
    pub(super) fitted: FittedTrace,
}
impl Trace {
    pub(super) fn new(sigma: f64) -> Self {
        let points = sample_trace(sigma);
        let mut zeros = Vec::new();
        // Refine local minima of |ζ| along the source line. A near miss is
        // never labeled as a zero: both complex components must vanish.
        for i in 1..points.len() - 1 {
            let norm = points[i].to_vec2().hypot();
            if norm >= points[i - 1].to_vec2().hypot() || norm >= points[i + 1].to_vec2().hypot() {
                continue;
            }
            let seed = TRACE_MAX * i as f64 / TRACE_STEPS as f64;
            let mut t = seed;
            for _ in 0..6 {
                let f = zeta(C(sigma, t));
                let a = zeta(C(sigma, t - 1e-4));
                let b = zeta(C(sigma, t + 1e-4));
                let d = C((b.0 - a.0) / 2e-4, (b.1 - a.1) / 2e-4);
                let denom = d.0 * d.0 + d.1 * d.1;
                if denom < 1e-16 {
                    break;
                }
                t -= ((f.0 * d.0 + f.1 * d.1) / denom).clamp(-0.05, 0.05);
            }
            let f = zeta(C(sigma, t));
            if (t - seed).abs() < 0.1
                && (0. ..=TRACE_MAX).contains(&t)
                && f.0.hypot(f.1) < 1e-8
                && zeros.last().is_none_or(|last: &f64| (t - *last).abs() > 0.01)
            {
                zeros.push(t);
            }
        }
        let fitted = FittedTrace::new(&points);
        Self { points, zeros, fitted }
    }
}
pub(super) fn trace_t(phase: f64) -> f64 {
    ((phase - 0.5) * 2.).clamp(0., 1.) * TRACE_MAX
}

pub(super) fn paths(wire: &Wire, phase: f64, transform: Affine, tolerance: f64) -> Vec<Vec<P>> {
    let mut result = Vec::new();
    let mut run = Vec::new();
    for sample in wire.samples.iter().chain(std::iter::once(&None)) {
        if let Some((a, b)) = sample {
            run.push(transform * (*a + (*b - *a) * phase));
        } else if !run.is_empty() {
            result.push(rdp(&run, tolerance));
            run.clear();
        }
    }
    result
}
// Keep tick labels readable at every camera scale.
pub(super) fn tick_step(pixels_per_unit: f64) -> f64 {
    let desired = 70. / pixels_per_unit;
    let power = 10f64.powf(desired.log10().floor());
    [1., 2., 5., 10.]
        .into_iter()
        .map(|n| n * power)
        .find(|step| *step >= desired)
        .unwrap_or(power * 10.)
}
pub(super) fn tick_text(value: f64, step: f64) -> String {
    let digits = (-step.log10().floor()).max(0.) as usize;
    let value = if value.abs() < step * 0.01 { 0. } else { value };
    format!("{value:.digits$}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use xgpui_curve::measure::PathEffect;
    #[::core::prelude::v1::test]
    fn known_values_and_conjugation() {
        for (s, want) in [
            (C(2., 0.), std::f64::consts::PI.powi(2) / 6.),
            (C(0., 0.), -0.5),
            (C(-1., 0.), -1. / 12.),
            (C(-2., 0.), 0.),
        ] {
            let got = zeta(s);
            assert!((got.0 - want).abs() < 1e-10, "{s:?}: {got:?}");
            assert!(got.1.abs() < 1e-10);
        }
        let a = zeta(C(0.5, 2.));
        let b = zeta(C(0.5, -2.));
        assert!((a.0 - b.0).abs() < 1e-12 && (a.1 + b.1).abs() < 1e-12);
        // First nontrivial zero lies beyond this demo's visible domain, but
        // checks that the continuation also behaves away from the real axis.
        let zero = zeta(C(0.5, 14.134725141734695));
        assert!(zero.0.hypot(zero.1) < 1e-9);
    }
    #[::core::prelude::v1::test]
    fn critical_line_passes_through_known_zeros() {
        let trace = sample_trace(0.5);
        assert!((trace[0].x + 1.460354508809587).abs() < 1e-11);
        assert!(trace.iter().all(|p| p.x.is_finite() && p.y.is_finite()));
        for t in [14.134725141734695, 21.022039638771555, 25.01085758014569, 37.586178158825675] {
            let q = zeta(C(0.5, t));
            assert!(q.0.hypot(q.1) < 1e-9, "t={t}: {q:?}");
        }
    }
    #[::core::prelude::v1::test]
    fn detects_crossings_but_not_near_misses() {
        let critical = Trace::new(0.5);
        assert!(critical.zeros.len() > 20);
        assert!((critical.zeros[0] - 14.134725141734695).abs() < 1e-8);
        assert!(Trace::new(0.6).zeros.is_empty());
        for sigma in [0.1, 0.9] {
            assert!(sample_trace(sigma).iter().all(|p| p.x.is_finite() && p.y.is_finite()));
        }
    }
    #[::core::prelude::v1::test]
    fn fitted_trace_preserves_samples_and_arc_length_correspondence() {
        for sigma in [0.1, 0.5, 0.9] {
            let trace = Trace::new(sigma);
            let fit = &trace.fitted;
            assert!(
                fit.fit.diagnostics().max_sample_error <= FIT_TOLERANCE * 1.01,
                "sigma={sigma}: error {}",
                fit.fit.diagnostics().max_sample_error
            );
            assert!(fit.fit.diagnostics().segments < TRACE_STEPS / 4);
            assert!(fit.spans.windows(2).all(|w| w[1].start >= w[0].end));
            for t in [0., 14.134725141734695, 40., 83.2, 120.] {
                assert!((fit.t_at_s(fit.s_at_t(t)) - t).abs() < 1e-7);
            }
            for fraction in [0.17, 0.53, 0.91] {
                let s = fit.measured.length() * fraction;
                let partial = fit.measured.apply(&PathEffect::new().trim(0. ..fraction).unwrap()).unwrap();
                let partial_measure = MeasuredPath::new(&partial, 1e-7).unwrap();
                assert!((partial_measure.length() - s).abs() < 1e-5);
                let end = partial_measure.point_at(partial_measure.length()).unwrap();
                assert!(end.distance(fit.measured.point_at(s).unwrap()) < 1e-6);
            }
        }
    }
    #[::core::prelude::v1::test]
    fn pole_is_split_and_frames_are_finite() {
        for wire in grid() {
            for phase in [0., 0.4, 1.] {
                for run in paths(&wire, phase, Affine::scale(100.), 0.6) {
                    assert!(run.iter().all(|p| p.x.is_finite() && p.y.is_finite()));
                    for pair in run.windows(2) {
                        assert!(pair[0].distance(pair[1]) < 3000.);
                    }
                }
            }
        }
    }
}
