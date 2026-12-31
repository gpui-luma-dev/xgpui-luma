//! The SDK table on the design surface page (issue #383): the Paging Table and Scrolling Table pages. Its
//! `.lss` (`table`) styles the frame, the header and body rows: hover, pressed, focused, disabled, and
//! `selected` for selected rows. Design mode pins the picked states on every row through the table's theme;
//! `:selected` keeps the selection, and without it no row is selected. A table lays out a virtualized list,
//! so each State matrix cell is a small table of its own, drawn in that cell's states.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use crate::lab_controls::{Choice, labels};
use super::choice_labels::{messages};
use xgpui_luma_l10n::{L10nExt, Localizer};
use xgpui_luma::infra::label::{IntegerFormatter, UiText};
use xgpui_luma::prelude::Label;
use std::collections::HashMap;
use std::sync::Arc;

use gpui::{AnyElement, AnyView, App, Context, Entity, SharedString, Subscription, Window, div, prelude::*, px};
use xgpui_luma::controls::pager;
use xgpui_luma::controls::table::{self, StyledTable, TableControl, TableEvent, TableTheme};
use xgpui_luma::style::lss::Theme;
use xgpui_luma::style::{StyleBinding, ThemeSource};
use xgpui_luma::theme::MetricTokens;

use super::surface_control::{OnSurfaceEvent, StateSet, SurfaceControl, SurfaceEvent};
use super::surface_page::ControlSide;
use crate::theme::Look;

/// The `.lss` states a row reads, and `focused` for the frame.
const STATES: [&str; 5] = ["hover", "pressed", "focused", "selected", "disabled"];
/// Rows in the live table, and in a matrix cell's.
const ROWS: usize = 48;
const CELL_ROWS: usize = 3;

/// Initial stage dimensions. Manual pages take their height from the rows.
const PAGING_STAGE: (f32, f32) = (610., 385.);
const SCROLLING_STAGE: (f32, f32) = (460., 321.);

pub(super) struct Row {
    id: usize,
    descriptions: Rc<Cell<bool>>,
}

impl Row {
    fn display_label(&self) -> Label {
        use messages::*;
        let id = self.id;
        let label = Label::new(match (id - 1) % 6 {
            0 => msg_table_budget(id),
            1 => msg_table_typography(id),
            2 => msg_table_shipping(id),
            3 => msg_table_sketch(id),
            4 => msg_table_backup(id),
            _ => msg_table_photo(id),
        });
        if self.descriptions.get() {
            label.description(match id % 3 {
                0 => msg_table_review(),
                1 => msg_table_today(),
                _ => msg_table_yesterday(),
            })
        } else {
            label
        }
    }
}

fn table_builder(id: impl Into<SharedString>, count: usize, descriptions: &Rc<Cell<bool>>) -> table::TableBuilder<Row> {
    use messages::*;
    table::TableBuilder::new_typed(id)
        .items((1..=count).map(|id| Row { id, descriptions: descriptions.clone() }))
        .aria_label(msg_table_files())
        .row_label(Row::display_label)
        .group_label(msg_table_moving)
        .selection_mode(table::TableSelectionMode::Extended)
        .column_resizing(true)
        .grid_view([
            table::TableColumn::fixed(
                msg_table_id(),
                64.,
                table::default_numeric_column_template(|row: &Row| row.id.to_string()),
            ),
            table::TableColumn::fill(msg_table_name(), table::default_text_column_template(Row::display_label)),
            table::TableColumn::fixed(
                msg_table_category(),
                120.,
                table::default_text_column_template(|row: &Row| {
                    if row.id.is_multiple_of(2) {
                        msg_table_spreadsheet()
                    } else {
                        msg_table_image()
                    }
                }),
            ),
        ])
}

/// The table from a theme's `table` control, every row in the picked states when some are pinned.
struct PinnedTableTheme {
    base: StyledTable,
    pinned: Option<StateSet>,
    /// Whether the rows draw the picked states too (matrix cells), or only the frame (the live table, whose rows a
    /// state override pins).
    rows: bool,
}

impl PinnedTableTheme {
    fn new(theme: Theme, pinned: Option<StateSet>) -> Self {
        Self { base: StyledTable::new(StyleBinding::new("table", ThemeSource::Fixed(theme))), pinned, rows: true }
    }

    /// This theme with only the frame in the picked states.
    fn frame_only(self) -> Self {
        Self { rows: false, ..self }
    }

    /// The base binding with the picked `names` pinned in its key (#433).
    fn pinned(&self, names: &[&str]) -> StyleBinding {
        let base = self.base.binding();
        match &self.pinned {
            Some(states) => names.iter().fold(base, |binding, name| binding.state(name, states.has(name))),
            None => base,
        }
    }
}

