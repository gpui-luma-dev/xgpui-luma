#![windows_subsystem = "windows"]

mod demo_check;
mod canvas_lab;
mod curve_lab;
mod pastel_waves;
mod standalone_benchmarks;
mod vgpu_examples;
mod app;
mod gamut_reveal;
mod color_gamut_page;
mod lab_controls;
mod language;
mod cli;
mod launch;
mod screen;
mod settings;
mod benchmarks;

mod app_shell;
#[cfg(target_os = "macos")]
mod native_appearance;
mod core_lab;
mod shell_lab;
mod compositions;
mod mini_app;
mod navigation;
mod gamut;
mod gpu_interop;
mod color_lab;
mod color_rgb;
mod color_stop;
mod color_stop_list;
mod color_demos;
mod color_renderers;
mod display_output;
mod media_lab;
mod photo_viewport;
mod parley_lab;
mod svg_lab;
mod shader;
mod gradient_builder;
mod theme;
mod studio_tabs;
#[path = "assets/assets.rs"]
mod assets;

use assets::Assets;
use gpui::{actions, App, KeyBinding, Menu, MenuItem};

actions!(xgpui_lab_app, [Quit]);

fn app_menu() -> Menu {
    Menu::new("XGPUI Lab").items([MenuItem::action("Quit", Quit)])
}

fn quit(_: &Quit, cx: &mut App) {
    cx.quit();
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let command = match cli::Command::parse(&args) {
        Ok(command) => command,
        Err(error) => {
            eprintln!("XGPUI Lab: {error:#}");
            std::process::exit(2);
        }
    };
    run(command, &args);
}

/// Report a failed worker and exit non-zero, so callers (CI, benchmark drivers) see the failure.
fn exit_on_error(label: &str, result: anyhow::Result<()>) {
    if let Err(error) = result {
        eprintln!("{label}: {error:#}");
        std::process::exit(1);
    }
}

fn run(command: cli::Command, args: &[String]) {
    use cli::Command;
    match command {
        // This path also verifies that a packaged Windows executable can load without
        // opening a GPU window or accessing a build machine's source directories.
        Command::Version => println!(
            "XGPUI Lab {} ({}-{}, {})",
            env!("CARGO_PKG_VERSION"),
            std::env::consts::ARCH,
            std::env::consts::OS,
            if cfg!(feature = "portable-app") {
                "portable"
            } else {
                "source"
            }
        ),
        Command::ListPages => app::Route::all().iter().for_each(|page| println!("{page}")),
        Command::WavesCheck(output) => gpui_platform::application().with_assets(Assets).run(move |cx| {
            exit_on_error("Waves check", pastel_waves::run_check(cx, output));
        }),
        Command::DemoCheck(output) => gpui_platform::application().with_assets(Assets).run(move |cx| {
            exit_on_error("Demo check", demo_check::run(cx, output));
        }),
        Command::PhotoCheck(output) => gpui_platform::application().with_assets(Assets).run(move |cx| {
            exit_on_error("Photo check", xgpui_luma::init(cx).and_then(|_| photo_viewport::run_check(cx, output)));
        }),
        Command::TextBenchmark { backend, mode, output } => exit_on_error("Text benchmark", {
            output
                .ok_or_else(|| anyhow::anyhow!("output directory required"))
                .and_then(|output| parley_lab::native::benchmark(&backend, &mode, &output))
        }),
        Command::SvgCase => exit_on_error("SVG benchmark", svg_lab::benchmarks::run_case_cli(args)),
        Command::StandaloneBenchmark => exit_on_error("Standalone benchmark", standalone_benchmarks::run_cli(args)),
        Command::Benchmark { suite, flag } => exit_on_error("Benchmark", benchmarks::run_cli(args, suite, flag)),
        Command::MediaBenchmark => exit_on_error("Media benchmark", media_lab::benchmarks::run_cli(args)),
        Command::GamutBenchmark => exit_on_error("Gamut benchmark", gamut::benchmarks::run_cli(args)),
        Command::NativeText { backend, frames } => {
            exit_on_error("Text diagnostic failed", parley_lab::native::run(&backend, frames));
        }
        Command::Lab { launch, text_system } => run_lab(launch, text_system),
    }
}

#[cfg(target_os = "linux")]
struct LinuxCursors(gpui_linux::system_cursor::LinuxCursorAccess);

#[cfg(target_os = "linux")]
impl gpui::Global for LinuxCursors {}

/// Open the Lab window. The shell receives its startup settings as a value, not from the process.
fn run_lab(launch: launch::LaunchOptions, text_system: cli::TextSystem) {
    // The first `Look` built in a process pays about 15 ms of one-time setup (shared stylesheet and
    // palette tables). Do it on a spare thread while the platform starts, so the window finds it done.
    std::thread::spawn(|| drop(theme::default_look()));
    app::warm_start(launch.start());
    // Use Parley throughout the lab by default; native remains available for
    // backend comparisons (`--text-system=native`).
    let parley_text_system = (text_system == cli::TextSystem::Parley)
        .then(|| {
            parley_lab::application_text_system()
                .inspect_err(|error| eprintln!("Parley text system unavailable, using the native one: {error:#}"))
                .ok()
        })
        .flatten();
    // Native cursors must use the same connection as the window. Match the default
    // Linux platform's headless policy for both Parley and native text.
    #[cfg(target_os = "linux")]
    let (platform, cursors) =
        gpui_linux::system_cursor::LinuxCursorAccess::create_platform(if std::env::var_os("ZED_HEADLESS").is_some() {
            gpui::WindowingModes::HEADLESS
        } else {
            gpui::WindowingModes::all()
        });
    #[cfg(not(target_os = "linux"))]
    let platform = gpui_platform::current_platform(false);
    let app = match parley_text_system.clone() {
        Some(text_system) => gpui::Application::with_platform_and_text_system(platform, text_system),
        None => gpui::Application::with_platform(platform),
    }
    .with_assets(Assets);

    app.run(move |cx| {
        #[cfg(target_os = "linux")]
        cx.set_global(LinuxCursors(cursors));
        if let Some(backend) = parley_text_system {
            parley_lab::paragraph_api::install_typeset(backend.clone(), cx);
            // Plain text too is laid out as Parley paragraphs, not only `typeset()` elements.
            xgpui_parley::install_text_layout(backend, cx);
        }
        cx.on_action(quit);
        cx.bind_keys([KeyBinding::new("cmd-q", Quit, None)]);
        cx.set_menus([app_menu()]);
        if let Err(error) = xgpui_luma::init(cx).and_then(|_| {
            theme::register_fonts(cx)?;
            xgpui_luma::focus::bind_default_focus_keys(cx);
            xgpui_luma::key_handling::bind_default_control_keys(cx);
            #[cfg(target_os = "macos")]
            shell_lab::native_views::bind_keys(cx);
            app_shell::open(cx, &launch)
        }) {
            eprintln!("failed to open XGPUI Lab: {error:?}");
        }
        launch::schedule_capture(&launch, cx);
    });
}
