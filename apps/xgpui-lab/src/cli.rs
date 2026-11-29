//! Command-line dispatch: the arguments are parsed once into a [`Command`], and `main` runs it.
//!
//! The Lab executable doubles as its own benchmark worker and check runner, so most flags do not
//! open the Lab window at all. Keeping the choice here (and out of `main`) means the shell never
//! sees an argument it does not own: the window receives only [`LaunchOptions`].
//!
//! Precedence is the order of the checks in [`Command::parse`]; the first match wins.
use std::path::PathBuf;

use anyhow::Result;

use crate::benchmarks::{self, Suite};
use crate::launch::LaunchOptions;

/// Which text system the Lab window uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TextSystem {
    /// Parley throughout the lab (the default).
    Parley,
    /// The platform's native text system, for backend comparisons.
    Native,
}

/// What this invocation of the executable does.
#[derive(Debug)]
pub(crate) enum Command {
    /// `--version`: print the version and exit, without touching the GPU.
    Version,
    /// `--list-pages`: print every page id.
    ListPages,
    /// `--waves-check <png>`
    WavesCheck(PathBuf),
    /// `--demo-check <dir>`: open the demo pages and capture them.
    DemoCheck(PathBuf),
    /// `--photo-check <png>`
    PhotoCheck(PathBuf),
    /// `--text-benchmark-backend <backend> [--text-benchmark-mode <mode>] --output <dir>`
    TextBenchmark { backend: String, mode: String, output: Option<PathBuf> },
    /// `--svg-case`, a worker of the SVG benchmark.
    SvgCase,
    /// `--standalone-benchmark` or `--dense-producer-worker`.
    StandaloneBenchmark,
    /// `--parley-benchmark`, `--shader-benchmark` or `--svg-benchmark`.
    Benchmark { suite: Suite, flag: &'static str },
    /// `--media-benchmark`
    MediaBenchmark,
    /// `--gamut-benchmark`
    GamutBenchmark,
    /// `--native-text-backend=<backend> [--scroll-frames=<n>]`
    NativeText { backend: String, frames: usize },
    /// No command flag: open the Lab window.
    Lab { launch: LaunchOptions, text_system: TextSystem },
}

impl Command {
    /// Decide what to run. Fails only on malformed window options (`--open`, `--theme`, ...).
    pub(crate) fn parse(args: &[String]) -> Result<Self> {
        let has = |flag: &str| args.iter().any(|arg| arg == flag);
        let path = |flag: &str| benchmarks::argument(args, flag).map(PathBuf::from);
        let prefixed = |prefix: &str| args.iter().find_map(|arg| arg.strip_prefix(prefix));

        if has("--version") {
            return Ok(Self::Version);
        }
        if let Some(output) = path("--waves-check") {
            return Ok(Self::WavesCheck(output));
        }
        if let Some(output) = path("--demo-check") {
            return Ok(Self::DemoCheck(output));
        }
        if let Some(backend) = benchmarks::argument(args, "--text-benchmark-backend") {
            return Ok(Self::TextBenchmark {
                backend: backend.to_owned(),
                mode: benchmarks::argument(args, "--text-benchmark-mode").unwrap_or("cpu").to_owned(),
                output: path("--output"),
            });
        }
        if has("--svg-case") {
            return Ok(Self::SvgCase);
        }
        if has("--standalone-benchmark") || has("--dense-producer-worker") {
            return Ok(Self::StandaloneBenchmark);
        }
        for (flag, suite) in [
            ("--parley-benchmark", Suite::Parley),
            ("--shader-benchmark", Suite::Shader),
            ("--svg-benchmark", Suite::Svg),
        ] {
            if has(flag) {
                return Ok(Self::Benchmark { suite, flag });
            }
        }
        if has("--media-benchmark") {
            return Ok(Self::MediaBenchmark);
        }
        if has("--gamut-benchmark") {
            return Ok(Self::GamutBenchmark);
        }
        if let Some(backend) = prefixed("--native-text-backend=") {
            let frames = prefixed("--scroll-frames=").and_then(|value| value.parse().ok()).unwrap_or(0);
            return Ok(Self::NativeText { backend: backend.to_owned(), frames });
        }
        if let Some(output) = path("--photo-check") {
            return Ok(Self::PhotoCheck(output));
        }
        if has("--list-pages") {
            return Ok(Self::ListPages);
        }
        // The last of `--text-system=native|parley` wins; Parley is the default.
        let text_system = args
            .iter()
            .rev()
            .find_map(|arg| match arg.as_str() {
                "--text-system=native" => Some(TextSystem::Native),
                "--text-system=parley" => Some(TextSystem::Parley),
                _ => None,
            })
            .unwrap_or(TextSystem::Parley);
        Ok(Self::Lab { launch: LaunchOptions::parse(args)?, text_system })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(list: &[&str]) -> Result<Command> {
        let args: Vec<String> = std::iter::once("xgpui-lab").chain(list.iter().copied()).map(str::to_owned).collect();
        Command::parse(&args)
    }

    #[test]
    fn flags_select_their_command() {
        assert!(matches!(parse(&["--version"]).unwrap(), Command::Version));
        assert!(matches!(parse(&["--list-pages"]).unwrap(), Command::ListPages));
        assert!(
            matches!(parse(&["--demo-check", "out"]).unwrap(), Command::DemoCheck(dir) if dir.as_os_str() == "out")
        );
        assert!(matches!(parse(&["--waves-check", "w.png"]).unwrap(), Command::WavesCheck(_)));
        assert!(matches!(parse(&["--photo-check", "p.png"]).unwrap(), Command::PhotoCheck(_)));
        assert!(matches!(parse(&["--svg-case"]).unwrap(), Command::SvgCase));
        assert!(matches!(parse(&["--dense-producer-worker"]).unwrap(), Command::StandaloneBenchmark));
        assert!(matches!(parse(&["--media-benchmark"]).unwrap(), Command::MediaBenchmark));
        assert!(matches!(parse(&["--gamut-benchmark"]).unwrap(), Command::GamutBenchmark));
        for (flag, expected) in [
            ("--parley-benchmark", Suite::Parley),
            ("--shader-benchmark", Suite::Shader),
            ("--svg-benchmark", Suite::Svg),
        ] {
            assert!(
                matches!(parse(&[flag]).unwrap(), Command::Benchmark { suite, flag: f } if suite == expected && f == flag)
            );
        }
        match parse(&["--text-benchmark-backend", "parley", "--output", "dir"]).unwrap() {
            Command::TextBenchmark { backend, mode, output } => {
                assert_eq!((backend.as_str(), mode.as_str(), output), ("parley", "cpu", Some(PathBuf::from("dir"))));
            }
            other => panic!("{other:?}"),
        }
        match parse(&["--native-text-backend=native", "--scroll-frames=12"]).unwrap() {
            Command::NativeText { backend, frames } => assert_eq!((backend.as_str(), frames), ("native", 12)),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_check_flag_without_its_value_falls_through() {
        // As before the split: `--demo-check` with nothing after it is not a command.
        assert!(matches!(parse(&["--demo-check"]).unwrap(), Command::Lab { .. }));
    }

    #[test]
    fn earlier_commands_win() {
        assert!(matches!(parse(&["--list-pages", "--version"]).unwrap(), Command::Version));
        assert!(matches!(parse(&["--list-pages", "--demo-check", "d"]).unwrap(), Command::DemoCheck(_)));
        assert!(matches!(parse(&["--open", "Typography", "--list-pages"]).unwrap(), Command::ListPages));
    }

    #[test]
    fn no_command_flag_opens_the_window_with_its_options() {
        match parse(&["--open", "Typography", "--theme", "light", "--text-system=native", "--text-system=parley"])
            .unwrap()
        {
            Command::Lab { launch, text_system } => {
                assert!(launch.route.is_some() && launch.theme.is_some());
                assert_eq!(text_system, TextSystem::Parley, "the last --text-system wins");
            }
            other => panic!("{other:?}"),
        }
        assert!(matches!(parse(&[]).unwrap(), Command::Lab { text_system: TextSystem::Parley, .. }));
        assert!(matches!(
            parse(&["--text-system=native"]).unwrap(),
            Command::Lab { text_system: TextSystem::Native, .. }
        ));
        for bad in [&["--open", "No Such Page"][..], &["--theme", "sepia"], &["--capture", "x.png"]] {
            assert!(parse(bad).is_err(), "{bad:?} is rejected");
        }
    }
}
