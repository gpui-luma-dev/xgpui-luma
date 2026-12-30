//! A variation owns the field geometry and colors. The renderer and output space
//! stay with the workshop so the same field can be compared across renderers.
use super::*;
use crate::gradient_builder::ImageAdjustments;

#[derive(Clone, PartialEq)]
pub(super) struct FieldSnapshot {
    points: Vec<ControlPoint>,
    background: ColorValue,
    spreads: Vec<f32>,
    transforms: Vec<[f32; 2]>,
    spread: f32,
    softness: f32,
    hsl: bool,
    mixing: Mixing,
    base: f32,
    adjustments: ImageAdjustments,
    grain: f32,
}

impl Default for FieldSnapshot {
    fn default() -> Self {
        let points = freeform::default_points();
        Self {
            background: default_mesh_background(),
            spreads: vec![100.; points.len()],
            transforms: vec![[0., 1.]; points.len()],
            points,
            spread: 100.,
            softness: 100.,
            hsl: false,
            mixing: Mixing::Ordered,
            base: 0.25,
            adjustments: ImageAdjustments::default(),
            grain: 0.,
        }
    }
}

fn p3(hex: u32) -> ColorValue {
    let c = gpui::rgb(hex);
    ColorValue::display_p3(c.r, c.g, c.b, 1.)
}

impl FieldSnapshot {
    // Positions are normalized. Each point also sets spread, rotation and stretch.
    fn preset(background: u32, nodes: &[(f32, f32, u32, f32, f32, f32)]) -> Self {
        let mut field = Self::default();
        field.background = p3(background);
        field.points.clear();
        field.spreads.clear();
        field.transforms.clear();
        for (col, &(u, v, color, spread, angle, stretch)) in nodes.iter().enumerate() {
            field.points.push(ControlPoint { row: 0, col: col as u8, u, v, color: p3(color) });
            field.spreads.push(spread);
            field.transforms.push([angle, stretch]);
        }
        field
    }

    fn thumbnail(&self) -> Option<Arc<RenderImage>> {
        let points =
            self.points.iter().map(|p| p.with_color(self.adjustments.adjust_color(p.color))).collect::<Vec<_>>();
        rasterize_freeform_preview(
            size(px(90.), px(54.)),
            &encode_points(&points, OutputSpace::Srgb),
            encode(self.adjustments.adjust_color(self.background), OutputSpace::Srgb),
            self.spread,
            self.hsl,
            &FieldShape {
                mixing: self.mixing,
                background_weight: self.base,
                point_transforms: &self.transforms,
                point_spreads: &self.spreads,
                softness_percent: self.softness,
            },
        )
    }
}

pub(super) struct Variation {
    snapshot: FieldSnapshot,
    button: Entity<Button>,
}

impl Variation {
    pub(super) fn presets(look: &Look, cx: &mut Context<GradientBuilder>) -> Vec<Self> {
        [
            ("Original", FieldSnapshot::default()),
            (
                "Aurora",
                FieldSnapshot::preset(
                    0x080c32,
                    &[
                        (0.76, 0.26, 0x533aff, 125., -32., 1.4),
                        (0.19, 0.81, 0x008add, 100., -28., 1.7),
                        (0.49, 0.51, 0x0af9af, 71., -37., 2.8),
                        (0.32, 0.56, 0xcaff91, 36., -33., 2.4),
                        (0.82, 0.86, 0x29125d, 80., 12., 1.2),
                    ],
                ),
            ),
            (
                "Solar flare",
                FieldSnapshot::preset(
                    0x300522,
                    &[
                        (0.2, 0.3, 0xff1260, 125., 28., 1.4),
                        (0.7, 0.65, 0xff5005, 110., -20., 1.5),
                        (0.61, 0.39, 0xffca32, 67., -42., 2.),
                        (0.48, 0.52, 0xfff2cd, 33., -38., 2.5),
                    ],
                ),
            ),
            (
                "Porcelain",
                FieldSnapshot::preset(
                    0xffebd5,
                    &[
                        (0.82, 0.85, 0x1830ba, 135., 40., 1.2),
                        (0.16, 0.55, 0x69bccf, 118., 55., 1.4),
                        (0.45, 0.57, 0xfafff4, 70., 62., 2.5),
                        (0.83, 0.32, 0xff9876, 60., -35., 1.6),
                    ],
                ),
            ),
            (
                "Ultraviolet",
                FieldSnapshot::preset(
                    0x160625,
                    &[
                        (0.2, 0.77, 0x5931ff, 110., 0., 1.),
                        (0.77, 0.2, 0xff43ad, 110., 0., 1.),
                        (0.51, 0.46, 0xab7bff, 80., 30., 1.8),
                        (0.52, 0.61, 0x270651, 55., 24., 2.6),
                        (0.26, 0.22, 0x64eaff, 35., 28., 2.9),
                    ],
                ),
            ),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (label, snapshot))| Self::new(i, label, snapshot, look, cx))
        .collect()
    }

    fn new(i: usize, label: &str, snapshot: FieldSnapshot, look: &Look, cx: &mut Context<GradientBuilder>) -> Self {
        let button = workshop::thumbnail(
            ("freeform", i),
            label,
            snapshot.thumbnail(),
            look,
            cx,
            GradientBuilder::recall_freeform,
        );
        Self { snapshot, button }
    }
}

