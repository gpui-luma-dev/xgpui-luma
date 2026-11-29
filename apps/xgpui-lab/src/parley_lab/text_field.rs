//! A text field and text area edited through GPUI's paragraph API.
//!
//! Chrome and colors come from Luma's text field look (`TextFieldTheme`), as the
//! SDK `TextField` resolves them; text layout, hit testing, carets, selection and
//! visual movement come from the application's paragraph backend. The
//! control also supports the native paragraph fallback.
//!
//! Positions are byte offsets with an affinity, so carets sit on cluster
//! boundaries and keep their side at direction changes. Deletion removes whole
//! grapheme clusters. Left/Right move visually.
//!
//! One line (the default) scrolls sideways and Enter submits. With
//! [`ParleyTextField::with_rows`] it is a text area: Parley wraps lines at the
//! control width, Enter inserts a line break (stored and reported as `\n`),
//! Up/Down keep the caret's horizontal
//! position, Home/End go to the visual line's ends and the content scrolls
//! vertically.
use std::{cell::Cell, ops::Range, sync::Arc, time::Duration};

use anyhow::Result;
use gpui::{
    Div, Role, Stateful, AnyElement, App, Bounds, ClipboardItem, ContentMask, Context, ElementInputHandler,
    EntityInputHandler, EventEmitter, DispatchPhase, FocusHandle, Focusable, Font, FontId, FontRun, Hsla, KeyDownEvent,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParagraphPosition, ParagraphShapeOptions, Pixels,
    PlatformParagraphLayout, Point, Render, SharedString, ScrollEvent, Task, TextAffinity, TextDirection,
    UTF16Selection, VisualDirection, Window, canvas, div, fill, point, prelude::*, px, size,
};
use unicode_segmentation::UnicodeSegmentation;

use super::field_proto::{FieldLook, HasStatus, Status, Validity};
use xgpui_luma::{
    controls::{
        button::ControlIcon,
        text::DEFAULT_MAX_CLIPBOARD_PASTE_BYTES,
        textfield::{
            TextFieldRenderModel, TextFieldState, TextFieldTemplate, TextFieldTemplateHandlers, TextFieldTheme,
            Validator,
        },
    },
    style::lss::{Overrides, PartId, Prop, Resolved},
};

/// Keep this much room between the caret and the viewport edge when scrolling.
const REVEAL_PADDING: f32 = 24.0;
const CARET_BLINK: Duration = Duration::from_millis(500);
const CARET_PAUSE: Duration = Duration::from_millis(300);
/// Drag autoscroll interval and fastest speed in lines per tick, as the SDK text area.
const AUTOSCROLL_TICK: Duration = Duration::from_millis(33);
const AUTOSCROLL_MAX_LINES: f32 = 6.0;

/// Semantic events, named as the SDK's `TextFieldEvent` and `TextAreaEvent`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParleyTextFieldEvent {
    /// The text changed; line breaks are `\n`.
    Change {
        value: String,
    },
    /// Enter in a one-line field.
    Submit {
        value: String,
    },
    FocusChanged {
        focused: bool,
    },
    EnabledChanged {
        enabled: bool,
    },
}

/// Builder options with the SDK `TextFieldBuilder`'s meanings.
#[derive(Clone)]
pub(super) struct Options {
    pub prefix_icon: Option<ControlIcon>,
    pub tab_stop: bool,
    pub compact: bool,
    pub full_width: bool,
    pub clean_on_escape: bool,
    pub select_all_on_tab_focus: bool,
    pub propagate_home_end_to_parent: bool,
    pub max_clipboard_paste_bytes: Option<usize>,
    pub allow_tab_character: bool,
    /// Testing aid: the text and background swapped, for contrast.
    pub invert_colors: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            prefix_icon: None,
            tab_stop: true,
            compact: false,
            full_width: true,
            clean_on_escape: false,
            select_all_on_tab_focus: false,
            propagate_home_end_to_parent: false,
            max_clipboard_paste_bytes: Some(DEFAULT_MAX_CLIPBOARD_PASTE_BYTES),
            allow_tab_character: false,
            invert_colors: false,
        }
    }
}

/// Truncate pasted text to `max_bytes` UTF-8 bytes on a character boundary, as the SDK does.
fn cap_paste(text: &str, max_bytes: Option<usize>) -> &str {
    let Some(mut end) = max_bytes.filter(|max| *max < text.len()) else {
        return text;
    };
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// Text and selection before an edit, for undo and redo.
#[derive(Clone)]
struct Snapshot {
    value: String,
    anchor: ParagraphPosition,
    caret: ParagraphPosition,
}

/// Kinds of edit that join one undo step while they continue without the
/// caret moving: a run of typing, a run of deleting, or one IME composition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EditGroup {
    Typing,
    Deleting,
    Composing,
}

/// Undo steps kept; older steps are dropped.
const MAX_UNDO_STEPS: usize = 100;

/// Geometry of the last painted frame, for hit testing and IME bounds.
#[derive(Clone)]
struct Geometry {
    /// Visible text area inside the padding.
    viewport: Bounds<Pixels>,
    /// Window position of the layout's local origin (scroll applied).
    origin: Point<Pixels>,
    layout: Arc<dyn PlatformParagraphLayout>,
    /// Unit of drag autoscroll.
    line_height: Pixels,
}

pub struct ParleyTextField {
    id: SharedString,
    theme: Arc<dyn TextFieldTheme>,
    /// Draws a one-line field's chrome; a text area still draws its own.
    template: Arc<dyn TextFieldTemplate>,
    font: Font,
    /// Visible lines of a text area; `None` for a one-line field.
    rows: Option<usize>,
    /// Base direction of every line; `Auto` takes each line's first strong character.
    direction: TextDirection,
    /// The text system honors `direction` (any paragraph layout: the native
    /// fallback uses it for each line's start edge); set when laid out.
    honors_direction: bool,
    enabled: bool,
    options: Options,
    /// What validation says about the value (#482); the validator and `set_invalid` set `Invalid`.
    status: Status,
    /// Paints `status` and focus when set; `None` keeps the SDK's look (an invalid field shows no ring).
    field_look: Option<FieldLook>,
    validator: Option<Validator>,
    aria_label: Option<SharedString>,
    undo_stack: Vec<Snapshot>,
    redo_stack: Vec<Snapshot>,
    /// The edit group the last edit belongs to, while it can still grow.
    group: Option<EditGroup>,
    /// Source text; a text area stores line breaks as [`LINE_SEPARATOR`].
    value: String,
    /// Bumped on every text change; keys the one-line width cache.
    revision: u64,
    /// One-line content width for (revision, font, font size), measured once per
    /// text change rather than on every frame.
    measured: Cell<Option<(u64, FontId, Pixels, Pixels)>>,
    placeholder: SharedString,
    /// Horizontal caret position kept across Up/Down, in layout coordinates.
    preferred_x: Option<Pixels>,
    anchor: ParagraphPosition,
    caret: ParagraphPosition,
    marked: Option<Range<usize>>,
    focus: FocusHandle,
    focused: bool,
    hovered: bool,
    dragging: bool,
    /// Last pointer position of a drag, for autoscroll while it is held past an edge.
    drag_position: Option<Point<Pixels>>,
    autoscroll_epoch: usize,
    autoscroll_task: Task<()>,
    overrides: Overrides,
    scroll: Pixels,
    reveal_caret: bool,
    caret_visible: bool,
    caret_epoch: usize,
    caret_task: Task<()>,
    geometry: Option<Geometry>,
    layout_error: Option<String>,
}

