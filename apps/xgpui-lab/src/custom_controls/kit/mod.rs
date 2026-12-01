//! The framework every Custom Control Examples page is built from.
//!
//! A page is a list of samples (`samples/`), shown as cards in a grid. The parts that stay the same
//! from one control family to the next live here: the card (title, subtitle, sample space, footer),
//! the type scale the card's text uses, the page backdrop, and the gallery that lays the cards out
//! and decides which one is active. A sample's own code never draws the card around it.
//!
//! To add a control family, add a page in `pages/` and its samples in `samples/<control>/`; nothing
//! in this folder changes.
pub(crate) mod backdrop;
pub(crate) mod card;
pub(crate) mod gallery;
pub(crate) mod sample;
pub(crate) mod type_scale;

pub(crate) use card::CardSize;
pub(crate) use gallery::{Gallery, PageSpec};
pub(crate) use sample::{Body, Rung, Sample};
