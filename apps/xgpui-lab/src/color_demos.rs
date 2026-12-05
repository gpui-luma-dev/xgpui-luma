//! Native color exploration views and ports of xgpui's color demonstrations.
mod chromaticity;
mod chromaticity_model;
mod chromaticity_shader;
mod hv_field_shader;
mod interop_field;
mod interop_field_engine;
mod native_cpu_field;
mod source_field;
mod interactive_spaces;
mod hidden_symbol;
mod flowers;
mod flowers_model;
mod italy;
mod italy_model;

pub(crate) use chromaticity::ChromaticityLab;
pub(crate) use interactive_spaces::InteractiveSpaces;
pub(crate) use flowers::FlowersLab;
pub(crate) use italy::ItalyLab;
pub(crate) use hidden_symbol::HiddenSymbolLab;
pub(crate) fn warm_chromaticity() {
    let _ = chromaticity_shader::programs();
}
