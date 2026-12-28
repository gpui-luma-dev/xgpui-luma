use std::time::Instant;

const STAGE_FRAMES: usize = 150;
const WARMUP: usize = 30;
pub(super) const SWEEP_FRAMES: usize = 3 * STAGE_FRAMES;

#[derive(Default)]
struct Stage {
    intervals: Vec<f64>,
    build_ms: f64,
}

pub(super) struct Timings {
    pub mean_ms: f64,
    pub p95_ms: f64,
    pub mean_build_ms: f64,
}

#[derive(Default)]
pub(super) struct Profile {
    pub frame: usize,
    last: Option<Instant>,
    stages: [Stage; 3],
}

impl Profile {
    pub fn begin(&mut self, now: Instant) -> usize {
        let stage = self.frame / STAGE_FRAMES;
        let last = self.last.replace(now);
        if self.frame % STAGE_FRAMES >= WARMUP
            && let Some(last) = last
        {
            self.stages[stage].intervals.push(now.duration_since(last).as_secs_f64() * 1000.);
        }
        self.frame += 1;
        if stage == 0 { 10_000 } else { 100_000 }
    }

    pub fn record_build(&mut self, milliseconds: f64) -> Option<[Timings; 3]> {
        let index = self.frame - 1;
        if index % STAGE_FRAMES >= WARMUP {
            self.stages[index / STAGE_FRAMES].build_ms += milliseconds;
        }
        if self.frame != SWEEP_FRAMES {
            return None;
        }
        Some(self.stages.each_mut().map(|stage| {
            stage.intervals.sort_by(f64::total_cmp);
            let n = stage.intervals.len();
            Timings {
                mean_ms: stage.intervals.iter().sum::<f64>() / n as f64,
                p95_ms: stage.intervals[(95 * n).div_ceil(100) - 1],
                mean_build_ms: stage.build_ms / n as f64,
            }
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn sweep_reports_three_stages_excluding_each_warmup() {
        let mut profile = Profile::default();
        let mut now = Instant::now();
        for index in 0..450 {
            let stage = index / 150;
            let ms = match index % 150 {
                0..30 => 500,
                144.. => 100,
                _ => 10 + stage,
            };
            now += Duration::from_millis(ms);
            assert_eq!(profile.begin(now), if stage == 0 { 10_000 } else { 100_000 });
            let results = profile.record_build(if index % 150 < 30 { 500. } else { 2. });
            assert_eq!(results.is_some(), index == 449);
            if let Some(results) = results {
                for (stage, timing) in results.iter().enumerate() {
                    let normal = 10. + stage as f64;
                    assert_eq!(timing.p95_ms, normal);
                    assert_eq!(timing.mean_ms, (114. * normal + 600.) / 120.);
                    assert_eq!(timing.mean_build_ms, 2.);
                }
            }
        }
    }
}