impl EventEmitter<ParleyTextFieldEvent> for ParleyTextField {}

fn at(byte_index: usize) -> ParagraphPosition {
    ParagraphPosition { byte_index, affinity: TextAffinity::Downstream }
}

/// Byte offset of a UTF-16 offset, clamped to the text.
fn byte_from_utf16(text: &str, utf16: usize) -> usize {
    let mut count = 0;
    for (index, ch) in text.char_indices() {
        if count + ch.len_utf16() > utf16 {
            return index;
        }
        count += ch.len_utf16();
    }
    text.len()
}

/// Hard line break between the text area's independently laid out paragraphs.
const LINE_SEPARATOR: char = '\n';

/// A single-line field stores no line breaks.
fn single_line(text: &str) -> String {
    text.replace(['\r', '\n', '\u{2028}', '\u{2029}'], "")
}

/// A text area normalizes CRLF, CR, U+2028 and U+2029 to LF.
fn multi_line(text: &str) -> String {
    text.replace("\r\n", "\n").replace(['\r', '\u{2028}', '\u{2029}'], "\n")
}

fn previous_grapheme(text: &str, index: usize) -> usize {
    text.grapheme_indices(true).rev().find(|(start, _)| *start < index).map_or(0, |(start, _)| start)
}

fn next_grapheme(text: &str, index: usize) -> usize {
    text.grapheme_indices(true).find(|(start, _)| *start > index).map_or(text.len(), |(start, _)| start)
}

fn is_word(segment: &str) -> bool {
    segment.chars().any(char::is_alphanumeric)
}

/// Start of the word before `index` (skipping separators), as on macOS Option-Left.
fn previous_word(text: &str, index: usize) -> usize {
    text.split_word_bound_indices()
        .rev()
        .find(|(start, segment)| *start < index && is_word(segment))
        .map_or(0, |(start, _)| start)
}

/// End of the word after `index` (skipping separators), as on macOS Option-Right.
fn next_word(text: &str, index: usize) -> usize {
    text.split_word_bound_indices()
        .find(|(start, segment)| start + segment.len() > index && is_word(segment))
        .map_or(text.len(), |(start, segment)| start + segment.len())
}

/// The word (or separator run) containing `index`, for double-click.
fn word_at(text: &str, index: usize) -> Range<usize> {
    text.split_word_bound_indices()
        .find(|(start, segment)| index < start + segment.len())
        .or_else(|| text.split_word_bound_indices().next_back())
        .map_or(0..0, |(start, segment)| start..start + segment.len())
}

// Public API mirrors the SDK text field; the lab page uses only part of it.
#[allow(dead_code)]
impl ParleyTextField {
    /// Start building a field, as `xgpui_luma::controls::textfield::new(id)`.
    #[allow(clippy::new_ret_no_self)]
    pub fn new(id: impl Into<SharedString>) -> ParleyTextFieldBuilder {
        ParleyTextFieldBuilder::new(id)
    }

