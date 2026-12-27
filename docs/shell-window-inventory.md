# Desktop window inventory (#715)

Static audit on 2026-12-27: Luma `3addc663`, XGPUI `972f44d3`. Nothing was
launched, so platform behaviour here comes from reading the code.

## Duplicate window controls

- GPUI requests server decorations when `WindowOptions::window_decorations` is unset.
- The SDK `TitleBar` draws its own controls on every non-macOS platform,
  whatever `window.window_decorations()` reports.
- XGPUI Lab's main window, App Luma, the shell examples, both studios, Plot Viz and the neumorphic demo have since been migrated; the rest of this section describes the audited commit.
- KDE Wayland grants server decorations, so both sets appear.
- Every window below marked "SDK TitleBar" has this path.
- Where the compositor imposes client decorations (GNOME Wayland), these
  windows get one set of controls but no shell client frame, so likely no resize edges.
- XGPUI Lab's main window was on `xgpui-shell` (`557eae16`) and left it in
  `df1f7046`.

## Luma windows

| App / window | Source | Opener | Controls | Action |
| --- | --- | --- | --- | --- |
| XGPUI Lab, main | `apps/xgpui-lab/src/app/titlebar.rs` | `open_shell_window_with_titlebar` | Shell | Migrated |
| XGPUI Lab, Shell Lab test (resizable, fixed) | same | `open_shell_window_with_titlebar` | Shell | Keep |
| XGPUI Lab, Native Views | `apps/xgpui-lab/src/shell_lab/native_views/diagnostic.rs` | `open_window` | System only if granted | Exempt: native probe |
| App Luma | `apps/app-luma/src/app/titlebar.rs` | `open_shell_window_with_titlebar` | Shell | Migrated |
| Luma Studio | `apps/luma-studio/src/app_shell.rs` | `open_shell_window_with_titlebar` | Shell | Migrated |
| Radix Studio | `apps/radix-studio/src/app_shell.rs` | `open_shell_window_with_titlebar` | Shell | Migrated |
| Plot Viz | `apps/luma-plot-viz/src/app_shell.rs` | `open_shell_window_with_titlebar` | Shell | Migrated |
| Shells: chat, detached, shell-2026, vscode | `apps/shells/common/src/window.rs` | `open_shell_window_with_titlebar` | Shell | Migrated |
| Shells: split-titlebar | `apps/shells/split-titlebar/src/app_shell.rs` | `open_shell_window` | Server, or shell client frame | Migrated |
| Neumorphic demo | `apps/neumorphic-demo/src/app_shell.rs` | `open_shell_window` | Server, or shell client frame | Migrated |

## XGPUI windows

| App / window | Source (under `apps/xgpui-ext-lab/`) | Opener | Action |
| --- | --- | --- | --- |
| Ext labs | `*/src/main.rs` and lab modules | `open_lab_window` → `open_shell_window` | Keep |
| Shell Lab | `shell-lab/src/main.rs` | Both shell openers | Keep |
| Cursor galleries (four) | `shell-lab/src/*cursor_gallery.rs` | `open_window` | Exempt: native probes |
| Native views | `shell-lab/src/native_views.rs` | `open_window` | Exempt: native probe |
| Platform features | `shell-lab/src/platform_features.rs` | `open_window` | Exempt: native probe |

## Exempt

- Native probe windows, which exist to exercise XGPUI itself without the shell:
  cursor galleries, native views and platform features, plus the Native Views
  window ported into XGPUI Lab.
- Web embeds: `apps/docs-embed`, `xgpui-ext-lab/extensions-web`.
- Headless tests and test fixtures in both repos.
- Benchmarks and probes: `sdk-perf`, the XGPUI Lab benchmark modules,
  `demo_check`, `photo_viewport::run_check`, the `pastel_waves` check and the
  Parley text diagnostic.

## Shared capability gaps

- Shell control names are fixed English (`control_label` in
  `xgpui-shell/src/lib.rs`). The Luma title bars pass localized names.
  XGPUI Lab, App Luma and both studios lost them on migration; restoring them needs an XGPUI change and release.

## Title bar focus

The shell header is outside the app's `luma_focus_scope`. A title bar with
focusable controls needs its own scope, or Tab stops working on those controls.

## Versions

- Luma uses `xgpui` 9.0.1 and `xgpui-shell` 0.9.0 (XGPUI Lab, App Luma, the shell examples, both studios, Plot Viz and the neumorphic demo).
- `xgpui-shell` 0.10.0 is published and needs `xgpui` 10.
