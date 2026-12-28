# Desktop window inventory (#715)

## Opening a Luma window

The standalone Luma `TitleBar` and its test helper have been removed.
`TITLE_BAR_HEIGHT`, `TITLE_BAR_LEFT_PADDING` and `is_left_mouse_down` remain in
`xgpui_luma::shell`. The SDK does not depend on `xgpui-shell`; native apps in this
repository depend on it directly.

```toml
xgpui-shell = "0.10.1"
```

Import `xgpui_shell::ShellApp`. Use `open_shell_window_with_titlebar` for
an app header or `open_shell_window` for the standard frame. The shell owns
the frame and window controls.

On Linux, shell 0.10.1 requests client decorations for windows with an app
header when `window_decorations` is unset. Explicit requests take precedence.
The split-titlebar example, neumorphic demo and standalone Platform Features
windows have no shell header, so they request `WindowDecorations::Client`
explicitly on Linux. Other platforms retain their defaults. The compositor
decides which decorations to grant.

## Appearance

App Luma, XGPUI Lab and its Native Views diagnostic use
`luma_app_common::sync_shell_appearance` to apply each window's theme with
`ShellWindowAppearance`. In the Lab, Desktop Preferences uses
`SystemAppearance` to track the desktop independently of the window override.

## KDE Wayland findings

The original audit of Luma `3addc663` and XGPUI `972f44d3` found that the
former SDK `TitleBar` could draw window controls even when KDE supplied them.
Moving to the shared shell removed duplicate controls. With the GPUI default
server decoration request, KDE still drew its title bar above the app toolbar.
In XGPUI Lab, KDE accepted a client decoration request and the two rows
became one. The shell now handles that request for windows with app headers (#723).

## Luma windows

| App / window | Source | Opener | Controls | Action |
| --- | --- | --- | --- | --- |
| XGPUI Lab, main | `apps/xgpui-lab/src/app/titlebar.rs` | `open_shell_window_with_titlebar` | Shell | Migrated |
| XGPUI Lab, Shell Lab test (resizable, fixed) | same | `open_shell_window_with_titlebar` | Shell | Keep |
| XGPUI Lab, Platform Features comparison | `apps/xgpui-lab/src/shell_lab/platform_features.rs` | `open_shell_window` | Server, or shell client frame | Ported |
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
| Platform features | `shell-lab/src/platform_features.rs` | `open_shell_window` | Ported |

## Exempt

- Native probe windows, which exist to exercise XGPUI itself without the shell:
  cursor galleries and native views, plus the Native Views
  window ported into XGPUI Lab.
- Web embeds: `apps/docs-embed`, `xgpui-ext-lab/extensions-web`.
- Headless tests and test fixtures in both repos.
- Benchmarks and probes: `sdk-perf`, the XGPUI Lab benchmark modules,
  `demo_check`, `photo_viewport::run_check`, the `pastel_waves` check and the
  Parley text diagnostic.

## Shared capability gaps

- The shell uses fixed English accessibility labels for window controls
  (`control_label` in `xgpui-shell/src/lib.rs`). XGPUI Lab, App Luma and both
  studios previously supplied localized labels through the removed widget.

## Title bar focus

The shell header is outside the app's `luma_focus_scope`. A title bar with
focusable controls needs its own scope, or Tab stops working on those controls.

## Versions

- Luma uses `xgpui` 10.0.0 and `xgpui-shell` 0.10.1 (XGPUI Lab, App Luma, the shell examples, both studios, Plot Viz and the neumorphic demo).
