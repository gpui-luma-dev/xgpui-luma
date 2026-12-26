use gpui::{point, px, size};

use super::*;

/// An editor on a 1000 × 560 canvas, fitted to its scene as the page is on first render.
fn editor() -> Editor {
    let mut editor =
        Editor { bounds: Bounds::new(point(px(20.), px(40.)), size(px(1000.), px(560.))), ..Editor::default() };
    editor.fit(false);
    editor
}

fn press(editor: &mut Editor, world: WorldPoint, shift: bool) {
    let at = editor.screen(world);
    editor.begin_move(editor.pick(world).unwrap(), at, shift);
}

#[test]
fn shapes_are_picked_by_their_geometry_not_their_boxes() {
    let editor = editor();
    let pick = |x, y| editor.pick(WorldPoint::new(x, y));
    // Inside the ring's hole, the rectangle underneath is hit, not the ring.
    assert_eq!(pick(270., 190.), Some(0));
    // On the ring itself.
    assert_eq!(pick(170., 110.), Some(1));
    // In the concave path's notch, which lies inside its box.
    assert_eq!(pick(600., 200.), None);
    // On the open curve's stroke, and away from it inside its box.
    assert_eq!(pick(70., 320.), Some(2));
    assert_ne!(pick(200., 320.), Some(2));
    // The overlapping rectangle.
    assert_eq!(pick(480., 380.), Some(4));
}

#[test]
fn picking_follows_a_shape_after_it_moves() {
    let mut editor = editor();
    let old = editor.scene.items()[1].bounds;
    assert!(editor.scene.set_bounds_many([(1, old.translated(WorldPoint::new(800., 0.)))]));
    assert_eq!(editor.pick(WorldPoint::new(970., 110.)), Some(1), "the ring at its new place");
    assert_eq!(editor.pick(WorldPoint::new(1070., 190.)), None, "its hole moved with it");
    assert_ne!(editor.pick(WorldPoint::new(170., 110.)), Some(1), "nothing left at the old place");
}

#[test]
fn shift_click_groups_and_escape_puts_a_move_back() {
    let mut editor = editor();
    press(&mut editor, WorldPoint::new(100., 120.), false);
    editor.up(editor.screen(WorldPoint::new(100., 120.)), false);
    press(&mut editor, WorldPoint::new(170., 110.), true);
    assert_eq!(editor.selected, BTreeSet::from([0, 1]));
    let before: Vec<_> = [0, 1].map(|i| editor.scene.items()[i].bounds).to_vec();
    press(&mut editor, WorldPoint::new(100., 120.), false);
    assert!(editor.moving.is_some(), "pressing a selected shape moves the group");
    editor.movement(editor.screen(WorldPoint::new(160., 170.)), true);
    assert_ne!(editor.scene.items()[0].bounds.min, before[0].min);
    editor.run(Action::Cancel);
    for (i, bounds) in before.iter().enumerate() {
        assert_eq!(editor.scene.items()[i].bounds.min, bounds.min, "shape {i} is back");
    }
    assert!(editor.moving.is_none());
}

#[test]
fn a_free_move_follows_the_pointer_and_a_snapped_one_shows_its_guides() {
    let mut editor = editor();
    let original = editor.scene.items()[4].bounds;
    press(&mut editor, WorldPoint::new(480., 380.), false);
    assert_eq!(editor.selected, BTreeSet::from([4]));
    editor.up(editor.screen(WorldPoint::new(493.25, 371.5)), true);
    let moved = editor.scene.items()[4].bounds;
    assert!((moved.min.x - original.min.x - 13.25).abs() < 1e-3 && (moved.min.y - original.min.y + 8.5).abs() < 1e-3);
    // A snapped move lands where snap_translation says, and shows its guides while dragging.
    let start = editor.scene.items()[4].bounds;
    press(&mut editor, WorldPoint::new(500., 380.), false);
    let pointer = WorldPoint::new(500. - (start.min.x - 80.) + 2., 380.);
    editor.movement(editor.screen(pointer), false);
    let expected = editor.scene.snap_translation(
        start,
        WorldPoint::new(pointer.x - 500., 0.),
        SNAP_DISTANCE / editor.camera.zoom(),
        SNAP_SEARCH / editor.camera.zoom(),
        |object| std::ptr::eq(object, &editor.scene.items()[4].data) || object.hidden || object.locked,
    );
    let snapped = editor.scene.items()[4].bounds;
    assert!((snapped.min.x - start.min.x - expected.delta.x).abs() < 1e-3);
    assert!(!editor.guides.is_empty(), "the left edges align with the background rectangle");
    editor.up(editor.screen(pointer), false);
    assert!(editor.guides.is_empty());
}

