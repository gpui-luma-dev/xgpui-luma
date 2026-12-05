//! Cursor Gallery: hover tiles for every xgpui cursor style, and for this platform's native system
//! cursors (AppKit on macOS, Win32 on Windows). Adapted from `xgpui-ext-lab`'s shell lab
//! (`cursor_gallery.rs`, `macos_cursor_gallery.rs`, xgpui#181). Linux native cursors need their own
//! platform setup, so they stay in that lab.
use gpui::{prelude::*, *};
use xgpui_luma_look_radix::Look;

use crate::screen::{PanelShell, TextRole, text};
use crate::theme::ColorVizLookExt as _;

type Styles = &'static [(CursorStyle, &'static str, &'static str)];

/// xgpui cursor styles: (style, CSS cursor value, what Windows shows for it).
pub(super) const STYLE_GROUPS: &[(&str, Styles)] = &[
    (
        "Hands and dragging",
        &[
            (CursorStyle::Arrow, "default", "Arrow pointer"),
            (CursorStyle::PointingHand, "pointer", "Pointing index finger"),
            (CursorStyle::OpenHand, "grab", "Arrow fallback (IDC_ARROW)"),
            (CursorStyle::ClosedHand, "grabbing", "Arrow fallback (IDC_ARROW)"),
            (CursorStyle::DragCopy, "copy", "Arrow fallback (IDC_ARROW)"),
            (CursorStyle::DragLink, "alias", "Pointing-hand fallback (IDC_HAND)"),
            (CursorStyle::OperationNotAllowed, "not-allowed", "Circle with a slash"),
        ],
    ),
    (
        "Resize",
        &[
            (CursorStyle::ResizeLeft, "w-resize", "Two-way fallback ↔"),
            (CursorStyle::ResizeRight, "e-resize", "Two-way fallback ↔"),
            (CursorStyle::ResizeLeftRight, "ew-resize", "Left–right resize arrows"),
            (CursorStyle::ResizeColumn, "col-resize", "Two-way fallback ↔"),
            (CursorStyle::ResizeUp, "n-resize", "Two-way fallback ↕"),
            (CursorStyle::ResizeDown, "s-resize", "Two-way fallback ↕"),
            (CursorStyle::ResizeUpDown, "ns-resize", "Up–down resize arrows"),
            (CursorStyle::ResizeRow, "row-resize", "Two-way fallback ↕"),
            (CursorStyle::ResizeUpLeftDownRight, "nwse-resize", "Diagonal resize ↖ ↘"),
            (CursorStyle::ResizeUpRightDownLeft, "nesw-resize", "Diagonal resize ↗ ↙"),
        ],
    ),
    (
        "Text and selection",
        &[
            (CursorStyle::IBeam, "text", "Vertical I-beam for text"),
            (CursorStyle::IBeamCursorForVerticalLayout, "vertical-text", "I-beam fallback (IDC_IBEAM)"),
            (CursorStyle::Crosshair, "crosshair", "Crosshair for precise selection"),
            (CursorStyle::ContextualMenu, "context-menu", "Arrow fallback (IDC_ARROW)"),
        ],
    ),
];

const TILE_WIDTH: f32 = 196.;

/// One hover tile: a name and a detail line.
fn tile(
    look: &Look,
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
    detail: impl Into<SharedString>,
) -> Stateful<Div> {
    let chrome = look.chrome();
    let hovered = look.interaction_colors().hovered;
    div()
        .id(id)
        .w(px(TILE_WIDTH))
        .min_h(px(56.))
        .p_2()
        .flex()
        .flex_col()
        .justify_center()
        .gap_1()
        .rounded_md()
        .border_1()
        .border_color(chrome.border)
        .bg(chrome.panel_background)
        .hover(move |style| style.bg(hovered))
        .child(text(look, TextRole::Label, name))
        .child(text(look, TextRole::Caption, detail))
}

fn tiles(children: impl IntoIterator<Item = impl IntoElement>) -> Div {
    div().flex().flex_wrap().gap_2().children(children)
}

/// The xgpui cursor styles, one panel per group. Each tile sets its style with `.cursor()`.
pub(super) fn style_panels(look: &Look, os: OperatingSystem) -> Vec<PanelShell> {
    let windows = os == OperatingSystem::Windows;
    STYLE_GROUPS
        .iter()
        .map(|&(title, styles)| {
            PanelShell::new(format!("xgpui cursor styles · {title}")).child(tiles(styles.iter().map(
                |&(style, css, on_windows)| {
                    let detail = if windows {
                        format!("{css} · {on_windows}")
                    } else {
                        css.to_owned()
                    };
                    tile(look, SharedString::from(format!("cursor-style-{style:?}")), format!("{style:?}"), detail)
                        .cursor(style)
                },
            )))
        })
        .collect()
}

