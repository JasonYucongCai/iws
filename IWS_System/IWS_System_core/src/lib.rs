#![forbid(unsafe_code)]

pub mod application;
mod backend_settings;
mod capabilities;
pub mod composition;
pub mod facilitation;
pub(crate) mod runtime_artifacts;
mod turn_activity;

pub use capabilities::recognize_ocr_inbox;
