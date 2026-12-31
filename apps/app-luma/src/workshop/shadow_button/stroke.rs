struct Stroke {
    paint: Paint,
    width: f32,
    offset: f32,
    dash: Option<[f32; 2]>,
}
impl BoxPainter for Stroke {
    fn paint(&self, a: &PaintedBox, w: &mut Window, _: &mut App) {
        let mut path = PathBuilder::stroke(px(self.width));
        if let Some(dash) = self.dash {
            path = path.dash_array(&dash.map(px));
        }
        a.trace(px(self.offset), &mut path);
        if let Ok(path) = path.build() {
            w.paint_path_with_paint(path, self.paint.clone());
        }
    }
}
