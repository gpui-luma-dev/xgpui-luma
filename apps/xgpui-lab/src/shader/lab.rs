//! The Shader workspace as a mini app: a [`Router`] over lazily built pages.
//!
//! Every page owns its own state, animation and lifecycle through [`MiniApp`]; the router maps a
//! page id to the page that serves it and builds that page on first visit. Pages that share an
//! entity (Shadows and Borders; the paint workbench's tabs) share a [`Slot`].

use gpui::{App, AppContext as _};

use super::{ShaderPage, grid::GridPane, mesh::MeshPane, seascape::SeaPane, shadows::ShadowPane};
use super::typography::TypographyDemo;
use crate::benchmarks::{self, Suite};
use crate::mini_app::{Mounted, PageSet, Router, Services};
use crate::pastel_waves::PastelWaves;

/// The page entity that serves a page id.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Slot {
    /// Gradients, Gradient Paints, WGSL Paints, Instancing, Brushes and Layer Effects.
    Workbench,
    Mesh,
    Grid,
    Seascape,
    /// Shadows and Borders.
    Shadows,
    Typography,
    Waves,
    Benchmarks,
}

impl PageSet for Slot {
    /// The slot that serves `page`, one of the ids in [`super::PAGES`].
    fn for_page(page: &'static str) -> Self {
        match page {
            "Gradients" | "Gradient Paints" | "WGSL Paints" | "Instancing" | "Brushes" | "Layer Effects" => {
                Self::Workbench
            }
            "Mesh Brush Editor" => Self::Mesh,
            "Shader Depot: Grid" => Self::Grid,
            "Shadertoy: Seascape" => Self::Seascape,
            "Shadows" | "Borders" => Self::Shadows,
            "Typography" => Self::Typography,
            "Pastel Waves" => Self::Waves,
            "Benchmarks" => Self::Benchmarks,
            other => unreachable!("shader page {other:?} is not in shader::PAGES or has no slot"),
        }
    }

    /// Construct the page. Called at most once per slot.
    fn build(self, services: &Services, cx: &mut App) -> Box<dyn Mounted> {
        let look = services.look.clone();
        match self {
            Self::Workbench => Box::new(cx.new(|cx| ShaderPage::new(look, cx))),
            Self::Mesh => Box::new(cx.new(|cx| MeshPane::new(look, cx))),
            Self::Grid => Box::new(cx.new(|cx| GridPane::new(look, cx))),
            Self::Seascape => Box::new(cx.new(|cx| SeaPane::new(look, cx))),
            Self::Shadows => Box::new(cx.new(|cx| ShadowPane::new(look, cx))),
            Self::Typography => Box::new(cx.new(|cx| TypographyDemo::new(look, cx))),
            Self::Waves => Box::new(cx.new(|cx| PastelWaves::new(look, cx))),
            Self::Benchmarks => Box::new(cx.new(|cx| benchmarks::Page::new(Suite::Shader, look, cx))),
        }
    }
}