    /// The control a builder describes; `spawn` also binds its callbacks.
    pub(crate) fn from_builder(mut builder: ParleyTextFieldBuilder, cx: &mut Context<Self>) -> Self {
        let theme = builder.resolve_theme(cx);
        let template = builder.take_template(cx);
        let mut this = Self {
            id: builder.id,
            theme,
            template,
            font: builder.font,
            rows: builder.rows,
            direction: builder.direction,
            honors_direction: false,
            enabled: builder.enabled,
            options: builder.options.clone(),
            status: Status::default(),
            field_look: None,
            validator: builder.validator.clone(),
            aria_label: builder.aria_label.clone(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            group: None,
            value: String::new(),
            revision: 0,
            measured: Cell::new(None),
            placeholder: builder.placeholder,
            preferred_x: None,
            anchor: at(0),
            caret: at(0),
            marked: None,
            focus: cx.focus_handle().tab_stop(builder.enabled && builder.options.tab_stop),
            focused: false,
            hovered: false,
            dragging: false,
            drag_position: None,
            autoscroll_epoch: 0,
            autoscroll_task: Task::ready(()),
            overrides: builder.overrides,
            scroll: px(0.0),
            reveal_caret: false,
            caret_visible: false,
            caret_epoch: 0,
            caret_task: Task::ready(()),
            geometry: None,
            layout_error: None,
        };
        this.value = this.normalize(&builder.value);
        this.anchor = at(this.value.len());
        this.caret = this.anchor;
        this.recompute_invalid();
        this
    }

    /// The validator's verdict on the current text, if there is a validator.
    fn recompute_invalid(&mut self) {
        if let Some(validator) = &self.validator {
            self.status.validity = if validator(&self.value()) {
                Validity::Valid
            } else {
                Validity::Invalid
            };
        }
    }

    /// Mark the text invalid (or valid) until the validator next runs.
    pub fn set_invalid(&mut self, invalid: bool, cx: &mut Context<Self>) {
        let validity = if invalid {
            Validity::Invalid
        } else if self.status.validity == Validity::Invalid {
            Validity::Valid
        } else {
            self.status.validity
        };
        if self.status.validity != validity {
            self.status.validity = validity;
            cx.notify();
        }
    }

    pub fn is_invalid(&self) -> bool {
        self.status.validity == Validity::Invalid
    }

    /// Paint `status` and focus in `look`, or return to the SDK's look with `None`.
    pub fn set_field_look(&mut self, look: Option<FieldLook>, cx: &mut Context<Self>) {
        if self.field_look != look {
            self.field_look = look;
            cx.notify();
        }
    }

    pub fn set_validator(&mut self, validator: Option<Validator>, cx: &mut Context<Self>) {
        self.validator = validator;
        self.recompute_invalid();
        cx.notify();
    }

    pub fn set_tab_stop(&mut self, tab_stop: bool, cx: &mut Context<Self>) {
        self.options.tab_stop = tab_stop;
        self.focus = self.focus.clone().tab_stop(self.enabled && tab_stop);
        cx.notify();
    }

    pub fn set_clean_on_escape(&mut self, clean_on_escape: bool, cx: &mut Context<Self>) {
        self.options.clean_on_escape = clean_on_escape;
        cx.notify();
    }

    pub fn set_max_clipboard_paste_bytes(&mut self, max_bytes: Option<usize>, cx: &mut Context<Self>) {
        self.options.max_clipboard_paste_bytes = max_bytes;
        cx.notify();
    }

    /// Replace the text, putting the caret at its end; emits no `Change`.
    /// Replaces the text and clears the undo history.
    pub fn set_value(&mut self, value: impl Into<String>, cx: &mut Context<Self>) {
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.group = None;
        self.value = self.normalize(&value.into());
        self.revision += 1;
        self.marked = None;
        self.geometry = None;
        self.recompute_invalid();
        self.anchor = at(self.value.len());
        self.set_caret(self.anchor, false, cx);
    }

    pub fn set_placeholder(&mut self, placeholder: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.placeholder = placeholder.into();
        cx.notify();
    }

    /// A disabled control takes no focus, pointer or keyboard input and draws dimmed.
    pub fn set_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        if self.enabled == enabled {
            return;
        }
        self.enabled = enabled;
        self.focus = self.focus.clone().tab_stop(enabled && self.options.tab_stop);
        if !enabled {
            self.hovered = false;
            self.dragging = false;
        }
        cx.emit(ParleyTextFieldEvent::EnabledChanged { enabled });
        cx.notify();
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    pub fn is_focused(&self) -> bool {
        self.focused
    }

    pub fn select_all(&mut self, cx: &mut Context<Self>) {
        self.anchor = at(0);
        self.set_caret(at(self.value.len()), true, cx);
    }

    /// Copy the selection to the clipboard, with line breaks as `\n`.
    pub fn copy_selection(&self, cx: &mut Context<Self>) {
        let range = self.selected_range();
        if !range.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(self.value[range].to_owned()));
        }
    }

    pub fn cut_selection(&mut self, cx: &mut Context<Self>) {
        let range = self.selected_range();
        if !range.is_empty() {
            self.copy_selection(cx);
            self.replace(range, "", None, false, cx);
        }
    }

    /// Replace the selection with the clipboard text, capped at
    /// `max_clipboard_paste_bytes`; a field drops its line breaks.
    pub fn paste(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            let text = cap_paste(&text, self.options.max_clipboard_paste_bytes).to_owned();
            self.replace(self.selected_range(), &text, None, false, cx);
        }
    }

    /// The text, with a text area's line breaks as `\n`.
    pub fn value(&self) -> String {
        self.value.clone()
    }

    pub fn is_multiline(&self) -> bool {
        self.rows.is_some()
    }

    /// Stored form of inserted text: line breaks per the control, and no other
    /// control characters, as the SDK's typed-text filter; tabs only with
    /// `allow_tab_character`.
    fn normalize(&self, text: &str) -> String {
        let lines = if self.is_multiline() {
            multi_line(text)
        } else {
            single_line(text)
        };
        let tabs = self.options.allow_tab_character;
        lines
            .chars()
            .filter(|ch| !ch.is_control() || (self.is_multiline() && *ch == LINE_SEPARATOR) || (tabs && *ch == '\t'))
            .collect()
    }

    /// Logical selection as (anchor, caret) positions.
    pub fn selection(&self) -> (ParagraphPosition, ParagraphPosition) {
        (self.anchor, self.caret)
    }

    pub fn scroll(&self) -> Pixels {
        self.scroll
    }

    pub fn layout_error(&self) -> Option<&str> {
        self.layout_error.as_deref()
    }

    fn selected_range(&self) -> Range<usize> {
        let (a, b) = (self.anchor.byte_index, self.caret.byte_index);
        a.min(b)..a.max(b)
    }

    fn utf16_range(&self, range: Range<usize>) -> Range<usize> {
        self.value[..range.start].encode_utf16().count()..self.value[..range.end].encode_utf16().count()
    }

    fn byte_range(&self, range: Range<usize>) -> Range<usize> {
        byte_from_utf16(&self.value, range.start)..byte_from_utf16(&self.value, range.end.max(range.start))
    }

    /// The field's style in `state`: the template's, with the compact size, the quiet focus ring of a disabled or
    /// invalid field, and its own overrides set over it.
    fn style_in(&self, state: TextFieldState) -> Arc<Resolved> {
        let mut overrides = Overrides::new();
        if self.options.compact {
            let geometry = xgpui_luma::theme::stylesheet::SharedGeometry::sdk();
            overrides = overrides
                .set(PartId::ROOT, Prop::<f32>::new("padding_y"), geometry.compact_textfield_padding_y)
                .set(PartId::ROOT, Prop::<f32>::new("height"), geometry.compact_textfield_height);
        }
        if let Some(look) = self.field_look {
            overrides = overrides.merge(&look.overrides(PartId::ROOT, self.status, self.focused, self.enabled));
        } else if !self.enabled || self.is_invalid() {
            overrides = overrides.set(
                PartId::ROOT,
                Prop::<xgpui_luma::style::lss::Color>::new("focus_border"),
                xgpui_luma::style::lss_color(gpui::transparent_black()),
            );
        }
        let mut overrides = overrides.merge(&self.overrides);
        let resolve = |overrides: &Overrides| {
            xgpui_luma::controls::text::resolve_text_field(
                &self.theme.style().with_overrides(overrides),
                state,
                self.enabled,
            )
        };
        if self.options.invert_colors {
            use xgpui_luma::style::PartRead;
            let base = resolve(&overrides);
            let (background, foreground) = (base.root().color("background"), base.root().color("foreground"));
            let color = |name: &'static str, value| {
                (Prop::<xgpui_luma::style::lss::Color>::new(name), xgpui_luma::style::lss_color(value))
            };
            for (prop, value) in [
                color("background", foreground),
                color("foreground", background),
                color("placeholder", background.opacity(0.6)),
                color("caret", background),
            ] {
                overrides = overrides.set(PartId::ROOT, prop, value);
            }
        }
        resolve(&overrides)
    }

    fn look(&self, _window: &Window) -> Face {
        let state = TextFieldState { hovered: self.hovered, invalid: self.is_invalid(), ..TextFieldState::default() };
        Face::read(&self.style_in(state))
    }

    fn font(&self, look: &Face) -> Font {
        Font { weight: look.typography.weight, ..self.font.clone() }
    }

    /// One-line layout no narrower than `viewport`, so start alignment (left for
    /// left-to-right, right for right-to-left) applies inside the field. Text
    /// wider than the field is laid out at its own width and scrolls.
    fn layout(&self, viewport: Pixels, look: &Face, window: &Window) -> Result<Arc<dyn PlatformParagraphLayout>> {
        let system = window.text_system();
        let font_size = px(look.typography.size);
        let font_id = system.resolve_font(&self.font(look));
        let runs = |text: &str| {
            if text.is_empty() {
                Vec::new()
            } else {
                vec![FontRun { len: text.len(), font_id }]
            }
        };
        let width = viewport.max(px(1.0));
        let options = self.shape_options();
        if self.is_multiline() {
            // Each hard line is its own paragraph, with its own base direction
            // unless one is set, wrapped at the control width.
            let layouts = self
                .value
                .split(LINE_SEPARATOR)
                .map(|line| {
                    system.layout_paragraph_with_options(
                        line.to_owned().into(),
                        font_size,
                        &runs(line),
                        &options,
                        width,
                    )
                })
                .collect::<Result<Vec<_>>>()?;
            return Ok(Arc::new(StackedLayout::new(self.value.clone(), LINE_SEPARATOR, font_size, layouts)?));
        }
        let runs = runs(&self.value);
        let text: SharedString = self.value.clone().into();
        let key = (self.revision, font_id, font_size);
        let content = match self.measured.get() {
            Some((revision, font, size, content)) if (revision, font, size) == key => content,
            _ => {
                let content = system.paragraph_content_widths_with_options(text.clone(), font_size, &runs, &options)?.1;
                self.measured.set(Some((key.0, key.1, key.2, content)));
                content
            }
        };
        // GPUI's frame cache keeps this layout while the text and width stay the same.
        let layout_width = if content <= width {
            width
        } else {
            (content + px(1.0)).ceil()
        };
        system.layout_paragraph_with_options(text, font_size, &runs, &options, layout_width)
    }

    /// Paragraph options for every line: the base direction. The width of a
    /// one-line field's text is its max-content width
    /// (`paragraph_content_widths`), from the same cached shape the layout uses.
    fn shape_options(&self) -> ParagraphShapeOptions {
        ParagraphShapeOptions::default().with_direction(self.direction)
    }

    /// Lay out for this frame, keep the caret visible and record geometry.
    fn prepare(&mut self, viewport: Bounds<Pixels>, look: &Face, window: &Window) -> Option<Geometry> {
        self.honors_direction = window.text_system().paragraph_support().supports_layout();
        let layout = match self.layout(viewport.size.width, look, window) {
            Ok(layout) => {
                self.layout_error = None;
                layout
            }
            Err(error) => {
                self.layout_error = Some(format!("{error:#}"));
                self.geometry = None;
                return None;
            }
        };
        // A field scrolls sideways, a text area vertically.
        let multiline = self.is_multiline();
        let (content, visible) = if multiline {
            (layout.size().height, viewport.size.height)
        } else {
            (layout.size().width, viewport.size.width)
        };
        let max_scroll = (content - visible).max(px(0.0));
        self.scroll = self.scroll.clamp(px(0.0), max_scroll);
        if self.reveal_caret
            && let Ok(caret) = layout.caret_bounds(self.caret)
        {
            let padding = if multiline {
                px(0.0)
            } else {
                px(REVEAL_PADDING).min(visible / 2.0)
            };
            let (near, far) = if multiline {
                (caret.top(), caret.bottom())
            } else {
                (caret.left(), caret.right())
            };
            let (near, far) = (near - self.scroll, far - self.scroll);
            if near < padding {
                self.scroll -= padding - near;
            } else if far > visible - padding {
                self.scroll += far - (visible - padding);
            }
            self.scroll = self.scroll.clamp(px(0.0), max_scroll);
        }
        self.reveal_caret = false;
        let origin = if multiline {
            point(viewport.left(), viewport.top() - self.scroll)
        } else {
            point(viewport.left() - self.scroll, viewport.top() + (viewport.size.height - layout.size().height) / 2.0)
        };
        let geometry = Geometry { viewport, origin, layout, line_height: px(look.typography.line_height) };
        self.geometry = Some(geometry.clone());
        Some(geometry)
    }

    fn hit(&self, position: Point<Pixels>) -> Option<ParagraphPosition> {
        self.hit_scrolled(position, px(0.0))
    }

    /// Hit test as if the content had scrolled `delta` further than when it was
    /// last painted (along the scroll axis), for autoscroll between frames.
    fn hit_scrolled(&self, position: Point<Pixels>, delta: Pixels) -> Option<ParagraphPosition> {
        let geometry = self.geometry.as_ref()?;
        if geometry.layout.source() != self.value {
            return None;
        }
        let mut origin = geometry.origin;
        if self.is_multiline() {
            origin.y -= delta;
        } else {
            origin.x -= delta;
        }
        let height = geometry.layout.size().height;
        let y = if self.is_multiline() {
            // Above the text is its first line, below it its last.
            (position.y - origin.y).clamp(px(0.0), (height - px(1.0)).max(px(0.0)))
        } else {
            // One line: hit test on its vertical center wherever the pointer is.
            height / 2.0
        };
        geometry.layout.hit_test(point(position.x - origin.x, y)).ok()
    }

    /// A drag position held inside the visible text, as the SDK's selection hit
    /// position: past an edge, the selection reaches the text at that edge and
    /// autoscroll brings more into view.
    fn clamp_to_viewport(&self, position: Point<Pixels>) -> Point<Pixels> {
        let Some(geometry) = &self.geometry else {
            return position;
        };
        let viewport = geometry.viewport;
        point(
            position.x.clamp(viewport.left(), (viewport.right() - px(1.0)).max(viewport.left())),
            position.y.clamp(viewport.top(), (viewport.bottom() - px(1.0)).max(viewport.top())),
        )
    }

    /// Scroll per autoscroll tick for a pointer past an edge along the scroll
    /// axis, as the SDK text area: one line per tick, up to six the further out
    /// the pointer is; zero inside the text or when nothing can scroll.
    fn autoscroll_delta(&self, position: Point<Pixels>) -> Pixels {
        let Some(geometry) = &self.geometry else {
            return px(0.0);
        };
        let (viewport, size) = (geometry.viewport, geometry.layout.size());
        let (at, start, end, content, visible) = if self.is_multiline() {
            (position.y, viewport.top(), viewport.bottom(), size.height, viewport.size.height)
        } else {
            (position.x, viewport.left(), viewport.right(), size.width, viewport.size.width)
        };
        if content - visible <= px(0.5) {
            return px(0.0);
        }
        let overflow = if at < start {
            at - start
        } else if at > end {
            at - end
        } else {
            return px(0.0);
        };
        let unit = geometry.line_height.max(px(1.0));
        let lines = (f32::from(overflow.abs()) / f32::from(unit)).clamp(1.0, AUTOSCROLL_MAX_LINES);
        unit * lines * f32::from(overflow).signum()
    }

    fn schedule_autoscroll(&mut self, cx: &mut Context<Self>) {
        self.autoscroll_epoch += 1;
        let epoch = self.autoscroll_epoch;
        self.autoscroll_task = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(AUTOSCROLL_TICK).await;
            if let Some(this) = this.upgrade() {
                this.update(cx, |this, cx| this.autoscroll_tick(epoch, cx));
            }
        });
    }

    fn autoscroll_tick(&mut self, epoch: usize, cx: &mut Context<Self>) {
        if epoch != self.autoscroll_epoch || !self.dragging {
            return;
        }
        let Some(position) = self.drag_position else {
            return;
        };
        let delta = self.autoscroll_delta(position);
        if delta == px(0.0) {
            return;
        }
        // The next frame clamps the offset to the content.
        self.scroll += delta;
        if let Some(hit) = self.hit_scrolled(self.clamp_to_viewport(position), delta) {
            self.caret = hit;
            self.preferred_x = None;
        }
        self.pause_caret_blink(cx);
        cx.notify();
        self.schedule_autoscroll(cx);
    }

    /// Logical ends of the visual line holding the caret.
    ///
    /// A row is a contiguous logical range, but with mixed directions its visual
    /// edges need not be its logical ends (in `abc אבג` the right edge is inside
    /// the text), so the ends are found by binary search over the character
    /// boundaries for the first and last caret on the row.
    fn line_bounds(&self) -> Option<Range<usize>> {
        let geometry = self.geometry.as_ref()?;
        let layout = &geometry.layout;
        let row = layout.caret_bounds(self.caret).ok()?.center().y;
        let boundaries: Vec<usize> =
            self.value.char_indices().map(|(index, _)| index).chain([self.value.len()]).collect();
        let row_of = |byte_index: usize, affinity| {
            layout
                .caret_bounds(ParagraphPosition { byte_index, affinity })
                .map_or(px(f32::MAX), |caret| caret.center().y)
        };
        // Rows hold increasing logical ranges, so a caret's row rises with its index.
        let first = boundaries.partition_point(|index| row_of(*index, TextAffinity::Downstream) < row - px(0.5));
        let after = boundaries.partition_point(|index| row_of(*index, TextAffinity::Upstream) <= row + px(0.5));
        let last = boundaries.len() - 1;
        let start = first.min(last);
        Some(boundaries[start]..boundaries[after.saturating_sub(1).clamp(start, last)])
    }

    /// Move one visual line up or down, keeping the horizontal position.
    fn move_vertical(&mut self, down: bool, extend: bool, cx: &mut Context<Self>) {
        let Some(layout) = self.geometry.as_ref().map(|geometry| geometry.layout.clone()) else {
            return;
        };
        let Ok(caret) = layout.caret_bounds(self.caret) else {
            return;
        };
        let x = self.preferred_x.unwrap_or(caret.left());
        let y = if down {
            caret.bottom() + px(1.0)
        } else {
            caret.top() - px(1.0)
        };
        let next = if y < px(0.0) {
            at(0)
        } else if y >= layout.size().height {
            at(self.value.len())
        } else {
            match layout.hit_test(point(x, y)) {
                Ok(next) => next,
                Err(_) => return,
            }
        };
        self.set_caret(next, extend, cx);
        self.preferred_x = Some(x);
    }

    fn scroll_wheel(&mut self, event: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_multiline() {
            return;
        }
        let line_height = px(self.look(window).typography.line_height);
        self.scroll -= event.delta.pixel_delta(line_height).y;
        cx.stop_propagation();
        cx.notify(); // The next prepare clamps the offset.
    }

    fn set_caret(&mut self, caret: ParagraphPosition, extend: bool, cx: &mut Context<Self>) {
        self.group = None; // Moving the caret ends a run of typing or deleting.
        self.caret = caret;
        if !extend {
            self.anchor = caret;
        }
        self.preferred_x = None; // Vertical moves set it again afterwards.
        self.reveal_caret = true;
        self.pause_caret_blink(cx);
        cx.notify();
    }

    fn replace(
        &mut self,
        range: Range<usize>,
        text: &str,
        selected: Option<Range<usize>>,
        mark: bool,
        cx: &mut Context<Self>,
    ) {
        let inserted = self.normalize(text);
        // `selected` is UTF-16 within `text`; map it through line-break normalization.
        let selected = selected
            .map(|r| {
                self.normalize(&text[..byte_from_utf16(text, r.start)]).len()
                    ..self.normalize(&text[..byte_from_utf16(text, r.end.max(r.start))]).len()
            })
            .unwrap_or(inserted.len()..inserted.len());
        let changed = self.value[range.clone()] != inserted;
        let group = if mark || self.marked.is_some() {
            Some(EditGroup::Composing)
        } else if inserted.is_empty() {
            Some(EditGroup::Deleting)
        } else if inserted.graphemes(true).count() == 1 {
            Some(EditGroup::Typing)
        } else {
            None // Paste, multi-character input: a step of its own.
        };
        if changed {
            // Typing over a selection starts a new step, then continues it.
            let continues =
                group.is_some() && group == self.group && (group != Some(EditGroup::Typing) || range.is_empty());
            if !continues {
                self.push_undo();
            }
            self.redo_stack.clear();
        }
        self.group = group;
        self.value.replace_range(range.clone(), &inserted);
        self.revision += 1;
        self.marked = (mark && !inserted.is_empty()).then(|| range.start..range.start + inserted.len());
        self.anchor = at(range.start + selected.start);
        self.caret = at(range.start + selected.end);
        // Never answer hit tests or IME geometry from a previous revision.
        self.geometry = None;
        self.reveal_caret = true;
        if changed {
            self.recompute_invalid();
            cx.emit(ParleyTextFieldEvent::Change { value: self.value() });
        }
        self.pause_caret_blink(cx);
        cx.notify();
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot { value: self.value.clone(), anchor: self.anchor, caret: self.caret }
    }

    fn push_undo(&mut self) {
        self.undo_stack.push(self.snapshot());
        if self.undo_stack.len() > MAX_UNDO_STEPS {
            self.undo_stack.remove(0);
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    /// Restore the text and selection from before the last edit step.
    pub fn undo(&mut self, cx: &mut Context<Self>) {
        if self.marked.is_none()
            && let Some(snapshot) = self.undo_stack.pop()
        {
            self.redo_stack.push(self.snapshot());
            self.restore(snapshot, cx);
        }
    }

    /// Reapply the last undone edit step.
    pub fn redo(&mut self, cx: &mut Context<Self>) {
        if self.marked.is_none()
            && let Some(snapshot) = self.redo_stack.pop()
        {
            self.undo_stack.push(self.snapshot());
            self.restore(snapshot, cx);
        }
    }

    fn restore(&mut self, snapshot: Snapshot, cx: &mut Context<Self>) {
        self.value = snapshot.value;
        self.anchor = snapshot.anchor;
        self.caret = snapshot.caret;
        self.group = None;
        self.marked = None;
        self.revision += 1;
        self.geometry = None;
        self.reveal_caret = true;
        self.recompute_invalid();
        cx.emit(ParleyTextFieldEvent::Change { value: self.value() });
        self.pause_caret_blink(cx);
        cx.notify();
    }

    fn delete(&mut self, backward: bool, word: bool, line: bool, cx: &mut Context<Self>) {
        let mut range = self.selected_range();
        if range.is_empty() {
            let index = self.caret.byte_index;
            // To the visual line's end in a text area, the text's end in a field.
            let line_ends = self.line_bounds().filter(|_| self.is_multiline()).unwrap_or(0..self.value.len());
            if backward {
                range.start = match (line, word) {
                    (true, _) => line_ends.start.min(index),
                    (_, true) => previous_word(&self.value, index),
                    _ => previous_grapheme(&self.value, index),
                };
            } else {
                range.end = match (line, word) {
                    (true, _) => line_ends.end.max(index),
                    (_, true) => next_word(&self.value, index),
                    _ => next_grapheme(&self.value, index),
                };
            }
        }
        if !range.is_empty() {
            self.replace(range, "", None, false, cx);
        }
    }

    fn move_horizontal(&mut self, direction: VisualDirection, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let modifiers = event.keystroke.modifiers;
        let extend = modifiers.shift;
        if modifiers.secondary(cx) {
            // Line start/end: logical, as in a single-line native field.
            let end = matches!(direction, VisualDirection::Right) != self.is_rtl();
            self.move_to_line_end(end, extend, cx);
            return;
        }
        if modifiers.alt {
            let forward = matches!(direction, VisualDirection::Right) != self.is_rtl();
            let index = self.caret.byte_index;
            let next = if forward {
                next_word(&self.value, index)
            } else {
                previous_word(&self.value, index)
            };
            self.set_caret(at(next), extend, cx);
            return;
        }
        let Some(layout) = self.geometry.as_ref().map(|geometry| geometry.layout.clone()) else {
            return;
        };
        if self.anchor.byte_index != self.caret.byte_index && !extend {
            // Collapse to the selection edge on the side of the key.
            let (Ok(a), Ok(b)) = (layout.caret_bounds(self.anchor), layout.caret_bounds(self.caret)) else {
                return;
            };
            let anchor_left = a.left() <= b.left();
            let edge = if anchor_left == matches!(direction, VisualDirection::Left) {
                self.anchor
            } else {
                self.caret
            };
            self.set_caret(edge, false, cx);
            return;
        }
        if let Ok(next) = layout.move_visual(self.caret, direction) {
            self.set_caret(next, extend, cx);
        }
    }

    /// To the logical start or end of the visual line (a text area) or the text (a field).
    fn move_to_line_end(&mut self, end: bool, extend: bool, cx: &mut Context<Self>) {
        let ends = self.line_bounds().filter(|_| self.is_multiline()).unwrap_or(0..self.value.len());
        let target = if end {
            // A wrapped line's end sits before the next line: keep the caret on this row.
            ParagraphPosition { byte_index: ends.end, affinity: TextAffinity::Upstream }
        } else {
            at(ends.start)
        };
        self.set_caret(target, extend, cx);
    }

    /// Base direction where the caret is: right-to-left if its visual line's
    /// logical start is right of its logical end. A text area's lines each have
    /// their own direction.
    fn is_rtl(&self) -> bool {
        // A set direction is every line's base direction, wherever the text system
        // honors it. Neutral text (digits, an empty line) can't show it visually.
        if self.direction != TextDirection::Auto && self.honors_direction {
            return self.direction == TextDirection::RightToLeft;
        }
        let (Some(geometry), Some(ends)) = (&self.geometry, self.line_bounds()) else {
            return false;
        };
        let end = ParagraphPosition { byte_index: ends.end, affinity: TextAffinity::Upstream };
        let (Ok(start), Ok(end)) = (geometry.layout.caret_bounds(at(ends.start)), geometry.layout.caret_bounds(end))
        else {
            return false;
        };
        start.left() > end.left()
    }

    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.enabled {
            cx.stop_propagation();
            return;
        }
        if self.marked.is_some() {
            return; // The platform IME owns keys during composition.
        }
        let modifiers = event.keystroke.modifiers;
        let secondary = modifiers.secondary(cx);
        let key = event.keystroke.key.as_str();
        let handled = match key {
            "z" if secondary && modifiers.shift => {
                self.redo(cx);
                true
            }
            "z" if secondary => {
                self.undo(cx);
                true
            }
            // Ctrl-Y also redoes on Windows and Linux.
            "y" if secondary && modifiers.control => {
                self.redo(cx);
                true
            }
            "a" if secondary => {
                self.select_all(cx);
                true
            }
            "c" if secondary => {
                self.copy_selection(cx);
                true
            }
            "x" if secondary => {
                self.cut_selection(cx);
                true
            }
            "v" if secondary => {
                self.paste(cx);
                true
            }
            "backspace" => {
                self.delete(true, modifiers.alt, secondary, cx);
                true
            }
            "delete" => {
                self.delete(false, modifiers.alt, secondary, cx);
                true
            }
            "left" => {
                self.move_horizontal(VisualDirection::Left, event, cx);
                true
            }
            "right" => {
                self.move_horizontal(VisualDirection::Right, event, cx);
                true
            }
            "up" | "down" if self.is_multiline() && !secondary => {
                self.move_vertical(key == "down", modifiers.shift, cx);
                true
            }
            // Cmd/Ctrl-Up/Down, and Up/Down in a field: the text's ends.
            "up" | "down" => {
                self.set_caret(at(if key == "down" { self.value.len() } else { 0 }), modifiers.shift, cx);
                true
            }
            "home" | "end" => {
                self.move_to_line_end(key == "end", modifiers.shift, cx);
                true
            }
            // Tab types a tab when allowed (Shift-Tab still moves focus back).
            "tab" if self.options.allow_tab_character && !modifiers.shift => {
                self.replace(self.selected_range(), "\t", None, false, cx);
                true
            }
            // As the SDK's default: Tab and Shift-Tab move focus.
            "tab" => {
                if modifiers.shift {
                    window.focus_prev(cx);
                } else {
                    window.focus_next(cx);
                }
                true
            }
            "escape" => {
                // As the SDK: Escape is always handled; it clears the text if asked to.
                if self.options.clean_on_escape && !self.value.is_empty() {
                    self.replace(0..self.value.len(), "", None, false, cx);
                }
                true
            }
            "enter" if self.is_multiline() => {
                self.replace(self.selected_range(), "\n", None, false, cx);
                true
            }
            "enter" => {
                cx.emit(ParleyTextFieldEvent::Submit { value: self.value() });
                true
            }
            _ => false,
        };
        if handled {
            window.prevent_default();
            let to_parent = self.options.propagate_home_end_to_parent && matches!(key, "home" | "end");
            if !to_parent {
                cx.stop_propagation();
            }
        }
    }

    fn mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.enabled {
            cx.stop_propagation();
            return;
        }
        window.focus(&self.focus, cx);
        let Some(hit) = self.hit(event.position) else {
            return;
        };
        match event.click_count {
            2 => {
                let word = word_at(&self.value, hit.byte_index);
                self.anchor = at(word.start);
                self.set_caret(at(word.end), true, cx);
            }
            count if count >= 3 => {
                self.anchor = at(0);
                self.set_caret(at(self.value.len()), true, cx);
            }
            _ => {
                self.set_caret(hit, event.modifiers.shift, cx);
                self.dragging = true;
            }
        }
    }

    /// Extend a drag selection to `position`, which may be anywhere in the window:
    /// the field follows the pointer until the button is released.
    fn drag_to(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        if !self.dragging {
            return;
        }
        self.drag_position = Some(position);
        if let Some(hit) = self.hit(self.clamp_to_viewport(position)) {
            self.set_caret(hit, true, cx);
        }
        if self.autoscroll_delta(position) != px(0.0) {
            self.schedule_autoscroll(cx);
        } else {
            self.autoscroll_epoch += 1; // Back inside: stop.
        }
    }

    fn end_drag(&mut self, cx: &mut Context<Self>) {
        self.drag_position = None;
        self.autoscroll_epoch += 1;
        self.autoscroll_task = Task::ready(());
        if self.dragging {
            self.dragging = false;
            cx.notify();
        }
    }

    fn sync_focus(&mut self, window: &Window, cx: &mut Context<Self>) {
        let focused = self.focus.is_focused(window);
        if focused == self.focused {
            return;
        }
        self.focused = focused;
        self.dragging = false;
        if focused {
            // As the SDK: Tab into the field selects all of it; a click does not.
            if self.options.select_all_on_tab_focus && window.last_input_was_keyboard() {
                self.anchor = at(0);
                self.caret = at(self.value.len());
            }
            self.reveal_caret = true;
            self.start_caret_blink(cx);
        } else {
            if self.options.select_all_on_tab_focus {
                self.caret = at(self.value.len());
                self.anchor = self.caret;
            }
            self.caret_epoch += 1;
            self.caret_visible = false;
        }
        cx.emit(ParleyTextFieldEvent::FocusChanged { focused });
    }

    fn start_caret_blink(&mut self, cx: &mut Context<Self>) {
        self.caret_visible = true;
        self.schedule_blink(CARET_BLINK, cx);
    }

    fn pause_caret_blink(&mut self, cx: &mut Context<Self>) {
        if self.focused {
            self.caret_visible = true;
            self.schedule_blink(CARET_PAUSE, cx);
        }
    }

    fn schedule_blink(&mut self, delay: Duration, cx: &mut Context<Self>) {
        self.caret_epoch += 1;
        let epoch = self.caret_epoch;
        self.caret_task = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            if let Some(this) = this.upgrade() {
                this.update(cx, |this, cx| {
                    if this.focused && this.caret_epoch == epoch {
                        this.caret_visible = !this.caret_visible;
                        this.schedule_blink(CARET_BLINK, cx);
                        cx.notify();
                    }
                });
            }
        });
    }
}