impl TableTheme for PinnedTableTheme {
    /// The frame in its picked focus and disabled states.
    fn style(&self) -> StyleBinding {
        self.pinned(&["focused", "disabled"])
    }

    /// The rows in their picked states (matrix cells), or their own (the live table, whose rows a state override
    /// pins).
    fn row_style(&self) -> StyleBinding {
        if self.rows {
            self.pinned(&["hover", "pressed", "focused", "disabled", "selected"])
        } else {
            self.base.binding()
        }
    }

    fn metrics(&self) -> MetricTokens {
        MetricTokens::default()
    }
}

struct PagingOptions {
    sizing: Choice,
    summary: Choice,
    automatic: Rc<Cell<bool>>,
}

pub(super) struct TableSurface {
    content: Choice,
    descriptions: Rc<Cell<bool>>,
    paging: Option<PagingOptions>,
    /// The page's control: the paging table, or the table itself.
    view: AnyView,
    table: Entity<TableControl<Row>>,
    /// Each matrix cell's table, made with the theme last bound.
    cells: RefCell<HashMap<SharedString, Entity<TableControl<Row>>>>,
}

fn selection_summary(selected: usize, total: usize) -> UiText {
    UiText::localized(move |cx| {
        cx.tr_message(messages::msg_table_selected(
            IntegerFormatter::format(selected, cx).as_ref(),
            IntegerFormatter::format(total, cx).as_ref(),
        ))
    })
}

impl TableSurface {
    pub(super) fn make_paging(look: &Arc<Look>, cx: &mut Context<ControlSide>) -> Box<dyn SurfaceControl> {
        Self::make(true, look, cx)
    }

    pub(super) fn make_scrolling(look: &Arc<Look>, cx: &mut Context<ControlSide>) -> Box<dyn SurfaceControl> {
        Self::make(false, look, cx)
    }

    fn make(paged: bool, look: &Arc<Look>, cx: &mut Context<ControlSide>) -> Box<dyn SurfaceControl> {
        let id = if paged { "paging-table" } else { "scrolling-table" };
        let descriptions = Rc::new(Cell::new(true));
        let details = descriptions.clone();
        let content = Choice::new(
            format!("{id}-content"),
            crate::language::messages::msg_wss_content(),
            look,
            labels(&["Label only", "Label + description"]),
            1,
            cx,
            move |side, index, cx| {
                details.set(index == 1);
                side.bind_control(cx);
                cx.notify();
            },
        );
        let builder = table_builder(format!("workshop-sdk-{id}"), ROWS, &descriptions).fill_height();
        let (view, table, paging): (AnyView, _, _) = if paged {
            let pager = super::pager_surface::localized_pager(pager::new("workshop-sdk-table-pager"))
                .page_size(|size| size.options([3, 4, 5]));
            let paging = table::PagingTableBuilder::new(builder.paged(4), pager)
                .selection_summary(selection_summary)
                .spawn(cx);
            let table = paging.read(cx).list().clone();
            let automatic = Rc::new(Cell::new(true));
            let fit = automatic.clone();
            let target = paging.clone();
            let sizing = Choice::new(
                "paging-table-sizing",
                crate::language::messages::msg_wss_page_sizing(),
                look,
                labels(&["Automatic", "Manual"]),
                0,
                cx,
                move |_, index, cx| {
                    fit.set(index == 0);
                    target.update(cx, |paging, cx| paging.set_auto_page_size(fit.get(), cx));
                    cx.notify();
                },
            );
            let target = paging.clone();
            let summary = Choice::new(
                "paging-table-summary",
                crate::language::messages::msg_wss_selection_summary(),
                look,
                labels(&["Show", "Hide"]),
                0,
                cx,
                move |_, index, cx| {
                    target.update(cx, |paging, cx| paging.set_selection_summary_visible(index == 0, cx));
                },
            );
            super::group_surface::localize_options(
                &sizing,
                &[crate::language::messages::msg_wss_automatic, crate::language::messages::msg_wss_manual],
                cx,
            );
            super::group_surface::localize_options(
                &summary,
                &[crate::language::messages::msg_wss_show, crate::language::messages::msg_wss_hide],
                cx,
            );
            (paging.into(), table, Some(PagingOptions { sizing, summary, automatic }))
        } else {
            let table = builder.scroll_mode(table::TableScrollMode::ScrollSmooth).spawn(cx);
            (table.clone().into(), table, None)
        };
        table.update(cx, |table, cx| {
            table.set_row_key(|row| row.id.to_string(), cx).expect("unique file IDs");
            table.set_row_reordering(true, cx).expect("file IDs configured");
        });
        cx.observe_global::<Localizer>(|side, cx| side.bind_control(cx)).detach();
        super::group_surface::localize_options(
            &content,
            &[crate::language::messages::msg_wss_label_only, crate::language::messages::msg_wss_label_description],
            cx,
        );
        Box::new(Self { content, descriptions, paging, view, table, cells: RefCell::default() })
    }