#[test]
fn recolor_lock_hide_and_show_all_act_on_the_selection() {
    let mut editor = editor();
    press(&mut editor, WorldPoint::new(480., 380.), false);
    editor.up(editor.screen(WorldPoint::new(480., 380.)), false);
    let (geometry, content, color) =
        (editor.scene.cache_key(), editor.scene.content_cache_key(), editor.scene.items()[4].data.color);
    editor.run(Action::Recolor);
    assert_eq!(editor.scene.cache_key(), geometry, "recolor leaves the geometry alone");
    assert_ne!(editor.scene.content_cache_key(), content, "but changes what the overview draws");
    assert_ne!(editor.scene.items()[4].data.color, color);
    editor.refresh_overview();
    assert_eq!(editor.overview_key, editor.scene.content_cache_key(), "the overview rebuilds");
    editor.run(Action::Lock);
    assert!(editor.pick(WorldPoint::new(480., 380.)).is_none(), "locked shapes can't be picked");
    editor.run(Action::Lock);
    assert_eq!(editor.pick(WorldPoint::new(480., 380.)), Some(4));
    editor.run(Action::Hide);
    assert!(editor.pick(WorldPoint::new(480., 380.)).is_none(), "hidden shapes can't be picked");
    editor.run(Action::ShowAll);
    assert_eq!(editor.pick(WorldPoint::new(480., 380.)), Some(4));
}

#[test]
fn fit_selection_frames_it_and_recenter_keeps_the_drawing_together() {
    let mut editor = editor();
    press(&mut editor, WorldPoint::new(480., 380.), false);
    editor.up(editor.screen(WorldPoint::new(480., 380.)), false);
    editor.run(Action::FitSelection);
    let bounds = editor.scene.items()[4].bounds;
    let viewport = editor.viewport();
    let screen = editor.camera.world_bounds_to_screen(bounds, viewport);
    assert!(screen.min.x >= FIT_PADDING - 1e-4 && screen.min.y >= FIT_PADDING - 1e-4);
    assert!(screen.max.x <= viewport.x - FIT_PADDING + 1e-4 && screen.max.y <= viewport.y - FIT_PADDING + 1e-4);

    let before: Vec<_> = editor.scene.items().iter().map(|item| item.bounds.min).collect();
    let zoom = editor.camera.zoom();
    editor.run(Action::Recenter);
    let after: Vec<_> = editor.scene.items().iter().map(|item| item.bounds.min).collect();
    let shift = WorldPoint::new(after[0].x - before[0].x, after[0].y - before[0].y);
    for (a, b) in before.iter().zip(&after) {
        assert!(
            (b.x - a.x - shift.x).abs() < 1e-9 && (b.y - a.y - shift.y).abs() < 1e-9,
            "shapes keep their placement"
        );
    }
    let all = editor.scene.items().iter().map(|item| item.bounds).reduce(union).unwrap();
    assert!(
        (all.min.x + all.max.x).abs() < 1e-9 && (all.min.y + all.max.y).abs() < 1e-9,
        "the drawing is centered on the origin"
    );
    assert_eq!(editor.camera.center(), WorldPoint::new(0., 0.));
    assert_eq!(editor.camera.zoom(), zoom, "re-centering keeps the zoom");
}

#[test]
fn background_marquee_selects_visible_unlocked_shapes_and_cancel_restores_selection() {
    let mut editor = editor();
    editor.selected.insert(4);
    editor.scene.data_mut(0).unwrap().locked = true;
    editor.scene.data_mut(1).unwrap().hidden = true;
    let start = editor.screen(WorldPoint::new(-100., -100.));
    let end = editor.screen(WorldPoint::new(1000., 1000.));
    editor.begin_marquee(start, false);
    editor.movement(end, false);
    assert_eq!(editor.selected, BTreeSet::from([2, 3, 4]));
    editor.cancel();
    assert_eq!(editor.selected, BTreeSet::from([4]));
    editor.begin_marquee(end, false);
    editor.up(start, false);
    assert_eq!(editor.selected, BTreeSet::from([2, 3, 4]));
}