/// Paint the glyphs near `visible`, skipping the rest of a long text. As
/// `gpui::paint_paragraph`, which paints every glyph.
fn paint_visible(
    layout: &dyn PlatformParagraphLayout,
    origin: Point<Pixels>,
    visible: Bounds<Pixels>,
    color_for_index: impl Fn(usize) -> Hsla,
    window: &mut Window,
) -> Result<()> {
    let font_size = layout.font_size();
    let margin = font_size * 2.0;
    let (left, right) = (visible.left() - margin, visible.right() + margin);
    let (top, bottom) = (visible.top() - margin, visible.bottom() + margin);
    for run in layout.runs() {
        for glyph in &run.glyphs {
            let position = origin + glyph.position;
            if position.x < left || position.x > right || position.y < top || position.y > bottom {
                continue;
            }
            if glyph.is_emoji {
                window.paint_emoji(position, run.font_id, glyph.id, font_size)?;
            } else {
                window.paint_glyph(position, run.font_id, glyph.id, font_size, color_for_index(glyph.index))?;
            }
        }
    }
    Ok(())
}

impl HasStatus for ParleyTextField {
    fn set_status(&mut self, status: Status, cx: &mut Context<Self>) {
        if self.status != status {
            self.status = status;
            cx.notify();
        }
    }
}

