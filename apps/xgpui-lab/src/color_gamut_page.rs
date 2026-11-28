//! Color & Gamut opens the chromaticity screen directly, without section tabs.
pub(crate) use crate::color_demos::ChromaticityLab as Page;

pub(crate) const APP: crate::mini_app::Definition = crate::mini_app::Definition {
    id: crate::mini_app::Workspace::new("color-gamut"),
    label: "Color & Gamut",
    group: crate::mini_app::Group::Lab,
    pages: &[("Chromaticity & Gamut", "Chromaticity & Gamut")],
    mount: |services, cx| {
        use gpui::AppContext as _;
        Box::new(cx.new(|cx| Page::new(services.look.clone(), cx)))
    },
};