#[test]
fn a_pan_survives_resize_until_fit_scene_is_requested() {
    let mut editor = editor();
    let start = editor.bounds.origin + point(px(2.), px(2.));
    let end = start + point(px(50.), px(38.));
    let before = editor.camera.center();
    assert!(editor.navigate(Navigation::Pan(end - start)));
    let center = editor.camera.center();
    assert_ne!(center, before);
    let zoom = editor.camera.zoom();
    let mut bounds = editor.bounds;
    bounds.size.height = px(400.);
    editor.set_bounds(bounds);
    assert_eq!(editor.camera.center(), center);
    assert_eq!(editor.camera.zoom(), zoom);

    editor.run(Action::FitScene);
    let fitted = editor.camera.zoom();
    bounds.size.height = px(800.);
    editor.set_bounds(bounds);
    assert!(editor.camera.zoom() > fitted);
}

#[test]
fn every_key_maps_to_its_action() {
    for (key, action) in [
        ("f", Action::FitScene),
        ("s", Action::FitSelection),
        ("c", Action::Recolor),
        ("l", Action::Lock),
        ("r", Action::RebuildIndex),
        ("0", Action::Recenter),
        ("escape", Action::Cancel),
    ] {
        assert_eq!(Action::for_key(key, Modifiers::default()), Some(action), "{key}");
    }
    for (key, action) in [("h", Action::Hide), ("v", Action::ShowAll)] {
        assert_eq!(Action::for_key(key, Modifiers::shift()), Some(action));
        assert_eq!(Action::for_key(key, Modifiers::default()), None);
    }
    assert_eq!(Action::for_key("x", Modifiers::default()), None);
}

#[cfg(feature = "test-support")]
#[test]
fn editor_routes_click_move_rollback_and_marquee_through_the_surface() {
    use gpui::MouseButton::Left;
    let mut app = gpui::TestAppContext::single();
    app.update(|cx| xgpui_luma::init(cx).unwrap());
    let (lab, cx) = app.add_window_view(|_, cx| ShapeEditor::new(crate::theme::default_look(), cx));
    cx.simulate_resize(size(px(1050.), px(1150.)));
    cx.run_until_parked();
    let (at, before, bounds) = cx.update(|_, cx| {
        let editor = &lab.read(cx).editor;
        (editor.screen(WorldPoint::new(480., 380.)), editor.scene.items()[4].bounds, editor.bounds)
    });
    cx.update(|_, cx| assert_eq!(lab.read(cx).surface.tool(), Some(SurfaceTool::Select)));
    cx.simulate_click(at, Default::default());
    cx.update(|_, cx| assert_eq!(lab.read(cx).editor.selected, BTreeSet::from([4])));
    let to = at + point(px(32.), px(12.));
    for shortcut in [Some("escape"), Some("r"), None] {
        cx.simulate_mouse_down(at, Left, Default::default());
        cx.simulate_mouse_move(to, Left, Default::default());
        cx.update(|_, cx| assert_ne!(lab.read(cx).editor.scene.items()[4].bounds.min, before.min));
        if let Some(key) = shortcut {
            cx.simulate_keystrokes(key);
        } else {
            lab.update(cx, |view, cx| view.leave(cx));
        }
        cx.update(|_, cx| {
            let view = lab.read(cx);
            assert!(!view.surface.is_active(), "shortcut {shortcut:?} or leaving the page must release the drag");
            assert_eq!(view.editor.scene.items()[4].bounds.min, before.min);
        });
        cx.simulate_mouse_up(to, Left, Default::default());
    }
    lab.update(cx, |view, cx| view.enter("Shape Editor", cx));
    cx.simulate_mouse_down(at, Left, Default::default());
    cx.simulate_mouse_move(to, Left, Default::default());
    cx.simulate_keystrokes("h");
    cx.simulate_mouse_up(to, Left, Default::default());
    cx.run_until_parked();
    let camera = cx.update(|_, cx| {
        let view = lab.read(cx);
        assert_eq!(view.tools.read(cx).selected_id().unwrap(), "pan");
        assert!(!view.editor.scene.items()[4].data.hidden);
        assert_eq!(view.editor.scene.items()[4].bounds.min, before.min);
        view.editor.camera.center()
    });
    cx.simulate_mouse_down(at, Left, Default::default());
    cx.simulate_mouse_up(to, Left, Default::default());
    cx.update(|_, cx| {
        let editor = &lab.read(cx).editor;
        assert_ne!(editor.camera.center(), camera);
        assert_eq!(editor.scene.items()[4].bounds.min, before.min);
        assert_eq!(editor.selected, BTreeSet::from([4]));
    });
    cx.simulate_keystrokes("v f");
    cx.run_until_parked();
    let inset = point(px(5.), px(5.));
    cx.simulate_mouse_down(bounds.origin + inset, Left, Default::default());
    cx.simulate_mouse_up(bounds.bottom_right() - inset, Left, Default::default());
    cx.update(|_, cx| {
        let editor = &lab.read(cx).editor;
        assert_eq!(editor.selected.len(), editor.scene.len());
        assert!(editor.marquee.is_none());
    });
}