impl GradientBuilder {
    pub(super) fn freeform_snapshot(&self) -> FieldSnapshot {
        FieldSnapshot {
            points: self.frame_points().collect(),
            background: self.background,
            spreads: self.point_spreads.clone(),
            transforms: self.frame_transforms().into_owned(),
            spread: self.frame_spread(),
            softness: self.softness_percent,
            hsl: self.freeform_hsl,
            mixing: self.freeform_mixing,
            base: self.field_background_weight,
            adjustments: self.image_adjustments,
            grain: self.freeform_page.grain,
        }
    }

    pub(super) fn load_freeform(&mut self, snapshot: FieldSnapshot, cx: &mut Context<Self>) {
        self.set_freeform_animation(false, cx);
        self.dismiss_point_popup(cx);
        self.points = snapshot.points;
        self.point_ids = (self.next_point_id..self.next_point_id + self.points.len() as u64).collect();
        self.next_point_id += self.points.len() as u64;
        self.point_spreads = snapshot.spreads;
        self.point_transforms = snapshot.transforms;
        self.background = snapshot.background;
        self.spread_percent = snapshot.spread;
        self.softness_percent = snapshot.softness;
        self.freeform_hsl = snapshot.hsl;
        self.freeform_mixing = snapshot.mixing;
        self.field_background_weight = snapshot.base;
        self.image_adjustments = snapshot.adjustments;
        self.freeform_page.grain = snapshot.grain;
        self.sync_mesh_background_stop(cx);
        self.sync_point_spread(cx);
        self.blend_selector.update(cx, |s, cx| {
            s.set_selected_id(if self.freeform_hsl { "hsl" } else { "rgb" }, cx);
        });
        self.freeform_mixing_selector.update(cx, |s, cx| {
            s.set_selected_id(
                if self.freeform_mixing == Mixing::Normalized {
                    "normalized"
                } else {
                    "ordered"
                },
                cx,
            );
        });
        for (track, value) in [
            (&self.spread_slider, self.spread_percent),
            (&self.softness_slider, self.softness_percent),
            (&self.field_background_slider, self.field_background_weight),
            (&self.saturation_slider, self.image_adjustments.saturation),
            (&self.vibrance_slider, self.image_adjustments.vibrance),
            (&self.freeform_page.grain_slider, self.freeform_page.grain),
        ] {
            track.update(cx, |s, cx| s.set_value(value, cx));
        }
        self.export_status = None;
        self.preview_image_cache = None;
        self.ensure_preview_image_cache(self.preview_size, cx);
        cx.notify();
    }

    pub(in crate::gradient_builder::builder) fn reset_freeform_workshop(&mut self, cx: &mut Context<Self>) {
        self.freeform_page.previous = None;
        self.freeform_page.playback.reset(self.freeform_page.brush(), cx);
        self.load_freeform(FieldSnapshot::default(), cx);
    }

    pub(super) fn save_freeform(&mut self, cx: &mut Context<Self>) {
        let snapshot = self.freeform_snapshot();
        let variations = &mut self.freeform_page.variations;
        if variations.iter().any(|v| v.snapshot == snapshot) {
            return;
        }
        let i = variations.len();
        variations.push(Variation::new(i, &format!("Variation {}", i + 1), snapshot, &self.look, cx));
        cx.notify();
    }

    fn recall_freeform(&mut self, i: usize, cx: &mut Context<Self>) {
        let current = self.freeform_snapshot();
        let next = &self.freeform_page.variations[i].snapshot;
        if *next != current || self.freeform_page.playback.running() {
            self.freeform_page.previous = Some(current);
            self.load_freeform(next.clone(), cx);
        }
    }

    pub(super) fn freeform_variations(&self, cx: &mut Context<Self>) -> Div {
        let page = &self.freeform_page;
        let current = self.freeform_snapshot();
        let active = page.variations.iter().position(|v| v.snapshot == current);
        workshop::variation_strip(
            &self.look,
            active,
            page.variations.iter().map(|v| &v.button),
            &page.save,
            page.previous.as_ref().map(|_| &page.undo),
            cx,
        )
    }
}
