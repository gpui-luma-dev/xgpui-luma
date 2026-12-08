//! The segmented choice read from `.lss` (issue #285): `segmented.lss`, and its presentation for a
//! radio group (issue #409): one track holding equal segments, the chosen one marked.

use crate::controls::control_group::{ControlGroupItemHandlerExt, ControlGroupItemLike, ControlGroupTemplate};
use crate::style::StyleStates;
use crate::theme::InteractionState;
use crate::style::PartRead;
use gpui::{Hsla, IntoElement, div, prelude::*, px};
use crate::style::lss::PartId;

use crate::style::StyleBinding;

/// A segment's states.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SegmentState {
    pub selected: bool,
    pub hovered: bool,
    pub pressed: bool,
    pub focus_visible: bool,
    pub disabled: bool,
}

/// The segmented choice's `.lss` values for one binding (the `segmented` control).
#[derive(Clone)]
pub struct StyledSegmented {
    binding: StyleBinding,
}

impl StyledSegmented {
    pub fn new(binding: StyleBinding) -> Self {
        Self { binding }
    }

    /// The SDK alone.
    pub fn sdk() -> Self {
        Self::new(StyleBinding::sdk("segmented"))
    }

    /// The track's style (#433): read its root.
    pub fn resolve_track(&self) -> std::sync::Arc<crate::style::lss::Resolved> {
        self.binding.resolve(&[], 1.0)
    }

    /// A segment's style in `state` (#433): read its `item` part, and while focus is visible the root's
    /// `focus_border` for its edge (see [`segment_border`]).
    pub fn resolve_segment(&self, state: SegmentState) -> std::sync::Arc<crate::style::lss::Resolved> {
        // The focus ring is drawn from `focus_visible`, not a style state.
        let interaction = InteractionState {
            hovered: state.hovered,
            pressed: state.pressed,
            disabled: state.disabled,
            ..InteractionState::default()
        };
        self.binding.resolve_states(StyleStates::new(interaction).selected(state.selected), 1.0)
    }
}

/// A segment's edge in `state`, from its resolved style (see [`StyledSegmented::resolve_segment`]): the focus
/// ring while focus is visible, else the `item` part's border.
pub fn segment_border(resolved: &crate::style::lss::Resolved, state: SegmentState) -> Hsla {
    if state.focus_visible {
        resolved.root().color("focus_border")
    } else {
        resolved.part(PartId::new("item")).color("border")
    }
}

