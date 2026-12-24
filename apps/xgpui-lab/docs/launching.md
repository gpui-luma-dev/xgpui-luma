# Launching a page and taking snapshots

Run `just app-lab` from the repository root. The Lab opens **Introduction**
in dark mode and requests a **1400 × 1000** window in logical pixels.
Select a crate name on Introduction to reveal its folder in **XGPUI Lab
Explorer**, then select an example in the sidebar. **XGPUI Demonstrations**
groups the color tools, gradient workshops, standalone benchmarks and vgpu examples.

Keep the [public overview](../../../pages/xgpui-lab.html) in sync with this guide.

## Start the Lab on a page

```bash
just app-lab --list-pages
just app-lab --open "xgpui/Renderer Diagnostics"
just app-lab --open "xgpui-curve/Zeta Mapping"
just app-lab --open "xgpui-gpu-interop/Interop Boids" --theme light
just app-lab --open "Color & Gamut/Chromaticity & Gamut" --hide-nav
just app-lab-nativetext --open "xgpui-parley/Text Field"
```

- `--list-pages` prints each section name and page ID without opening a window.
  Check your build for `xgpui-color/White Balance` (ICC v4 export),
  `xgpui-shader/Continuous Corners` (smoothing and backdrop blur fallback)
  and `xgpui/Native Views` (a separate AppKit window on macOS).
- `--open PAGE` accepts the printed route or its English sidebar label. Matching
  ignores case. A unique page name like `Typography` works alone. Qualify
  `Mesh Lattice` as `xgpui-curve/Mesh Lattice` for geometry or
  `Gradients/mesh-lattice` for the gradient workshop.
- `--theme light|dark` starts in that theme.
- `--hide-nav` closes the sidebar. Its title bar button reopens it.
- `--size WIDTHxHEIGHT` overrides the requested size. The minimum is `720x480`.
- Parley is the default text system. The Lab falls back to native text if Parley
  fails to initialize. `just app-lab-nativetext` passes `--text-system=native`.

## Rendering requirements

- **Shader** includes Gradient Paints, WGSL Paints, Grid, Seascape and Pastel
  Waves. The native Waves renderer uses Metal on macOS, D3D11 on Windows and
  wgpu on Linux. Brushes and Layer Effects request SDR for backdrop capture.
  The optional `grid-wgpu` feature adds a backend comparison to the Grid benchmark.
- **Video Frames** generates synthetic BGRA frames. macOS uses Metal and also
  offers NV12. Windows uses D3D11. Linux playback requires a build with the
  Vulkan DMA-BUF source and a compatible device and driver. The page can be
  listed even when the source is unavailable.
- **Wide Color Fills** reports whether wide-gamut output is active. Check the
  output mode before comparing Display P3 and sRGB.

## Find a benchmark

| Where to look | What to measure |
| --- | --- |
| `xgpui-gamut/Benchmarks` | Wide-gamut rendering and SDR comparisons |
| `xgpui-svg/Benchmarks` | SVG parsing and rasterization |
| Standalone Benchmarks | Quad Composition (`Quad Benchmark`) and Color Field (`Color Field Benchmark`) |
| Color Renderers | Measurements inside Color Fields and Rings & Arcs |
| xgpui-parley | CPU diagnostics in Text Shaping and Scrolling |

For command-line runs, pass a case and an output directory to `--media-benchmark`,
`--parley-benchmark`, `--shader-benchmark`, `--gamut-benchmark`, `--svg-benchmark`
or `--standalone-benchmark`. Some cases open native windows. Use a release build
for timings.

```bash
just app-lab --release --shader-benchmark grid --output target/lab-grid
just app-lab --release --media-benchmark video --output target/lab-video
```

## Capture one page

```bash
cargo run -p xgpui-lab -- --open "Color Spaces" --size 1440x900 --capture /tmp/color-spaces.png
```

`--capture PNG` requires `--open`. It opens the Lab, waits for the page to settle
(`--settle MS`, default 3000), saves the rendered window at display scale and quits.
Use `--hide-nav` to leave the sidebar out.

## Regression snapshots

