# Freeform renderer comparison

[Investigation #725](https://github.com/gpui-luma-dev/xgpui-luma/issues/725) · [Paint Lab reference](https://github.com/gpui-luma-dev/xgpui/tree/3b9c040159f2eee51659c4ec290c809ef6afe1b5/apps/xgpui-ext-lab/paint-lab/src/freeform)

## Recommendation

Add an optional **Shader brush / wgpu** comparison inside **Gradients → Freeform** in a follow-up. Keep CPU raster with Ordered mixing as the default and keep the existing CPU comparison available. Use two equal, full-field views with the same aspect ratio. A clipped half of a single field hides the corresponding point in the other renderer.

The editor already owns point selection, handles, color adjustments, variations, undo and preview sizing. A dedicated page would duplicate those controls and invite the two copies to drift. Keep Paint Lab as the isolated reference for renderer timings and GPU experiments. Use the published brush and interop APIs and adapt the reference equations and test cases. Keep editor state, controls and comparison policy in Luma.

## What the prototype establishes

The [workshop](../src/gradient_builder/builder/freeform_page.rs) now supports the rotation and stretch handle on Shader brush. A drag uses `Brush::freeform_interactive` even at unit stretch. Releasing the handle returns to `freeform_transformed`, which can select the ordinary program for an entirely circular field. Keep the previous brush alive while building its replacement. Positions and colors specialize programs starting at four points. Moving centers in Drift can therefore cause recompilation.

[Transform playback](../src/gradient_builder/builder/freeform_page/motion.rs) holds centers and colors fixed and sweeps the first point through a full rotation and stretch **2–8**. Switching between Shader brush and wgpu keeps the phase. Stop restores the original field. Saving a variation captures the sampled pose. Spread is specific to the field renderer and switches to Drift on the brush.

This prototype still switches renderers. **Compare with CPU raster** uses the existing [CPU split](../src/gradient_builder/builder/view.rs). It cannot establish simultaneous brush and wgpu presentation. The automated drag test covers crossings through 1 separately from the animation sweep.

### Dependencies

[The XGPUI release](https://github.com/gpui-luma-dev/xgpui/releases/tag/release-2026-12-30-27a12768c1b8) provides the APIs from [XGPUI #683](https://github.com/gpui-luma-dev/xgpui/pull/683). Use `xgpui-shader 0.11.1` with `portable-shaders` and the existing Linux `wgpu` feature. The Lab uses `xgpui-wgpu 9.0.1` and the existing `xgpui-gpu-interop 0.10.0`. The workspace also picks up web 9.0.1, iOS 8.0.1 and macros 1.0.9. All 20 XGPUI packages in the lockfile match the release checksums without path overrides.

## Comparing like inputs

For each frame, sample the clock once. Materialize adjusted positions, encoded colors, angle and stretch in point order. Give the brush and the [GPU field](../src/gradient_builder/builder/freeform/mod.rs) the same immutable sample. Use normalized receiver coordinates with clockwise angles from +X. After rotation into point-local axes, squared distance is `d² = x² / stretch + y² × stretch`. At stretch 1 rotation has no effect.

| Reference | What to compare |
| --- | --- |
| Luma exponential | Keep [the existing field shader](../src/gradient_builder/color_field/field.wgsl). Choose Normalized RGB, zero background weight, 100% global and point spread, and 100% softness. With opaque points the weights reduce to `exp(-5 × d²)`. Expect a different blend from the brush. |
| Matching inverse square | Add a comparison-only weighting option to the wgpu pass. Normalize weights of `1 / d²` and return the point color at an exact center before dividing. Use Paint Lab’s [field shader](https://github.com/gpui-luma-dev/xgpui/blob/3b9c040159f2eee51659c4ec290c809ef6afe1b5/apps/xgpui-ext-lab/paint-lab/src/freeform/field.wgsl) as the reference. Luma’s Normalized setting alone still uses exponential weights. |

For parity checks use distinct, opaque sRGB points, RGB blending and zero grain. The brush ignores background, radius and softness and has no HSL or P3 output. Luma’s field supports coincident centers, alpha, ordering and wide output. Flag invalid brush inputs and preserve the editor’s settings when comparison ends. Full-precision wgpu axes, packed brush transforms and 8-bit surface quantization can produce small pixel differences. Compare geometry and falloff separately.

## Frame delivery and measurement

Luma’s [FieldView](../src/gradient_builder/builder/freeform/interop.rs) coalesces updates while a background job runs. A brush built immediately can get ahead of the displayed surface. In comparison mode, pair each requested pose and extent with a sequence number. Keep the last matched pair while waiting, discard stale completions after resize or reset and advance only when the surface for that pose is available. Reuse an unchanged paused frame. A busy slot gets a deferred retry. On device loss or unavailable interop, clear the stale image, show the error and offer retry while leaving the brush usable.

Reuse [Paint Lab’s playback approach](https://github.com/gpui-luma-dev/xgpui/blob/3b9c040159f2eee51659c4ec290c809ef6afe1b5/apps/xgpui-ext-lab/paint-lab/src/freeform.rs) for a separate comparison clock. Freeze on pause or manual edit and exclude paused time on resume. Support rotation, stretch or both, on the selected point or all points. Sweep 1/9–9 and land exactly on 1 when crossing it. Apply speed once to the shared time step. Reset both panels and counters together.

| Measure | Interpretation |
| --- | --- |
| Shared FPS and frame interval | Use one window of view updates and elapsed time, including scheduling delays. Also show the last matched sequence to expose a stalled surface. |
| Brush build and program changes | Time brush construction on the CPU. Count changes with `shares_fill_program` across successive live brushes. This does not count backend pipeline compilations. |
| wgpu CPU submit | Time uniform packing, command encoding and presentation on the producer. The brush renders in the main pass, so these CPU timings cover different work. |
| wgpu completion | `step_gpu_ms` measures smoothed time from submission to observed completion, including queue delay. There is no isolated brush GPU timer. |
| Shown, skipped, busy | Use surface counters `composited`, `unshown` and `would_block`. Reset the baseline on target recreation. Count coalesced editor requests separately. |

The current [metrics](../src/gradient_builder/builder/metrics.rs) summarize UI preparation and update cadence. They cannot rank GPU execution speed.

## Verification and remaining work

Headless checks ran on Fedora Linux with Radeon 780M and Vulkan. The same cases still need live paired presentation checks on Linux, Windows and macOS. The release CI for XGPUI does not verify the Luma prototype.

| Evidence | Result |
| --- | --- |
| Luma drag inputs | At 3, 4 and 16 points, compare every center, color, angle and stretch through 0.5 → 1 → 2 → 1 → 0.5 → 1 → 9. The inline and specialized paths each retain one fill program per drag. |
| Luma playback | Switching engines at a fixed tick preserves the animated pose. Tests also cover saved frames, reset, handle access and recovery from invalid edits. |
| Luma interop | `pending_work_coalesces_edits_and_physical_resize` checks the newest request and paused reuse. The hardware test `interop_preserves_snapshots_and_recreates_target_on_resize` holds three snapshots, observes backpressure, resizes and simulates device loss. The wgpu pixel test compares the field with its CPU reference. |
| Paint Lab | All seven Freeform tests passed, including the hardware-only paused-surface test at 480×300 and 800×500. The pixel test checks both falloffs against a CPU calculation at 3, 4 and 16 points. The motion test crosses neutral repeatedly without program changes. |

**Manual test plan**

1. Run `just app-lab --open "Gradients/freeform"` in Luma. Select Shader brush and drag a selected point’s arrow through circular stretch in each direction. Check that the center stays fixed. Repeat with 3, 4 and 16 points.
2. Start Transform, vary speed, switch to wgpu and back, save a variation, stop and recall it. Check that only the first point animates, Stop restores the source and the saved pose survives resize. Verify Reset.
3. Run `just paint freeform` in XGPUI. Compare the two views with both falloffs. Exercise selected and all points, rotation and stretch separately and together, pause, resize and reset. Check for a stationary paused image and stable program count through neutral.
4. When Luma gains the paired view, repeat step 3 there. Check matched frame numbers under backpressure. Force an unavailable interop path and verify the error, stale-image removal and retry. The current device-loss test does not exercise that UI path.
