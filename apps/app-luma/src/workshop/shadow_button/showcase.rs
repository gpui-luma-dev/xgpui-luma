//! Four additional collections. Each recipe resolves to ordinary editable values.
use super::*;

fn solid(c: u32) -> Ink {
    Ink::solid(Some(gpui::rgb(c).into()))
}
fn tint(c: u32, opacity: f32) -> Ink {
    let mut ink = solid(c);
    ink.stops[0].alpha = opacity;
    ink
}
fn gradient(colors: &[u32], angle: f32) -> Ink {
    Ink { angle, ..Ink::new(colors) }
}
fn shade(colors: &[u32], y: f32, blur: f32, spread: f32, opacity: f32, falloff: f32) -> Layer {
    Layer {
        gradient: gradient(colors, 90.),
        falloff,
        color: Some(gpui::rgb(colors[0]).into()),
        ..Layer::new(y, blur, spread, opacity)
    }
}
impl Style {
    pub(super) fn showcase(&mut self, index: usize) {
        match index {
            9..=16 => self.chromatic(index - 9),
            17..=24 => self.glass(index - 17),
            25..=32 => self.neon(index - 25),
            33..=40 => self.finish(index - 33),
            _ => unreachable!("unknown button preset"),
        }
    }

    fn chromatic(&mut self, i: usize) {
        let ramps: &[&[u32]] = &[
            &[0xff397d, 0xf79823, 0x865aff, 0x00bded],
            &[0x17edaf, 0x00adf3, 0x8440ff],
            &[0xffc628, 0xff4517, 0xcb1457],
            &[0x591eff, 0xe252ff],
            &[0x00d4f0, 0xff3584],
            &[0x222440, 0x464774],
            &[0xff310a, 0xffb815, 0xff310a],
            &[0x16e5ec, 0x035ab9, 0x132057],
        ];
        let colors = ramps[i];
        self.shader = true;
        self.face = solid([0x16172c, 0x103942, 0x771c30, 0xf4eaff, 0x151928, 0xffda48, 0x38161c, 0x052b48][i]);
        self.radius = [12., 26., 8., 16., 6., 2., 24., 14.][i];
        let mut layer = shade(
            colors,
            [8., 5., 9., 6., 4., 5., 0., 4.][i],
            [15., 22., 13., 24., 7., 0., 13., 10.][i],
            [-1., 1., 0., 2., 0., 0., 2., 0.][i],
            88.,
            [1., 1.5, 0.75, 2., 0.5, 1., 0.75, 1.25][i],
        );
        layer.gradient.angle = [90., 115., 60., 135., 90., 90., 180., 180.][i];
        self.layers = vec![layer];
        match i {
            0 => self.lettering = gradient(&[0xff9e82, 0xf1caff, 0x68edff], 90.),
            1 => {
                self.border = Border::Gradient;
                self.edge = gradient(colors, 115.);
                self.width = 1.;
            }
            2 => {
                self.face = gradient(&[0xd13a09, 0x942552], 150.);
                self.layers.push(Layer { inset: true, ..shade(colors, 2., 4., 0., 85., 1.) });
            }
            3 => self.smoothing = 95.,
            4 => {
                self.layers[0].x = -5.;
                self.layers.push(Layer { x: 5., ..shade(&[0xff3388, 0x783dff], -3., 5., 0., 80., 1.) });
            }
            5 => {
                self.layers[0].x = 5.;
                self.border = Border::Solid;
                self.edge = solid(0x222440);
            }
            6 => {
                self.show_ring = true;
                self.ring = gradient(colors, 30.);
                self.ring_gap = 2.;
                self.ring_width = 1.;
            }
            _ => {
                self.layers[0].inset = true;
                self.layers.push(shade(colors, 5., 13., -2., 60., 1.));
            }
        }
    }
    fn glass(&mut self, i: usize) {
        let (base, alpha, edge, blur, radius) = [
            (0xffffff, 56., 0xffffff, 12., 14.),
            (0x006d79, 77., 0x9afff8, 8., 24.),
            (0xffbad9, 74., 0xfff0f8, 16., 10.),
            (0x101224, 84., 0x949ebc, 20., 8.),
            (0x0b6047, 80., 0x87ffbc, 5., 16.),
            (0xfffaec, 82., 0xffeda8, 25., 24.),
            (0xffb53a, 76., 0xffeb94, 9., 6.),
            (0xb1e2ff, 71., 0xf3ffff, 14., 18.),
        ][i];
        self.frost = blur;
        self.face = tint(base, alpha);
        self.foreground = Some(if matches!(i, 1 | 3 | 4) {
            gpui::white()
        } else {
            gpui::rgb(0x14203a).into()
        });
        self.radius = radius;
        self.edge = gradient(&[edge, base, edge], 140.);
        self.edge.stops[1].alpha = 15.;
        self.border = Border::Gradient;
        self.width = if i.is_multiple_of(2) { 1. } else { 2. };
        self.layers = vec![
            Layer { color: Some(gpui::rgb(0x122441).into()), ..Layer::new(5., 14., -3., 32.) },
            Layer { inset: true, color: Some(gpui::white()), ..Layer::new(1., 3., 0., 48.) },
        ];
        if i == 7 {
            self.face = gradient(&[edge, base, 0x91baff], 160.);
            for stop in &mut self.face.stops {
                stop.alpha = 68.;
            }
        }
    }
    fn neon(&mut self, i: usize) {
        let (a, b) = [
            (0x16ffce, 0x2ccfff),
            (0xff2a91, 0x4871ff),
            (0x95abff, 0xf0fcff),
            (0xf446ff, 0xff884f),
            (0xe3ff5b, 0x54ec72),
            (0xff8b2c, 0xffdf9c),
            (0xff2044, 0x59f4ff),
            (0x62caff, 0xbb75ff),
        ][i];
        self.face = solid(0x0c1122);
        self.radius = [24., 4., 22., 14., 10., 24., 2., 16.][i];
        self.illuminated = true;
        self.animated = i != 0;
        self.width = [2., 3., 1., 2., 2., 2., 1., 3.][i];
        self.lights = gradient(&[a, b], 90.);
        self.softness = [5., 2., 2., 6., 4., 7., 1., 5.][i];
        self.trail = [45., 15., 22., 28., 6., 34., 12., 20.][i];
        self.period = [3., 1.8, 5., 3.2, 2.2, 7., 0.9, 2.8][i];
        self.easing = [0, 0, 0, 1, 3, 0, 2, 1][i];
        self.border = Border::Gradient;
        self.edge = gradient(&[a, b], 120.);
        for stop in &mut self.edge.stops {
            stop.alpha = if i == 0 { 80. } else { 32. };
        }
        self.shader = true;
        self.layers = vec![shade(&[a, b], 3., 12., -1., 45., 1.)];
        if matches!(i, 0 | 3 | 7) {
            self.lettering = gradient(&[a, 0xffffff, b], 90.);
        }
        if i == 1 {
            self.border = Border::Dashed;
            self.dash = 4.;
            self.gap = 3.;
        }
        if i == 5 {
            self.face = Ink { kind: Fill::Radial, y: 90., ..Ink::new(&[0x873719, 0x1d1222]) };
        }
    }
    fn finish(&mut self, i: usize) {
        self.radius = [17., 12., 20., 15., 8., 12., 5., 16.][i];
        self.smoothing = [100., 75., 90., 65., 40., 80., 0., 100.][i];
        self.face = solid(0x161a28);
        self.layers = vec![Layer { color: Some(gpui::rgb(0x101429).into()), ..Layer::new(4., 9., -2., 34.) }];
        match i {
            0 => {
                self.face = gradient(&[0xffffff, 0xe1e7f2], 180.);
                self.edge = solid(0xc2cfe0);
                self.border = Border::Solid;
                self.width = 1.;
            }
            1 => {
                self.lettering = gradient(&[0x95e4ff, 0xab9fff, 0xffa1bd], 90.);
                self.face = solid(0x090b13);
            }
            2 => {
                self.face = Ink { kind: Fill::Conic, ..Ink::new(&[0xffc7ef, 0x78f5ef, 0xffedb1, 0xffc7ef]) };
                self.foreground = Some(gpui::black());
            }
            3 => {
                self.face = Ink { kind: Fill::Diamond, angle: 25., ..Ink::new(&[0x97416a, 0x561843, 0x240c29]) };
                self.lettering = gradient(&[0xffdab6, 0xffffff], 90.);
            }
            4 => {
                self.border = Border::Gradient;
                self.edge = gradient(&[0xffbd80, 0x955239, 0xffe1b5], 105.);
                self.lettering = self.edge.clone();
                self.lettering.stops[1].color = Some(gpui::rgb(0xff9060).into());
            }
            5 => {
                self.face = gradient(&[0x94f4f7, 0xe0bcff, 0xffcde2, 0xbbffce], 115.);
                self.foreground = Some(gpui::rgb(0x32224b).into());
                self.border = Border::Solid;
                self.edge = solid(0xffffff);
            }
            6 => {
                self.face = solid(0x103b86);
                self.border = Border::Dashed;
                self.edge = solid(0xbbecff);
                self.width = 1.;
                self.dash = 6.;
                self.gap = 4.;
            }
            _ => {
                self.lettering = Ink { kind: Fill::Radial, ..Ink::new(&[0xffea71, 0xff9bcf, 0x83e6ff]) };
                self.edge = Ink { kind: Fill::Conic, ..Ink::new(&[0xffea71, 0xff9bcf, 0x83e6ff, 0xffea71]) };
                self.border = Border::Gradient;
            }
        }
    }
}
