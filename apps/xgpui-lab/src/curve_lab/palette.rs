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

// Stroke Picking: the stroke footprint and its guides, on the same plate.

/// The painted footprint while the pointer misses it.
pub(super) const FOOTPRINT: u32 = 0x5aa9ff;
/// The footprint, and the pointer dot, on a hit.
pub(super) const HIT: u32 = 0x4dd2a8;
/// The pointer dot on a miss.
pub(super) const MISS: u32 = 0xff6b6b;
/// The footprint's bounding box.
pub(super) const BOUNDS: u32 = 0xffd166;
/// The connector's centerline.
pub(super) const CENTERLINE: u32 = 0x9fb0cc;

// Contour Frames: the path and the frames sampled along it.

/// The sampled path.
pub(super) const PATH: u32 = 0x8fa3c3;
/// Tangent arrows.
pub(super) const TANGENT_ARROW: u32 = 0x4dd2a8;
/// Normal ticks.
pub(super) const NORMAL_TICK: u32 = 0xffd166;
/// The point each frame sits on.
pub(super) const FRAME_POINT: u32 = 0xf0f5ff;

// Node Editor: anchors by mode, and the selected node's handles.

/// Corner anchors.
pub(super) const NODE_CORNER: u32 = 0xff9f43;
/// Smooth and symmetric anchors, and handles.
pub(super) const NODE_HANDLE: u32 = 0x9ecbff;
/// Automatic (Catmull-Rom, natural, Hobby) anchors.
pub(super) const NODE_AUTO: u32 = 0x7ee0a1;

// Series Curves and Shapes & Strokes: series lines, sample markers, area fills and the clip viewport.

/// A series line, and the fitted freehand centerline.
pub(super) const SERIES: u32 = 0x8fd3ff;
/// Sample markers.
pub(super) const SERIES_SAMPLE: u32 = 0xffffff;
/// Area fills, drawn translucent.
pub(super) const SERIES_AREA: u32 = 0x3a8fd9;
/// The clipping viewport.
pub(super) const VIEWPORT: u32 = 0xf2a65a;
/// The squircle fill.
pub(super) const SQUIRCLE: u32 = 0x3a6bc4;
/// The freehand stroke's outline.
pub(super) const FREEHAND: u32 = 0xe8eefc;

// ACES Log: the two encodings and the landmarks behind them.

/// ACEScct.
pub(super) const ACESCCT: u32 = 0x8fd3ff;
/// The 48-nit log2 shaper.
pub(super) const LOG2_SHAPER: u32 = 0xf2a65a;
/// Code value 1.0 and linear 1.0.
pub(super) const ACES_ONE: u32 = 0xa8643a;
/// ACEScct's linear break, 2⁻⁷.
pub(super) const ACES_BREAK: u32 = 0x4f8c96;

// Mesh Lattice: tangent arms along each axis.

/// U tangents.
pub(super) const TANGENT_U: u32 = 0xff8a65;
/// V tangents.
pub(super) const TANGENT_V: u32 = 0x64d2ff;

// Spine Inspector: the frame at t and the trim ends.

/// The frame's tangent arm.
pub(super) const FRAME_TANGENT: u32 = 0xff5a5a;
/// The frame's normal arm.
pub(super) const FRAME_NORMAL: u32 = 0x5aff8a;
/// The trim's ends.
pub(super) const TRIM_END: u32 = 0xffa040;
