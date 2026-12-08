# SDK event naming

Conventions for the SDK's events and callbacks, every rename needed to meet them, and the events added and
removed with the renames. A rename alone does not change when an event fires; where behaviour changes, it is
listed below.

Status: applied on `refactor/event-names` (from `main` after #569).

## Conventions

| # | Rule | Example |
| --- | --- | --- |
| 1 | State that changed is `<Noun>Changed`, carrying the new state | `ValueChanged`, `SelectionChanged`, `OpenChanged` |
| 2 | Something the user asked for is a bare verb | `Activate`, `Select`, `Submit`, `Commit`, `Clear`, `Dismiss` |
| 3 | A phase is `<Thing>Started` and `<Thing>Ended` | `DragStarted`, `ResizeEnded` |
| 4 | A callback is `on_` plus its variant | `ValueChanged` → `on_value_changed` |
| 5 | Invoking something is `Activate`, from mouse or keyboard | button, list item, tree node, tab |
| 6 | The control's own value is `ValueChanged`; chosen items are `SelectionChanged`; typed search text is `QueryChanged` | checkbox / tabs / combo box |
| 7 | The item with the keyboard cursor is `ActiveItemChanged`; `FocusChanged` is only real focus | groups, lists, trees, tables |
| 8 | A part of a control is prefixed: `Item…`, `Handle…`, `Thumb…` | `ItemHoverChanged` |
| 9 | A string id is `item_id`; a data row's own key is `item_key`; `key` alone is a keyboard key | |
| 10 | On/off words stay as the control says them: `checked`, `on`, `selected` | |
| 11 | A `set_*` method never reports the value it sets. Commands (`open`, `toggle`, `select_all`, paging) and the user do. A call that ends a hover, press or open popup (disabling, say) reports the end | |
| 12 | A right-click is `ItemContextRequested` on an item and `ContextRequested` on a control, with the window position. It selects and moves nothing | |

## Renames

### `AccordionEvent`

| Today | Becomes | Fields | Callback |
| --- | --- | --- | --- |
| `ItemFocused` | `ActiveItemChanged` |  | `on_item_focused` → `on_active_item_changed` |

### `AutocompleteEvent`

| Today | Becomes | Fields | Callback |
| --- | --- | --- | --- |
| `Change` | `QueryChanged` |  | `on_value_changed` → `on_query_changed` |

### `ButtonEvent`

| Today | Becomes | Fields | Callback |
| --- | --- | --- | --- |
| `Click` | `Activate` |  | `on_click` → `on_activate` |

### `CheckboxEvent`

| Today | Becomes | Fields | Callback |
| --- | --- | --- | --- |
| `Change` | `ValueChanged` |  | `on_value_changed` stays |

### `ColorFieldEvent`

| Today | Becomes | Fields | Callback |
| --- | --- | --- | --- |
| `Change` | `ValueChanged` |  | `on_value_changed` stays |
| `Release` | `Commit` |  | `on_release` → `on_commit` |
| `DragStart` | `DragStarted` |  | `on_drag_start` → `on_drag_started` |
| `DragEnd` | `DragEnded` |  | `on_drag_end` → `on_drag_ended` |

### `ComboBoxEvent`

| Today | Becomes | Fields | Callback |
| --- | --- | --- | --- |
| `Change` | `QueryChanged` |  | `on_value_changed` → `on_query_changed` |

### `ControlGroupEvent`

| Today | Becomes | Fields | Callback |
| --- | --- | --- | --- |
| `Activate` | same | `activated_id` → `item_id` |  |
| `Change` | `SelectionChanged` | `changed_id` → `item_id` | `on_value_changed` → `on_selection_changed` |
| `ItemFocused` | `ActiveItemChanged` |  | `on_item_focused` → `on_active_item_changed` |

### `DockSplitterEvent`

| Today | Becomes | Fields | Callback |
| --- | --- | --- | --- |
| `ResizeStart` | `ResizeStarted` |  | `on_resize_start` → `on_resize_started` |
| `ResizeEnd` | `ResizeEnded` |  | `on_resize_end` → `on_resize_ended` |
| `Resize` | `Resized` |  | `on_resize_delta` → `on_resized` |

### `ListBoxEvent`

| Today | Becomes | Fields | Callback |
| --- | --- | --- | --- |
| `ItemActivated` | `Activate` | `key` → `item_key` | `on_item_activated` → `on_activate` |
| `ActiveItemChanged` | same | `active` → `item_key` |  |
| `FocusChanged` | same | `is_focused` → `focused` |  |

### `OverlayWindowEvent`

| Today | Becomes | Fields | Callback |
| --- | --- | --- | --- |
| `Opened` | `OpenChanged` |  | `on_opened` → `on_open_changed` |
| `Dismissed` | `OpenChanged` |  | `on_dismissed` → `on_open_changed` |

### `PopupMenuEvent`

| Today | Becomes | Fields | Callback |
| --- | --- | --- | --- |
| `ActionClick` | `Activate` |  | `on_action_click` → `on_activate` |

### `RadioButtonEvent`

| Today | Becomes | Fields | Callback |
| --- | --- | --- | --- |
| `Change` | `ValueChanged` |  | `on_value_changed` stays |

### `RadioGroupEvent`

| Today | Becomes | Fields | Callback |
| --- | --- | --- | --- |
| `Activate` | same | `value` → `item_id` |  |
| `Change` | `SelectionChanged` | `value` → `item_id` | `on_value_changed` → `on_selection_changed` |
| `ItemFocused` | `ActiveItemChanged` |  | `on_item_focused` → `on_active_item_changed` |

### `ResizablePanelsEvent`

| Today | Becomes | Fields | Callback |
| --- | --- | --- | --- |
| `ResizeStart` | `ResizeStarted` |  | `on_resize_start` → `on_resize_started` |
| `ResizeEnd` | `ResizeEnded` |  | `on_resize_end` → `on_resize_ended` |

### `ScrollbarEvent`

| Today | Becomes | Fields | Callback |
| --- | --- | --- | --- |
| `Change` | `ValueChanged` |  | `on_value_changed` stays |
| `DragStart` | `DragStarted` |  | `on_drag_start` → `on_drag_started` |
| `DragEnd` | `DragEnded` |  | `on_drag_end` → `on_drag_ended` |

### `SearchSelectorEvent`

| Today | Becomes | Fields | Callback |
| --- | --- | --- | --- |
| `Change` | `QueryChanged` |  | `on_value_changed` → `on_query_changed` |

### `SelectionPanelEvent`

| Today | Becomes | Fields | Callback |
| --- | --- | --- | --- |
| `ActivateRow` | `Activate` |  | `on_activate_row` → `on_activate` |
| `ActiveIndexChanged` | `ActiveItemChanged` |  | `on_active_index_changed` → `on_active_item_changed` |
| `HoverChanged` | `HoveredItemChanged` |  | `on_hover_changed` → `on_hovered_item_changed` |

### `SelectorEvent`

| Today | Becomes | Fields | Callback |
| --- | --- | --- | --- |
| `Change` | `SelectionChanged` |  | `on_value_changed` → `on_selection_changed` |

### `SidebarEvent`

| Today | Becomes | Fields | Callback |
| --- | --- | --- | --- |
| `Select` | `Activate` | `id` → `item_id` | `on_select` → `on_activate` |
| `ItemFocused` | `ActiveItemChanged` | `id` → `item_id` | `on_item_focused` → `on_active_item_changed` |
| `HoverChanged` | same | `id` → `item_id` | `on_hover_changed` stays |
| `SubMenuToggle` | `ExpandedChanged` | `id` → `item_id`, `open` → `expanded` | `on_sub_menu_toggle` → `on_expanded_changed` |
| `ItemPressedChanged` | same | `id` → `item_id` |  |

### `SliderEvent`

| Today | Becomes | Fields | Callback |
| --- | --- | --- | --- |
| `Change` | `ValueChanged` |  | `on_value_changed` stays |
| `Release` | `Commit` |  | `on_release` → `on_commit` |
| `DragStart` | `DragStarted` |  | `on_drag_start` → `on_drag_started` |
| `DragEnd` | `DragEnded` |  | `on_drag_end` → `on_drag_ended` |

### `SplitButtonEvent`

| Today | Becomes | Fields | Callback |
| --- | --- | --- | --- |
| `ActionClick` | `Activate` |  | `on_action_click` → `on_activate` |

### `SplitViewEvent`

| Today | Becomes | Fields | Callback |
| --- | --- | --- | --- |
| `ResizeStart` | `ResizeStarted` |  | `on_resize_start` → `on_resize_started` |
| `ResizeEnd` | `ResizeEnded` |  | `on_resize_end` → `on_resize_ended` |

### `SwitchEvent`

| Today | Becomes | Fields | Callback |
| --- | --- | --- | --- |
| `Change` | `ValueChanged` |  | `on_value_changed` stays |

### `TableEvent`

| Today | Becomes | Fields | Callback |
| --- | --- | --- | --- |
| `ActiveIndexChanged` | `ActiveItemChanged` | `active_index` → `index` | `on_active_index_changed` → `on_active_item_changed` |
| `RowHoverChanged` | `ItemHoverChanged` |  | `on_row_hover_changed` → `on_item_hover_changed` |

### `TabsEvent`

| Today | Becomes | Fields | Callback |
| --- | --- | --- | --- |
| `Activate` | same | `tab_id` → `item_id` |  |
| `Reactivate` | same | `tab_id` → `item_id` |  |
| `Change` | `SelectionChanged` | `tab_id` → `item_id` | `on_value_changed` → `on_selection_changed` |
| `ItemFocused` | `ActiveItemChanged` | `tab_id` → `item_id` | `on_item_focused` → `on_active_item_changed` |
| `DropdownRequested` | same | `tab_id` → `item_id` |  |
| `ItemBoundsChanged` | same | `tab_id` → `item_id` |  |
| `ItemHoverChanged` | same | `tab_id` → `item_id` |  |
| `ItemPressedChanged` | same | `tab_id` → `item_id` |  |

### `TextAreaEvent`

| Today | Becomes | Fields | Callback |
| --- | --- | --- | --- |
| `Change` | `ValueChanged` |  | `on_value_changed` stays |

### `TextFieldEvent`

| Today | Becomes | Fields | Callback |
| --- | --- | --- | --- |
| `Change` | `ValueChanged` |  | `on_value_changed` stays |

### `ToggleEvent`

| Today | Becomes | Fields | Callback |
| --- | --- | --- | --- |
| `Change` | `ValueChanged` |  | `on_value_changed` stays |

### `ToolbarEvent`

| Today | Becomes | Fields | Callback |
| --- | --- | --- | --- |
| `Click` | `Activate` | `id` → `item_id` | `on_click` → `on_activate` |
| `Change` | `ItemValueChanged` | `id` → `item_id` | `on_value_changed` → `on_item_value_changed` |

### `TooltipEvent`

| Today | Becomes | Fields | Callback |
| --- | --- | --- | --- |
| `Shown` | `OpenChanged` |  | `on_shown` → `on_open_changed` |
| `Hidden` | `OpenChanged` |  | `on_hidden` → `on_open_changed` |

### `TreeViewDragEvent`

| Today | Becomes | Fields | Callback |
| --- | --- | --- | --- |
| `Started` | `DragStarted` | `node_id` → `item_id`, `node_ids` → `item_ids` |  |
| `Ended` | `DragEnded` | `node_id` → `item_id`, `node_ids` → `item_ids` |  |
| `Rejected` | `DropRejected` | `node_id` → `item_id`, `node_ids` → `item_ids` |  |
| `ItemsRemoved` | same | `node_id` → `item_id`, `node_ids` → `item_ids` |  |
| `ItemsAdded` | same | `node_id` → `item_id`, `node_ids` → `item_ids` |  |
| `ItemsReordered` | same | `node_id` → `item_id`, `node_ids` → `item_ids` |  |
| `Dropped` | same | `node_id` → `item_id`, `node_ids` → `item_ids` |  |

### `TreeViewEvent`

| Today | Becomes | Fields | Callback |
| --- | --- | --- | --- |
| `NodeActivated` | `Activate` | `node_id` → `item_id` | `on_node_activated` → `on_activate` |
| `ActiveNodeChanged` | `ActiveItemChanged` | `node_id` → `item_id` | `on_active_node_changed` → `on_active_item_changed` |
| `RowHoverChanged` | `ItemHoverChanged` | `node_id` → `item_id` | `on_row_hover_changed` → `on_item_hover_changed` |
| `NodeExpanded` | `ExpandedChanged` | `node_id` → `item_id` | `on_node_expanded` → `on_expanded_changed` |
| `NodeCollapsed` | `ExpandedChanged` | `node_id` → `item_id` | `on_node_collapsed` → `on_expanded_changed` |
### Drag events (`DragDropEvent`, `SidebarDragEvent`)

Variant names already follow the rules. Only the field changes, on every variant: `keys` → `item_keys` on
`DragDropEvent` (generic data keys), `keys` → `item_ids` on `SidebarDragEvent` (string ids).

`AccordionDragEvent` and `TabsDragEvent` are aliases of these and follow them.

## Where behaviour changes

| Change | What a handler sees differently |
| --- | --- |
| Tree `NodeExpanded` + `NodeCollapsed` → `ExpandedChanged { expanded }` | one variant, read the flag |
| `OverlayWindowEvent` `Opened` + `Dismissed` → `OpenChanged { open }` | the same |
| `TooltipEvent` `Shown` + `Hidden` → `OpenChanged { open }` | the same |
| Escape on an open combo box or autocomplete | closes the list and sends `Dismiss`, keeping the text; a second Escape clears it |

## Also renamed

- `ToolbarItem::on_click` → `on_activate`, `ToolbarItem::on_change` → `on_value_changed`.
- `CommandEvent::is_click()` → `is_activate()`.

## Unchanged on purpose

- **Sidebar `HoverChanged`** keeps its shape (`item_id: Option`). It also reports the rail submenu opening, so
  splitting it into "left" and "entered" would not have been a rename.

- `FocusChanged`, `HoverChanged`, `PressedChanged`, `OpenChanged`, `PageChanged`, `SelectionChanged` where
  already named so.
- `Select` on menus and search pickers, `Complete`, `Clear`, `Dismiss`, `Submit`.
- `TableEvent::SelectedKeysChanged`: it matches the table's `row_key` and `set_selected_keys`.
- `ThumbAdded`, `ThumbRemoved`, `ThumbSelected`, `RowDrag`, `DragDrop`, `ProjectionChanged`.
- The press events' `key` (a keyboard key).
- `SelectionEvent`, `TextSelectionEvent`, `SidebarPanelEngineEvent`: internal, not part of this.

## Added

| Event | On |
| --- | --- |
| `Activate` | table (double-click, Enter) |
| `ItemContextRequested` | list box, tree, table, tabs, sidebar, control group, radio group |
| `ContextRequested` | slider (`thumb_id`, `value`) |
| `ActiveItemChanged` | combo box, autocomplete, search selector (the highlight in the open list) |
| `Commit` | text field and text area (focus leaves after an edit), scrollbar (a value settles) |
| `PressedChanged { pressed, key }` | checkbox, toggle, switch, radio button; keyboard presses on accordion and sidebar |
| `HoverChanged` | selector, search selector, combo box, autocomplete, popover button |
| `ItemHoverChanged` | list box |
| `FocusChanged` | toolbar, popover button |
| `Dismiss` | popover button, overlay window |

`RadioGroupEvent::SelectionChanged` also carries `selected_ids`. Every named variant above has a callback, and
so do the older variants that lacked one (sidebar focus, tab, group and radio item hover, text hover).

`ListBoxInput` gains `RequestContext` and `Hover`; `bind_row` sends both and takes the row's `on_hover`.
`TooltipEvent`, `TreeViewDragEvent` and `PopoverButtonEvent` are `non_exhaustive`.

## Removed

- `EnabledChanged` everywhere: only the application's own code caused it.
- `SidebarEvent::PresentationChanged`, `SelectionPanelEvent::OpenChanged`,
  `TreeViewEvent::SelectionPolicyChanged`: only a setter caused them.
- The value on `DragEnded` (slider, scrollbar, color field): `Commit` carries it.

## Decided against

- Item bounds and panel sizes stay in the event stream.
- The three resize payloads stay different (width, delta, sizes).
- The list box keeps returning its events as well as emitting them.
- The scroll container has no events.
- `Activate` does not carry mouse button or modifiers, and Return and keypad Enter are one key.
- Split view, resizable panels and pager have no control-level focus: the first and last have nothing
  focusable, and resizable panels report their handles.
