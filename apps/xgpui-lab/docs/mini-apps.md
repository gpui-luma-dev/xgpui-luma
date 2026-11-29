# Mini apps

The Lab is a shell that hosts independently owned **mini apps**. The shell owns the window, the
titlebar, navigation and mounting. A mini app owns its pages, its state and any work that runs
while it is visible. The two meet only in
[`src/mini_app.rs`](../src/mini_app.rs).

Related: [lab-screen-api.md](lab-screen-api.md) (how a page lays itself out),
[launching.md](launching.md) (`--open`, `--capture`, `--list-pages`),
[XGPUI-LAB-DESIGN.md](XGPUI-LAB-DESIGN.md) (the rules).

## The contract

A mini app is a GPUI view that implements `MiniApp`:

```rust
pub(crate) trait MiniApp: Render + Sized + 'static {
    fn enter(&mut self, page: &'static str, cx: &mut Context<Self>);   // show `page`
    fn leave(&mut self, cx: &mut Context<Self>);                       // stop hidden work
    fn presentation(&self, cx: &App) -> Presentation { .. }            // optional
    fn ready_for_capture(&self, cx: &App) -> bool { true }             // optional
}
```

| Rule | What it means |
|---|---|
| Mounted on first visit | The shell builds a mini app when one of its pages is first opened, never at launch. It is kept, with its state, for the life of the window. |
| One `leave`, then one `enter` | Every navigation calls `leave` on the page being left, then `enter` on the page being shown. Moving between two pages of the same mini app gives it both calls. |
| `leave` stops hidden work | Animations, timers, and background work (a running benchmark, a video source) are stopped or cancelled in `leave`. Selections, scroll position and entities stay. |
| Presentation is requested, never applied | A page that needs SDR or wide-gamut output reports it from `presentation`. Only the shell changes the window's colour mode, and it restores the user's choice when nothing asks. A page with its own mode switch keeps the choice as state and reports it. |
| Capture waits for readiness | `--capture` and `--demo-check` wait until `ready_for_capture` is true, so a frame is never taken of a placeholder. |

Do not call `Window::set_color_mode` from a page, and do not start work in `new` that `leave`
cannot stop.

## Registering a mini app

Each mini app declares one `Definition` next to its own code:

```rust
pub(crate) const APP: Definition = Definition {
    id: Workspace::new("xgpui-canvas"),
    label: "xgpui-canvas",               // sidebar heading and the `section/` prefix of `--open`
    group: Group::Extension,             // which sidebar list
    pages: &[("Spatial Canvas", "Spatial Canvas"), ("Mandelbrot", "Mandelbrot")], // (id, title)
    mount: |services, cx| { /* build once; Box<dyn Mounted> */ },
};
```

and the shell lists it once in `REGISTRY` in [`src/app.rs`](../src/app.rs). The sidebar,
`--open`, `--list-pages` and `--demo-check` are all derived from the registry, so:

- **adding a page** edits only the mini app (its `pages` and its `enter`);
- **adding a mini app** adds one line to `REGISTRY`.

`Services` is what `mount` receives: the shared `look` and the `p3_error` from window setup.

### Many pages, one entity or several

A mini app made of independent pages does not write a dispatcher. It implements `PageSet`, a small
enum naming the page entities, and mounts `Router<S>`:

```rust
impl PageSet for Slot {
    fn for_page(page: &'static str) -> Self { /* explicit arms; unreachable! for unknown ids */ }
    fn build(self, services: &Services, cx: &mut App) -> Box<dyn Mounted> { /* cx.new(..) */ }
}
mount: |services, _| Box::new(cx.new(|_| Router::<Slot>::new(services.clone())))
```

The router builds each page on first visit and forwards `enter`, `leave`, `presentation` and
`ready_for_capture` to the page being shown. Several page ids may share one slot (Shadows and
Borders), and each slot's page is itself a `MiniApp`. Shader, Color, Gamut, Media, Parley, SVG,
GPU Interop, Shell Lab and Standalone Benchmarks use this.

## Reference implementation: Canvas

[`src/canvas_lab.rs`](../src/canvas_lab.rs) is the smallest complete mini app: one view serving
two pages that share one camera, selection and scene.

- **Definition.** `APP` registers `Spatial Canvas` and `Mandelbrot` under `xgpui-canvas`. `mount`
  builds one `Lab`; nothing is constructed before the first visit.
- **`enter(page)`** calls `activate(page == "Mandelbrot")`. Switching pages resets the view and
  toggles the fractal; entering the page that is already showing changes nothing.
