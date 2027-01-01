//! The app's joined toggle group, drawn after Radix's toggle group: a bordered surface frame with a
//! gray edge, adjoining toggle faces split by gray separators, a gray face that tints on hover, and an
//! accent tint when selected. Built on the SDK's group and toggle engines, with colors from [`Look`].

use std::sync::Arc;

use gpui::{AnyElement, App, Window, div, prelude::*, px};
use xgpui_luma::controls::button::{ButtonRenderModel, ButtonTemplate, StyledButtonTemplate};
use xgpui_luma::controls::control_group::{
    ControlGroupItemLike, ControlGroupItemTemplate, ControlGroupLayout, ControlGroupTemplate,
    animated_toggle_button_item_template, control_group_item_layout_template,
};
use xgpui_luma::controls::toggle::ToggleData;
use xgpui_luma::infra::focus_adorner::FocusAdorner;
use xgpui_luma::infra::label::{ReadingDirection, ResolvedLabel};
use xgpui_luma::infra::popup_placement::LayoutDirection;
use xgpui_luma::style::PartRead;
use xgpui_luma::style::lss::{Color, Overrides, PartId, Prop, Value};
use xgpui_luma::theme::InteractionState;

use super::{ColorVizLookExt, Look, ScaleFamily};

/// Radix's group and face corner radius.
const RADIUS: f32 = 4.0;

fn reverse_row(layout: ControlGroupLayout, cx: &App) -> bool {
    layout == ControlGroupLayout::Horizontal && ReadingDirection::of(cx) == LayoutDirection::RightToLeft
}

impl Look {
    /// The group frame: a surface with a gray 6 edge and 4 px corners, no shadow.
    pub(crate) fn control_group_template<T>(&self) -> ControlGroupTemplate<T>
    where
        T: ControlGroupItemLike + 'static,
    {
        let look = self.clone();
        let template = control_group_item_layout_template(move |items, model, _, cx| {
            let gray = |step| look.resolve_step(ScaleFamily::Gray, step).hsla();
            div()
                .relative()
                .flex()
                .items_center()
                // A row too narrow for its faces (long translations) continues on the next one.
                .when(model.layout != ControlGroupLayout::Vertical, |shell| shell.flex_wrap().max_w_full())
                .when(model.layout == ControlGroupLayout::Vertical, |shell| shell.flex_col().items_stretch())
                .when(reverse_row(model.layout, cx), |shell| shell.flex_row_reverse())
                .rounded(px(RADIUS))
                .bg(look.chrome().panel_background)
                .border(px(1.0))
                .border_color(gray(6))
                // Each in a column, so a face in a vertical group can take the frame's width.
                .children(items.into_elements().map(|item| div().flex_none().flex().flex_col().child(item)))
        });
        Arc::new(move |model, handlers, window, cx| template(model, handlers, window, cx).flex().items_start())
    }

    /// Joined toggle faces; `content` receives the item and its label resolved for this render.
    pub(crate) fn group_item_template<T>(
        &self,
        content: impl Fn(&T, &ResolvedLabel) -> AnyElement + Send + Sync + 'static,
    ) -> ControlGroupItemTemplate<T>
    where
        T: ControlGroupItemLike + Clone + 'static,
    {
        let look = self.clone();
        let content = Arc::new(content);
        xgpui_luma::controls::control_group::make_control_group_item_template::<T, _, _>(move |item, window, cx| {
            // Separators, outer corners and focus rings belong to physical edges.
            let first = item.index == 0;
            let last = item.index + 1 == item.sibling_count;
            let (first, last) = if reverse_row(item.layout, cx) {
                (last, first)
            } else {
                (first, last)
            };
            let template = Arc::new(JoinedToggleTemplate { look: look.clone(), first, last, layout: item.layout });
            let content = content.clone();
            let label = item.label.clone();
            animated_toggle_button_item_template(template, false, move |item: &T| content(item, &label))(
                item, window, cx,
            )
        })
    }
}

struct JoinedToggleTemplate {
    look: Look,
    first: bool,
    last: bool,
    layout: ControlGroupLayout,
}

