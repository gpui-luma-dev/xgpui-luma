//! The checkbox, radio and switch put their label beside the face on the reading direction's side: the face
//! first in left to right, mirrored in right to left (the `LabelAdorner`).

use gpui::{AnyView, Context, IntoElement, Render, TestAppContext, Window, div, prelude::*, px};

use crate::infra::popup_placement::{LayoutDirection, set_layout_direction};
use crate::infra::presenter::HasPresenter;

/// Whichever control the case builds, in a fixed-width row so the packing edge is the same for all.
struct Host(AnyView);

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().w(px(300.)).debug_selector(|| "host".into()).child(self.0.clone())
    }
}

fn label() -> impl IntoElement {
    div().debug_selector(|| "label".into()).child("Apply")
}

#[test]
fn the_label_sits_after_the_face_in_left_to_right_and_before_it_in_right_to_left() {
    type Build = fn(&mut Context<Host>) -> AnyView;
    let controls: [(&str, Build); 3] = [
        ("checkbox", |cx| super::checkbox::new("c").content(|_, _| label()).spawn(cx).into()),
        ("radio", |cx| super::radio_button::new("r").content(|_, _| label()).spawn(cx).into()),
        ("switch", |cx| super::switch::new("s").content(|_, _| label()).spawn(cx).into()),
    ];
    for (name, build) in controls {
        for (direction, label_is_right_of_centre) in
            [(LayoutDirection::LeftToRight, false), (LayoutDirection::RightToLeft, true)]
        {
            let mut app = TestAppContext::single();
            app.update(|cx| set_layout_direction(direction, cx));
            let (_, cx) = app.add_window_view(|_, cx| Host(build(cx)));
            cx.run_until_parked();
            let host = cx.debug_bounds("host").expect("the host is drawn");
            let label = cx.debug_bounds("label").expect("the label is drawn");
            assert_eq!(
                label.center().x > host.center().x,
                label_is_right_of_centre,
                "{name}, {direction:?}: the face packs to the {} edge, so the label sits {} the middle",
                if label_is_right_of_centre { "right" } else { "left" },
                if label_is_right_of_centre {
                    "right of"
                } else {
                    "left of"
                },
            );
        }
    }
}