- **`leave`** calls `suspend`: the view goes inactive (it renders an empty `div`), any gesture and
  the space-bar pan are cancelled, a running profile sweep is dropped with a status message, and the
  fractal renderer is suspended. Camera, selection and the scene are kept, so coming back resumes
  where the user left off.
- **`ready_for_capture`** is true for the scene, and for the fractal once it has refined and finished sharpening.
- **Layout.** Both pages are `LabScreen`s (`canvas_lab/screen.rs`) around one viewport, with
  selectors `spatial-canvas-*` and `mandelbrot-*`. The viewport owns scroll and pinch.
- **Tests** (in `canvas_lab.rs`): controls change the scene and `suspend` clears pending work; both
  pages render every `LabScreen` slot, and the fractal page does not leave the scene's hero behind.

Copy this shape for a new mini app: a view with `active`, an `enter` that switches state, a
`leave` that stops what must not run hidden, and a test for each.

## Reference: the Control Workshop

The Workshop ([`src/workshop/mod.rs`](../src/workshop/mod.rs)) is **not** a registered mini app.
It is the shell's second *destination* (the rail switches between the Lab Explorer and the
Workshop), with its own sidebar of SDK controls, so it sits beside the registry rather than in it.
It is still built the same way: lazily, owning its state, with the shell talking to it through a
small surface.

- **Built on first open.** `XgpuiLabApp::workshop()` constructs it the first time the Workshop is
  chosen (its control lists take about 60 ms) and keeps it. A test asserts it does not exist at
  launch. When it is built late, the shell replays the theme and sidebar state it missed.
- **Entry points the shell uses:** `Workshop::new(look, cx)`, `set_sidebar_hidden`, `sync_theme`,
  and the three sidebar lists. The shell shares those lists with the explorer panel through
  `WorkshopSidebars`, so the panel can draw them once they exist.
- **Catalog.** [`workshop/catalog.rs`](../src/workshop/catalog.rs) lists the controls
  (`COMPONENT_CATALOG`), matching Luma Studio's ids and order apart from `LAB_ONLY` and
  `STUDIO_ONLY`, which a test checks.
- **Each catalog entry carries its sample.** An entry in `COMPONENT_CATALOG` is `id`, `label` and a
  `SampleSource`: `Surface` (an SDK control's `.lss` name and its surface factory), `Custom` (a
  hand-built sample such as the colour controls) or `Unavailable(reason)` for the two ids with no SDK
  control (`split-view-inset`, `toggle-group`), whose reason is shown on the page. An entry cannot be
  added without one, so a control that shows in the sidebar always has a page or a stated reason.
- **Samples are built per page, once.** `Workshop::select(id)` builds the page from the entry's
  `SampleSource` on first selection and keeps it in `samples`.
- **Looks.** Design surface pages use the app's Radix look and follow its light/dark; the older
  samples keep their own light page look (`SampleLooks`). `Sample::uses_shell_look` records which.

## Benchmarks while hidden

Every benchmark has one of two policies, chosen by where its measurement runs:

| Policy | Benchmarks | Why |
|---|---|---|
| **Cancelled on `leave`** | The embedded benchmark pages (Parley, Shader and SVG suites, `benchmarks::Page`) and Standalone Benchmarks (Quad, Color Field, Dense Metal) | They measure while the shell is drawing, or start worker processes (`run_self`). Timings taken while the user is elsewhere would be skewed, and workers must not outlive the page. The run reports `benchmark cancelled`. |
| **Continues while hidden** | Media Benchmarks, Gamut Benchmarks, and the SVG lab's "Run 5 CPU samples" | They measure in their own hidden or separate window (Media cadence and scrolling, Gamut captures) or on a background thread (CPU samples), so the shell's page being hidden does not affect them. Results are kept and shown when the user returns. Media has a cancel button and stops on `Drop`; Gamut runs five frames per case and finishes on its own. |

A new benchmark picks the first policy unless it measures in a window or thread of its own, and
documents the choice here.

## Checking a change

```powershell
cargo test -p xgpui-lab --features test-support --bin xgpui-lab
cargo run -p xgpui-lab --release -- --list-pages
cargo run -p xgpui-lab --release -- --open "xgpui-canvas/Mandelbrot" --capture out.png
```

`every_registered_page_can_be_opened_through_the_shell` opens every page and checks that its mini
app mounts exactly once; `the_registry_is_well_formed_and_resolves_every_page_to_its_owner` checks
ids and labels.