impl JoinedToggleTemplate {
    /// Face colors by state: surface and gray text at rest, tinted on hover and press, an accent
    /// tint when selected, and gray 8 text when disabled.
    fn colors(&self, selected: bool, state: InteractionState) -> (gpui::Hsla, gpui::Hsla) {
        let gray = |step| self.look.resolve_step(ScaleFamily::Gray, step).hsla();
        let accent = |step| self.look.resolve_step(ScaleFamily::Color, step).hsla();
        let surface = self.look.chrome().panel_background;
        if state.disabled {
            return (surface, gray(8));
        }
        let hovered = state.hovered || state.focused;
        match (selected, state.pressed, hovered) {
            (true, true, _) => (accent(5), accent(11)),
            (true, false, true) => (accent(4), accent(11)),
            (true, false, false) => (accent(3), accent(11)),
            (false, true, _) => (gray(4), gray(11)),
            (false, false, true) => (gray(3), gray(11)),
            (false, false, false) => (surface, gray(11)),
        }
    }
}

impl ButtonTemplate<ToggleData> for JoinedToggleTemplate {
    fn render(
        &self,
        model: &ButtonRenderModel<ToggleData>,
        window: &mut Window,
        cx: &mut App,
    ) -> gpui::Stateful<gpui::Div> {
        let (background, foreground) = self.colors(model.data.selected, model.state);
        let root = PartId::ROOT;
        let clear = xgpui_luma::style::lss_color(gpui::transparent_black());
        let template = StyledButtonTemplate::<ToggleData>::live(self.look.provider()).with_overrides(
            &Overrides::new()
                .set(root, Prop::<Color>::new("background"), xgpui_luma::style::lss_color(background))
                .set(root, Prop::<Color>::new("foreground"), xgpui_luma::style::lss_color(foreground))
                .set(root, Prop::<Color>::new("border"), clear)
                .set(root, Prop::<Color>::new("focus_border"), clear)
                .set(root, Prop::<Value>::new("shadow"), Value::Shadow(Vec::new().into())),
        );
        let resolved = template.resolve_face(model.role, model.state, window.scale_factor());
        let height = resolved.root().number("height");
        let text_padding = px(((height - 16.0) / 2.0 + 8.0).clamp(8.0, 16.0));
        let model = ButtonRenderModel {
            id: model.id.clone(),
            data: model.data,
            content: model.content.clone(),
            role: model.role,
            state: model.state,
            compact: true,
            elevation: false,
            round: false,
            radius_override: std::cell::Cell::new(Some(RADIUS)),
            ..Default::default()
        };
        let (first, last) = (self.first, self.last);
        let vertical = self.layout == ControlGroupLayout::Vertical;
        let radius = px(RADIUS);
        let separator = !last;
        let border = self.look.resolve_step(ScaleFamily::Gray, 6).hsla();
        let focus_color = self.look.colors().accent;
        let focus = FocusAdorner::new(self.look.metrics().focus);
        let outset = px(focus.width);
        let focus_radius = radius + outset;
        let outline = focus
            .overlay(focus_color, model.state.focused && !model.state.disabled, 0.0, true)
            .top(-outset)
            .right(-outset)
            .bottom(-outset)
            .left(-outset)
            .when(first && !vertical, |ring| ring.rounded_tl(focus_radius).rounded_bl(focus_radius))
            .when(last && !vertical, |ring| ring.rounded_tr(focus_radius).rounded_br(focus_radius))
            .when(first && vertical, |ring| ring.rounded_tl(focus_radius).rounded_tr(focus_radius))
            .when(last && vertical, |ring| ring.rounded_bl(focus_radius).rounded_br(focus_radius));
        template
            .with_modifier(move |face, _| {
                face.border_0()
                    .rounded_none()
                    .min_w(px(height))
                    .px(text_padding)
                    .text_color(foreground)
                    .when(vertical, |face| face.w_full().justify_center())
                    .when(first && !vertical, |face| face.rounded_tl(radius).rounded_bl(radius))
                    .when(last && !vertical, |face| face.rounded_tr(radius).rounded_br(radius))
                    .when(first && vertical, |face| face.rounded_tl(radius).rounded_tr(radius))
                    .when(last && vertical, |face| face.rounded_bl(radius).rounded_br(radius))
                    .when(separator && !vertical, |face| face.border_r_1().border_color(border))
                    .when(separator && vertical, |face| face.border_b_1().border_color(border))
            })
            .render(&model, window, cx)
            // The SDK wraps each item in a row; growing takes that row's width.
            .when(vertical, |root| root.flex_grow(1.))
            // Draw above neighboring faces without changing item or group bounds.
            .child(gpui::deferred(outline))
            .debug_selector({
                let id = model.id.clone();
                move || id.to_string()
            })
    }
}
