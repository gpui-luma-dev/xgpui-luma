# Embedded shell lab

The explorer's **xgpui-shell** section ports the diagnostics from
`xgpui/apps/xgpui-ext-lab/shell-lab/src/main.rs` into the Lab's shared Radix
presentation. It uses the published `xgpui-shell` dependency; no sibling checkout
patch or upstream source modification is required.

- **Shell Lab:** the actual `ClientFramePreview` renderer with simulated
  floating/maximized/tiled/fullscreen state, appearance, activation, Close focus
  and hover, and platform/fallback, close-only or left-aligned buttons. The style
  inspector displays the resolved colors, typography, geometry and actions.
  The same page includes contrast, focus accent (including black), logical scale,
  typography, reduced motion and titlebar action overrides, plus reset. Overrides
  are retained across explorer navigation and affect only the preview.
  **New window** and **New fixed-size window** open independent full Lab windows,
  directly on Shell Lab. Each starts with its own theme and preview defaults.
  Fixed-size windows disable native resizing; the page reports the actual mode.
  Close test windows with their native controls; no restart or CLI flags are needed.

- **Platform Features** compares the desktop preference, application appearance,
  shell appearance and GPUI window reading. Choose **Open another window** to
  compare independent windows. Set one to **Light** and another to **Dark**,
  then switch **Application** between **System**, **Light** and **Dark**.
  Only windows set to **Follow app** inherit the application choice. The system
  change counter tracks desktop changes while the page is visible.
  The Lab keeps its content theme and restores its normal chrome on leaving
  the page. Select **System** to clear the application override.

The **xgpui** folder hosts the platform diagnostics.

- **Desktop Preferences:** current platform appearance, preferences, capabilities,
  decoration mode, window state and device scale. Missing desktop readings are
  shown as “not reported”. Availability varies by platform.
- **Cursor Gallery** compares xgpui styles with native system cursors. On Linux,
  open `--open "xgpui/Cursor Gallery"` in a Wayland or X11 session.
  The Linux panel identifies the active backend. Each tile shows a Wayland
  protocol shape, a resolved Xcursor name or an unavailable status. Hover an
  available tile to preview it. Leaving the tile or page restores the window's
  normal cursor. The gallery uses the current window's display connection.

All interactive settings use SDK selectors and Radix builders. The sample content
keeps the Lab's own theme, independently of simulated frame appearance. Desktop,
window-state, appearance, display and button-layout observers refresh diagnostics;
the event log retains the twelve most recent distinct messages.

Shell Lab preview controls never move, resize, minimize or close the host Lab.
Platform Features applies real appearance overrides through `xgpui-shell`.

Headless tests exercise SDK selector callbacks, override resolution and reset,
page retention, explorer routing and preservation of host window/desktop state.
No GUI launch or manual platform acceptance is implied by these tests.
