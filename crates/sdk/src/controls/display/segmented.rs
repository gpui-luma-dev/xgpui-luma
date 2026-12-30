//! The segmented choice read from `.lss` (issue #285): `segmented.lss`, and its presentation for a
//! radio group (issue #409): one track holding equal segments, the chosen one marked.

use crate::controls::control_group::{
    ControlGroupItemHandlerExt, ControlGroupItemLike, ControlGroupTemplate, ControlGroupItemRenderModel,
    ControlGroupRenderModel,
};
use crate::controls::radio_group::{horizontal_radio_group, horizontal_radio_item};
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
/// from the group's item template, or the resolved title when there is none. Descriptions are
/// exposed to assistive technology without adding a second line. A group with an item element
/// template draws each segment with that instead, at an equal share of the track. Use it as a radio group's
/// template (`radio_group::horizontal(..).single_required().template(segmented_template(..))`).
pub fn segmented_template<T: ControlGroupItemLike + 'static>(styled: StyledSegmented) -> ControlGroupTemplate<T> {
    std::sync::Arc::new(move |model, handlers, window, cx| {
        let segments = model
            .items
            .iter()
            .zip(handlers.into_item_handlers())
            .map(|(item, handlers)| {
                render_segment(model, item, &styled, window, cx)
                    .when(item.enabled, |segment| segment.cursor_pointer())
                    .control_group_item_bindings(handlers, item.enabled)
            })
            .collect::<Vec<_>>();
        let track_style = styled.resolve_track();
        let track = track_style.root();
        let border_width = track.number("border_width");
        horizontal_radio_group(model)
            .items_center()
            .p(px(track.number("padding")))
            .gap(px(track.number("gap")))
            .when(border_width > 0.0, |group| group.border(px(border_width)).border_color(track.color("border")))
            .rounded(px(track.number("radius")))
            .bg(track.color("background"))
            .children(segments)
    })
}

fn render_segment<T: ControlGroupItemLike>(
    model: &ControlGroupRenderModel<'_, T>,
    item: &ControlGroupItemRenderModel<'_, T>,
    styled: &StyledSegmented,
    window: &mut gpui::Window,
    cx: &mut gpui::App,
) -> gpui::Stateful<gpui::Div> {
    let element = if let Some(template) = model.item_element_template {
        template(item, model.item_template, window, cx)
    } else {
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
            None => div().min_w_0().truncate().child(item.label.title.clone()).into_any_element(),
        };
        div()
            .id(format!("{}-{}", model.id, item.item.id()))
            .debug_selector(|| format!("{}-{}", model.id, item.item.id()))
            .flex()
            .items_center()
            .justify_center()
            .min_w_0()
            .h(px(segment.number("height")))
            .px(px(segment.number("padding_x")))
            .rounded(px(segment.number("radius")))
            .border_1()
            .border_color(segment_border(&resolved, state))
            .bg(segment.color("background"))
            .when_some(segment.box_shadow_opt(), |segment, shadow| segment.shadow(shadow))
            .text_size(px(typography.size))
            .line_height(px(typography.line_height))
            .text_color(segment.color("foreground"))
            .child(content)
    };
    horizontal_radio_item(element, item, cx)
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

    #[test]
    fn segments_expose_radio_names_descriptions_and_checked_state() {
        use crate::infra::label::{Label, UiText};
        use gpui::{Element, Role, Toggled, accesskit::Node};

        let mut app = TestAppContext::single();
        let (_, cx) = app.add_window_view(|_, cx| {
            let styled = StyledSegmented::sdk();
            let track = segmented_template(styled.clone());
            Host(
                radio_group::horizontal("alignment")
                    .items([
                        ControlGroupItem::new("a").label(
                            Label::new(UiText::localized(|_| "يسار".into())).description("محاذاة النص إلى اليسار"),
                        ),
                        ControlGroupItem::new("b").aria_label(UiText::localized(|_| "وسط".into())),
                        ControlGroupItem::new("private-id"),
                    ])
                    .selected("b")
                    .with_template(move |model, handlers, window, cx| {
                        let root = track(model, handlers, window, cx);
                        assert_eq!(root.a11y_role(), Some(Role::RadioGroup));
                        for (index, name, description, checked) in [
                            (0, Some("يسار"), Some("محاذاة النص إلى اليسار"), Toggled::False),
                            (1, Some("وسط"), None, Toggled::True),
                            (2, None, None, Toggled::False),
                        ] {
                            let row = render_segment(model, &model.items[index], &styled, window, cx);
                            assert_eq!(row.a11y_role(), Some(Role::RadioButton));
                            let mut node = Node::new(Role::RadioButton);
                            row.write_a11y_info(&mut node);
                            assert_eq!(node.label(), name);
                            assert_eq!(node.description(), description);
                            assert_eq!(node.toggled(), Some(checked));
                            assert_eq!(node.position_in_set(), Some(index));
                        }
                        root
                    })
                    .spawn(cx),
            )
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("alignment-a").is_some());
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

    /// A track's outline and inset move the segments in from its edge.
    #[test]
    fn a_track_border_and_padding_inset_the_segments() {
        use crate::look::{SdkLook, SdkLookSource};
        use crate::style::lss::Source;
        use crate::theme::ThemeMode;

        struct App(&'static str);
        impl SdkLookSource for App {
            fn layer(&self, _: ThemeMode) -> Vec<Source> {
                vec![Source::new("app.lss", self.0)]
            }
        }

        let selected_x = |lss: &'static str| {
            let look = SdkLook::with_source(ThemeMode::Light, std::sync::Arc::new(App(lss))).unwrap();
            let styled = look.segmented();
            let fill = styled
                .resolve_segment(SegmentState { selected: true, ..Default::default() })
                .part(PartId::new("item"))
                .color("background");
            let mut app = TestAppContext::single();
            let (_, cx) = app.add_window_view(|_, cx| {
                Host(
                    radio_group::horizontal("segmented")
                        .single_required()
                        .items([ControlGroupItem::new("a").label("Alpha")])
                        .selected("a")
                        .template(segmented_template(styled.clone()))
                        .spawn(cx),
                )
            });
            cx.run_until_parked();
            quads_filled_with(cx, fill)[0]
        };

        let flush = selected_x("");
        let inset = selected_x("segmented { part root { padding = exact(4)  border_width = exact(1) } }");
        assert_eq!(inset - flush, 5.);
    }

    /// The group templates that draw their own items still hand an item to a custom element template, and the
    /// element it returns takes the group's input (#409).
    #[test]
    fn segmented_and_radio_row_templates_honor_an_item_element_template() {
        use crate::controls::control_group::{ControlGroupItemElementTemplate, ControlGroupTemplate};
        use crate::controls::radio_button::default_radio_button_template;
        use crate::controls::radio_group::radio_group_buttons_template;

        let templates: [(&str, ControlGroupTemplate<ControlGroupItem>); 2] = [
            ("segmented", segmented_template(StyledSegmented::sdk())),
            ("radio rows", radio_group_buttons_template(default_radio_button_template())),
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
