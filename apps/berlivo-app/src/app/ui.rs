//! UI facade: re-exports the split view modules.

pub(crate) use super::theme::apply_style;
#[cfg(not(windows))]
pub(crate) use super::views::common::binding_from_egui;
pub(crate) use super::views::shell::render;
