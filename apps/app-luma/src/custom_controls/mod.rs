//! Custom Control Examples: how an app restyles an SDK control locally, without rewriting it.
//!
//! One page per control family; Button Styles is the first. Every page is a grid of cards, and every
//! card holds one live sample. See `README.md` in this folder for where things live and how to add a
//! sample or a control family.
//!
//! - `kit/` is the framework: the card, the type scale, the backdrop and the gallery.
//! - `samples/<control>/<sample>/` is one folder per sample, with its body and any custom template.
//! - `pages/` lists each page's samples.
mod kit;
mod pages;
mod samples;
mod standard_look;

use std::sync::Arc;

use gpui::{AnyView, AppContext, Context, Entity, IntoElement, ParentElement, Render, Styled, Window, div};
use crate::theme::Look;
use crate::language::messages::*;
use crate::language::MessageFn;

/// Sidebar groups in the same order as the retained galleries in `page`.
pub(crate) const PAGES: [MessageFn; 3] = [msg_cc_page_buttons, msg_cc_page_sliders, msg_cc_page_switches];
pub(crate) const LOOK_PAGES: [MessageFn; 7] = [
    msg_nav_look_standard,
    msg_nav_look_buttons,
    msg_nav_look_choices,
    msg_nav_look_fields,
    msg_nav_look_collections,
    msg_nav_look_tree,
    msg_nav_look_pager,
];

/// The destination's page entity: one view per page, showing the selected one.
pub(crate) struct Pages {
    views: Vec<AnyView>,
    galleries: Vec<Entity<kit::Gallery>>,
    selected: usize,
}

/// The destination's page entity.
pub(crate) type Page = Pages;

/// Builds one gallery page from the look.
type BuildPage = fn(&Arc<Look>, &mut Context<kit::Gallery>) -> kit::PageSpec;

/// Builds the destination's pages.
pub(crate) fn page(look: Arc<Look>, cx: &mut Context<Page>) -> Page {
    let button = cx.new(|cx| {
        let spec = pages::button_styles::page(&look, cx);
        kit::Gallery::new(look.clone(), spec)
    });
    let slider = cx.new(|cx| {
        let spec = pages::slider_styles::page(&look, cx);
        kit::Gallery::new(look.clone(), spec)
    });
    let switch = cx.new(|cx| {
        let spec = pages::switch_styles::page(&look, cx);
        kit::Gallery::new(look.clone(), spec)
    });
    let look_pages: [BuildPage; LOOK_PAGES.len() - 1] = [
        pages::look_styles::buttons_page,
        pages::look_styles::choices_page,
        pages::look_styles::fields_page,
        pages::look_styles::collections_page,
        pages::look_styles::tree_page,
        pages::look_styles::pager_page,
    ];
    let mut galleries = vec![button, slider, switch];
    for build in look_pages {
        galleries.push(cx.new(|cx| {
            let spec = build(&look, cx);
            kit::Gallery::new(look.clone(), spec)
        }));
    }
    let mut views: Vec<AnyView> = galleries.iter().map(|gallery| gallery.clone().into()).collect();
    // The standard look page is not a gallery of cards; it leads the Look group.
    views.insert(PAGES.len(), cx.new(|cx| standard_look::StandardLook::new(look.clone(), cx)).into());
    Pages { views, galleries, selected: 0 }
}

impl Pages {
    /// Shows page `index`.
    pub(crate) fn select(&mut self, index: usize, cx: &mut Context<Self>) {
        if index < self.views.len() && self.selected != index {
            self.selected = index;
            cx.notify();
        }
    }

    /// The destination is being left.
    pub(crate) fn leave(&mut self, cx: &mut Context<Self>) {
        for gallery in self.galleries.clone() {
            gallery.update(cx, |gallery, cx| gallery.leave(cx));
        }
    }
}

impl Render for Pages {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(self.views[self.selected].clone())
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use super::*;
    use gpui::{TestAppContext, px};

