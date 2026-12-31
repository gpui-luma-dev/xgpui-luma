//! The pager as the app's look draws it, with numbered pages.
use std::sync::Arc;

use gpui::{Context, IntoElement, ParentElement, Styled};
use xgpui_luma::controls::pager::{self, PagerStyle, PagerTemplateParameters};

use super::{row, sample};
use crate::custom_controls::kit::{CardSize, Gallery, Sample};
use crate::language::{self, messages::*};
use crate::theme::Look;

pub(crate) fn pager(look: &Arc<Look>, _index: usize, cx: &mut Context<Gallery>) -> Sample {
    let pager = pager::new("look-pager")
        .template_parameters(PagerTemplateParameters::default().aria_label(language::text(msg_pager_navigation)))
        .page_count(12)
        .page_size(|size| size.value(10))
        .spawn(cx);
    pager.update(cx, |pager, cx| {
        pager.set_template(look.pager_template(), cx);
        pager.set_style(PagerStyle::Numeric, cx);
    });
    sample(msg_cc_look_pager_name, msg_cc_look_pager_sub, CardSize::WIDE, move |_, _| {
        row().w_full().child(pager.clone()).into_any_element()
    })
}