/// The Shader workspace: a [`Router`] over its pages.
pub(crate) type ShaderLab = Router<Slot>;

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use super::*;
    use crate::mini_app::{ColorRequirement, MiniApp as _};
    use gpui::TestAppContext;

    fn lab(app: &mut TestAppContext) -> (gpui::Entity<ShaderLab>, &mut gpui::VisualTestContext) {
        app.update(|cx| xgpui_luma::init(cx).expect("initialize SDK"));
        let (lab, cx) =
            app.add_window_view(|_, _| ShaderLab::new(Services { look: crate::theme::default_look(), p3_error: None }));
        cx.run_until_parked();
        (lab, cx)
    }

    fn go(lab: &gpui::Entity<ShaderLab>, page: &'static str, cx: &mut gpui::VisualTestContext) {
        lab.update(cx, |lab, cx| {
            lab.leave(cx);
            lab.enter(page, cx);
        });
        cx.run_until_parked();
    }

    #[test]
    fn every_page_has_an_intended_slot() {
        // Written out on purpose: adding a page to `PAGES` must also decide which page serves it.
        let expected = [
            ("Gradients", Slot::Workbench),
            ("Mesh Brush Editor", Slot::Mesh),
            ("Gradient Paints", Slot::Workbench),
            ("WGSL Paints", Slot::Workbench),
            ("Shader Depot: Grid", Slot::Grid),
            ("Shadertoy: Seascape", Slot::Seascape),
            ("Pastel Waves", Slot::Waves),
            ("Instancing", Slot::Workbench),
            ("Typography", Slot::Typography),
            ("Brushes", Slot::Workbench),
            ("Layer Effects", Slot::Workbench),
            ("Shadows", Slot::Shadows),
            ("Borders", Slot::Shadows),
            ("Benchmarks", Slot::Benchmarks),
        ];
        let ids: Vec<_> = super::super::PAGES.iter().map(|(id, _)| *id).collect();
        assert_eq!(ids, expected.map(|(id, _)| id), "PAGES and the expected slots list the same pages in order");
        for (id, slot) in expected {
            assert_eq!(Slot::for_page(id), slot, "{id}");
        }
    }

    #[test]
    fn presentation_follows_the_shown_page() {
        let mut app = TestAppContext::single();
        let (lab, cx) = lab(&mut app);
        for (page, expected) in [
            ("Typography", ColorRequirement::Sdr),
            ("Brushes", ColorRequirement::Sdr),
            ("Pastel Waves", ColorRequirement::Sdr),
            ("Layer Effects", ColorRequirement::Sdr),
            ("Benchmarks", ColorRequirement::Any),
            ("Gradients", ColorRequirement::Any),
        ] {
            go(&lab, page, cx);
            cx.update(|_, cx| assert_eq!(lab.read(cx).presentation(cx).color, expected, "{page}"));
        }
    }

    #[test]
    fn visiting_a_page_builds_only_that_page() {
        let mut app = TestAppContext::single();
        let (lab, cx) = lab(&mut app);
        let all = super::super::PAGES.iter().map(|(id, _)| *id).collect::<Vec<_>>();
        cx.update(|_, cx| assert!(all.iter().all(|page| !lab.read(cx).is_built(page)), "nothing before a visit"));

        go(&lab, "Typography", cx);
        let built = |cx: &gpui::App| all.iter().filter(|page| lab.read(cx).is_built(page)).copied().collect::<Vec<_>>();
        cx.update(|_, cx| assert_eq!(built(cx), ["Typography"]));

        // Shadows and Borders are one page entity; revisiting reuses it.
        go(&lab, "Shadows", cx);
        let shadows = cx.update(|_, cx| lab.read(cx).page_as::<ShadowPane>("Shadows").unwrap().entity_id());
        go(&lab, "Borders", cx);
        cx.update(|_, cx| {
            assert_eq!(lab.read(cx).page_as::<ShadowPane>("Borders").unwrap().entity_id(), shadows);
            assert!(!lab.read(cx).is_built("Pastel Waves") && !lab.read(cx).is_built("Benchmarks"));
        });
    }

    #[test]
    fn leaving_stops_animations_and_they_stay_stopped_on_return() {
        let mut app = TestAppContext::single();
        let (lab, cx) = lab(&mut app);
        go(&lab, "Borders", cx);
        let shadows = cx.update(|_, cx| lab.read(cx).page_as::<ShadowPane>("Borders").unwrap());
        shadows.update(cx, |pane, _| pane.animated = true);
        go(&lab, "Typography", cx);
        shadows.update(cx, |pane, _| assert!(!pane.animated, "leaving halts the border animation"));
        go(&lab, "Borders", cx);
        shadows.update(cx, |pane, _| assert!(!pane.animated, "returning does not resume it"));
    }
}