[`scripts/lab_snapshots.py`](../scripts/lab_snapshots.py) builds once and captures
pages in dark and light, then compares two runs:

```bash
python3 apps/xgpui-lab/scripts/lab_snapshots.py capture target/lab-snapshots/before
# change code
python3 apps/xgpui-lab/scripts/lab_snapshots.py capture target/lab-snapshots/after
python3 apps/xgpui-lab/scripts/lab_snapshots.py compare target/lab-snapshots/before target/lab-snapshots/after
```

- The script has its own page list, 1440 × 900 window and 4000 ms delay.
  Override them with `--page` (repeatable), `--size` and `--settle`.
  Use `--theme` for one theme or `--hide-nav` to close the sidebar.
- `compare` reports `same`, `CHANGED` and `MISSING`, and exits non-zero when
  anything changed. Byte-identical PNGs are identical renders. With ImageMagick
  installed it also counts differing pixels and writes highlighted diffs to
  `after/diff/`.
- Keep the size and theme the same between runs. Animated pages (waves, video,
  sweeps) differ from run to run; leave them out or expect changes.
- Each capture opens a native window, so run it on a machine where that is fine.

### Zeta Mapping

Zeta Mapping starts playing immediately. To compare fixed poses, run the
[headless graph test](../src/curve_lab/tests.rs) with a native GPU backend.

```bash
cargo test --locked -p xgpui-lab --features test-support --bin xgpui-lab paused_zeta_review_frames
```

The test draws the App Lab page at 1280 × 900 and 1× scale. It pauses at
0%, 25%, 50%, 72% and 100% with σ = 0.5, then repeats 72% with σ = 0.7.
It checks trace visibility and compares the graph across poses, themes and
redraws in memory. The comparison excludes the inset and controls so changes
there cannot hide a frozen plot. Text uses a headless stub. The upstream
[Zeta capture task](https://github.com/gpui-luma-dev/xgpui/blob/74db8f3d4b9bcd83e2b840af2ff5cb341ad2e2b0/apps/xgpui-ext-lab/curve-lab/src/review.rs)
saves full screenshots of the upstream lab and times CPU drawing separately
from GPU rendering and readback.

Keep the [CPU baseline](https://github.com/gpui-luma-dev/xgpui/blob/74db8f3d4b9bcd83e2b840af2ff5cb341ad2e2b0/apps/xgpui-ext-lab/extensions-web/src/curve/zeta_review.rs)
upstream. It times evaluation, Bézier fitting, arc-length measurement and
path construction in a fixed 900 × 600 viewport. Both labs use the same
12,289 samples, fit tolerance of 0.002 and curve stroker. The baseline skips
App Lab's layout, camera and interactive trace trimming. App Lab's
[model tests](../src/curve_lab/zeta.rs) check fitting accuracy and arc-length
mapping at the same three σ values (0.1, 0.5 and 0.9).

## Parley CPU frame comparisons

Open **xgpui-parley → Scrolling** and select **Compare CPU frames**. This pauses
live playback. The comparison runs on a headless Parley backend even when the
shell uses native text. Cancel the run with **Cancel** or leave the page.
Completed results stay in memory until the next run. **Export JSON…** saves both
workloads to a file you choose.

- **Layout cost** draws 100 labels, 40 wrapped paragraphs and 40 truncated
  cells. Compare flat GPUI lines and Parley provider layout over 60 frames per
  case. Cold uses new strings, warm repeats a page and reflow alternates the
  paragraph width between 220 and 260 px.
- **Scrolling table** compares flat lines, provider layout and explicit
  `typeset()` elements. All three use the same 5,000 multilingual rows.
  Each of 120 frames advances by eight rows and checks that exactly the
  intended 24 rows are visible.

Each case starts with fresh caches and discards five warm-up frames. The table
shows nearest-rank p50, p90 and p95 CPU draw times in milliseconds. These
exclude GPU work and display pacing. Use a release build for comparisons.

These commands run each case without a display and save its report.

```bash
cargo run --release -p xgpui-lab -- --parley-benchmark layout-cost --output target/parley-layout
cargo run --release -p xgpui-lab -- --parley-benchmark scrolling-table --output target/parley-table
```
