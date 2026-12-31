//! One SDK sidebar owns keyboard focus, branch expansion and the active page.
use std::collections::HashMap;

use gpui::{Context, Entity};
use lucide_svg_static::Icon;
use xgpui_luma::controls::sidebar::*;

use super::LumaApp;
use crate::compositions::ColorCompositions;
use crate::language::{MessageFn, messages::*, text};
use crate::theme::Look;
use crate::{custom_controls, workshop};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Page {
    Control(&'static str),
    Custom(usize),
    Composition(&'static str),
    Settings,
}

pub(super) fn sidebar(look: &Look, cx: &mut Context<LumaApp>) -> Entity<SidebarControl> {
    let mut routes = HashMap::new();
    let mut branch = |id: &'static str, title: MessageFn, icon, entries: Vec<(String, MessageFn, Page)>| {
        let mut sub = SidebarMenuSubBuilder::new();
        for (key, label, page) in entries {
            sub = sub.item(SidebarMenuItemBuilder::new(key.clone(), text(label)));
            routes.insert(key, page);
        }
        SidebarMenuItemBuilder::new(id, text(title)).icon(icon).expanded(id == "shell-controls").sub(sub)
    };
    let [controls, prototypes, colors] = workshop::navigation();
    let workshop_route = |(id, title)| (format!("control-{id}"), title, Page::Control(id));
    let controls = controls.into_iter().chain(colors).map(workshop_route).collect();
    let custom = custom_controls::PAGES
        .into_iter()
        .enumerate()
        .map(|(index, title)| (format!("custom-{index}"), title, Page::Custom(index)))
        .chain(prototypes.into_iter().map(workshop_route))
        .collect();
    let looks = custom_controls::LOOK_PAGES
        .into_iter()
        .enumerate()
        .map(|(index, title)| (format!("look-{index}"), title, Page::Custom(custom_controls::PAGES.len() + index)))
        .collect();
    let compositions = ColorCompositions::PAGES
        .iter()
        .map(|&(id, title)| (format!("composition-{id}"), title, Page::Composition(id)))
        .collect();
    let menu = SidebarMenuBuilder::new("pages")
        .item(branch("shell-controls", msg_nav_control_workshop, Icon::PanelsTopLeft, controls))
        .item(branch("shell-custom", msg_nav_custom_controls, Icon::SlidersHorizontal, custom))
        .item(branch("shell-look", msg_nav_look, Icon::Paintbrush, looks))
        .item(branch("shell-color", msg_nav_color, Icon::Palette, compositions));
    routes.insert("shell-settings".into(), Page::Settings);
    let panel = SidebarBuilder::new("luma-navigation")
        .header(SidebarHeaderBuilder::new().title(text(msg_app_title)))
        .content(SidebarContentBuilder::new().group(SidebarGroupBuilder::new().menu(menu)))
        .footer(
            SidebarFooterBuilder::new()
                .child(SidebarMenuItemBuilder::new("shell-settings", text(msg_nav_settings)).icon(Icon::Settings)),
        );
    xgpui_luma::controls::sidebar::new("shell-sidebar")
        .selected_id(format!("control-{}", workshop::START_CONTROL))
        .panel_template(look.sidebar_template())
        // Keep adjacent sections immediately reachable when closing the long controls list.
        .motion_enabled(false)
        .auto_hide_scrollbar(true)
        .sidebar(panel)
        .on_activate(cx, move |app, id, cx| {
            if let Some(&page) = routes.get(id.as_str()) {
                app.show(page, cx);
            }
        })
        .spawn(cx)
}