impl Focusable for ParleyTextField {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for ParleyTextField {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.enabled && self.focus.is_focused(window) {
            window.blur(cx);
        }
        self.sync_focus(window, cx);
        let look = self.look(window);
        let enabled = self.enabled;
        let focused = self.focused;
        let adorner = xgpui_luma::infra::focus_adorner::FocusAdorner::new(self.theme.metrics().focus);
        let focus_gap = adorner.extent();
        let show_placeholder = self.value.is_empty() && !focused;
        let entity = cx.entity();
        let focus = self.focus.clone();
        let (anchor, caret, marked) = (self.anchor, self.caret, self.marked.clone());
        let selected = self.selected_range();
        let caret_visible = focused && self.caret_visible;
        let dragging = self.dragging;
        let canvas_look = look.clone();
        let line_height = px(look.typography.line_height);

        let text = canvas(
            {
                let entity = entity.clone();
                let look = canvas_look.clone();
                move |bounds, window, cx| entity.update(cx, |this, _| this.prepare(bounds, &look, window))
            },
            move |bounds, geometry, window, cx| {
                if dragging {
                    // Capture the pointer for the drag, wherever it goes in the window.
                    let mover = entity.clone();
                    window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                        if phase == DispatchPhase::Capture {
                            mover.update(cx, |this, cx| this.drag_to(event.position, cx));
                        }
                    });
                    let releaser = entity.clone();
                    window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                        if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
                            releaser.update(cx, |this, cx| this.end_drag(cx));
                        }
                    });
                }
                window.handle_input(&focus, ElementInputHandler::new(bounds, entity), cx);
                let Some(geometry) = geometry else {
                    return;
                };
                let look = canvas_look;
                let layout = geometry.layout.as_ref();
                let origin = geometry.origin;
                window.with_content_mask(Some(ContentMask { bounds: geometry.viewport }), |window| {
                    if let Ok(rects) = layout.selection_bounds(anchor, caret) {
                        for rect in rects {
                            window.paint_quad(fill(
                                Bounds::new(origin + rect.origin, rect.size),
                                look.selection_background,
                            ));
                        }
                    }
                    let color = |index: usize| -> Hsla {
                        if selected.contains(&index) {
                            look.selection_foreground
                        } else {
                            look.foreground
                        }
                    };
                    if let Err(error) = paint_visible(layout, origin, geometry.viewport, color, window) {
                        eprintln!("Parley text field paint: {error:#}");
                    }
                    if let Some(marked) = &marked
                        && let Ok(rects) = layout.selection_bounds(at(marked.start), at(marked.end))
                    {
                        let thickness = px(look.composition_underline_width.max(1.0));
                        for rect in rects {
                            window.paint_quad(fill(
                                Bounds::new(
                                    origin + point(rect.left(), rect.bottom() - thickness),
                                    size(rect.size.width, thickness),
                                ),
                                look.foreground,
                            ));
                        }
                    }
                    if caret_visible
                        && selected.is_empty()
                        && let Ok(rect) = layout.caret_bounds(caret)
                    {
                        window.paint_quad(fill(
                            Bounds::new(origin + rect.origin, size(px(look.caret_width), rect.size.height)),
                            look.caret,
                        ));
                    }
                });
            },
        )
        .size_full();

        if self.rows.is_none() {
            return self.render_with_template(text, look, focus_gap, window, cx);
        }

        // A text area shows `rows` lines inside the field's padding and border; it
        // draws its own chrome until it moves to the SDK's text area template.
        let rows = self.rows;
        let viewport_height = line_height * rows.unwrap_or(1) as f32;
        let control_height = viewport_height + px(2.0 * (look.padding_y + look.border_width));
        let viewport = div().relative().min_w(px(0.0)).flex_1().h(viewport_height).child(text).when(
            show_placeholder,
            |viewport| {
                viewport.child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .overflow_hidden()
                        .text_color(look.placeholder)
                        .child(self.placeholder.clone()),
                )
            },
        );

        let control = div()
            .id("control")
            .relative()
            .w_full()
            .h(control_height)
            .flex()
            .items_center()
            .px(px(look.padding_x))
            .py(px(look.padding_y))
            .bg(look.background)
            .border(px(look.border_width))
            .border_color(look.border)
            .rounded(px(look.radius))
            .font_family(look.font_family.clone())
            .text_size(px(look.typography.size))
            .line_height(line_height)
            .when(enabled, |control| control.cursor_text())
            .when(!enabled, |control| control.cursor_not_allowed().opacity(look.opacity))
            .when_some(look.shadow.clone().filter(|shadows| !shadows.is_empty()), |control, shadows| {
                control.shadow(shadows)
            })
            .child(viewport);

        div()
            .id(self.id.clone())
            .map(|root| self.accessible(root))
            .relative()
            .w_full()
            .p(px(focus_gap))
            .track_focus(&self.focus)
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                this.hovered = *hovered && this.enabled;
                cx.notify();
            }))
            .on_key_down(cx.listener(Self::key_down))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .on_scroll(cx.listener(Self::scroll_wheel))
            .child(control)
            .child(adorner.overlay(look.focus_border, focused && enabled, look.radius, false))
            .into_any_element()
    }
}

