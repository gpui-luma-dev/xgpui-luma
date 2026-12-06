//! The switch on the shared choice template (issue #285): a track with a sliding thumb.
//!
//! Values come from `.lss` (`switch.lss`); an instance's model can still override the track and thumb
//! size, the extra track length, the orientation and the radius.

use crate::style::PartRead;
use gpui::{AnyElement, App, Div, ElementId, SharedString, Stateful, Window, div, prelude::*, px};
use crate::style::lss::{PartId, PartView, box_shadows};

use crate::controls::button::{
    ButtonContentContext, ButtonContentFace, ButtonRenderModel, ButtonTemplate, button_content_context,
};
use crate::controls::button_family::ButtonFamilyRole;
use crate::controls::choice::styled::{
    ChoiceData, StyledChoiceTemplate, focus_adorner, hsl, label_style, length, transparent,
};
use crate::controls::switch::{SwitchData, SwitchOrientation};
use crate::infra::shadow_layout::should_paint_shadow;
use crate::infra::template::TemplateWithModifiers;
use crate::theme::snap_to_pixel;

/// A switch template whose values come from `.lss` files.
pub type StyledSwitchTemplate = StyledChoiceTemplate<SwitchData>;

impl ChoiceData for SwitchData {
    const CONTROL: &'static str = "switch";
    const ON_STATE: &'static str = "checked";

    fn is_on(&self) -> bool {
        self.checked
    }

    fn progress(&self) -> f32 {
        self.progress
    }

    fn toward(on: bool) -> Self {
        SwitchData::new(on)
    }

    fn root_id(id: &SharedString) -> ElementId {
        (id.clone(), 0usize).into()
    }

