//! First-class rendering modes for GridMat (`CuttingMat`, `SwissCalendar`, `Hybrid`).

pub mod cutting_mat;
pub mod swiss_calendar;

pub use swiss_calendar::{
    render_cutting_mat_clock, render_swiss_overlay, resolve_calendar_style, ResolvedCalendarStyle,
};
