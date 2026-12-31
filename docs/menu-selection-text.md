# Localization and accessibility in SDK controls

Start with [the Fluent checkbox walkthrough](../pages/localization.html)
and [accessible controls](../pages/accessibility.html). This reference covers
the SDK APIs, custom templates and migration details by control.

- [Connect the app language](#connect-the-app-language)
- [Checkbox, Radio Button and Switch](#checkbox-radio-button-and-switch)
- [Keyboard and accessibility actions](#keyboard-and-accessibility-actions)
- [Text Field](#text-field) and [Text Area](#text-area)
- [Popup Menu](#popup-menu), [Selector](#selector) and [Autocomplete](#autocomplete)
- [Pager](#pager), [Paging Table](#paging-table) and [Scrolling Table](#scrolling-table)
- [Identity and events](#identity-and-events) and [migration](#migrating-callers)

## Connect the app language

An application supplies text and stable IDs. The localizer chooses a translation
and supplies reading direction. Each control resolves its label when it renders.
Its template uses the resolved label and the LSS placement for that direction.
Radix and Shadcn can style the same SDK control.

### Load and switch

1. Enable `sdk` on `xgpui-luma-l10n`. Add `format-numbers` for locale-aware
   integer display. The SDK remains usable with plain strings and no localizer.
2. Give each locale the same message IDs, attributes and argument names.
   See the Lab’s [English](../apps/xgpui-lab/locales/en.ftl) and
   [Arabic](../apps/xgpui-lab/locales/ar.ftl) resources. The
   [build script](../apps/xgpui-lab/build.rs) uses the `build-support` feature
   to compare catalogs and generate typed constructors from English.
3. At startup, create a `Localizer`, add the resources, and call
   `xgpui_luma_l10n::install(localizer, cx)?`. Pass the generated messages
   to controls. The [Lab integration](../apps/xgpui-lab/src/language.rs)
   shows the complete setup and shared language picker.
4. Call `xgpui_luma_l10n::set_locale("ar".parse()?, cx)` to refresh open
   windows. A return value of `false` means the app has no installed localizer.
   The active locale supplies direction and formatting even if an individual
   translation comes from a parent locale or falls back to English.

| Supply | What the control retains | When it changes |
| --- | --- | --- |
| `"Save"` or `cx.tr("save")` | A literal or an already formatted string | The app replaces the value |
| `msg_save()` | A message and owned arguments | The control resolves it for the active locale |
| `UiText::localized(move \|cx\| …)` | A resolver on the UI thread | Each render reads the current app state |
| `Label::new(title).description(detail)` | A title and optional supporting message | Both resolve together for presentation and accessibility |

Keep a stable ID for each action or item. Persist it instead of a translated
title or a filtered index. A locale switch changes display text. Application
data such as a typed query, selected ID or slider value belongs to the user.
If a custom host caches measured row heights, invalidate those measurements
after changing the text. See [ListBox](#vertical-listbox) and
[Table](#scrolling-table) for each host’s API.

### Names, values and descriptions

Use a visible title for the accessible name where the builder accepts a
`Label`. Supply `.aria_label(...)` for an icon, custom presenter or compact
control. Give an editable field a persistent name in addition to its prompt.
Keep the current value and checked, disabled or expanded state separate from
the name. For example a checked checkbox with the name “Enable notifications”
keeps that name when unchecked.

Keep the supplied focus and action handlers when replacing a template.
A custom panel owns the roles, values and actions of any options it builds.
Use the [native testing checklist](../pages/accessibility.html#test) to
check keyboard focus, the active option and the committed value separately.

## Button, Icon Button, Trigger Button and Toggle

```rust
Button::new("apply")
    .icon(LucideIcon::Check)
    .label(Label::new(msg_button_apply()).description(msg_button_apply_description()))
    .spawn(cx);

Button::icon("settings", LucideIcon::Settings)
    .aria_label(msg_button_settings())
    .spawn(cx);

trigger_button::new("sort").label(msg_button_sort()).spawn(cx);
toggle::new("highlight").label(msg_toggle_highlight()).spawn(cx);
```

The SDK resolves each label when the control renders. The title supplies the
accessible name and the second line supplies the description. An explicit
`.aria_label()` overrides the name. Custom `.content()` and `.label()` share
one slot, so the last call wins. Icon Button stays icon-only.

Existing literal labels still work. If a button previously displayed its ID,
supply an explicit label. The SDK button builder has an inherent
`.label()` method. Look wrappers that use `HasPresenter::label` still
need that trait for their string presenter. Typed builders still reset content when
changing payload types, so set the label after `.typed()`. Call `set_label`
on a live button or toggle to replace text in place. IDs and events are unchanged.

The default button icon follows the start of the line, and a trigger chevron
follows the end. Override either side in LSS with a fixed `left` or `right`.
The directional defaults are shown below.

```lss
button { icon_position = { ltr: left, rtl: right } }
trigger_button { chevron_position = { ltr: right, rtl: left } }
```

In app-lab, choose Trigger Button on the Button page. Use Design mode to
switch between a title and a title with a description or to change placement.

## Checkbox, Radio Button and Switch

The SDK builder can receive the title on its own, a title with a
description, or just an accessible name. Here are three alternatives using
the same generated messages.

```rust
use xgpui_luma::{controls::checkbox, prelude::Label};

checkbox::new("notifications")
    .label(msg_notifications())
    .spawn(cx);

checkbox::new("notifications-detail")
    .label(Label::new(msg_notifications()).description(msg_notifications_description()))
    .spawn(cx);

checkbox::new("notifications-compact")
    .aria_label(msg_notifications())
    .spawn(cx);
```

The compact example omits `.label()` entirely. Use the same approach for
the SDK Radio Button and Switch. In the Radix and Shadcn choice wrappers,
`HasPresenter::label` takes string content and `.aria_label()` accepts a
localized name. For a retained title and description, use the SDK builder
with the Look’s template, as in the [Radix example](../pages/checkbox.html#use).

```lss
checkbox {
    label_position: inline_position = { ltr: right, rtl: left }
}
```

The title and supporting line move as a unit. To keep the label on the left
for both languages, override `label_position = left`. Use the reverse map to
place the label before the box in reading order. The property selects a
physical side. It does not set paragraph direction. See
[directional style resolution](style-crate-api.md#directional-placement).

In app-luma → Control Workshop → Checkbox, switch Language in Test mode.
Use Design mode to compare No label, Label and Label + description and the
four placements. The checked state should survive each change.

## Keyboard and accessibility actions

A button or choice with a label description keeps that description when a
tooltip is attached. Distinct help follows the description. Repeating the
same text does not add a second copy. Clearing the tooltip restores the
original description.

The default Badge, Callout, Card header, Accordion text panel and Sidebar
subtitle expose passive text. A visible label does not need keyboard focus
to appear in the accessibility tree.

ListBox, Table, Tabs and Sidebar handle accessible clicks on rendered items
directly. A partially clipped item can still be activated by its identity.
For a keyed table a reordered row is resolved by its current key. Removed
and disabled rows cannot be selected by a delayed action.

With reordering enabled, Alt+Shift+Up or Down moves the active item one
position in a vertical list, table, tree, accordion or expanded sidebar.
Use Alt+Shift+Left or Right for tabs and horizontal lists. Horizontal keys
follow the physical direction on screen. Assistive technology can decrement
or increment the item's one-based position in logical order. Accordion exposes
the position on its drag handle. These actions use the existing keyed drop
handlers and acceptance policy. Tree and Sidebar moves stay among siblings.
A sorted or filtered tree disables sibling reordering.

In a table with resizable columns, Tab to a divider and press Left or Right
to move it by eight pixels. Each divider exposes the preceding column's
logical width, limits and increment, decrement and set-value actions.

The SDK-rendered Linux title bar uses each window action's name by default.
Supply localized names with
`.window_control_labels(minimize, maximize, restore, close)`.

## Badge

```rust
Badge::new(msg_badge_upgrade()).icon(Icon::Sparkles)
```

The SDK, Radix and Shadcn accept a literal or localized label. A badge stays
passive. Its decorative icon follows the app's reading direction by default.

```lss
badge { icon_position = { ltr: left, rtl: right } }
```

Swap the sides to put the icon after the label in reading order, or set
`left` or `right` to pin it. An explicit `.icon_placement(BadgeIconPlacement::End)`
overrides LSS. Shadcn's existing `.start_icon()` and `.end_icon()` now follow
reading order. The original Shadcn import for `BadgeIconPlacement` still works.

Build badges on the UI thread because `UiText` may retain a message.
`into_element()` still returns a `Div`. Looks with their own frame can use
`into_content()` to share the SDK's label and icon layout. Existing strings
and stylesheets still work. There is no change to serialization.

## Callout

```rust
Callout::new(msg_callout_shipping_delay()).icon(Icon::Info)
```

The app language aligns every line of the message. The icon stays beside
the first line, and LSS chooses its side independently.

```lss
callout { icon_position = { ltr: left, rtl: right } }
```

For example, set `icon_position = left` to keep the icon on the left while
Arabic text stays right-aligned. Omit `.icon()` to give the message the full
width. In app-lab, use Language in either mode and Content and Icon position
in Design mode.

The SDK and Radix helper now accept `UiText` and share the same renderer.
Literal strings, existing SVG paths and the returned `Div` still work.
Build callouts on the UI thread. Serialization is unchanged.

## Card

```rust
Card::new()
    .title(msg_card_title())
    .description(msg_card_description())
    .child(custom_content())
```

The SDK and Shadcn resolve the two optional header fields independently.
Each wraps and aligns to the app language. Omitting both removes the header
and its spacing. A custom Shadcn header takes precedence. The app controls
the contents and layout of the body.

```lss
card { footer_position = { ltr: right, rtl: left } }
```

Shadcn positions its existing footer as a unit. Its children keep their
order. To pin it to a physical side, set `left` or `right`. The SDK's
`card::header` and `card::footer` helpers let looks share this layout.
Pass a style resolved for the current reading direction. The app-lab Card
page uses the same footer helper for its status badge.

Strings still work. Build cards on the UI thread because localized
`UiText` can retain a message. Serialization is unchanged.

## Avatar

```rust
Avatar::new(msg_avatar_initials())
    .aria_label(msg_avatar_full_name())
    .image(profile_photo)
```

The app supplies initials and a separate accessible name. SDK and Radix
resolve both at render time. The fallback trims whitespace, uppercases
the text and keeps up to two grapheme clusters. A letter and its combining
marks count as one for both truncation and font sizing. Use `.icon(...)`
to replace the initials. All fallbacks stay centered in either direction.

The image keeps its accessible name while loading and on failure.
Omit the name for decorative avatars. The default ID comes from the
constructor's call site. Use `.id(user_id)` for siblings built in a loop.

Literal strings still work. SDK callers passing a custom `AsRef<str>`
can pass `value.as_ref()` to the new `Into<UiText>` constructor. Both
avatars now use `RenderOnce`. Wrap them in a `div()` if you previously
styled the returned `Div` directly. Radix still exports `AvatarStyle`
and applies its overrides after the SDK chooses the font size. Its
context-free `resolve_style()` previews localized text at the single-letter
size. LSS and serialization are unchanged.

## Sidebar

```rust
let item = sidebar::sidebar_menu_item(
    "typography",
    Label::new(msg_sidebar_typography()).description(msg_sidebar_details()),
).icon(Icon::FileText);
let group = sidebar::sidebar_group()
    .label(msg_sidebar_section())
    .menu(sidebar::sidebar_menu("destinations").item(item));
let panel = sidebar::sidebar("workspace")
    .header(sidebar::sidebar_header().title(msg_sidebar_title()).subtitle(msg_sidebar_subtitle()))
    .content(sidebar::sidebar_content().group(group));
let navigation = sidebar::new("navigation")
    .aria_label(msg_sidebar_nav())
    .sidebar(panel)
    .spawn(cx);
```

The SDK resolves headers, groups and item labels on each render. The navigation
region uses the header title when the app omits `aria_label`. Item descriptions
remain accessible in the icon rail. Give each top-level rail item an icon.
The host chooses where to put the panel. Reading direction controls indentation,
disclosure arrows, keyboard navigation and the side where the rail menu opens.
The forward arrow opens a branch or enters it. The opposite arrow closes it
or returns to its parent.

Expanded panels with `SidebarDragDrop` use the localized title for the drag
preview. Selection, expansion, actions and drag destinations keep their IDs.
Literal strings work in both the SDK and Shadcn builders. Localized models
stay on the UI thread. No serialization changes are required.

Item `.badge(...)` and item or group `.action(...)` accept localized messages.
Templates receive the resolved text on each item and group heading. The default
template still leaves badge and action presentation to the application.

For custom templates, add `description: None`, `badge: None` and
`action_label: None` to existing `SidebarRenderedNode` literals and use
`SidebarPanelTemplateHandlers::default()` for unused handlers.
Forward `rail_interaction` to the interactive Floating Menu template for
accessible leaf activation and branch expansion. Use `None` for passive previews.
The new `rail_submenu_child_hovers` field carries nested menu hover callbacks.

## Stepper

```rust
StepperBuilder::new("checkout", 3)
    .aria_label(msg_stepper_checkout())
    .labels(vec![
        Label::new(msg_stepper_account()),
        Label::new(msg_stepper_shipping()).description(msg_stepper_shipping_description()),
        Label::new(msg_stepper_payment()),
    ])
    .state_text(|state| match state {
        StepState::Complete => msg_stepper_complete(),
        StepState::InProgress => msg_stepper_current(),
        StepState::Incomplete => msg_stepper_incomplete(),
    })
    .spawn(cx);
```

The SDK exposes a passive ordered list. Its items keep their workflow order
and announce the committed step and status while the badges animate.
Completing the workflow clears the current marker. The app owns navigation,
status wording and any content supplied with `step_content`.

Badge numbers and the fallback names of untitled steps use the same
[integer formatter as Pager](#pager).

```lss
first_step_position: inline_position = { ltr: left, rtl: right }
label_position: inline_position = { ltr: right, rtl: left }
```

Horizontal progression follows `first_step_position`. Use
`.orientation(ProgressOrientation::Vertical)` for top-to-bottom steps or
`.direction(...)` to force physical progression. Connectors and panel
transitions follow that progression. Vertical `StepperLabelPlacement::Side`
uses `label_position` independently. `Below` remains the default. `Start`
and `End` follow reading order. For a fixed side use `Side` and a literal
`left` or `right` in LSS.

Literal strings still work with `labels` and `set_labels`. SDK and Shadcn
builders retain localized text on the UI thread. Exhaustive placement matches
need a `Side` arm. Existing templates receive resolved titles through
`StepperRenderModel::labels`. Delegate `first_step_position` and
`render_labeled` in wrappers to preserve placement and the extra `StepperText`
fields. The render model and serialized values are unchanged.

## Progress

```rust
progress::new("download")
    .linear()
    .aria_label(msg_progress_download())
    .value_text(msg_progress_percent)
    .value(40)
    .spawn(cx);
```

The SDK exposes a passive progress indicator. The app supplies its name and
optional value text. The formatter receives the current value in the app's
range, even during animation. Indeterminate progress retains its name and
omits the numeric value and formatted text.

Horizontal bars use `minimum_position: inline_position = { ltr: left, rtl: right }`
for the fill, thumb and shimmer. The value stays the same when the language
changes. Vertical bars and rings keep their direction. An explicit
`.direction(...)` or `set_direction` always wins. Use
`set_orientation(ProgressOrientation::Horizontal, cx)` to resume automatic
placement on a running control.

Existing builder calls still work. Construct SDK, Radix and Shadcn progress
builders on the UI thread because they can now retain localized messages.
Custom templates default to a left minimum. Wrappers should delegate
`ProgressTemplate::minimum_position` and draw using the resolved
`ProgressRenderModel::direction`. The render model and serialization are unchanged.

## Slider

```rust
slider::new("volume")
    .aria_label(msg_slider_volume())
    .value_text(msg_slider_percent)
    .value(30)
    .spawn(cx);

slider::new("levels")
    .aria_label(msg_slider_levels())
    .multi_stop()
    .thumb_values([(30, None), (75, None)])
    .thumb_label(|index| msg_slider_level(index + 1))
    .value_text(msg_slider_percent)
    .spawn(cx);
```

The app supplies the accessible name and optional unit text. The SDK exposes
the numeric range, step and current value even without a formatter. Multiple
thumbs have separate slider nodes. Tab and Shift+Tab visit them in insertion
order within a Luma focus scope. The label callback receives the current
zero-based index. Events continue to identify each thumb by its stable ID.

Horizontal sliders use `minimum_position: inline_position = { ltr: left, rtl: right }`.
Set it to `left` or `right` in LSS for a fixed minimum. The builder's
`.reversed(true)` and the live `set_reversed` flip the resulting direction.
Vertical tracks, dials and rings respond only to explicit reversal.
Arrows along a linear track move physically. Page Up and Page Down adjust
the value numerically, and Home and End target the minimum and maximum.

Existing builders need no migration. A custom template defaults to a left
minimum and can implement `SliderTemplate::minimum_position` to opt in.
Wrappers should delegate it. Draw using `SliderRenderModel::reversed`,
which already includes placement. The SDK owns input and accessibility
across looks. No serialized values change.

## Color Swatch

```rust
ColorSwatch::new(color).aria_label(msg_selected_color());

Button::new("edit-fill")
    .typed(ColorSwatchData { color, ..Default::default() })
    .aria_label(msg_edit_fill())
    .template(Arc::new(ColorSwatchButtonTemplate))
    .spawn(cx);
```

A static swatch with a nonblank name exposes an image. Leave it unnamed
for decoration or beside an equivalent readout. Use `.id(...)` for named
siblings created in a loop. The default identity comes from the call site.

For an editor trigger, name the button and keep `ColorSwatchData.open`
in sync with the editor. The button announces its expanded state. Both
names resolve in the current language. The app supplies the color description
and updates it when the source color changes.

These optional methods belong to `xgpui-luma-color` across looks. Existing
render calls, payloads and serialized colors need no changes. Like other
controls holding `UiText`, construct the swatch on the UI thread. Pass the
source color between threads.

## Color Slider

```rust
ColorSliderBuilder::hue("hue", 210.)
    .aria_label(msg_color_hue())
    .value_text(msg_color_degrees)
    .spawn(cx);

ColorSliderBuilder::gradient("stops", 0.5, colors)?
    .multi_stop()
    .thumb_values([(0.2, None), (0.8, None)])
    .aria_label(msg_color_stops())
    .thumb_label(|index| msg_color_stop(index + 1))
    .value_text(|value| msg_slider_percent((value * 100.).round()))
    .spawn(cx);
```

The app supplies channel names, stop labels and formatted values. The builder
forwards them to Slider, which resolves them in the current language. Stop
indices follow insertion order. Explicit thumb values replace the constructor's
initial value. A later `.value(...)` updates the first stop.

The `color_slider` template uses Slider's `minimum_position` rules. Custom
color delegates sample the normalized value from zero to one regardless of
direction. Use `context.paint_reversed()` when painting the track.

Removing `ColorChannel.label` is a source change in `xgpui-luma-color`.
Remove that field from custom channel definitions and use `channel.name`
to choose an app message. Channel identifiers, numeric ranges and serialized
colors are unchanged. The accessibility methods are additive across looks.

In app-lab, choose a gradient in Color Slider, then Multiple stops. Click
the track to add a stop, use Tab to move between stops and Delete to remove
the active stop. At least two stops remain.

## Color Ring and Color Arc

```rust
ColorRingBuilder::hue("hue", 210., 1., 0.5)
    .aria_label(msg_color_hue())
    .value_text(msg_color_degrees)
    .spawn(cx);

ColorArcBuilder::lightness("lightness", 0.5, 210., 1.)
    .aria_label(msg_color_lightness())
    .value_text(|value| msg_slider_percent((value * 1000.).round() / 10.))
    .spawn(cx);
```

Both controls expose one slider. The app supplies its name and value text.
Switching language preserves the angles and arrow keys. Use `.reversed(true)`
to flip the track. Custom delegates apply reversal when painting and sample
the logical position directly for thumb previews.

Ring arrows move by angle. Accessibility actions adjust the numeric channel
by its step. On mirrored saturation and lightness rings, numeric edits stay
on the current half. The SDK's optional `SliderValueMapping::value_to_position_near`
defaults to `value_to_position` for existing mappings. The builder methods
in `xgpui-luma-color` are optional across looks. Existing calls, serialized
values and LSS need no migration.

## Color Field, Triangle and Wheel

```rust
ColorFieldState::saturation_value_triangle("fill", hsv, 16.)
    .aria_label(msg_color_triangle())
    .axis_labels(msg_color_saturation(), msg_color_value())
    .value_text(|color| msg_field_sv_value(
        (color.s * 100.).round(),
        (color.v * 100.).round(),
    ))
```

The field is one keyboard Tab stop. Its accessible group has two adjustable
sliders in model order. Supply names and a color description with the three
optional builders above. Names and values resolve in the current language.
Each accessibility adjustment that changes the color emits one `ValueChanged`
and one `Commit`. Disabled fields expose their values without actions.

The first channel runs left to right and the second bottom to top before
rotation. Hue uses degrees and the other channels use percentages. Wheels
use hue and radius. A zero radius retains the hue. A triangle limits each
channel to the positions available at the current value of the other one.
Rotation changes the picture and pointer mapping. Arrows move on screen.
Reading direction leaves the picture and input coordinates unchanged.

These additions belong to `xgpui-luma-color` and work across looks. Existing
calls and serialized colors need no migration. When a supplied color lands
outside the domain, the constructor and setters project it to the thumb's
position. Use `set_hsv` for live changes. No LSS changes are required.

## Tooltip

```rust
button.help(msg_tooltip_help(), cx);

let tip = Tooltip::new(msg_tooltip_help()).shortcut(msg_tooltip_shortcut());
another_button.tooltip(tip, cx);
```

Attach once. The owner resolves the message and optional hint together on
each render. The same text supplies the accessible description and the
bubble. The control keeps its accessible name. Clearing help restores the
control's own description. A blank message suppresses help and a blank
shortcut leaves no gap.

```lss
tooltip { shortcut_position = { ltr: right, rtl: left } }
```

Use `left` or `right` to pin the shortcut. The message wraps and aligns
with the app language independently. Above and below still describe the
bubble's placement relative to its target.

The SDK, Radix and Shadcn share this behavior. Strings still work. Build
tooltip configurations on the UI thread because `UiText` can retain a
localization callback. Custom templates receive resolved strings and
`TooltipRenderModel::shortcut_position`. Code constructing that model by
hand needs the new field. For standalone previews, pass a binding with
the current reading direction to `resolve_tooltip` and use `from_resolved`.
Serialization is unchanged.

In app-lab, hover or keyboard-focus the Copy style button in Test mode.
Design mode and the matrix show the open bubble.

## Field label and `form_field!`

```rust
let email = textfield::new("email").aria_label(msg_email()).spawn(cx);
form_field!(msg_email(), chrome; email)
```

`field_label` accepts a literal or a localized message. It resolves the caption
at render time, wraps it to the available width and aligns it left in LTR or
right in RTL. Existing literal calls and `form_field!` syntax still work.
There are no LSS or serialization changes.

The macro places the caption above its child. A row keeps its own layout
and each input needs its own accessible name. Try switching languages in
app-lab’s **Compositions → Color Harmonies** to see both a row and a single
selector under their captions.

## Text Field

The SDK and Parley implementations of Text Field and Text Area expose
grapheme boundaries, word starts, run direction and selection. Measured
runs include character positions and widths in window coordinates, with
scroll and scale applied. Runs can split at a soft wrap or direction change.
Runs on the same visual line stay linked. Selection and replacement actions
use the editor’s existing input handler.

```rust
textfield::new("reply")
    .placeholder(msg_textfield_prompt())
    .aria_label(msg_textfield_reply())
    .prefix_icon(Icon::MessageSquare)
    .spawn(cx);
```

Both engines expose the caret and selection through AccessKit text runs in
Text Field and Text Area. Enabled editors accept selection changes, selection
replacement and whole-value replacement through their normal editing path.

Both Text Field and Parley Text Field resolve the hint and accessible name
at render time. The hint, name and user-entered value are separate. The
app language positions the hint and the empty caret. LSS places the icon.

```lss
textfield { prefix_icon_position = { ltr: left, rtl: right } }
```

Use a fixed `left` or `right` to pin the icon. Physical content insets stay
on their assigned sides. Text follows the first strong character by default.
Use `.direction(gpui::TextDirection::RightToLeft)` for a field that needs
a fixed paragraph direction, including a digits-only value. Mixed-script
editing requires a text backend with full bidirectional layout, such as
Parley. The native fallback supports start alignment.

Strings still work. Both look builders forward the SDK options. Build fields
on the UI thread because `UiText` can retain a localized message. Custom SDK
templates should place `handlers.editor` in their text viewport so pointer
and IME coordinates match the painted text. Static previews can pass
`editor: None`. Exhaustive `TextFieldState` literals need `reading_direction`
or `..Default::default()`. Event payloads and serialization are unchanged.

## Text Area

```rust
textarea::new("notes")
    .placeholder(msg_textarea_prompt())
    .aria_label(msg_textarea_notes())
    .rows(4)
    .spawn(cx);
```

Both editors expose a multiline input. Changing language updates the prompt
and accessible name without replacing the user's text. Each paragraph takes
its direction from its first strong character. Soft wraps keep that direction.
Empty paragraphs follow the app language. Use
`.direction(gpui::TextDirection::RightToLeft)` to force every paragraph to RTL.
Full mixed-script editing requires a bidi-capable backend such as Parley.

```lss
textarea {
    scrollbar_position = { ltr: right, rtl: left }
    resize_handle_position = right
}
```

Here the scrollbar follows the app language and the grip stays at the bottom
right. Both follow the app language by default.

Strings still work in the SDK and both looks. Build on the UI thread.
Custom SDK templates receive `handlers.content`. Place its editor in the
clipped viewport, include the optional scrollbar and show the resize handle
when enabled. Static previews pass `content: None`. Exhaustive
`TextAreaState` literals need `reading_direction` or `..Default::default()`.
Events and serialization are unchanged.

## Toolbar

```rust
let link = Button::icon("link-button", Icon::Link).spawn(cx);
let bold = toggle::new("bold-button").icon(Icon::Bold).spawn(cx);

toolbar::new("editor")
    .aria_label(msg_toolbar_editor())
    .item(ToolbarItem::command_button("link", link, cx).label(msg_toolbar_link()))
    .separator("format")
    .item(ToolbarItem::toggle_button("bold", bold, cx).label(msg_toolbar_bold()))
    .spawn(cx);
```

Use `.label()` for an icon command's accessible name. A `Label` description
supplies help. The toolbar attaches these to the hosted control itself and
leaves its visible content, focus, selection and input handling in place.
An explicit button name takes precedence. Missing labels stay empty.
Events keep the same IDs across language changes.

The default horizontal row mirrors in RTL. Left and Right follow the drawn
positions. A focused text field keeps its caret keys. Custom presenters
receive the resolved `ToolbarItemRenderModel::label` and own their semantics.
Custom toolbar templates should report each child's bounds through
`ToolbarRenderedItem::on_bounds` in logical order, including separators.
For inert previews, set the new field to `None`.

The SDK, Radix and Shadcn builders accept `.aria_label()`. Literal labels
still work. Shadcn toolbar menu and selector helpers now accept `Into<UiText>`.
Update those signatures in third-party implementations of
`ShadcnToolbarItemExt`. No LSS or serialized data migration is needed.

## Control Group

```rust
control_group::new("alignment")
    .horizontal()
    .aria_label(msg_alignment())
    .items([
        ControlGroupItem::new("left").label(msg_align_left()),
        ControlGroupItem::new("center")
            .label(Label::new(msg_align_center()).description(msg_align_center_description())),
        ControlGroupItem::new("right").label(msg_align_right()),
    ])
    .item_template(control_group::labeled_toggle_button_item_template(default_toggle_template()))
    .selected("center")
    .spawn(cx);
```

A language change resolves the labels again and preserves selection and focus.
The standard horizontal group mirrors in RTL. Left and Right follow the displayed
row. Home and End use the first and last enabled items in data order. Vertical
groups keep their top-to-bottom order.

The group and individual items accept `.aria_label()`. By default the item
title and description supply the accessible name and description. For an
icon-only item, use `ControlGroupItem::new("left").aria_label(msg_align_left())`
with an icon template. IDs never supply display text or accessible names.
A custom item element with an explicit role owns its accessibility information.

Literal labels still work. Custom item types can keep implementing `label()`
for literal titles or implement `resolve_label(cx)` for localized content.
Read `model.label` in item templates. When constructing a
`ControlGroupItemRenderModel` directly, supply `label: item.resolve_label(cx)`.
The item and the transient `ButtonRenderModel::content` presenter can now hold
UI-thread data. Keep them on the UI thread. Stored button presenters retain
their existing thread-safety requirements. No serialized data changes.

## Icon Group

Icon Group uses Control Group's selection, accessibility and navigation. Give the
group and each icon a localized name. Use the stable ID to choose the glyph.

```rust
radix::icon_group_builder(&look, "alignment")
    .aria_label(msg_alignment())
    .items([
        IconGroupItem::new("left").aria_label(msg_align_left()),
        IconGroupItem::new("center").aria_label(msg_align_center()),
        IconGroupItem::new("right").aria_label(msg_align_right()),
    ])
    .item_template(radix::icon_group_item_template(&look, radix::RadixSize::Two, alignment_icon))
    .spawn(cx);
```

Shadcn's `IconGroup` also accepts `.aria_label()`. Radix mirrors joined horizontal
faces in RTL and keeps vertical order. For text beside an icon, set `.label(...)`
and use `radix::labeled_group_item_template`. Its callback receives
`|item, label|` with the resolved title, description and reading direction.
Existing one-argument callbacks and serialized data are unchanged.

## Radio Group

```rust
radio_group::new("frequency")
    .aria_label(msg_frequency())
    .horizontal()
    .items([
        RadioGroupItem::new("daily").label(msg_daily()),
        RadioGroupItem::new("weekly")
            .label(Label::new(msg_weekly()).description(msg_weekly_description())),
    ])
    .selected("weekly")
    .spawn(cx);
```

The SDK draws radio buttons by default. The title names each option for
assistive technology. Use `.aria_label()` on an item to override its name
or give an indicator-only option a name. The description is also available
to assistive technology. Single-selection groups report radio buttons.
Multiple-selection groups report independent checkboxes.

The builder sets orientation. Vertical is the default. Horizontal groups
mirror with the reading direction. The separate `radio.lss` property
`label_position` still controls which side of each radio its text occupies.
A fixed side leaves the order of the options alone. Arrow keys move focus,
and Space selects. The existing `selection_follows_active(true)` option
selects on movement. Radix enables it by default.

When migrating a custom radio template, remove its layout argument and
select `.horizontal()` or `.vertical()` on the SDK builder. Shadcn uses
`radio_group_template(style)` for both orientations. Use
Shadcn’s `RadioGroup::horizontal(id)` for a horizontal group.
`RadioGroupLayout` aliases `ControlGroupLayout`. The inner group exposes
`layout()` and `items()` for read-only previews. IDs, events and serialized
data are unchanged.

## Segmented Control

```rust
radio_group::horizontal("alignment")
    .aria_label(msg_alignment())
    .items([
        RadioGroupItem::new("left").label(msg_align_left()),
        RadioGroupItem::new("center")
            .label(Label::new(msg_align_center()).description(msg_align_center_description())),
        RadioGroupItem::new("right").label(msg_align_right()),
    ])
    .selected("center")
    .template(segmented_template(StyledSegmented::sdk()))
    .spawn(cx);
```

The segmented template displays one line per option. It exposes the full
title and optional description to assistive technology. For custom icons,
supply `.aria_label()` on each item. Horizontal radio groups and segmented
controls share equal-width columns and mirror in RTL. Left and Right follow
the displayed segments. Home and End use logical order. A language change
preserves the focused and selected IDs.

## Accordion

```rust
accordion::new("policies")
    .aria_label(msg_store_policies())
    .items([
        AccordionItem::new(
            "shipping",
            AccordionTrigger::new(Label::new(msg_shipping_policy()).description(msg_shipping_description())),
            AccordionContent::text(msg_shipping_body()),
        ),
        AccordionItem::new(
            "quality",
            AccordionTrigger::new(msg_quality_guarantee()),
            AccordionContent::text(msg_quality_body()),
        ),
    ])
    .reordering(true)
    .drag_handle_label(msg_move_section())
    .spawn(cx);
```

The trigger title names the button, its expanded panel and the drag preview.
The description supplies a second line and accessible help. Use
`.aria_label()` on a custom trigger to name it and its panel. A preview with
no visible title uses that name. Item IDs stay private. The optional
`.drag_handle_label()` supplies both the grip name and the tooltip.

In RTL, the grip and leading icon move to the right. The default closed
chevron points left. Explicit `.disclosure_icons()` overrides stay as supplied.
Left and Right mirror, including their Ctrl or Command shortcuts. Up, Down,
Home, End and drop positions follow the vertical order in both languages.

Existing string titles and custom element builders still work. Localized
items retain UI-thread resolvers, so construct them on the UI thread.
Custom templates can use `trigger.resolve_label(cx)`, `content.render(window, cx)`
and the render model’s disclosure icons. No LSS or serialized data changes
are required.

## Tabs

```rust
Tabs::new("settings")
    .aria_label(msg_tab_list())
    .items([
        TabsItem::new("typography").label(msg_tab_typography()).leading_icon(type_icon),
        TabsItem::new("spacing").label(msg_tab_spacing()),
        TabsItem::new("display").label(msg_tab_display()),
    ])
    .active("typography")
    .reordering(true)
    .spawn(cx);
```

Tabs display one title. A label description supplies accessible help. Use
`.aria_label()` on an icon-only tab. Omitting the title keeps the ID private.
The active panel takes its accessible name from its tab. Event titles and drag
previews resolve in the current language. Use IDs for selection and reordering.

In RTL the first tab is on the right and its leading icon is on the right of
the title. Left and Right move visually. Home, End and drop proposal keys
follow data order. Custom content transitions retain logical Forward and
Backward directions.

The SDK, Radix and Shadcn builders accept literals or localized labels in
`.tab()` and `.tab_with()`. For custom templates, `TabsRenderItem::label`
already contains the resolved title. When creating render items directly,
supply `aria_label` and `description` or set both to `None`. For raw items,
use `resolve_label(cx)` for localized content. `label_text()` only returns
literal titles. Items with message resolvers live on the UI thread.
No serialization or LSS changes are required.

## Dialog

```rust
OverlayWindowBuilder::new("shipping")
    .aria_label(msg_dialog_heading())
    .aria_description(msg_dialog_body())
    .position(OverlayWindowPosition::Start)
    .content(|_, _, cx| shipping_preferences(cx))
    .spawn(cx);
```

The app renders the heading, body and actions. Resolve their messages in the
content callback. The SDK resolves both optional accessibility messages on
each render and never uses the window ID as a name. Call `set_template` to
rebind the shell without replacing the dialog or its controls.

`Start` and `End` follow the active reading direction. `Left`, `Right`, the
corners and dragged coordinates stay physical. An open dialog repositions
using its measured size when translated text wraps. Existing exhaustive
matches on `OverlayWindowPosition` need arms for the two new variants.
`OverlayWindowModel` now retains UI-thread-only `UiText` resolvers. Keep the
model on the UI thread and resolve messages inside the content callback.
No serialization or LSS changes are required.

Modal dialogs keep Tab and Shift-Tab inside. Modeless dialogs let focus move
back to the page. Closing returns focus to the opener unless focus has already
moved outside the dialog.

## Scrollbar, ScrollContainer and PopupScrollSurface

```rust
let timeline = Scrollbar::new("timeline")
    .horizontal()
    .aria_label(msg_timeline())
    .viewport(0., 1000., 200., 400.)
    .spawn(cx);

let files = ScrollContainer::new("files", look.scrollbar_template(), cx)
    .scrollbar_side(ScrollbarSide::End)
    .placement(ScrollbarPlacement::Inset);
files.scrollbar().update(cx, |bar, cx| bar.set_aria_label(msg_files(), cx));
```

Offsets measure distance from reading start. A horizontal bar starts on the
right in RTL. Left and Right move its thumb physically. Vertical bars always
start at the top and use Up and Down. Home and End select the exact limits.
Changing direction keeps the value and ends a horizontal drag.

Both scroll surfaces default to `ScrollbarSide::End`. Use `Start` for the
other reading edge or `Left` and `Right` for a fixed edge. An inset gutter
moves with the bar. Overlay bars reserve no space. Both surfaces expose
`scrollbar()` to name the bar. The SDK supplies its role, orientation,
numeric range and actions. The name is optional and resolves on each render.

Continue forwarding `ValueChanged` to the host's `set_vertical_offset`, and
call `sync_scrollbar` or the popup's `sync` during render. Viewport offsets
retain fractional pixels. The step sets the keyboard and accessibility
increment. Explicit ranges still snap to steps and allow the exact endpoint.

Existing builder signatures and serialization are unchanged. Custom templates
receive the physical thumb position in `ScrollbarRenderModel::percentage`.
The SDK handles mirroring and input across looks. No LSS changes are needed.

## Resizable Panels

```rust
let tools = ResizablePanelSpec::new_render_with(|cx| tools_view(cx))
    .aria_label(msg_tools())
    .min(px(80.));

ResizablePanels::horizontal("workspace")
    .double_click_collapse(Some(ResizeCollapseBehavior::new(
        ResizeCollapseMode::ToMinSize,
        ResizeCollapseDirection::Start,
    )))
    .panel(tools)
    .panel(ResizablePanelSpec::new_render(editor))
    .spawn(cx);
```

Use `new_render_with` for content that needs the current language. Existing
`new_render` callbacks still work. A divider takes its accessible name and
size from the pane it collapses, or the first pane in the pair by default.
Supply `.aria_label(...)` on that pane. Its range respects both panes' limits.

Horizontal strips follow reading direction. Vertical strips stay top to bottom.
For fixed window chrome, use `.layout_direction(LayoutDirection::LeftToRight)`
to keep the first pane on the left. Panel IDs, indices and size events always
follow declaration order. Changing sides ends a drag at the last applied size.

Arrows move the divider physically. Shift increases the step. Home and End
choose the controlled pane's minimum and maximum. When double-click collapse
is enabled, Enter or Space also collapses and restores the same pane, even
across a language change. Programmatic `PanelHideMode::ToMinSize` keeps the
divider usable. `PanelHideMode::Completely` requires the app to show the pane.

Exhaustive matches on `ResizeCollapseDirection` need `Start` and `End`.
`Left` and `Right` remain physical. Custom render model literals need
`reversed` and `handles`. The SDK handles direction, input and accessibility
across looks. No LSS or serialization changes are required.

## DockPanel and DockSplitter

```rust
let divider = DockSplitter::for_pane("library-divider", DockSide::Start, px(140.), px(80.)..=px(260.))
    .aria_label(msg_dock_library())
    .spawn(cx);

DockPanel::new().start(library).start(divider).fill(playground)
```

Use the same edge for the pane and its divider. `start` and `end` follow the
language in both the builder and `dock_panel!`. The four physical edges stay
fixed. Changing languages preserves docking order, focus and pane sizes.
A drag ends if the pane switches sides.

The app owns the size. Save it on `ResizeStarted`. On `Resized`, add
`DockSide::Start.resize_delta(total_delta, cx)` to the saved width, clamp
the result to the pane limits and call `set_pane_size` on the divider.
This keeps the accessible value current without emitting another resize.

Arrow keys move the divider along its axis. Shift uses a larger step.
`for_pane` derives the orientation, enables Home and End for the size limits
and exposes the range and resize actions to assistive technology.
`DockSplitter::new` still works for standalone dividers with no known range.

Exhaustive matches on `DockSide` need `Start` and `End`. Custom render model
literals need `aria_label`, `pane` and `keyboard_step`, and handler literals
need `set_value`. No LSS or serialization changes are required.

## Split View

```rust
SplitView::new("workspace")
    .separator_aria_label(msg_split_view_separator())
    .sidebar_with(|cx| projects(cx))
    .content_with(|cx| preview(cx))
    .spawn(cx);
```

The sidebar defaults to `SplitViewPosition::Start`. Use `.sidebar_position(...)`
to choose `End` or pin the sidebar to `Left` or `Right`. Call
`set_sidebar_position` to change it on a live view. Both pane callbacks and
the optional accessible name resolve on each render. Changing languages
keeps the preferred width, collapse state and separator focus. A drag ends
if the sidebar switches sides.

Use `.preview_mode(SplitViewPreviewMode::Overlay)` for temporary previews over
the workspace or `Resize` to move its edge. Forward the titlebar button's hover
changes to `set_preview_trigger_hovered(hovered, cx)` and activation to
`toggle_collapsed(cx)`. Optionally enable the closed edge with
`.edge_trigger(SplitViewEdgeTrigger::Both)` for dwell and click, or select
`Hover` or `Click` alone. Explicit `preview(cx)` and `dismiss_preview(cx)`
skip the hover delays. A preview keeps `collapsed()` true until pinned.

For preview-enabled hosts, [split_view.lss](../crates/sdk/src/controls/layout/split_view/split_view.lss)
provides `expand`, `collapse`, `preview_enter` and `preview_exit` transitions.
The `preview_delay`, `edge_delay` and `dismiss_delay` numbers are milliseconds.
Override them or `edge_width` in the look, app stylesheet or corresponding
builder methods. An explicit `.motion` edit to `extent` applies one transition
to all four actions. Hosts without previews keep their shared extent timing.

Focus the divider and use Left and Right to move it physically. Home and End
choose the smallest and largest available widths. Enter or Space toggles
collapse, including on a fixed-width pane. The splitter exposes its expanded
state and, when resizable, its width and limits to assistive technology.

The SDK owns placement and interaction across looks. Existing `sidebar`,
`content`, `render_pane` and `set_panes` calls still work. To keep the old
left placement in RTL, set `SplitViewPosition::Left`. Custom templates can
read `sidebar_on_right`, `sidebar_min_width`, `sidebar_max_width`,
`separator_focus` and `separator_aria_label` on `SplitViewRenderModel`. Supply
those fields in struct literals. In `SplitViewTemplateHandlers`, report the
space remaining after the separator through `available_width` and send
keyboard and accessibility width requests through `separator_resize`.
No serialization or LSS changes are required.

## Slide Panel

```rust
let mut state = SlidePanelState::new(
    SlidePanelTopAnchor::WindowEdge,
    SlidePanelSizeConfig::new(0., 280., 720.),
)
.aria_label(msg_slide_panel_heading())
.aria_description(msg_slide_panel_body())
.resize_handle(msg_slide_panel_resize(), cx, |host: &mut Host| &mut host.state);

state.open(SlidePanelEdge::End, opener);
```

Keep the state on the owning view. Resolve the visible content each render.
The SDK resolves the accessible names, description and logical edge each
render too. `Start` and `End` mirror with the language. The four physical
edges stay fixed. Insets support either side. Use `set_geometry` to rebind
the look while preserving a user resize.

The optional `resize_handle` registers a named splitter with the owner's
focus cycle. Arrows move the divider physically. Home and End choose the
minimum and maximum size. A zero initial size uses the stylesheet. Pass the
same viewport to layout and to `begin_resize(pointer, viewport, cx)` and
`update_resize(pointer, viewport, cx)`. A drag ends if the drawer swaps sides.

Update exhaustive edge matches and replace `SlidePanelEdge::label` and
`description` with app messages. Pass `cx` last to the SDK and Radix overlay,
surface and inset renderers and to the SDK inner handle renderer. The inset
also takes its viewport after the state. No serialization or LSS changes
are required.

## Popover

```rust
PopoverButton::<()>::new("delivery")
    .aria_label(msg_popover_trigger())
    .panel_aria_label(msg_popover_heading())
    .trigger(|model, cx| delivery_trigger(model.open, cx))
    .content(|_, _, cx| delivery_options(cx))
    .spawn(cx);
```

The app draws the trigger and content. Resolve their messages inside the
callbacks so an open panel can resize as the language changes. Both accessible
names accept messages or literals. The panel uses the explicit trigger name
when its own name is omitted. Neither name falls back to the control ID.

`Smart`, `BelowStart` and `AboveStart` align left in LTR and right in RTL.
`BelowCenter` stays centered. Enter and Space activate a managed trigger.
Escape dismisses by default and returns focus to the opener. With
`TriggerOpenOn::Never`, the app owns trigger accessibility and activation.

## Popup Menu

```rust
PopupMenuBuilder::new("page-actions")
    .label(msg_display_options())
    .items([
        MenuItem::new("export")
            .label(Label::new(msg_export()).description(msg_export_description()))
            .submenu([
                MenuItem::new("pdf").label(msg_export_pdf()),
                MenuItem::new("png").label(msg_export_png()),
            ]),
        MenuItem::separator("divider"),
        MenuItem::new("copy").label(msg_copy_styling()),
    ])
    .spawn(cx)
```

The trigger takes a title. Menu rows can also show a description. Changing
language updates the open menu and submenu in place. Selecting a leaf emits
its stable ID and the displayed title. The description stays in the menu.

The trigger and menu use the visible title as their accessible name. Supply
`.aria_label(msg_display_options())` for an icon-only trigger or a custom
face. Each submenu takes its name from the parent row. Use stable, unique
IDs within each pane so delayed actions still identify the intended command.

Keyboard navigation scrolls the active row into view in each pane. With
Escape dismissal enabled, Escape closes the submenu first and returns to
its parent. A second Escape dismisses the menu.

Custom templates wrapping the default template should forward
`PopupMenuTemplateHandlers::menu_interaction`. Static previews constructing
the handlers directly can set `menu_interaction: None`. No LSS changes are needed.

| Reading direction | Preferred submenu side | Open | Close |
| --- | --- | --- | --- |
| LTR | Right | Right arrow | Left arrow |
| RTL | Left | Left arrow | Right arrow |

The submenu can flip to fit the window. Keyboard navigation still follows the
reading direction. The explicit `PopupMenuPlacement::RightEnd` placement
keeps the main menu on the physical right.

The default LSS positions are independent of keyboard navigation.

```lss
popup_menu {
  chevron_position: inline_position = { ltr: right, rtl: left }
}
floating_menu {
  item_icon_position: inline_position = { ltr: left, rtl: right }
  submenu_arrow_position: inline_position = { ltr: right, rtl: left }
}
```

Use `left` or `right` instead of a map to fix a side. The arrow stays
outermost when the arrow and item icon share a side.

PopupMenu, ContextMenu and SplitButton resolve menu items for their templates.
Custom rows read `label_text()` and `description_text()`. Build menu items on
the UI thread because localized messages can capture UI state.

## Floating Menu

When hosting the renderer directly, resolve the items and style on every
render, before measuring the menu. Use the same items for selection events.

```rust
MenuItem::resolve_labels(&mut items, cx);
let style = StyleBinding::new("floating_menu", source)
    .reading_direction(ReadingDirection::of(cx));
```

Keep `FloatingMenuState` and two GPUI `ScrollHandle`s on the host.
Build `MenuInteraction` each render so the accessible menu name follows the
language. Pass the parent ID to `set_submenu_expanded` and request a reveal
after keyboard or accessibility navigation. Normal pointer movement and
manual scrolling should leave the scroll position alone.

```rust
let owner = cx.weak_entity();
let interaction = MenuInteraction::new(
    msg_save_page_menu(),
    &self.root_scroll,
    &self.submenu_scroll,
    move |id, expand, window, cx| {
        let _ = owner.update(cx, |panel, cx| {
            if panel.state.set_submenu_expanded(&panel.items, id, expand) {
                panel.focus.focus(window, cx);
                panel.reveal_active = true;
                cx.notify();
            }
        });
    },
    cx,
).reveal_active(std::mem::take(&mut self.reveal_active));

ThemedFloatingMenuTemplate::new()
    .render_interactive_panes(
        &model, handlers, outside, Some(&interaction), window.viewport_size().height,
    )
    .track_focus(&self.focus)
    .key_context(ControlKeyProfile::Menu.menu_context(cx))
```

Use `item_click_targets` to build the click handlers in render order.
Each handler captures the parent ID, if any, and the command ID. Look up
the current command with `leaf_by_id` on both pointer and accessible clicks.
Accessible clicks arrive as keyboard events. IDs must be unique within each
pane. A child can only be activated or hovered while its parent is open.

The host controls dismissal. In app-lab, Escape closes the submenu and
returns to its parent. The main panel stays visible after selection.
Existing previews can continue using `render_panes` with no API or LSS changes.

## Split Button

```rust
SplitButton::new("save")
    .label(msg_save_page())
    .menu_aria_label(msg_save_page_menu())
    .aria_description(msg_save_page_instructions())
    .primary_disabled_description(msg_save_page_unavailable())
    .items([MenuItem::new("export").label(msg_export())])
    .spawn(cx)
```

The primary title names the group and both buttons by default. Use
`.aria_label(msg_save_page())` for an icon-only or custom primary face.
The group and menu inherit that name. Supply `.menu_aria_label(...)` for
a distinct menu name. Clear the primary override with
`set_aria_label(None, cx)` to follow the visible title again.

The primary button exposes activation. The menu button exposes click
and either expand or collapse. Disabling the primary button leaves the
menu available. Disabling the control removes both sets of actions.
Invalid state applies to the group and both buttons.

The group description applies
when both buttons are enabled. When only the primary action is disabled,
its own description can explain how to open the menu. The SDK supplies
the roles, keyboard shortcuts and expanded state. Help text is optional.

`popup_menu.chevron_position` places the entire menu button. The divider
stays between the buttons. The primary action’s end icon follows reading
direction even when the menu button is fixed to a physical side.

## Context Menu

`ContextMenuBuilder::label` and `ContextMenu::set_label` take a literal or
localized target title. The default target aligns the title to the start of
the line. A custom `target_content` controls its own layout. Menu items use
the same labels, descriptions and LSS settings as Popup Menu.

The target and menu use the localized title as their accessible name.
Use `.aria_label(msg_page_actions())` for a custom target. Clear an override
with `set_aria_label(None, cx)`. The accessibility action `ShowContextMenu`
opens the menu at the keyboard anchor and highlights the first enabled row.
Hovering a submenu row moves the keyboard cursor to it. Keyboard navigation
keeps that row visible. With Escape dismissal enabled, Escape closes the
submenu first, then the main menu. Use stable IDs within each pane.

Custom templates should forward `menu_interaction` and `submenu_hovers` from
`ContextMenuTemplateHandlers`. Static previews constructing handlers directly
can use `None` and `Vec::new()`, respectively.

| Open with | LTR | RTL |
| --- | --- | --- |
| Right-click | Extend right from the pointer | Extend left from the pointer |
| Shift+F10 or Menu | Align to the target’s bottom left | Align to the target’s bottom right |

Changing language while the menu is open keeps the original click point or
follows the target’s new start edge. The menu can move to fit the window.

## Selector

```rust
Selector::new("image-quality")
    .aria_label(msg_image_quality())
    .placeholder(msg_select_quality())
    .items([
        SelectorItem::new("high")
            .label(Label::new(msg_quality()).description(msg_quality_description())),
        SelectorItem::new("standard").label(msg_standard()),
    ])
    .selected_id("high")
    .spawn(cx)
```

The SDK, Radix and Shadcn builders accept `.aria_label()` and `.placeholder()`.
The accessible name stays with the control. The placeholder is a hint until
selection, and the committed title becomes the value. Existing `.label()`
calls still set the placeholder. Use `set_aria_label(None, cx)` to clear the
name. These additions require no migration or serialization changes.

The default popup exposes a listbox with named options, their descriptions,
positions, selection and disabled state. Moving the highlight leaves the
trigger value unchanged. Custom row content uses the item's resolved label
for accessibility. A fully custom panel supplies its own option semantics.

The default trigger shows the selected title. Popup rows also show the
optional description. Changing locale refreshes both while preserving the
selection. The event label captures the title in the locale at selection time.
LSS controls the two sides independently through `selector.chevron_position`
and `floating_menu.checkmark_position`. Both default to `{ ltr: right, rtl: left }`.

Existing string labels still work. In custom templates, use
`SelectorItemLike::resolve_label(cx)` on the item for the current title and
description. `SelectorItem::label_text()` returns only literal titles.
Build selector items on the UI thread because their messages may retain
UI-thread data.

## Selection Panel

```rust
selection_panel::new("image-quality")
    .aria_label(msg_image_quality())
    .items([
        SelectionPanelItem::new("high")
            .label(Label::new(msg_quality()).description(msg_quality_description())),
        SelectionPanelItem::new("automatic").label(msg_automatic()),
    ])
    .selected_source_index(Some(0))
    .spawn(cx)
```

The listbox takes its accessible name from `.aria_label()`. Each option uses
the resolved title and description. The active option follows keyboard
navigation. Enter or Space commits the selection.

Give each item a unique, stable ID. Replacing the items preserves selection
and highlight by ID. Filtering out the selected item keeps the selection.
Filtering out the active item clears the highlight. Closing the panel
removes it from the tab order and accessibility tree until it reopens.

The panel inherits `item_icon_position` and `checkmark_position` from
`floating_menu`. Each accepts a direction map or a fixed side. When both
share a side, the checkmark sits at the outer edge.

The scrollable panel measures the first page of rows and allows enough
height for the tallest row. A custom panel template should return one
direct child per visible item for measured scrolling.

Plain strings and custom items implementing `label()` still work. Custom
templates can call `item.resolve_label(cx)` through `SelectionPanelItemLike`.
The literal accessors only return text supplied directly. Build the items
on the UI thread because localized messages can capture UI state.

## Vertical ListBox

Keep the item key stable across language changes. The host supplies a
`Label` for each mounted item and chooses how to draw it.

```rust
let list = ListBoxControl::new_with_labels(
    state, Self::on_input, item_id, |item| item.label.clone(), cx,
).virtualization(ListBoxVirtualization::Measured { estimated_height: 48., overscan: 1 });

// In the host's render method
let flow = ListBoxFlow::VerticalContent { viewport_height: 160., gap: 2. };
ListBoxBuilder::from_control("quality", &mut self.list, flow.layout((0., 0.)),
    |row, item, _| row.children(item.label.as_ref().map(|label| style.label(label))),
)
.flow(flow, (0., 0.))
.aria_label(msg_select_quality())
.build(&template, window, cx)
```

Here `style` is the template's `StyledListBox`. Its label layout follows
reading direction and uses the LSS `description` part. Custom templates can
read the resolved title and description directly. The title names the option
and drag preview. Supporting text becomes the accessible description.
Set the list's own accessible name explicitly. An omitted name stays unset.

The host observes locale changes and calls `list.invalidate_measurements(None, cx)`.
Width and snapshot changes invalidate measurements automatically. Reflow keeps
a fully visible active row in view and respects scrolling away from it.

Existing `ListBoxControl::new` callbacks returning plain text still work.
Adapters using `ListBoxRenderParts::item_label` now receive a borrowed callback
returning `Label`. The shared builder applies accessible names. Direct render
model literals need the new optional row label or the optional resolved list
name. The raw state iterator leaves the row label unset.

## Horizontal ListBox

Use the same keyed items, localized labels and accessible list name as the
vertical list. Give cards a fixed size and choose how many extra cards to mount
on either side of the viewport.

```rust
let flow = ListBoxFlow::Horizontal { item_width: 156., item_height: 92., gap: 6. };
ListBoxBuilder::from_control("quality", &mut self.list, flow.layout((0., 0.)),
    |row, item, _| row.children(item.label.as_ref().map(|label| style.label(label))))
    .flow(flow, (0., 0.))
    .virtualization(ListBoxVirtualization::Uniform { overscan: 1 })
    .aria_label(msg_select_quality())
    .build(&template, window, cx)
```

The first card starts on the left in LTR and the right in RTL. Left and Right
move to the card on that side. Home, End, ranges and accessible positions
follow the same item order in both languages. Horizontal gestures and dragging
near an edge scroll toward that physical edge.

In RTL the right half of a card accepts a drop before it. The left half accepts
a drop after it. The host always receives a logical insertion key from
`proposal.before()`, with `None` for the end of the list.

## Tree View

Use `display_label` when the text a person sees differs from the source text
used to filter or sort siblings. The callback receives the stable ID and a
reference to the node data. Plain trees continue to show `TreeNode::label`.

```rust
TreeViewBuilder::new("files")
    .items(nodes)
    .sort(|a, b| a.label.cmp(&b.label))
    .display_label(|_, file| {
        Label::new(file.name.clone()).description(file.kind.message())
    })
    .aria_label(msg_tree_files())
    .drag_drop(TreeViewDragDrop::new(scope, drop_nodes)
        .drag_selected(true)
        .group_label(msg_tree_moving))
    .spawn(cx)
```

The example keeps filenames literal and localizes file types. The title can
also be a message. The default template measures wrapped descriptions using
the LSS `description` part and `description_gap`. On locale or content changes,
call `tree.invalidate_measurements(cx)` to refresh cached heights. Installing
a new template already does this.

The title names the tree item and its single-node drag preview. Supporting
text is the accessible description. A group preview counts the moving roots
once, including each selected descendant through its moving ancestor. Without
`group_label` the preview shows just the number.

In RTL, Left expands or enters a branch and Right collapses or returns to a
parent. Named `ExpandNode` and `CollapseNode` actions keep their meaning.
Indentation, the default disclosure arrow, the scrollbar and drop targets
mirror together. Explicit disclosure icons are preserved. Before and After
retain their vertical order.

Custom rows can keep using `FlatTreeNode::label` for the resolved title or read
`display_label` for the full label. Direct struct literals must supply the new
`FlatTreeNode::display_label` and `TreeViewPalette` description fields. The
source node and stored data formats are unchanged.

## Pager

The application supplies both the page message and the names of the
navigation buttons. Hide the text when the icons are sufficient visually.

```rust
pager::new("results")
    .page_count(12)
    .aria_label(msg_pager_navigation())
    .page_indicator(msg_pager_position)
    .navigation(|nav| nav
        .first(msg_pager_first())
        .previous(msg_pager_previous())
        .next(msg_pager_next())
        .last(msg_pager_last())
        .show_labels(false))
    .page_size(|size| size.label(msg_pager_size()).options([10, 25, 50]).value(25))
    .spawn(cx)
```

```ftl
pager-position = Page { $current } of { $total }
```

To migrate a Pager builder, move the four direction labels into
`navigation` and drop the `_label` suffix. Move `show_first_last` and
`numeric_slot_count` there too, and rename `show_navigation_labels` to
`show_labels`. Replace `.page_size(25)` with `.page_size(|size| size.value(25))`.
Move `dismiss` and the remaining `page_size_*` setters into that closure,
dropping the prefix. Repeated calls update only the specified settings.
Runtime getters, setters and `PagerTemplateParameters` stay unchanged.

The indicator receives one-based display numbers. Page numbers and ellipsis
buttons use the same message for their accessible target, falling back to the
target number. Omitting the indicator hides it in Minimal and Edge. The
standalone size picker appears when both a label and options are present.
The application owns the page count when page size changes. In the open
size picker, the list identifies its active option and announces its value
without changing the committed size until the user selects it.

With the `sdk` and `format-numbers` features enabled on `xgpui-luma-l10n`,
`install` connects the current locale to the SDK's `IntegerFormatter`.
Numeric buttons, page sizes and fallback page names follow the locale's
numbering system, including `ar-u-nu-arab` and `ar-u-nu-latn`. Without a
provider the SDK uses plain decimal digits. Paging Table uses the same pager.

The app still receives integers in page and selection callbacks. For a
message with display-only arguments, format them when resolving the text.
Keep numeric arguments used for plural rules separate.

```rust
use xgpui_luma::infra::label::{IntegerFormatter, UiText};
use xgpui_luma_l10n::L10nExt;

fn page_position(page: usize, total: usize) -> UiText {
    UiText::localized(move |cx| {
        cx.tr_message(msg_pager_position(
            IntegerFormatter::format(page, cx).as_ref(),
            IntegerFormatter::format(total, cx).as_ref(),
        ))
    })
}
```

Pass this function to `.page_indicator(page_position)`.

RTL mirrors the layout and default horizontal icons. Explicit icon sets stay
as supplied. Left and Right follow the visual direction. Home, End, Page Up
and Page Down keep their logical actions. With the pager focused, Down opens
the picker. Arrow keys browse, Enter accepts and Escape cancels.

Literal builder calls and `page_indicator_formatter` still work. Template
authors resolve labels with the app context, for example
`model.page_indicator(cx)`. It returns an optional string. Direct
`PagerRenderModel` literals now need `page_size_active` and `focus_visible`.
Build `PagerTemplateParameters` on the UI thread with its builder methods.
Its retained labels and formatter result use `UiText`, and the formatter is
optional. Event indices and serialization are unchanged.

## Paging Table

Use the same localized rows and headers as Scrolling Table. Pass a Pager
configured as above. Paging Table supplies the page index, count and size
and keeps the Pager's style, template and accessible names.

```rust
PagingTableBuilder::new(
    files.paged(10),
    pager.page_size(|size| size.label(msg_pager_size()).options([10, 25, 50])),
)
.selection_summary(msg_table_selected)
.spawn(cx)
```

```ftl
table-selected = { $selected } of { $total } selected
```

Manual pages show the chosen number of rows. Add `.fill_height()` to fit
the page to the available height and hide the picker. The default row
template measures descriptions on the current page. Call
`list.invalidate_measurements(cx)` after changing external label content.
An explicit `.visible_rows(n)` takes precedence over automatic sizing.
Use `set_auto_page_size(false, cx)` to restore the last manual size and
choices. A visible active row stays on screen when the size changes.

The SDK no longer supplies English footer text. Existing builders compile.
Supply the size label to show the picker and opt into a summary to report
selected and total counts across all pages. Explicit Pager info text or a
custom info slot takes precedence. `set_selection_summary_visible(false, cx)`
hides a configured summary without clearing selection. Page indices and
events are unchanged.

## Scrolling Table

Keep row keys independent of the localized headers and cells. Use the same
function for a file's accessible row label, drag title and visible name.

```rust
fn file_label(file: &File) -> Label {
    Label::new(file.name.clone()).description(file.status.message())
}

let files = TableBuilder::new_typed("files")
    .items(rows)
    .aria_label(msg_table_files())
    .row_label(file_label)
    .group_label(msg_table_moving)
    .grid_view([
        TableColumn::fixed(msg_table_id(), 64.,
            default_numeric_column_template(|file: &File| file.id.to_string())),
        TableColumn::fill(msg_table_name(), default_text_column_template(file_label)),
    ])
    .column_resizing(true)
    .fill_height()
    .spawn(cx);
```

Enable reordering with `set_row_key` and `set_row_reordering` on the control.
Group previews default to the count. In RTL the first column moves to the
right. Resize handles and numeric alignment mirror with the columns. Selection,
accessible indices and drop targets keep their logical order.

The LSS `description` part and `description_gap` control supporting text.
Call `invalidate_measurements(cx)` when changing language or external content.
Standard scrolling rows measure near the viewport. Use `visible_row_height`
for a fixed height that fits all content. Custom row templates retain their
existing measurement policy.

Literal constructors still work. For a localized column, use
`resolve_header(cx)` to get the current title. `header()` returns only literal
text and is empty for a message. Explicit `TableLabelFn` callbacks now return
`Label` and can convert strings with `.into()`. Build `TableColumn` and
`TableLabel` on the UI thread. The SDK owns these semantics across looks,
with no change to serialized row data.

## SearchSelector

```rust
SearchSelectorBuilder::from_selector_items("quality", [
    SelectorItem::new("high")
        .label(Label::new(msg_quality()).description(msg_quality_description())),
    SelectorItem::new("standard").label(msg_standard()),
])
.aria_label(msg_image_quality())
.placeholder(msg_select_quality())
.search_aria_label(msg_search_quality())
.search_placeholder(msg_search_quality_hint())
.no_matches_text(msg_no_matches())
.spawn(cx)
```

Use `.aria_label()` for the trigger and `.search_aria_label()` for the popup
input. Each name resolves independently of the hints, query and committed
title. The SDK and both looks accept these optional messages. Existing
calls work unchanged. There are no serialization or LSS changes.

Enter, Space or Down opens the selector and focuses the filter. Space
then edits the query. Home, End and paging skip disabled results. The
list announces the highlighted option separately from the selection,
and the localized empty message is a status. Escape returns focus to
the trigger without committing a result.

The trigger shows the selected title. The popup searches the translated title
and can show a description below it. A locale change while searching refreshes
the results and keeps the query, focus and committed ID. Zero matches leaves the
field open for editing. Clearing the query restores all rows. Neither action
emits a selection or clears the committed value.

Use `set_selector_items` to replace localized choices. The existing
`SearchSelectorBuilder::new` and `set_items` accept plain `SelectionItem` values.
Custom row templates receive the current title in `item.label` and optional
supporting text in `item.description`. The filter and callbacks use only the title.

The trigger reads `selector.search_icon_position`. The popup reads
`floating_menu.checkmark_position`. Each accepts a fixed side or the same
directional mappings as Selector. The popup keeps its empty field hint visible
on focus by overriding `textfield.focused_placeholder_opacity` to 1.

## ComboBox

```rust
ComboBoxBuilder::from_selector_items("quality", [
    SelectorItem::new("high")
        .label(Label::new(msg_quality()).description(msg_quality_description()))
        .selected(true),
    SelectorItem::new("standard").label(msg_standard()),
])
.input(|input| input.aria_label(msg_image_quality()).placeholder(msg_select_quality()))
.clear_button(|button| button.aria_label(msg_clear_selection()))
.popup_list(|list| list.no_matches_text(msg_no_matches()))
.spawn(cx)
```

The editable field owns focus and the expand and collapse actions. Its
accessible name stays independent of the typed text and the placeholder.
Replace `.clear_aria_label(name)` with `.clear_button(|button| button.aria_label(name))`.
Omitting the name preserves the button role and the enabled clear action.
The popup reports the highlighted option separately from the committed
selection and announces the localized empty state.

Down opens the list. While open, Home, End, Page Up and Page Down skip
disabled results. Escape dismisses the list and preserves the query. When
closed, these navigation keys leave the popup closed for text editing.

In the SDK and both looks, move the field name, placeholder, typing policy,
`clean_on_escape` and `show_down_arrow` into `input`. Move `show_clear_button`
to `clear_button` as `visible`. Move `no_matches_text`, row limits, scrolling
and wheel policies into `popup_list`. Serialized styles stay unchanged.
Custom templates can apply
`(handlers.clear_button_accessibility)(button)` to the clear button.
Code constructing `ComboBoxTemplateHandlers` directly can use
`..Default::default()` for the new handler.

The field displays the selected title. Only the popup shows descriptions.
Changing language translates the selected title. During editing, the field
keeps the typed query and filters the new titles, even if the query exactly
matched a previous title. Zero matches keeps the popup open.

On blur, an exact match commits, an empty query clears the selection, and
an unmatched query restores the previous selection in the current language.
Use `selected_id()` to read the committed ID. Replacing choices with
`set_selector_items` keeps that ID if present and preserves any active query.
`ComboBoxBuilder::new` still accepts plain `SelectionItem` values.

Set `combobox.arrow_position`, `combobox.clear_button_position` and
`floating_menu.checkmark_position` independently. Each accepts `left`,
`right` or a direction map such as `{ ltr: right, rtl: left }`. When both
buttons share a side, the arrow sits closest to the edge.

## Autocomplete

```rust
AutocompleteBuilder::from_selector_items("quality", [
    SelectorItem::new("high")
        .label(Label::new(msg_quality()).description(msg_quality_description())),
    SelectorItem::new("standard").label(msg_standard()),
])
.aria_label(msg_search_quality())
.clear_aria_label(msg_clear_selection())
.placeholder(msg_search_quality_hint())
.no_matches_text(msg_no_matches())
.spawn(cx)
```

The field and clear button accept optional localized names in the SDK and
both looks. The editable field exposes expand and collapse actions. The list
announces the highlighted suggestion separately from the accepted ID and
reports the empty message as a status. Activation uses the suggestion ID
even if the results change order. Removed, filtered or disabled suggestions
cannot be accepted by a delayed click.

Escape dismisses suggestions. Down reopens results for the current query.
An empty field stays closed. With the popup open, Home, End, Page Up and
Page Down skip disabled suggestions. With it closed, Home and End move
the caret.

Existing builder calls and serialized styles are unchanged. Custom templates
can apply `(handlers.clear_button_accessibility)(button)` to their clear
button. Code constructing `AutocompleteTemplateHandlers` directly can use
`..Default::default()` for the new handler.

Typing filters the translated titles. Descriptions appear only in the popup.
Click a suggestion or press Enter to accept it. Leaving the field closes the
popup and preserves the exact text, even when a suggestion is highlighted.
Applications that relied on automatic selection on blur should handle free
text through `QueryChanged`.

Changing language translates the accepted title by ID. Editing clears
`selected_id()` and subsequent language changes preserve the query.
Use `set_selector_items` to replace suggestions. The plain
`AutocompleteBuilder::new` constructor still accepts `SelectionItem` values.
Custom suggestion templates can read `label_text()` and `description_text()`
on each resolved row.

Without `no_matches_text`, an unmatched query closes the popup. The default
popup minimum is one row. Set the stylesheet minimum to seven to retain the
previous height. Use `autocomplete.clear_button_position` to choose a fixed
side or a direction map. The default is `{ ltr: right, rtl: left }`.

## Identity and events

Use a unique, stable item ID for application state and commands. Labels can
repeat, change, or be empty. A filtered row's visible position can change on
each keystroke. Autocomplete now exposes the source ID to its items template,
so a template can use the same key that selection events report.

| Control | Event | Meaning |
| --- | --- | --- |
| PopupMenu, ContextMenu, SplitButton | `Select` | An enabled leaf was activated. Submenu parents and separators do not select. |
| Selector | `SelectionChanged` | The user chose a different item. Replacing items or changing the placeholder does not emit a selection. |
| ComboBox, Autocomplete, SearchSelector | `Select`, `Complete` | The chosen item's ID and plain label are captured together. `QueryChanged` reports user input separately. |
| SelectionPanel | `Activate` | The item ID identifies the action. Source and visible indices locate the row at activation. |

Where the event carries `label`, it is a snapshot of the item's plain text.
Use `item_id` to look up current text later. A custom template can draw richer
content without changing what callbacks receive.

## Migrating callers

- Existing Split Button title strings still work. Applications supply any
  spoken instructions that used to be built into the template. Direct
  `PopupMenuRenderModel` and `SplitButtonRenderModel` literals need
  `split_accessibility: Default::default()` or explicit resolved text.
  Existing `SplitButtonAccessibility` literals can use `primary_label: None`.
  Custom templates constructing `SplitFaceHandlers` must supply
  `activate_primary` and `set_menu_expanded`. Forward the supplied handlers
  when wrapping a template. Static previews can keep `split_faces: None`.
- Supply `.label(...)` on menu triggers, context targets and built-in rows that
  need text. Custom `SelectorItemLike` and `SelectionPanelItemLike` implementations
  should implement `label()` when they need a plain label. Omitted labels are
  empty. An icon-only or custom face may still need an explicit accessible name.
- Use `SelectorBuilder::placeholder` and `Selector::set_placeholder` for the
  unselected trigger. The existing `label` and `set_label` methods remain aliases.
  Selecting an item whose label is empty still counts as a selection.
- Set `placeholder` explicitly on ComboBox, Autocomplete and SearchSelector to
  retain a prompt. SearchSelector's `search_placeholder` belongs to the popup
  input. Both hints and `no_matches_text` default to empty. Supply the app's
  own empty-results message to replace the previous English default.
- `ThemedSelectorTemplate::with_selected_item_template` customizes the selected
  trigger independently. Without an override, the trigger continues to reuse
  the popup row template. Neither template runs for the placeholder.

The SDK owns these semantics across looks. `SelectionItem::new` and its import
paths are unchanged. Add `description: None` to existing struct literals or use
the constructor. Exhaustive patterns must include the new field or use `..`.
Build SearchSelector, ComboBox and Autocomplete on the UI thread because they can retain localized messages.
`label_text()` provides the same plain text to filtering, templates and events.
The changes preserve callback signatures and introduce no serialized data changes.

## Deferred work

Review language-specific search matching. Keep language-specific rules out of look styles.
