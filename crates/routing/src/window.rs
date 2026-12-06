//! Time windows of closures, placements and racks.
//!
//! See `docs/routing.md` ("Closures and temporary obstacles"),
//! `docs/data-model.md` ("Time") and ADR 0009, point 1. The router only
//! compares the moment it is given; it never reads the clock.

use core_types::Timestamp;

/// Returns whether a time window is active at a moment.
///
/// The window is half-open: active when `valid_from <= at < valid_to`. A
/// missing bound is open on that side, so a window with neither bound is
/// always active.
///
/// # Arguments
///
/// * `valid_from` - The first moment of the window, if any.
/// * `valid_to` - The first moment after the window, if any.
/// * `at` - The moment asked for, in UTC.
///
/// # Returns
///
/// `true` when `at` lies inside the window.
pub(crate) fn is_active(
    valid_from: Option<Timestamp>,
    valid_to: Option<Timestamp>,
    at: Timestamp,
) -> bool {
    let has_started = valid_from.is_none_or(|valid_from| valid_from <= at);
    let has_ended = valid_to.is_some_and(|valid_to| valid_to <= at);
    has_started && !has_ended
}

/// Returns whether a time window makes its placement or rack temporary.
///
/// # Arguments
///
/// * `valid_from` - The first moment of the window, if any.
/// * `valid_to` - The first moment after the window, if any.
///
/// # Returns
///
/// `true` when the window has at least one bound; `false` for a permanent
/// one.
pub(crate) fn is_temporary(valid_from: Option<Timestamp>, valid_to: Option<Timestamp>) -> bool {
    valid_from.is_some() || valid_to.is_some()
}