    fn render(
        template: &StyledChoiceTemplate<Self>,
        model: &ButtonRenderModel<Self>,
        window: &mut Window,
        cx: &mut App,
    ) -> Stateful<Div> {
        let progress = model.data.progress.clamp(0.0, 1.0);
        let scale_factor = window.scale_factor();
        let (animated, settled) = template.resolve_pair(model, scale_factor);
        let root = settled.root();
        let focus = focus_adorner(root);
        let focus_ring_extent = focus.extent();
        let focus_color = hsl(root.focus_border()).unwrap_or_else(transparent);
        let focused = model.state.focused && !model.state.disabled;
        let border_width = length(root, "border_width");
        let gap = root.gap().unwrap_or(0.0);

        // `.lss` sizes, then the instance's model overrides.
        let snap = |v: f32| snap_to_pixel(v, scale_factor);
        let track_width = model.switch_track_width.map(snap).unwrap_or_else(|| length(root, "track_width"));
        let track_height = model.switch_track_height.map(snap).unwrap_or_else(|| length(root, "track_height"));
        let thumb_size = model.switch_thumb_size.map(snap).unwrap_or_else(|| length(root, "thumb_size"));
        let track_padding = length(root, "track_padding");
        let track_length = snap(track_width + model.switch_track_width_extra);
        let (track_width, track_height) = match model.switch_orientation {
            SwitchOrientation::Horizontal => (track_length, track_height),
            SwitchOrientation::Vertical => (track_height, track_length),
        };
        let track_radius = model.radius_override.get().unwrap_or_else(|| length(root, "track_radius"));
        let thumb_radius = track_radius.min(thumb_size * 0.5);

        let horizontal = matches!(model.switch_orientation, SwitchOrientation::Horizontal);
        let on = model.data.checked;

        let animated_track = animated.part(PartId::new("track"));
        let animated_thumb = animated.part(PartId::new("thumb"));
        let track_background = hsl(animated_track.background()).unwrap_or_else(transparent);
        let track_border = hsl(animated_track.border()).unwrap_or_else(transparent);
        let (label_color, typography, font_family) = label_style(settled.part(PartId::new("label")));

        let mut thumb = div()
            .id("thumb")
            .flex_none()
            .size(px(thumb_size))
            .flex()
            .items_center()
            .justify_center()
            .bg(hsl(animated_thumb.background()).unwrap_or_else(transparent))
            .border(px(border_width))
            .border_color(hsl(animated_thumb.border()).unwrap_or_else(transparent))
            .rounded(px(thumb_radius));
        if let Some(shadow) = painted_shadow(settled.part(PartId::new("thumb")), model.elevation, model.state.disabled)
        {
            thumb = thumb.shadow(shadow);
        }

        let content_look = ButtonContentFace {
            background: track_background,
            foreground: label_color,
            muted_foreground: label_color,
            border: Some(track_border),
            typography,
            font_family: font_family.clone(),
            radius: track_radius,
            gap,
            height: track_height,
            icon_size: thumb_size,
        };
        let content_model = button_content_context(model, content_look);
        if let Some(content) = &model.switch_thumb_content {
            thumb = thumb.child(content(&content_model, cx));
        }

        // The track is as long as `.lss` says, or as long as its content needs: the thumb's room
        // plus the content, whichever way the switch is set (see `track_content_cell`).
        let mut track_visual = div().id("track").relative().flex().bg(track_background).border(px(border_width));
        track_visual = if horizontal {
            track_visual.min_w(px(track_width)).h(px(track_height))
        } else {
            track_visual.flex_col().w(px(track_width)).min_h(px(track_height))
        };
        // Clipped to the track's rounded ends, so content never shows outside them.
        track_visual = track_visual.border_color(track_border).rounded(px(track_radius)).overflow_hidden();
        if let Some(content) = &model.switch_track_content {
            let other = ButtonContentContext { data: SwitchData::new(!on), ..content_model.clone() };
            let shown = content(&content_model, cx);
            let hidden = content(&other, cx);
            let thumb_zone = thumb_size + 2.0 * track_padding;
            // The thumb is at the start of the track when off (horizontal) or on (vertical).
            let thumb_first = on != horizontal;
            track_visual = track_visual.child(track_content_cell(shown, hidden, thumb_zone, thumb_first, horizontal));
        }
        // The thumb slides in flow, inside the border: the free room is split before and after it
        // in proportion to its progress, so it always keeps `track_padding` from the track's ends.
        let (before, after) = if horizontal {
            (progress, 1.0 - progress)
        } else {
            (1.0 - progress, progress)
        };
        let room = |grow: f32| div().flex_grow(grow).flex_basis(px(0.));
        let mut thumb_layer = div().absolute().top_0().right_0().bottom_0().left_0().flex().items_center();
        thumb_layer = if horizontal {
            thumb_layer.px(px(track_padding))
        } else {
            thumb_layer.flex_col().py(px(track_padding))
        };
        track_visual = track_visual.child(thumb_layer.child(room(before)).child(thumb).child(room(after)));
        // Each part draws its own shadow: `track.shadow` around the track, `thumb.shadow` under the thumb.
        if let Some(shadow) = painted_shadow(settled.part(PartId::new("track")), model.elevation, model.state.disabled)
        {
            track_visual = track_visual.shadow(shadow);
        }

        let track = div().relative().child(track_visual);
        let track = if focus_ring_extent > 0.0 {
            // The slot is as long as the track needs (the `.lss` length is only its minimum), so a
            // track grown to fit its content keeps the room it needs.
            let slot = div().id("track-slot").relative().flex().items_center().justify_center();
            let slot = if horizontal {
                slot.min_w(px(track_width + focus_ring_extent * 2.0)).h(px(track_height + focus_ring_extent * 2.0))
            } else {
                slot.w(px(track_width + focus_ring_extent * 2.0)).min_h(px(track_height + focus_ring_extent * 2.0))
            };
            slot.child(track).child(focus.overlay(focus_color, focused, track_radius, false)).into_any_element()
        } else {
            track.into_any_element()
        };

        let mut control = div().id(Self::root_id(&model.id)).relative().flex().items_center().rounded(px(track_radius));
        if matches!(model.role, ButtonFamilyRole::Icon) {
            control = control.child(track);
        } else {
            let baseline = length(root, "label_baseline_shift");
            let label = div().mt(px(baseline)).child((model.content)(&content_model, cx));
            control = control
                .gap(px(gap))
                .text_color(label_color)
                .text_size(px(typography.size))
                .line_height(px(typography.line_height))
                .font_family(font_family)
                .font_weight(typography.weight)
                .child(track)
                .child(label);
        }

        let mut root_element = template.apply_modifiers(control, model);
        root_element = crate::style::fade(root_element, root.opacity());
        if !model.state.disabled {
            root_element = root_element.cursor_pointer();
        }
        root_element
    }
}

/// The track's content, in flow so it sizes the track: beside a zone that holds the thumb's room.
///
/// Both states' content is laid out in the same box and only the current one is shown, so the
/// track is as long as the longer of the two and never changes length when the switch toggles.
fn track_content_cell(
    shown: AnyElement,
    hidden: AnyElement,
    thumb_zone: f32,
    thumb_first: bool,
    horizontal: bool,
) -> Div {
    // Both contents in one box, so it is as long as the longer. The hidden one has no thickness (and
    // no opacity), so it adds length only. (A one-cell grid would do this for icons of a fixed size, but
    // gives text no width.)
    let stack = if horizontal {
        div()
            .flex()
            .flex_col()
            .items_center()
            .child(shown)
            .child(div().h(px(0.)).opacity(0.0).child(hidden))
    } else {
        div().flex().items_center().child(shown).child(div().w(px(0.)).opacity(0.0).child(hidden))
    };
    let cell = div().flex_grow(1.).flex().items_center().justify_center().child(stack);
    let zone = if horizontal {
        div().flex_none().w(px(thumb_zone))
    } else {
        div().flex_none().h(px(thumb_zone))
    };
    let row = div().flex_grow(1.).flex();
    let row = if horizontal { row } else { row.flex_col() };
    if thumb_first {
        row.child(zone).child(cell)
    } else {
        row.child(cell).child(zone)
    }
}