/// A group template that draws its items as segments in one shared track (a segmented control).
///
/// Selection, keyboard and focus stay the control group's; this only draws. Colors and geometry
/// come from `styled` (`segmented.lss`, so a look supplies only that file), and each item's content
/// from the group's item template, or its label when there is none. A group with an item element
/// template draws each segment with that instead, at an equal share of the track. Use it as a radio group's
/// template (`radio_group::horizontal(..).single_required().template(segmented_template(..))`).
pub fn segmented_template<T: ControlGroupItemLike + 'static>(styled: StyledSegmented) -> ControlGroupTemplate<T> {
    std::sync::Arc::new(move |model, handlers, window, cx| {
        let segments = model
            .items
            .iter()
            .zip(handlers.into_item_handlers())
            .map(|(item, handlers)| {
                if let Some(element_template) = model.item_element_template {
                    return element_template(item, model.item_template, window, cx)
                        .flex_1()
                        .when(item.enabled, |segment| segment.cursor_pointer())
                        .control_group_item_handlers(handlers);
                }
                let state = SegmentState {
                    selected: item.selected,
                    hovered: item.state.hovered,
                    pressed: item.state.pressed,
                    focus_visible: item.state.focus_visible,
                    disabled: item.state.disabled,
                };
                let resolved = styled.resolve_segment(state);
                let segment = resolved.part(PartId::new("item"));
                let typography = segment.typography(14.0, 20.0);
                let content = match model.item_template {
                    Some(template) => template(item, window, cx),
                    None => div().child(item.item.label().clone()).into_any_element(),
                };
                div()
                    .id(format!("{}-{}", model.id, item.item.id()))
                    .flex()
                    .items_center()
                    .justify_center()
                    .flex_1()
                    .h(px(segment.number("height")))
                    .px(px(segment.number("padding_x")))
                    .rounded(px(segment.number("radius")))
                    .border_1()
                    .border_color(segment_border(&resolved, state))
                    .bg(segment.color("background"))
                    .text_size(px(typography.size))
                    .line_height(px(typography.line_height))
                    .text_color(segment.color("foreground"))
                    .when(item.enabled, |segment| segment.cursor_pointer())
                    .child(content)
                    .control_group_item_handlers(handlers)
            })
            .collect::<Vec<_>>();
        let track_style = styled.resolve_track();
        let track = track_style.root();
        div()
            .id(model.id.clone())
            .flex()
            .items_center()
            .rounded(px(track.number("radius")))
            .bg(track.color("background"))
            .children(segments)
    })
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use gpui::{Context, Render, TestAppContext, Window};

    use super::*;
    use crate::controls::control_group::ControlGroupItem;
    use crate::controls::radio_group::{self, RadioGroup};

    struct Host(RadioGroup<ControlGroupItem>);

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().w(px(300.)).child(self.0.clone())
        }
    }

    /// The x of every painted quad filled with `color`, left to right, in logical pixels.
    fn quads_filled_with(cx: &mut gpui::VisualTestContext, color: Hsla) -> Vec<f32> {
        cx.update(|window, _| {
            let scale = window.scale_factor();
            let mut xs: Vec<f32> = window
                .painted_quads()
                .iter()
                .filter(|quad| quad.background.as_solid() == Some(color))
                .map(|quad| quad.bounds.origin.x.as_f32() / scale)
                .collect();
            xs.sort_by(f32::total_cmp);
            xs
        })
    }

    /// The segmented template draws the chosen segment in the `:selected` fill and moves it when the
    /// selection changes; the other segments keep the plain one (#409).
    #[test]
    fn the_selected_segment_is_filled_and_follows_the_selection() {
        let styled = StyledSegmented::sdk();
        let fill = |selected| {
            styled
                .resolve_segment(SegmentState { selected, ..Default::default() })
                .part(PartId::new("item"))
                .color("background")
        };
        let (selected_fill, plain_fill) = (fill(true), fill(false));
        assert_ne!(selected_fill, plain_fill, "the SDK's selected and plain segments differ");

        let mut app = TestAppContext::single();
        let (host, cx) = app.add_window_view(|_, cx| {
            Host(
                radio_group::horizontal("segmented")
                    .single_required()
                    .items([ControlGroupItem::new("a").label("Alpha"), ControlGroupItem::new("b").label("Beta")])
                    .selected("b")
                    .template(segmented_template(StyledSegmented::sdk()))
                    .spawn(cx),
            )
        });
        cx.run_until_parked();

        let at_b = quads_filled_with(cx, selected_fill);
        assert_eq!(at_b.len(), 1, "one segment is selected");

        host.update(cx, |host, cx| host.0.update(cx, |group, cx| group.set_selected("a", cx)));
        cx.run_until_parked();
        let at_a = quads_filled_with(cx, selected_fill);
        assert_eq!(at_a.len(), 1, "still one segment is selected");
        assert!(at_a[0] < at_b[0], "the selected fill moved from the second segment to the first");
    }

    /// The group templates that draw their own items still hand an item to a custom element template, and the
    /// element it returns takes the group's input (#409).
    #[test]
    fn segmented_and_radio_row_templates_honor_an_item_element_template() {
        use crate::controls::control_group::{ControlGroupItemElementTemplate, ControlGroupTemplate};
        use crate::controls::radio_button::default_radio_button_template;
        use crate::controls::radio_group::{RadioGroupLayout, radio_group_buttons_template};

        let templates: [(&str, ControlGroupTemplate<ControlGroupItem>); 2] = [
            ("segmented", segmented_template(StyledSegmented::sdk())),
            (
                "radio rows",
                radio_group_buttons_template(default_radio_button_template(), RadioGroupLayout::Horizontal),
            ),
        ];
        for (name, template) in templates {
            let element: ControlGroupItemElementTemplate<ControlGroupItem> = std::sync::Arc::new(|item, _, _, _| {
                let id = item.item.id().clone();
                div().id(id.clone()).debug_selector(move || format!("custom-{id}")).size(px(20.))
            });
            let mut app = TestAppContext::single();
            let (host, cx) = app.add_window_view(|_, cx| {
                Host(
                    radio_group::horizontal("custom")
                        .single_required()
                        .items([ControlGroupItem::new("a"), ControlGroupItem::new("b")])
                        .selected("a")
                        .item_element_template(element)
                        .template(template)
                        .spawn(cx),
                )
            });
            cx.run_until_parked();
            let at = cx.debug_bounds("custom-b").unwrap_or_else(|| panic!("{name} draws the custom element")).center();
            cx.simulate_click(at, Default::default());
            cx.run_until_parked();
            host.update(cx, |host, cx| assert_eq!(host.0.read(cx).selected_id(cx).as_deref(), Some("b"), "{name}"));
        }
    }

    /// Content that notes the text color around it when drawn.
    #[derive(IntoElement)]
    struct Probe(std::sync::Arc<std::sync::Mutex<Option<Hsla>>>);

    impl gpui::RenderOnce for Probe {
        fn render(self, window: &mut Window, _: &mut gpui::App) -> impl IntoElement {
            *self.0.lock().unwrap() = Some(window.text_style().color);
            div()
        }
    }

    /// A segment draws the disabled state it is given, so a state override shows on an enabled group (#409).
    #[test]
    fn a_segment_draws_its_given_disabled_state() {
        use crate::controls::control_group::{ControlGroupItemRenderModel, make_control_group_item_template};
        use crate::infra::state::CompositeItemState;

        let seen = std::sync::Arc::<std::sync::Mutex<Option<Hsla>>>::default();
        let probe = seen.clone();
        let mut app = TestAppContext::single();
        let (host, cx) = app.add_window_view(|_, cx| {
            let content =
                make_control_group_item_template(move |_: &ControlGroupItemRenderModel<'_, ControlGroupItem>, _, _| {
                    Probe(probe.clone())
                });
            Host(
                radio_group::horizontal("segmented")
                    .items([ControlGroupItem::new("a")])
                    .item_template(content)
                    .template(segmented_template(StyledSegmented::sdk()))
                    .spawn(cx),
            )
        });
        let foreground = |disabled| {
            StyledSegmented::sdk()
                // The group's only item is selected.
                .resolve_segment(SegmentState { selected: true, disabled, ..Default::default() })
                .part(PartId::new("item"))
                .color("foreground")
        };
        cx.run_until_parked();
        assert_eq!(*seen.lock().unwrap(), Some(foreground(false)));

        host.update(cx, |host, cx| {
            host.0.update(cx, |group, cx| {
                group.set_item_state_override(
                    Some(std::sync::Arc::new(|_: &gpui::SharedString, state: CompositeItemState| CompositeItemState {
                        disabled: true,
                        ..state
                    })),
                    cx,
                )
            })
        });
        cx.run_until_parked();
        assert_eq!(*seen.lock().unwrap(), Some(foreground(true)));
    }

    /// Every segment state keeps its content readable on its fill, in both modes.
    #[test]
    fn segment_content_stands_out_from_its_fill_in_every_state() {
        for mode in ["light", "dark"] {
            let theme = crate::style::default_theme().with_mode(mode).unwrap();
            let styled = StyledSegmented::new(StyleBinding::new("segmented", crate::style::ThemeSource::Fixed(theme)));
            for selected in [false, true] {
                for state in [
                    SegmentState::default(),
                    SegmentState { hovered: true, ..Default::default() },
                    SegmentState { hovered: true, pressed: true, ..Default::default() },
                    SegmentState { disabled: true, ..Default::default() },
                ] {
                    let state = SegmentState { selected, ..state };
                    let resolved = styled.resolve_segment(state);
                    let item = resolved.part(PartId::new("item"));
                    let contrast = (item.color("background").l - item.color("foreground").l).abs();
                    // Disabled text is meant to be faint, but not gone.
                    assert!(contrast >= 0.2, "{mode} {state:?}: lightness contrast {contrast}");
                }
            }
        }
    }
}
