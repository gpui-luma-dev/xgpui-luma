//! Command-line benchmarks. Dense producers use a bounded copy of this executable.
mod quad;
mod field;
mod dense;

use anyhow::{Result, ensure};
use serde_json::{json, Value};
use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Quad,
    Field,
    /// CLI-only Metal regression worker.
    Dense,
}
impl Kind {
    fn slug(self) -> &'static str {
        match self {
            Self::Quad => "quad",
            Self::Field => "field",
            Self::Dense => "dense",
        }
    }
}

fn run(kind: Kind, args: &[String], output: &Path, cancel: &AtomicBool) -> Result<Value> {
    std::fs::create_dir_all(output)?;
    let result = (|| match kind {
        Kind::Quad => quad::run(args, output, cancel),
        Kind::Field => field::run(args, output, cancel),
        Kind::Dense => {
            ensure!(cfg!(target_os = "macos"), "Dense producers require native macOS Metal");
            let count = crate::benchmarks::argument(args, "--producers").unwrap_or("512");
            let mut cases = Vec::new();
            for control in [true, false] {
                let directory = output.join(if control { "control" } else { "dense" });
                cases.push(crate::benchmarks::run_self(
                    &[
                        "--dense-producer-worker".into(),
                        "--producers".into(),
                        count.into(),
                        "--control".into(),
                        control.to_string(),
                        "--output".into(),
                        directory.to_string_lossy().into_owned(),
                    ],
                    &directory,
                    cancel,
                )?);
            }
            Ok(
                json!({"cases":cases,"errors":[],"checks":["single producer control","dense/sparse/dense replacement","replay","exact linear P3 pixels"]}),
            )
        }
    })();
    let mut report = match result {
        Ok(report) => report,
        Err(error) => {
            let report = json!({"outcome":if cancel.load(Ordering::Relaxed){"cancelled"}else{"failed"},"errors":[format!("{error:#}")]});
            std::fs::write(output.join("report.json"), serde_json::to_vec_pretty(&report)?)?;
            return Err(error);
        }
    };
    report["outcome"] = json!("completed");
    report["errors"] = json!([]);
    report["workload"] = json!(kind.slug());
    std::fs::write(output.join("report.json"), serde_json::to_vec_pretty(&report)?)?;
    Ok(report)
}
pub fn run_cli(args: &[String]) -> Result<()> {
    let output = PathBuf::from(
        crate::benchmarks::argument(args, "--output").ok_or_else(|| anyhow::anyhow!("--output required"))?,
    );
    if args.iter().any(|a| a == "--dense-producer-worker") {
        let count = crate::benchmarks::argument(args, "--producers").unwrap_or("512").parse::<u32>()?;
        ensure!((2..=4096).contains(&count), "producers must be 2..=4096");
        let control = crate::benchmarks::argument(args, "--control") == Some("true");
        dense::run(control, count)?;
        std::fs::create_dir_all(&output)?;
        std::fs::write(
            output.join("report.json"),
            serde_json::to_vec_pretty(
                &json!({"control":control,"producers":if control{1}else{count},"frames":3,"cycles":3,"errors":[]}),
            )?,
        )?;
        return Ok(());
    }
    let kind = match crate::benchmarks::argument(args, "--standalone-benchmark") {
        Some("quad") => Kind::Quad,
        Some("field") => Kind::Field,
        Some("dense") => Kind::Dense,
        _ => anyhow::bail!("expected quad, field, or dense"),
    };
    let mut forwarded = Vec::new();
    let mut i = 1;
    while i < args.len() {
        if args[i] == "--standalone-benchmark" || args[i] == "--output" {
            i += 2;
        } else {
            forwarded.push(args[i].clone());
            i += 1;
        }
    }
    run(kind, &forwarded, &output, &AtomicBool::new(false))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[::core::prelude::v1::test]
    fn cpu_workloads_keep_measurement_counts_and_cancel_without_success() {
        for kind in [Kind::Quad, Kind::Field] {
            let dir = tempfile::tempdir().unwrap();
            let args =
                ["--cpu-only", "--frames", "2", "--warmup", "1", "--width", "64", "--height", "64"].map(str::to_owned);
            let report = run(kind, &args, dir.path(), &AtomicBool::new(false)).unwrap();
            assert_eq!(report["measured_frames"], 2);
            assert_eq!(report["warmup_frames"], 1);
            assert_eq!(report["outcome"], "completed");
            assert!(!dir.path().join("capture.png").exists());
            assert!(run(kind, &args, dir.path(), &AtomicBool::new(true)).is_err());
            let report: Value =
                serde_json::from_slice(&std::fs::read(dir.path().join("report.json")).unwrap()).unwrap();
            assert_eq!(report["outcome"], "cancelled");
        }
    }
}