/// A part's `shadow` as it is painted: none when the instance has elevation off, is disabled, or the
/// part has no shadow layers.
fn painted_shadow(part: PartView<'_>, elevation: bool, disabled: bool) -> Option<Vec<gpui::BoxShadow>> {
    let layers = part.shadow()?;
    should_paint_shadow(elevation, disabled, !layers.is_empty()).then(|| box_shadows(layers))
}

/// The SDK's default switch template: the SDK's `.lss` files alone.
pub fn default_template() -> std::sync::Arc<dyn ButtonTemplate<SwitchData>> {
    static TEMPLATE: std::sync::OnceLock<std::sync::Arc<dyn ButtonTemplate<SwitchData>>> = std::sync::OnceLock::new();
    TEMPLATE.get_or_init(|| std::sync::Arc::new(StyledSwitchTemplate::sdk())).clone()
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use gpui::IntoElement;

    use super::*;

    #[test]
    fn styled_switch_layout_is_stable_across_states_orientations_and_scales() {
        for role in [ButtonFamilyRole::Text, ButtonFamilyRole::Icon] {
            for orientation in [SwitchOrientation::Horizontal, SwitchOrientation::Vertical] {
                // With track content too, whose size differs between the states: the track takes the
                // larger of the two, so it keeps its length when the switch toggles.
                for with_content in [false, true] {
                    let template = StyledSwitchTemplate::sdk();
                    crate::infra::focus_adorner::testing::assert_stable_layout(move |state, on, window, cx| {
                        let mut model = ButtonRenderModel {
                            data: SwitchData::new(on),
                            state,
                            role,
                            switch_orientation: orientation,
                            ..Default::default()
                        };
                        if with_content {
                            model.switch_track_content = Some(std::sync::Arc::new(|model, _| {
                                let length = if model.data.checked { 60.0 } else { 20.0 };
                                div().w(px(length)).h(px(length)).into_any_element()
                            }));
                        }
                        template.render(&model, window, cx).into_any_element()
                    });
                }
            }
        }
    }
}

#[cfg(test)]
mod shadow_tests {
    use crate::style::lss::{Source, Theme, Value};

    use super::*;
    use crate::style::fixture;

    fn switch(theme: &Theme, states: &[&str]) -> std::sync::Arc<crate::style::lss::Resolved> {
        theme.resolve(&theme.key_named("switch", &[], states).expect("key"))
    }

    /// The SDK track reads the control elevation; the thumb has no shadow unless a look sets one.
    #[test]
    fn sdk_switch_shadows_the_track_not_the_thumb() {
        for theme in fixture::themes() {
            fixture::assert_reads(&theme, "switch", &[], "track", "shadow", "elevation.control");
            let resolved = switch(&theme, &[]);
            assert!(painted_shadow(resolved.part(PartId::new("thumb")), true, false).is_none(), "no thumb shadow");
            assert!(painted_shadow(resolved.part(PartId::new("track")), true, false).is_some(), "a track shadow");
        }
    }

    /// A look that sets `thumb.shadow` gets it painted on the thumb, unless elevation is off or the
    /// switch is disabled; the track keeps its own shadow.
    #[test]
    fn a_thumb_shadow_is_painted_on_the_thumb() {
        let theme = fixture::light();
        let sheet = theme
            .stylesheet()
            .with_source("app", Source::new("lifted.lss", "switch { part thumb { shadow = elevation.menu } }"))
            .expect("compiles");
        let theme = theme.with_stylesheet(&sheet).expect("binds");
        let resolved = switch(&theme, &[]);
        let thumb = resolved.part(PartId::new("thumb"));
        let menu_layers = match fixture::token(&theme, "elevation.menu", "shadow") {
            Value::Shadow(layers) => layers.len(),
            other => panic!("a shadow: {other:?}"),
        };
        assert_eq!(painted_shadow(thumb, true, false).map(|s| s.len()), Some(menu_layers));
        assert!(painted_shadow(thumb, false, false).is_none(), "elevation off");
        assert!(painted_shadow(thumb, true, true).is_none(), "disabled");
        assert!(
            painted_shadow(resolved.part(PartId::new("track")), true, false).is_some(),
            "the track keeps its shadow"
        );
    }
}