impl ParleyTextField {
    /// Accessibility of the focused element: the SDK text field's `TextInput`
    /// role (`MultilineTextInput` for a text area), plus the label, the current
    /// text as the value, and the placeholder.
    fn accessible(&self, root: Stateful<Div>) -> Stateful<Div> {
        let role = if self.is_multiline() {
            Role::MultilineTextInput
        } else {
            Role::TextInput
        };
        root.role(role)
            .aria_value(self.value())
            .when(!self.placeholder.is_empty(), |root| root.aria_placeholder(self.placeholder.clone()))
            .when_some(self.aria_label.clone(), |root, label| root.aria_label(label))
    }

    /// A one-line field: the SDK template draws the chrome (background, border,
    /// padding, focus ring, placeholder, modifiers) around an empty value, and the
    /// Parley text is laid over its text area.
    ///
    /// The template paints text itself with `shape_line` and has no slot for text
    /// it does not draw, so the overlay repeats its geometry: focus ring, border
    /// and horizontal padding. That missing slot is what the SDK template needs
    /// before this control can move into the SDK.
    fn render_with_template(
        &self,
        text: impl IntoElement,
        look: Face,
        focus_gap: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let empty = SharedString::default();
        // The template shows its placeholder for an empty value; hide it under real text.
        let placeholder = if self.value.is_empty() {
            self.placeholder.clone()
        } else {
            empty.clone()
        };
        let state = TextFieldState {
            hovered: self.hovered,
            focused: self.focused,
            focus_visible: self.focused,
            invalid: self.is_invalid(),
            ..TextFieldState::default()
        };
        let style = self.style_in(state);
        let model = TextFieldRenderModel {
            id: &self.id,
            placeholder: &placeholder,
            value: &empty,
            prefix_icon: self.options.prefix_icon.as_ref(),
            enabled: self.enabled,
            full_width: self.options.full_width,
            state,
            marked_range: None,
            caret_visible: false,
            horizontal_scroll: 0.0,
            character_offsets: vec![0.0],
            style,
        };
        // Pointer input is handled on the wrapper below: in headless tests the
        // template root's mouse-down listener never fired under the text overlay,
        // while the wrapper's did. Drags are captured window-wide; see `drag_to`.
        let handlers = TextFieldTemplateHandlers {
            hover: Box::new(|_, _, _| {}),
            mouse_down: Box::new(|_, _, _| {}),
            mouse_move: Box::new(|_, _, _| {}),
            mouse_up: Box::new(|_, _, _| {}),
            mouse_up_out: Box::new(|_, _, _| {}),
            click: Box::new(|_, _, _| {}),
            key_down: Box::new(cx.listener(Self::key_down)),
            drag_move: Box::new(|_, _, _| {}),
        };
        // As the SDK text field does, the template's root is the focused element.
        let chrome = self.accessible(self.template.render(&model, handlers, window, cx).track_focus(&self.focus));
        let inset = px(focus_gap + look.border_width.max(0.0) + look.padding_x);
        // The template puts a prefix icon before the text, on the left.
        let icon = if self.options.prefix_icon.is_some() {
            px(look.icon_size + look.gap)
        } else {
            px(0.0)
        };
        let line_height = px(look.typography.line_height);
        // The overlay belongs to the template's root, so it follows the root's own
        // width (with or without `full_width`) and height, not the wrapper's.
        let overlay = div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(px(look.min_height + 2.0 * focus_gap))
            .pl(inset + icon)
            .pr(inset)
            .flex()
            .items_center()
            .when(!self.enabled, |overlay| overlay.opacity(look.opacity))
            .child(div().w_full().h(line_height).child(text));
        div()
            .id(SharedString::from(format!("{}-parley", self.id)))
            .relative()
            .when(self.options.full_width, |wrapper| wrapper.w_full())
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                this.hovered = *hovered && this.enabled;
                cx.notify();
            }))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .child(chrome.child(overlay))
            .into_any_element()
    }
}