    /// The SDK table, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn table(&self) -> Entity<TableControl<Row>> {
        self.table.clone()
    }
}

impl SurfaceControl for TableSurface {
    fn title(&self) -> &'static str {
        if self.paging.is_some() {
            "Paging Table"
        } else {
            "Scrolling Table"
        }
    }

    fn view(&self) -> AnyView {
        self.view.clone()
    }

    fn options(&self) -> Option<AnyElement> {
        let paging = self.paging.as_ref()?;
        Some(div().flex().items_center().gap(px(16.)).child(paging.sizing.clone()).into_any_element())
    }

    fn design_options(&self) -> Option<AnyElement> {
        Some(
            div()
                .flex()
                .items_center()
                .gap(px(16.))
                .child(self.content.clone())
                .when_some(self.paging.as_ref(), |options, paging| options.child(paging.summary.clone()))
                .into_any_element(),
        )
    }

    fn stage_width(&self) -> Option<f32> {
        Some(if self.paging.is_some() {
            PAGING_STAGE.0
        } else {
            SCROLLING_STAGE.0
        })
    }

    fn stage_height(&self) -> Option<f32> {
        match &self.paging {
            Some(paging) => paging.automatic.get().then_some(PAGING_STAGE.1),
            None => Some(SCROLLING_STAGE.1),
        }
    }

    fn bind(&self, theme: Theme, pinned: Option<&StateSet>, cx: &mut App) {
        // The frame draws the picked states; of the rows, only the first does, the others draw at rest (#397).
        let styled = Arc::new(PinnedTableTheme::new(theme, pinned.cloned()).frame_only());
        let rows = pinned.map(|states| states.first_item_override(0usize));
        self.table.update(cx, |table, cx| {
            table.set_theme(styled, cx);
            table.set_item_state_override(rows, cx);
        });
        // Cells are remade in the new theme.
        self.cells.borrow_mut().clear();
    }

    fn set_enabled(&self, enabled: bool, cx: &mut App) {
        self.table.update(cx, |table, cx| table.set_enabled(enabled, cx));
    }

    fn template_states(&self) -> Vec<&'static str> {
        STATES.to_vec()
    }

    /// Whether a row is selected.
    fn lasting_states(&self, cx: &App) -> Vec<(&'static str, bool)> {
        vec![("selected", !self.table.read(cx).selected_indices().is_empty())]
    }

    fn subscribe(&self, cx: &mut Context<ControlSide>, on_event: OnSurfaceEvent) -> Subscription {
        cx.subscribe(&self.table, move |side: &mut ControlSide, _, event: &TableEvent, cx| {
            // Scrolling reports are noise.
            if matches!(event, TableEvent::ScrollChanged { .. }) {
                return;
            }
            let state = match event {
                TableEvent::ItemHoverChanged { hovered, .. } => Some(("hover", *hovered)),
                TableEvent::FocusChanged { focused } => Some(("focused", *focused)),
                TableEvent::SelectionChanged { selected_indices } => Some(("selected", !selected_indices.is_empty())),
                _ => None,
            };
            on_event(side, SurfaceEvent { line: format!("{event:?}"), state }, cx);
        })
    }

    /// A three-row table in `states`, its second row selected when `:selected` is.
    fn cell(&self, theme: &Theme, id: SharedString, states: &StateSet, _: &mut Window, cx: &mut App) -> AnyElement {
        let table = self
            .cells
            .borrow_mut()
            .entry(id.clone())
            .or_insert_with(|| {
                let builder = table_builder(id, CELL_ROWS, &self.descriptions);
                if self.descriptions.get() {
                    builder.visible_row_height(64_f32)
                } else {
                    builder
                }
                .selected_index(1)
                .visible_rows(CELL_ROWS)
                .enabled(false)
                .theme(Arc::new(PinnedTableTheme::new(theme.clone(), Some(states.clone()))))
                .spawn(cx)
            })
            .clone();
        div().w(px(360.)).child(table).into_any_element()
    }

    #[cfg(all(test, feature = "test-support"))]
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use gpui::{Focusable, TestAppContext};

    use super::*;
    use crate::workshop::surface_page::WorkMode;
    use crate::workshop::tests_support::open_surface;

    #[test]
    fn page_and_selection_messages_follow_numbering_changes_in_place() {
        let page = crate::workshop::pager_surface::page_position(2, 12);
        let summary = selection_summary(3, 25);
        TestAppContext::single().update(|cx| {
            crate::language::install_messages(cx).unwrap();
            for (tag, current, total, selected, rows) in
                [("ar-u-nu-arab", "٢", "١٢", "٣", "٢٥"), ("ar-u-nu-latn", "2", "12", "3", "25")]
            {
                assert!(xgpui_luma_l10n::set_locale(tag.parse().unwrap(), cx));
                assert_eq!(page.resolve(cx), cx.tr_message(messages::msg_pager_position(current, total)));
                assert_eq!(summary.resolve(cx), cx.tr_message(messages::msg_table_selected(selected, rows)));
            }
        });
    }

    #[test]
    fn paging_table_sizes_localized_rows_and_keeps_selection_and_manual_size() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "paging-table");
        let side = cx.update(|_, cx| page.read(cx).side());
        let (table, sizing, content, summary) = cx.update(|_, cx| {
            let surface = side.read(cx).control_as::<TableSurface>().unwrap();
            (
                surface.table(),
                surface.paging.as_ref().unwrap().sizing.clone(),
                surface.content.clone(),
                surface.paging.as_ref().unwrap().summary.clone(),
            )
        });
        let automatic = cx.update(|_, cx| table.read(cx).page_size().unwrap());
        assert!(cx.debug_bounds("pager-size").is_none());
        let info = cx.debug_bounds("pager-info").unwrap();
        let next = cx.debug_bounds("pager-nav-next-1").unwrap();
        assert!(info.left() < next.left());
        let tall = cx.debug_bounds("table-motion-1").unwrap().size.height;
        assert_eq!(automatic, 5);
        assert!(cx.debug_bounds("table-motion-5").unwrap().bottom() <= info.top());
        cx.simulate_click(next.center(), Default::default());
        cx.run_until_parked();
        cx.update(|_, cx| {
            assert_eq!(table.read(cx).current_page(), 1);
            table.update(cx, |table, cx| {
                table.set_selected_indices([0, automatic + 1], cx);
                table.set_active_index(Some(automatic + 1), cx);
            });
            crate::language::set_language(1, cx);
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("table-column-0").unwrap().left() > cx.debug_bounds("table-column-1").unwrap().left());
        assert!(cx.debug_bounds("pager-info").unwrap().left() > cx.debug_bounds("pager-nav-next-2").unwrap().left());
        cx.update(|_, cx| sizing.select(1, cx));
        cx.run_until_parked();
        cx.update(|_, cx| assert_eq!(table.read(cx).page_size(), Some(4)));
        let size = cx.debug_bounds("pager-size").unwrap();
        cx.simulate_click(size.center(), Default::default());
        cx.run_until_parked();
        assert!(cx.debug_bounds("pager-size-1").is_some());
        table.update(cx, |table, cx| table.set_selected_indices([0, automatic + 1, ROWS - 1], cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("pager-size-1").is_some());
        cx.simulate_keystrokes("down enter");
        cx.run_until_parked();
        let active = automatic + 1;
        cx.update(|_, cx| {
            let table = table.read(cx);
            assert_eq!(table.page_size(), Some(5));
            assert_eq!(table.current_page(), active / 5);
            assert_eq!(table.active_index(), Some(active));
        });
        assert!(cx.debug_bounds("table-motion-10").unwrap().bottom() <= cx.debug_bounds("pager-info").unwrap().top());
        cx.update(|_, cx| sizing.select(0, cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("pager-size").is_none());
        side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
        cx.update(|_, cx| content.select(0, cx));
        cx.run_until_parked();
        cx.update(|_, cx| {
            let list = table.read(cx);
            let compact = list.page_size().unwrap();
            assert!(compact > automatic, "{compact} label rows vs {automatic} with descriptions");
            assert_eq!(list.current_page(), active / compact);
        });
        assert!(cx.debug_bounds("table-motion-7").unwrap().size.height < tall);
        for (choice, visible) in [(1, false), (0, true)] {
            cx.update(|_, cx| summary.select(choice, cx));
            cx.run_until_parked();
            assert_eq!(cx.debug_bounds("pager-info").is_some(), visible);
        }
        cx.update(|_, cx| sizing.select(1, cx));
        cx.run_until_parked();
        cx.update(|_, cx| {
            let table = table.read(cx);
            assert_eq!(table.page_size(), Some(5));
            assert_eq!(table.selected_indices(), [0, active, ROWS - 1]);
        });
    }

    #[test]
    fn scrolling_table_mirrors_resizing_and_keeps_keyed_rows_when_labels_change() {
        use gpui::{MouseButton::Left, point};
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "scrolling-table");
        let side = cx.update(|_, cx| page.read(cx).side());
        let (table, content) = cx.update(|_, cx| {
            let surface = side.read(cx).control_as::<TableSurface>().unwrap();
            (surface.table(), surface.content.clone())
        });
        let first = cx.debug_bounds("table-column-0").unwrap();
        let tall = cx.debug_bounds("table-motion-1").unwrap().size.height;
        assert!(first.left() < cx.debug_bounds("table-column-1").unwrap().left());
        cx.update(|_, cx| crate::language::set_language(1, cx));
        cx.run_until_parked();
        let rtl = cx.debug_bounds("table-column-0").unwrap();
        assert!(rtl.left() > cx.debug_bounds("table-column-1").unwrap().left());
        let handle = cx.debug_bounds("table-column-resize-0").unwrap().center();
        assert!((handle.x - rtl.left()).abs() < px(1.));
        let end = handle - point(px(26.), px(0.));
        cx.simulate_mouse_down(handle, Left, Default::default());
        cx.simulate_mouse_move(handle - point(px(10.), px(0.)), Left, Default::default());
        cx.simulate_mouse_move(end, Left, Default::default());
        cx.simulate_mouse_up(end, Left, Default::default());
        cx.run_until_parked();
        let resized = cx.debug_bounds("table-column-0").unwrap();
        let cell = cx.debug_bounds("table-cell-0-0").unwrap();
        assert_eq!(resized.size.width, first.size.width + px(26.));
        assert_eq!((resized.left(), resized.right()), (cell.left(), cell.right()));

        let start = cx.debug_bounds("table-motion-1").unwrap().center();
        let second = cx.debug_bounds("table-motion-2").unwrap();
        let target = point(start.x, second.bottom() - px(5.));
        cx.simulate_click(start, Default::default());
        cx.simulate_mouse_down(start, Left, Default::default());
        cx.simulate_mouse_move(start + point(px(15.), px(0.)), Left, Default::default());
        cx.simulate_mouse_move(target, Left, Default::default());
        cx.run_until_parked();
        assert!(cx.debug_bounds("table-row-drag-preview").unwrap().right() < target.x);
        cx.simulate_mouse_up(target, Left, Default::default());
        cx.run_until_parked();
        cx.update(|_, cx| {
            assert_eq!(table.read(cx).items()[0].id, 2);
            assert_eq!(table.read(cx).selected_keys(), [SharedString::from("1")]);
            crate::language::set_language(0, cx);
        });
        side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
        cx.update(|_, cx| content.select(0, cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("table-motion-1").unwrap().size.height < tall);
        assert_eq!(cx.debug_bounds("table-column-0").unwrap().size.width, resized.size.width);
        cx.update(|_, cx| {
            assert_eq!(table.read(cx).items()[1].id, 1);
            assert_eq!(table.read(cx).selected_indices(), [1]);
        });
    }

    #[test]
    fn the_table_pages_select_rows_and_pin_their_states() {
        for (id, last) in [("paging-table", 47), ("scrolling-table", 47)] {
            let mut app = TestAppContext::single();
            let (page, cx) = open_surface(&mut app, id);
            let side = cx.update(|_, cx| page.read(cx).side());
            let table = cx.update(|_, cx| side.read(cx).control_as::<TableSurface>().expect("a table").table());

            cx.update(|window, cx| table.read(cx).focus_handle(cx).focus(window, cx));
            cx.run_until_parked();
            cx.simulate_keystrokes("end space");
            cx.run_until_parked();
            cx.update(|_, cx| assert_eq!(table.read(cx).selected_indices(), [last], "{id}"));
            assert!(cx.update(|_, cx| side.read(cx).state_on("selected")), "{id} follows the selection");

            side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
            side.update(cx, |side, cx| side.choose_interaction("hover", cx));
            cx.run_until_parked();
            let pinned = cx.update(|_, cx| side.read(cx).pinned()).expect("Design draws picked states");
            assert!(pinned.has("hover") && pinned.has("selected"), "{id}: {pinned:?}");

            side.update(cx, |side, cx| side.show_matrix(cx));
            cx.run_until_parked();
            assert!(cx.debug_bounds("workshop-surface-matrix-cell-0-0").is_some(), "{id}'s matrix draws tables");
        }
    }
}