#[cfg(feature = "test-support")]
#[test]
fn the_page_fits_the_scene_and_its_buttons_run_actions() {
    let mut app = gpui::TestAppContext::single();
    app.update(|cx| xgpui_luma::init(cx).expect("initialize SDK"));
    let (lab, cx) = app.add_window_view(|_, cx| ShapeEditor::new(crate::theme::default_look(), cx));
    lab.update(cx, |lab, cx| lab.enter("Shape Editor", cx));
    cx.run_until_parked();
    for slot in [
        "shape-editor-title",
        "shape-editor-hero",
        "shape-editor-cards",
        "shape-editor-canvas",
        "shape-editor-overview",
    ] {
        assert!(cx.debug_bounds(slot).is_some(), "{slot}");
    }
    cx.update(|_, cx| assert!(lab.read(cx).ready_for_capture(cx), "the first render with a size fits the scene"));
    let (toolbar, canvas) =
        (cx.debug_bounds("shape-editor-toolbar").unwrap(), cx.debug_bounds("shape-editor-canvas").unwrap());
    assert!(toolbar.bottom() <= canvas.top(), "the buttons sit above the canvas");
    let (cards, overview) =
        (cx.debug_bounds("shape-editor-cards").unwrap(), cx.debug_bounds("shape-editor-overview").unwrap());
    assert!(cards.top() > canvas.bottom(), "the cards row is below the canvas");
    assert!(cards.contains(&overview.center()), "the overview is a card in that row");
    let mut last_zoom = 0.;
    let mut last_height = px(0.);
    for height in [800., 1150., 1350., 2200.] {
        cx.simulate_resize(size(px(1050.), px(height)));
        cx.run_until_parked();
        let canvas = cx.debug_bounds("shape-editor-canvas").unwrap();
        let zoom = cx.update(|_, cx| lab.read(cx).editor.camera.zoom());
        if height == 800. {
            assert_eq!(canvas.size.height, px(400.));
        } else if height == 2200. {
            assert_eq!(canvas.size.height, canvas.size.width);
        } else {
            assert!(canvas.size.height > last_height);
            if height == 1150. {
                assert!(zoom > last_zoom, "resize should refit an untouched scene");
            }
        }
        last_height = canvas.size.height;
        last_zoom = zoom;
    }
    let manual = lab.update(cx, |lab, cx| {
        lab.editor.navigate(Navigation::Zoom { anchor: lab.editor.bounds.center(), factor: 1.5 });
        cx.notify();
        lab.editor.camera.zoom()
    });
    cx.simulate_resize(size(px(900.), px(800.)));
    cx.run_until_parked();
    cx.update(|_, cx| assert_eq!(lab.read(cx).editor.camera.zoom(), manual));
    let hide = cx.update(|_, cx| lab.read(cx).buttons[4].clone());
    lab.update(cx, |lab, _| lab.editor.selected = BTreeSet::from([4]));
    hide.update(cx, |_, cx| cx.emit(xgpui_luma::controls::button::ButtonEvent::Activate));
    cx.run_until_parked();
    cx.update(|_, cx| assert!(lab.read(cx).editor.scene.items()[4].data.hidden, "the Hide button hides the selection"));
}
