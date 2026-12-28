/// Check the physical left mouse button on macOS before starting a window drag.
/// Other platforms return `true` and rely on the caller's drag event.
///
/// On macOS, `window.start_window_move()` delegates to `-[NSWindow performWindowDragWithEvent:]`,
/// passing `[NSApp currentEvent]`. If the drag is initiated after the mouse button has already been
/// released (e.g. rapid flick/click or delayed runloop dispatch), AppKit logs:
/// "Warning: Window move completed without beginning".
///
/// Checking the real-time button state ensures we only initiate native window dragging while the
/// left mouse button is physically held down.
#[inline]
pub fn is_left_mouse_down() -> bool {
    #[cfg(target_os = "macos")]
    {
        unsafe extern "C" {
            fn CGEventSourceButtonState(state_id: i32, button: u32) -> bool;
        }
        unsafe { CGEventSourceButtonState(0, 0) }
    }
    #[cfg(not(target_os = "macos"))]
    {
        true
    }
}
