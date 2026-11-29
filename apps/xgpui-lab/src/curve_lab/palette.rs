//! The graph's data colors. The plate, grid and annotations are the subject of the page, like the
//! Canvas scene, so they keep one dark treatment in both themes; everything around them (cards,
//! panels, controls, the inset's frame) comes from the look.

/// The graph and inset background.
pub(super) const PLATE: u32 = 0x060b13;
/// Background grid lines in the graph.
pub(super) const GRID: u32 = 0x183544;
/// The real and imaginary axes.
pub(super) const AXIS: u32 = 0x708095;
/// Axis ticks and annotations.
pub(super) const LABEL: u32 = 0xc2d0e3;
/// The source inset's own grid.
pub(super) const INSET_GRID: u32 = 0x243b50;
/// The inset's critical line, σ = ½.
pub(super) const INSET_CRITICAL: u32 = 0x698099;
/// The inset's draggable source line.
pub(super) const SOURCE_LINE: u32 = 0x84d8ff;
/// The drawing tip, its source marker and the axis-projection corner.
pub(super) const TIP: u32 = 0xffd166;
/// The tangent line at the tip.
pub(super) const TANGENT: u32 = 0x70e6ff;
/// Sample markers and the original-sample overlay.
pub(super) const SAMPLE: u32 = 0xffffff;
