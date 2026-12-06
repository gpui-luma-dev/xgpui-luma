use gpui::{prelude::*, *};

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum ThumbShape {
    #[default]
    Circle,
    Square,
    Bar,
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum ThumbAxis {
    #[default]
    Horizontal,
    Vertical,
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum TrackEndcaps {
    #[default]
    Rounded,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThumbLayoutHint {
    pub supported_positions: &'static [super::types::ThumbPosition],
    pub preferred_position: super::types::ThumbPosition,
    pub preferred_track_endcaps: TrackEndcaps,
}

impl ThumbShape {
    pub fn layout_hint(self) -> ThumbLayoutHint {
        use super::types::ThumbPosition;
        const ALL_POSITIONS: &[ThumbPosition] = &[ThumbPosition::InsideSlider, ThumbPosition::EdgeToEdge];
        const INSIDE_ONLY: &[ThumbPosition] = &[ThumbPosition::InsideSlider];

        match self {
            ThumbShape::Circle | ThumbShape::Square => ThumbLayoutHint {
                supported_positions: ALL_POSITIONS,
                preferred_position: ThumbPosition::InsideSlider,
                preferred_track_endcaps: TrackEndcaps::Rounded,
            },
            ThumbShape::Bar => ThumbLayoutHint {
                supported_positions: INSIDE_ONLY,
                preferred_position: ThumbPosition::InsideSlider,
                preferred_track_endcaps: TrackEndcaps::Rounded,
            },
        }
    }
}

pub(crate) fn bar_main_axis_size(thumb_size: Pixels) -> Pixels {
    // Bar width should be roughly 30% of thumb size
    px((thumb_size.as_f32() * 0.3).max(4.0))
}

pub type ColorThumbPainter =
    std::sync::Arc<dyn Fn(Bounds<Pixels>, &mut Window, &mut App) -> anyhow::Result<()> + Send + Sync>;

#[derive(IntoElement)]
pub struct ColorThumb {
    style: ThumbStyle,
    painter: Option<ColorThumbPainter>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThumbStyle {
    pub size: Pixels,
    pub color: Option<Hsla>,
    pub shape: ThumbShape,
    pub axis: ThumbAxis,
    pub active: bool,
    pub border_outer: Hsla,
    pub border_inner: Hsla,
    pub border_width: Pixels,
    pub inner_inset: Pixels,
    pub square_radius: Pixels,
    pub active_shadow: bool,
    pub show_inner_border: bool,
    pub show_outer_border: bool,
}

impl ThumbStyle {
    pub fn new(size: impl Into<Pixels>) -> Self {
        Self {
            size: size.into(),
            color: None,
            shape: ThumbShape::default(),
            axis: ThumbAxis::default(),
            active: false,
            border_outer: black(),
            border_inner: white(),
            border_width: px(1.0),
            inner_inset: px(2.0),
            square_radius: px(0.0),
            active_shadow: true,
            show_inner_border: true,
            show_outer_border: true,
        }
    }

    fn metrics(self) -> ThumbMetrics {
        let thumb_inner_size = self.size - self.inner_inset;
        let bar_outer_main = bar_main_axis_size(self.size);
        let bar_inner_main = bar_outer_main - self.inner_inset;
        let thumb_inner_cross = self.size - self.inner_inset;

        ThumbMetrics { thumb_inner_size, bar_outer_main, bar_inner_main, thumb_inner_cross }
    }
}

impl Default for ThumbStyle {
    fn default() -> Self {
        Self::new(px(0.0))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct ThumbMetrics {
    thumb_inner_size: Pixels,
    bar_outer_main: Pixels,
    bar_inner_main: Pixels,
    thumb_inner_cross: Pixels,
}

impl ColorThumb {
    pub fn new(size: impl Into<Pixels>) -> Self {
        Self { style: ThumbStyle::new(size), painter: None }
    }

    pub fn background_painter(mut self, painter: ColorThumbPainter) -> Self {
        self.painter = Some(painter);
        self
    }

    pub fn color(mut self, color: impl Into<Hsla>) -> Self {
        self.style.color = Some(color.into());
        self
    }

    pub fn shape(mut self, shape: ThumbShape) -> Self {
        self.style.shape = shape;
        self
    }

    pub fn axis(mut self, axis: ThumbAxis) -> Self {
        self.style.axis = axis;
        self
    }

    pub fn square_radius(mut self, radius: impl Into<Pixels>) -> Self {
        self.style.square_radius = radius.into();
        self
    }

    pub fn active(mut self, active: bool) -> Self {
        self.style.active = active;
        self
    }

    pub fn border_outer_color(mut self, color: impl Into<Hsla>) -> Self {
        self.style.border_outer = color.into();
        self
    }

    pub fn border_inner_color(mut self, color: impl Into<Hsla>) -> Self {
        self.style.border_inner = color.into();
        self
    }

    /// The rings from a control's `.lss` (#545): the `thumb` part's border and width (the outer ring) and the
    /// `thumb_inner` part's border.
    pub(crate) fn ringed(self, style: &xgpui_luma::style::lss::Resolved) -> Self {
        use xgpui_luma::style::PartRead;
        use xgpui_luma::style::lss::PartId;
        let (outer, inner) = (style.part(PartId::new("thumb")), style.part(PartId::new("thumb_inner")));
        self.border_width(px(outer.number("border_width")))
            .border_outer_color(outer.color("border"))
            .border_inner_color(inner.color("border"))
    }

    /// The width of both rings (1px by default); the inner ring sits inside the outer one.
    pub fn border_width(mut self, width: impl Into<Pixels>) -> Self {
        self.style.border_width = width.into();
        self.style.inner_inset = self.style.border_width * 2.0;
        self
    }

    #[allow(dead_code)] // Kept for future thumb-style experiments in stories.
    pub fn inner_border(mut self, show: bool) -> Self {
        self.style.show_inner_border = show;
        self
    }

    #[allow(dead_code)] // Kept for future thumb-style experiments in stories.
    pub fn outer_border(mut self, show: bool) -> Self {
        self.style.show_outer_border = show;
        self
    }

    fn render_bar(style: ThumbStyle, metrics: ThumbMetrics) -> Div {
        div()
            .when(style.axis == ThumbAxis::Vertical, |this| this.w(style.size).h(metrics.bar_outer_main))
            .when(style.axis == ThumbAxis::Horizontal, |this| this.w(metrics.bar_outer_main).h(style.size))
            .child(
                div()
                    .when(style.axis == ThumbAxis::Vertical, |this| this.w(style.size).h(metrics.bar_outer_main))
                    .when(style.axis == ThumbAxis::Horizontal, |this| this.w(metrics.bar_outer_main).h(style.size))
                    .when(style.show_outer_border, |this| {
                        this.border(style.border_width).border_color(style.border_outer)
                    })
                    .when_some(style.color, |this, color| this.bg(color))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .when(style.axis == ThumbAxis::Vertical, |this| {
                                this.w(metrics.thumb_inner_cross).h(metrics.bar_inner_main)
                            })
                            .when(style.axis == ThumbAxis::Horizontal, |this| {
                                this.w(metrics.bar_inner_main).h(metrics.thumb_inner_cross)
                            })
                            .when(style.show_inner_border, |this| {
                                this.border(style.border_width).border_color(style.border_inner)
                            })
                            .when_some(style.color, |this, color| this.bg(color))
                            .when(style.active && style.active_shadow, |this| this.shadow_md()),
                    ),
            )
    }

    fn render_circle_or_square(style: ThumbStyle, metrics: ThumbMetrics) -> Div {
        let is_circle = style.shape == ThumbShape::Circle;
        let square_radius = style.square_radius;
        let inner_square_radius = (square_radius - style.inner_inset).max(px(0.0));

        div()
            .size(style.size)
            .map(|this| {
                if is_circle {
                    this.rounded_full()
                } else {
                    this.rounded(square_radius)
                }
            })
            .when(style.show_outer_border, |this| this.border(style.border_width).border_color(style.border_outer))
            .when_some(style.color, |this, color| this.bg(color))
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .size(metrics.thumb_inner_size)
                    .map(|this| {
                        if is_circle {
                            this.rounded_full()
                        } else {
                            this.rounded(inner_square_radius)
                        }
                    })
                    .when(style.show_inner_border, |this| {
                        this.border(style.border_width).border_color(style.border_inner)
                    })
                    .when_some(style.color, |this, color| this.bg(color))
                    .when(style.active && style.active_shadow, |this| this.shadow_md()),
            )
    }
}

impl RenderOnce for ColorThumb {
    fn render(self, _: &mut Window, _cx: &mut App) -> impl IntoElement {
        let style = self.style;
        let metrics = style.metrics();

        let root = match style.shape {
            ThumbShape::Bar => Self::render_bar(style, metrics),
            ThumbShape::Circle | ThumbShape::Square => Self::render_circle_or_square(style, metrics),
        };
        root.relative().when_some(self.painter, |root, painter| {
            root.child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, cx| {
                        let _ = painter(bounds, window, cx);
                    },
                )
                .absolute()
                .top(px(2.))
                .left(px(2.))
                .size((style.size - px(4.)).max(px(0.))),
            )
        })
    }
}

/// A radial control's thumb (the color ring's and arc's) centered at `center`: a circle in `color`, ringed and
/// shadowed from the control's `.lss` (#545): the `thumb` part's border, width and shadow (the outer ring), and the
/// `thumb_inner` part's border.
pub(crate) fn styled_radial_thumb(
    id: impl Into<gpui::ElementId>,
    center: (f32, f32),
    size: f32,
    color: Hsla,
    style: &xgpui_luma::style::lss::Resolved,
) -> gpui::Stateful<Div> {
    use xgpui_luma::style::PartRead;
    use xgpui_luma::style::lss::PartId;
    let half = size * 0.5;
    div()
        .id(id)
        .absolute()
        .left(px(center.0 - half))
        .top(px(center.1 - half))
        .size(px(size))
        .rounded_full()
        .shadow(style.part(PartId::new("thumb")).box_shadow())
        .child(ColorThumb::new(px(size)).shape(ThumbShape::Circle).active(false).color(color).ringed(style))
}