impl EntityInputHandler for ParleyTextField {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.byte_range(range);
        *actual = Some(self.utf16_range(range.clone()));
        Some(self.value[range].to_owned())
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.value.encode_utf16().count())
    }

    fn selected_text_range(&mut self, _: bool, _: &mut Window, _: &mut Context<Self>) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.utf16_range(self.selected_range()),
            reversed: self.caret.byte_index < self.anchor.byte_index,
        })
    }

    fn set_selected_text_range(&mut self, range: Range<usize>, _: &mut Window, cx: &mut Context<Self>) {
        let range = self.byte_range(range);
        self.anchor = at(range.start);
        self.set_caret(at(range.end), true, cx);
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked.clone().map(|range| self.utf16_range(range))
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.marked = None;
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range.map(|r| self.byte_range(r)).or(self.marked.clone()).unwrap_or_else(|| self.selected_range());
        self.replace(range, text, None, false, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range.map(|r| self.byte_range(r)).or(self.marked.clone()).unwrap_or_else(|| self.selected_range());
        self.replace(range, text, selected, true, cx);
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let geometry = self.geometry.as_ref()?;
        if geometry.layout.source() != self.value {
            return None;
        }
        let range = self.byte_range(range);
        let start = if range.start == self.caret.byte_index {
            self.caret
        } else {
            at(range.start)
        };
        let caret = geometry.layout.caret_bounds(start).ok()?;
        let rect = if range.is_empty() {
            caret
        } else {
            geometry.layout.selection_bounds(start, at(range.end)).ok()?.first().copied().unwrap_or(caret)
        };
        Some(Bounds::new(geometry.origin + rect.origin, rect.size))
    }

    fn character_index_for_point(
        &mut self,
        position: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let hit = self.hit(position)?;
        Some(self.value[..hit.byte_index].encode_utf16().count())
    }
}

