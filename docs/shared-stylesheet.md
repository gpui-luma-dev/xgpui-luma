# Shared stylesheet contract

`CommonStylesheet` holds the settings that every look shares and that `.lss` does not
cover. It does not style controls: their geometry, colors, typography and state
appearance come from `.lss` files, described in the
[style language](style-language-design.md) and its [API](style-crate-api.md).
SDK-only applications need no look crate.

## What it holds

| Section | Holds |
| --- | --- |
| `common.motion` | Typed animation roles |
| `common.row_limits.<family>` | Picker viewport row budgets and the pager's slot count |
| `common.font_features` | Named OpenType features (four-character tags, integer values) |
| `common.icons` | Default glyph identities: Lucide catalog names or `svg:path/to/icon.svg` |
| `common.recipes.<family>` | Palette role remapping (see [below](#palette-recipes)) |

Everything else lives in `.lss`:

| Data | Where |
| --- | --- |
| Per-control geometry and appearance | each control's `.lss` file |
| Token values: metrics, typography, palette, elevation | `theme/tokens.lss` and `theme/palette.lss` |
| Shared helper, compact-input, drag and layout chrome | `tokens { geometry { … } }` in `theme/tokens.lss`, read as `SharedGeometry` |
| Title-bar dimensions and platform insets | `shell/title_bar.lss`, read as `ShellGeometry` |

Looks set font families with their own API (Radix: `Look::set_fonts`). The public
`TITLE_BAR_HEIGHT` and `TITLE_BAR_LEFT_PADDING` constants are authored in Rust.

## Using it

`CommonStylesheet::sdk_default()` returns the cached SDK baseline. Clone it and edit
the copy with `.with(|sheet| …)`:

```rust
use xgpui_color::GamutMapping;
use xgpui_luma::theme::{ThemeMode, stylesheet::{CommonStylesheet, RowLimits}};
let sheet = CommonStylesheet::sdk_default().clone().with(|sheet| {
    sheet.row_limits.0.insert("pager".into(), RowLimits { min: Some(3), max: Some(9) });
});
let tokens = sheet.theme_tokens(ThemeMode::Light, GamutMapping::CssLocalMinde)?;
assert_eq!(tokens.stylesheet.row_limits.resolve("pager"), (3, 9));
```

`theme_tokens` returns the SDK's `ThemeTokens` for one mode with the sheet captured
in it. The token values come from the `.lss` token files, not from the sheet.

## External TOML

`CommonStylesheet::parse` reads one document and `resolve_layers` overlays several on
the SDK baseline, in order. Shadcn reads the same sections through
`StylesheetConfig::parse`; Radix takes a sheet through `Look::set_common_stylesheet`.

- Settings go under `[common]`. Other root sections are left for the look's parser.
- Unknown names under `[common]` are errors. This includes the old per-control sections
  (`[common.button]`, `[common.tabs]` and the rest) and `[common.tokens]`.
- Missing values inherit. Explicit zero, false and empty arrays remain overrides.
- Numbers may be written as `math(...)` arithmetic.
- Applications own file access and input-size limits.

## Snapshots and precedence

Resolution order is SDK baseline, then the look, then programmatic look changes, then
explicit control overrides. Builders capture the sheet given to `.stylesheet(&sheet)`,
so rebuild controls to adopt a new one. Radix clones share edits and forks copy
independently. Explicit setters require the host to notify affected views.

Instance icon pairs, row-limit setters, look callbacks and template modifiers take
precedence over the sheet. Replacing Sidebar content at runtime keeps the host's
captured disclosure defaults; panel-local icon pairs or a panel-local stylesheet take
precedence.

Row budgets are unsigned integers. Zero is kept, but a nonempty list still shows at
least one row. For font features, a value of zero disables a feature and an empty
array clears the inherited set.

## Palette recipes

A recipe maps a semantic palette slot to another shared semantic source, rather than
copying a color. All sources are read from the original palette, so swapping two slots
cannot cascade. Missing mappings inherit the SDK recipe.

**Recipes do not restyle controls.** Controls take their colors from `.lss`. Of the
SDK's own rendering, only the title bar reads recipes (the `shell` family):

```rust
use xgpui_luma::theme::stylesheet::{CommonStylesheet, PaletteRole};
let sheet = CommonStylesheet::sdk_default().clone().with(|sheet| {
    sheet.recipes.0.entry("shell".into()).or_default().insert(
        PaletteRole::ShellHoverBackground,
        PaletteRole::ShellActiveBackground,
    );
});
```

An application or third-party theme can apply a family itself with
`sheet.recipes.palette(family, &tokens.palette)`.

## Motion

`[common.motion]` is SDK-owned and shared by SDK applications and looks. See
[Motion](../pages/motion.html) for the schema, role list and examples.
`CommonStylesheet::motion_defaults()` overlays authored roles on the SDK baseline;
programmatic look edits and instance overrides then apply. An authored role replaces
the complete transition, and partial transitions are rejected. Instant transitions and
zero durations disable a role. Timed transitions require duration and easing; springs
require positive finite stiffness and damping.

Look authors can start with `MotionDefaults::default()` and overlay
`sheet.motion.apply_to(&mut defaults)`. SDK builders accept the same component profiles
through `motion_defaults(...)`. `Transition::description()` exposes built-in
parameters or identifies custom motion.

### Drop layout

`[common.motion.<control>.drop_layout]` configures motion after a drop. SDK collection
builders accept `.motion(|m| m.drop_layout = Transition::spring(300.0, 28.0))`. Use
`Transition::instant()` to disable one role, or `motion_enabled(false)` to disable all
roles. Reduced motion settles immediately. Existing controls keep their captured look
profile.

The SDK commits collection state and lifecycle events before animating. Only mounted
local positions animate. See [Drag and drop](../pages/drag-drop.html#drop-motion) for
per-control coverage and limits.

## Related

- [Create your own Look](../pages/create-look.html#baseline) has compiled examples.
- The [styling inventory](sdk-style-inventory.md) and its
  [CSV](sdk-style-candidates.csv) are historical audits from before `.lss`.