/// This platform's native system cursors, one panel per group, or a note where there are none.
pub(super) fn native_panels(look: &Look, os: OperatingSystem) -> Vec<PanelShell> {
    native::panels(look, os)
}

#[cfg(target_os = "macos")]
mod native {
    use std::{cell::Cell, rc::Rc};

    use gpui::{prelude::*, *};
    use gpui_macos::system_cursor::{
        MacSystemCursor as Cursor, NSCursorFrameResizeDirections as Directions, NSCursorFrameResizePosition as Position,
    };
    use xgpui_luma_look_radix::Look;

    use super::{tile, tiles};
    use crate::screen::PanelShell;

    const STANDARD: &[(Cursor, &str)] = &[
        (Cursor::Arrow, "Arrow"),
        (Cursor::IBeam, "Text I-beam"),
        (Cursor::VerticalText, "Vertical text"),
        (Cursor::Crosshair, "Crosshair"),
        (Cursor::PointingHand, "Pointing hand"),
        (Cursor::OpenHand, "Open hand"),
        (Cursor::ClosedHand, "Closed hand"),
        (Cursor::OperationNotAllowed, "Operation not allowed"),
        (Cursor::DisappearingItem, "Disappearing item"),
        (Cursor::DragCopy, "Drag copy"),
        (Cursor::DragLink, "Drag link"),
        (Cursor::ContextualMenu, "Contextual menu"),
        (Cursor::ZoomIn, "Zoom in"),
        (Cursor::ZoomOut, "Zoom out"),
    ];
    const DIVIDERS: &[(Cursor, &str)] = &[
        (Cursor::ColumnResize, "Column · both directions"),
        (Cursor::ColumnResizeLeft, "Column · left"),
        (Cursor::ColumnResizeRight, "Column · right"),
        (Cursor::RowResize, "Row · both directions"),
        (Cursor::RowResizeUp, "Row · up"),
        (Cursor::RowResizeDown, "Row · down"),
    ];
    const LEGACY: &[(Cursor, &str)] = &[
        (Cursor::ResizeLeft, "Left"),
        (Cursor::ResizeRight, "Right"),
        (Cursor::ResizeLeftRight, "Left and right"),
        (Cursor::ResizeUp, "Up"),
        (Cursor::ResizeDown, "Down"),
        (Cursor::ResizeUpDown, "Up and down"),
    ];
    const FRAME_POSITIONS: &[(Position, &str)] = &[
        (Position::Top, "Top"),
        (Position::TopRight, "Top right"),
        (Position::Right, "Right"),
        (Position::BottomRight, "Bottom right"),
        (Position::Bottom, "Bottom"),
        (Position::BottomLeft, "Bottom left"),
        (Position::Left, "Left"),
        (Position::TopLeft, "Top left"),
    ];
    const FRAME_DIRECTIONS: &[(Directions, &str)] = &[
        (Directions::Inward, "inward"),
        (Directions::Outward, "outward"),
        (Directions::All, "both directions"),
    ];

    pub(super) fn panels(look: &Look, _os: OperatingSystem) -> Vec<PanelShell> {
        // The cursor a hovered tile set, so leaving another tile doesn't clear it.
        let active: Rc<Cell<Option<Cursor>>> = Rc::default();
        let list = |cursors: &[(Cursor, &str)]| cursors.iter().map(|&(c, l)| (c, l.to_owned())).collect::<Vec<_>>();
        let frames = FRAME_POSITIONS
            .iter()
            .flat_map(|&(position, edge)| {
                FRAME_DIRECTIONS.iter().map(move |&(directions, direction)| {
                    (Cursor::FrameResize { position, directions }, format!("{edge} · {direction}"))
                })
            })
            .collect();
        [
            ("Standard AppKit cursors", list(STANDARD)),
            ("Row and column dividers", list(DIVIDERS)),
            ("Frame edges and corners", frames),
            ("Legacy AppKit resize cursors", list(LEGACY)),
        ]
        .into_iter()
        .map(|(title, cursors)| {
            PanelShell::new(format!("Native macOS · {title}")).child(tiles(cursors.into_iter().map(
                |(cursor, label)| {
                    let available = cursor.load().is_some();
                    let active = active.clone();
                    tile(
                        look,
                        SharedString::from(format!("native-cursor-{label}")),
                        label,
                        if available {
                            "NSCursor"
                        } else {
                            "Unavailable on this macOS"
                        },
                    )
                    .when(available, |tile| {
                        tile.on_hover(move |hovered, window, _| {
                            let next = if *hovered {
                                Some(cursor)
                            } else if active.get() == Some(cursor) {
                                None
                            } else {
                                return;
                            };
                            match Cursor::set_for_window(window, next) {
                                Ok(()) => active.set(next),
                                Err(error) => log::warn!("Could not select {cursor:?}: {error:#}"),
                            }
                        })
                    })
                },
            )))
        })
        .collect()
    }
}