#[path = "text_field/builder.rs"]
mod builder;
#[path = "text_field/stacked.rs"]
mod stacked;
use stacked::StackedLayout;
pub use builder::ParleyTextFieldBuilder;

#[path = "text_field/page.rs"]
pub(crate) mod page;

#[cfg(all(test, feature = "test-support"))]
#[path = "text_field/tests.rs"]
mod tests;

#[cfg(all(test, feature = "test-support"))]
#[path = "text_field/sdk_parity_tests.rs"]
mod sdk_parity_tests;

/// What the Parley field reads of its resolved style (#433).
#[derive(Clone)]
pub(super) struct Face {
    pub(super) composition_underline_width: f32,
    pub(super) caret_width: f32,
    pub(super) opacity: f32,
    pub(super) background: gpui::Hsla,
    pub(super) foreground: gpui::Hsla,
    pub(super) border: gpui::Hsla,
    pub(super) focus_border: gpui::Hsla,
    pub(super) placeholder: gpui::Hsla,
    pub(super) selection_background: gpui::Hsla,
    pub(super) selection_foreground: gpui::Hsla,
    pub(super) caret: gpui::Hsla,
    pub(super) shadow: Option<Vec<gpui::BoxShadow>>,
    pub(super) typography: xgpui_luma::theme::LumaTextStyle,
    pub(super) font_family: SharedString,
    pub(super) min_height: f32,
    pub(super) padding_x: f32,
    pub(super) padding_y: f32,
    pub(super) gap: f32,
    pub(super) radius: f32,
    pub(super) border_width: f32,
    pub(super) icon_size: f32,
}

impl Face {
    fn read(resolved: &Resolved) -> Self {
        use xgpui_luma::style::PartRead;
        let root = resolved.root();
        Self {
            composition_underline_width: xgpui_luma::theme::stylesheet::SharedGeometry::sdk()
                .composition_underline_width,
            caret_width: root.number("caret_width"),
            opacity: root.opacity(),
            background: root.color("background"),
            foreground: root.color("foreground"),
            border: root.color("border"),
            focus_border: root.color("focus_border"),
            placeholder: root.color("placeholder"),
            selection_background: root.color("selection_background"),
            selection_foreground: root.color("selection_foreground"),
            caret: root.color("caret"),
            shadow: root.box_shadow_opt(),
            typography: xgpui_luma::controls::text::input_typography(root),
            font_family: root.font_family_name(),
            min_height: root.height().unwrap_or(0.0),
            padding_x: root.number("padding_x"),
            padding_y: root.number("padding_y"),
            gap: root.gap().unwrap_or(0.0),
            radius: root.radius().unwrap_or(0.0),
            border_width: root.number("border_width"),
            icon_size: root.number("icon_size"),
        }
    }
}
