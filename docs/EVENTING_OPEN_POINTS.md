# Eventing: open points

Behaviour and coverage questions left after the naming change (see [EVENT_NAMING.md](EVENT_NAMING.md)). Taken
from the eventing review of 15 October 2026, formerly `pages/eventing.html`, and from the later audit. Checked
against the code on 2026-12-08. Nothing here is agreed.

## Duplicate or noisy

- **Slider pointer-up reports the value twice,** as `Commit` and then `DragEnded`.
- **Layout traffic shares the event stream:** `ItemBoundsChanged` (groups, tabs) and `SizesChanged` (resizable
  panels, including animation frames).
- **Close and cancel:** menus and pickers send `OpenChanged { open: false }` on every close and add `Dismiss`
  only for a cancel. The overlay window and popover button have no such distinction.
- **Resizing reports three shapes:** split view a width, dock splitter a delta, resizable panels every size.

## Lost between layers

- **Radio group** keeps only the first of the group's selected ids.
- **Sidebar** drops its engine's focus and collapse events.
- **Popover button** does not pass on the panel's `Dismiss` or `FocusChanged`.
- **Toolbar** reports activation and values only, not its items' focus or open state.

## Missing

- **Table row activation:** Enter, Space and click only select.
- **Right-click requests** on items.
- **Highlight moves** in combo box, autocomplete and search selector are silent (the selection panel reports
  its own).
- **Scroll container** has no events.
- **Text area** has no `Submit`; neither text control commits on focus loss.
- **How something was activated:** no mouse button, modifiers or position.

## Shape

- **List box** returns events in a batch (`ListBoxUpdate`) as well as emitting them; no other collection does.
- **`PopoverButtonEvent`, `TooltipEvent`, `TreeViewDragEvent`** are not `non_exhaustive`.
- **Setters** emit on some controls and not others. Composites such as the paging table, popover button and
  sidebar depend on the ones that do, so changing this means rewiring them.
