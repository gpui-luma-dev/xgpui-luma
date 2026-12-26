//! The initiating button owns the gesture through release. Only the free-movement
//! modifier is sampled again during an edit.
use gpui::{App, Modifiers, MouseButton, MouseDownEvent, Pixels, Point};
use super::{Navigation, NavigationSource, SurfaceTool, element::State, policy::Tool};

const DRAG_THRESHOLD: f64 = 2.;

#[derive(Clone, Copy, Default)]
pub(super) enum Gesture<T> {
    #[default]
    Idle,
    Pan {
        button: MouseButton,
        previous: Point<Pixels>,
    },
    Pending {
        origin: Point<Pixels>,
        target: Option<T>,
        additive: bool,
        marquee: bool,
    },
    Editing,
}

impl<T> Gesture<T> {
    pub fn button(&self) -> Option<MouseButton> {
        match self {
            Self::Idle => None,
            Self::Pan { button, .. } => Some(*button),
            Self::Pending { .. } | Self::Editing => Some(MouseButton::Left),
        }
    }
}

impl<M, T: Copy> State<M, T> {
    pub(super) fn begin(&self, model: &mut M, event: &MouseDownEvent, space: bool) -> bool {
        if self.gesture.get().button().is_some() {
            return false;
        }
        let origin = event.position;
        let pan_only = space || self.editor_tool().is_some_and(|active| active.get() == SurfaceTool::Pan);
        if !pan_only
            && event.button == MouseButton::Left
            && event.click_count == 2
            && let Some(double_click) = self.double_click
        {
            double_click(model, origin);
            return true;
        }
        let pan = Gesture::Pan { button: event.button, previous: origin };
        match event.button {
            MouseButton::Middle => self.gesture.set(pan),
            MouseButton::Left if pan_only => self.gesture.set(pan),
            MouseButton::Left => match &self.tool {
                Tool::Viewer => self.gesture.set(pan),
                Tool::Drawing(tool) => {
                    self.gesture.set(Gesture::Editing);
                    (tool.start)(model, origin);
                }
                Tool::Editor(tool) => {
                    let force_marquee = (tool.marquee_when)(event.modifiers);
                    // A forced marquee overrides a drag, but a Shift-click still toggles the hit.
                    let target = (tool.pick)(model, origin);
                    let marquee = force_marquee || (target.is_none() && tool.marquee);
                    let additive = (tool.additive)(event.modifiers);
                    self.gesture.set(Gesture::Pending { origin, target, additive, marquee });
                }
            },
            MouseButton::Right => {
                let Tool::Drawing(tool) = &self.tool else { return false };
                let Some(secondary) = tool.secondary else { return false };
                secondary(model, origin);
            }
            _ => return false,
        }
        true
    }

    pub(super) fn advance(
        &self,
        model: &mut M,
        position: Point<Pixels>,
        modifiers: Modifiers,
        release: bool,
        cx: &mut App,
    ) {
        match self.gesture.get() {
            Gesture::Idle => return,
            Gesture::Pan { button, previous } => {
                self.gesture.set(if release {
                    Gesture::Idle
                } else {
                    Gesture::Pan { button, previous: position }
                });
                let delta = position - previous;
                if delta != Point::default() {
                    self.apply_navigation(model, Navigation::Pan(delta), NavigationSource::Drag, cx);
                }
                return;
            }
            Gesture::Pending { origin, target, additive, marquee } => {
                let Tool::Editor(tool) = &self.tool else { return };
                if (position - origin).magnitude() <= DRAG_THRESHOLD {
                    if release {
                        self.gesture.set(Gesture::Idle);
                        if target.is_none()
                            && let Some(click) = tool.background_click
                        {
                            click(model, origin);
                        } else {
                            (tool.select)(model, target, additive);
                        }
                    }
                    return;
                }
                if target.is_none() && !marquee {
                    (tool.select)(model, None, additive);
                    self.gesture.set(if release {
                        Gesture::Idle
                    } else {
                        Gesture::Pan { button: MouseButton::Left, previous: position }
                    });
                    self.apply_navigation(model, Navigation::Pan(position - origin), NavigationSource::Drag, cx);
                    return;
                }
                self.gesture.set(Gesture::Editing);
                match target {
                    Some(id) if !marquee => (tool.move_start)(model, id, origin, additive),
                    _ => (tool.marquee_start)(model, origin, additive),
                }
            }
            Gesture::Editing => {}
        }

        // The release itself can be the first point beyond the threshold.
        if !matches!(self.gesture.get(), Gesture::Editing) {
            return;
        }
        if release {
            self.gesture.set(Gesture::Idle);
        }
        match &self.tool {
            Tool::Editor(tool) => {
                let handle = if release { tool.release } else { tool.drag };
                handle(model, position, (tool.free)(modifiers));
            }
            Tool::Drawing(tool) => {
                let handle = if release { tool.release } else { tool.drag };
                handle(model, position);
            }
            Tool::Viewer => {}
        }
    }

    pub(super) fn take_cancel(&self) -> Option<fn(&mut M)> {
        if !matches!(self.gesture.take(), Gesture::Editing) {
            return None;
        }
        match &self.tool {
            Tool::Editor(tool) => Some(tool.cancel),
            Tool::Drawing(tool) => Some(tool.cancel),
            Tool::Viewer => None,
        }
    }
}