#[cfg(target_os = "windows")]
mod native {
    use std::{cell::Cell, rc::Rc};

    use gpui::{prelude::*, *};
    use gpui_windows::WindowsSystemCursor as Cursor;
    use xgpui_luma_look_radix::Look;

    use super::{tile, tiles};
    use crate::screen::PanelShell;

    pub(super) fn panels(look: &Look, _os: OperatingSystem) -> Vec<PanelShell> {
        // The cursor a hovered tile set, so leaving another tile doesn't clear it.
        let active: Rc<Cell<Option<Cursor>>> = Rc::default();
        [("Standard Win32 cursors", Cursor::STANDARD), ("Additional Win32 resources", Cursor::ADDITIONAL)]
            .into_iter()
            .map(|(title, cursors)| {
                PanelShell::new(format!("Native Windows · {title}")).child(tiles(cursors.iter().map(|&cursor| {
                    let available = cursor.load().is_ok();
                    let active = active.clone();
                    let resource = cursor as u16;
                    tile(
                        look,
                        ("native-cursor", resource as usize),
                        cursor.name(),
                        if available {
                            format!("Resource {resource}")
                        } else {
                            format!("Resource {resource} · Unavailable")
                        },
                    )
                    .when(available, |tile| {
                        tile.on_hover(move |hovered, window, _| {
                            let next = if *hovered {
                                Some(cursor)
                            } else if active.get() == Some(cursor) {
                                None
                            } else {
                                return;
                            };
                            match Cursor::set_for_window(window, next) {
                                Ok(()) => active.set(next),
                                Err(error) => log::warn!("Could not select {cursor:?}: {error:#}"),
                            }
                        })
                    })
                })))
            })
            .collect()
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
mod native {
    use gpui::OperatingSystem;
    use xgpui_luma_look_radix::Look;

    use crate::screen::{PanelShell, TextRole, text};

    pub(super) fn panels(look: &Look, os: OperatingSystem) -> Vec<PanelShell> {
        vec![PanelShell::new("Native system cursors").child(text(
            look,
            TextRole::Caption,
            format!(
                "Native cursors on {os:?} need their own Wayland/X11 platform setup, so they aren't shown inside the Lab. Run xgpui-ext-lab's shell lab with --linux-cursor-gallery."
            ),
        ))]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn the_gallery_lists_every_xgpui_cursor_style_once() {
        let listed: Vec<CursorStyle> = STYLE_GROUPS.iter().flat_map(|(_, styles)| styles.iter().map(|s| s.0)).collect();
        // Exhaustive on purpose: a new xgpui cursor style fails to compile here until it's listed.
        let all = |style: CursorStyle| match style {
            CursorStyle::Arrow
            | CursorStyle::IBeam
            | CursorStyle::Crosshair
            | CursorStyle::ClosedHand
            | CursorStyle::OpenHand
            | CursorStyle::PointingHand
            | CursorStyle::ResizeLeft
            | CursorStyle::ResizeRight
            | CursorStyle::ResizeLeftRight
            | CursorStyle::ResizeUp
            | CursorStyle::ResizeDown
            | CursorStyle::ResizeUpDown
            | CursorStyle::ResizeUpLeftDownRight
            | CursorStyle::ResizeUpRightDownLeft
            | CursorStyle::ResizeColumn
            | CursorStyle::ResizeRow
            | CursorStyle::IBeamCursorForVerticalLayout
            | CursorStyle::OperationNotAllowed
            | CursorStyle::DragLink
            | CursorStyle::DragCopy
            | CursorStyle::ContextualMenu => 21,
        };
        assert_eq!(listed.len(), all(CursorStyle::Arrow));
        for (i, style) in listed.iter().enumerate() {
            assert!(!listed[..i].contains(style), "{style:?} is listed twice");
        }
    }
}
