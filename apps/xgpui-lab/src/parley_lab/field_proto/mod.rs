//! Prototype for #482: a shared `Status` and a generic `Field` around the Parley text field and the
//! SDK checkbox. Lab-only; if it is accepted, `Status` moves into the SDK's `InteractionState` and the
//! paint in `status.rs` becomes `.lss` rules.
mod checkbox;
mod field;
pub(crate) mod page;
mod status;

pub use field::Field;
pub use status::{FieldLook, HasStatus, Status, Validity};

#[cfg(all(test, feature = "test-support"))]
mod tests;