    #[test]
    fn custom_and_look_pages_render_in_every_language() {
        let mut app = TestAppContext::single();
        app.update(|cx| {
            xgpui_luma::init(cx).unwrap();
            crate::language::install_messages(cx).unwrap();
        });
        let (pages, cx) = app.add_window_view(|_, cx| page(crate::theme::default_look(), cx));
        for tag in ["en", "ar"] {
            cx.update(|_, cx| {
                xgpui_luma_l10n::set_locale(tag.parse().unwrap(), cx);
            });
            for index in 0..(PAGES.len() + LOOK_PAGES.len()) {
                pages.update(cx, |pages, cx| pages.select(index, cx));
                cx.run_until_parked();
            }
        }
    }

    #[test]
    fn the_tree_view_and_pager_look_pages_draw_their_controls() {
        let mut app = TestAppContext::single();
        app.update(|cx| {
            xgpui_luma::init(cx).unwrap();
            crate::language::install_messages(cx).unwrap();
        });
        let (pages, cx) = app.add_window_view(|_, cx| page(crate::theme::default_look(), cx));
        cx.simulate_resize(gpui::size(px(1400.), px(1200.)));
        let first = PAGES.len() + LOOK_PAGES.len() - 2;
        for (index, selectors) in
            [(first, &["look-tree/node/budget"][..]), (first + 1, &["pager-page-0", "pager-nav-next-1"][..])]
        {
            pages.update(cx, |pages, cx| pages.select(index, cx));
            cx.run_until_parked();
            for selector in selectors {
                assert!(cx.debug_bounds(selector).is_some(), "{selector}");
            }
        }
    }

    /// Pointer input is mirrored right to left, so the full templates must draw the handle there too.
    #[test]
    fn full_template_handles_follow_the_pointer_in_every_language() {
        // (track, the handles that may answer the click, half a handle's width)
        const SLIDERS: [(&str, &[&str], f32); 3] = [
            ("cc-range-track", &["cc-range-handle-0", "cc-range-handle-1"], 7.5),
            ("cc-steps-track", &["cc-steps-handle"], 10.),
            ("cc-emoji-track", &["cc-emoji-handle"], 15.),
        ];
        let mut app = TestAppContext::single();
        app.update(|cx| {
            xgpui_luma::init(cx).unwrap();
            crate::language::install_messages(cx).unwrap();
        });
        let (pages, cx) = app.add_window_view(|_, cx| page(crate::theme::default_look(), cx));
        pages.update(cx, |pages, cx| pages.select(1, cx));
        cx.simulate_resize(gpui::size(px(1400.), px(1200.)));
        for tag in ["en", "ar"] {
            cx.update(|window, cx| {
                xgpui_luma_l10n::set_locale(tag.parse().unwrap(), cx);
                window.refresh();
            });
            cx.run_until_parked();
            let rtl = tag == "ar";
            let mut x_of = |selector| cx.debug_bounds(selector).unwrap().center().x;
            assert_eq!(x_of("cc-range-handle-0") > x_of("cc-range-handle-1"), rtl, "{tag}: Range minimum side");
            assert_eq!(x_of("cc-steps-label-0") > x_of("cc-steps-label-4"), rtl, "{tag}: Steps minimum side");
            // The Emoji track is inset from its root by half a handle.
            let (fill, root) = (cx.debug_bounds("cc-emoji-fill").unwrap(), cx.debug_bounds("cc-emoji-track").unwrap());
            let gap = if rtl {
                root.right() - fill.right()
            } else {
                fill.left() - root.left()
            };
            assert!((gap - px(15.)).abs() < px(1.), "{tag}: Emoji fill starts at its minimum side, gap {gap:?}");
            for (track, handles, half) in SLIDERS {
                let bounds = cx.debug_bounds(track).unwrap_or_else(|| panic!("{track} is rendered"));
                // A quarter of the way along from the left, which is one of the Steps stops.
                let x = bounds.left() + px(half) + (bounds.size.width - px(2. * half)) * 0.25;
                cx.simulate_click(gpui::point(x, bounds.center().y), gpui::Modifiers::none());
                cx.run_until_parked();
                let centers: Vec<_> =
                    handles.iter().map(|handle| cx.debug_bounds(handle).unwrap().center().x).collect();
                assert!(
                    centers.iter().any(|center| (*center - x).abs() < px(3.)),
                    "{tag} {track}: clicked at {x:?}, handles are at {centers:?}"
                );
            }
        }
    }
}
