//! Route planning: A* with route profiles, closures and directions.
//!
//! Depends only on `core`. No I/O, so the same code runs on the server and,
//! through the `wasm` crate, in the browser. A [`Graph`] is built once from a
//! snapshot; [`find_route`] then searches it for each [`RouteRequest`].
//! [`racks_for_item`] gives the racks that hold an item at a moment;
//! [`goals_for_item`] and [`starts_for_rack`] turn an item and a manual entry
//! into goal and start nodes, and [`directions`] turns a route into steps.

#![warn(missing_docs)]
#![warn(clippy::missing_docs_in_private_items)]
#![warn(clippy::missing_errors_doc)]
#![warn(clippy::missing_panics_doc)]
#![warn(clippy::unwrap_used)]
#![deny(unsafe_code)]

mod closures;
mod cost;
mod directions;
mod filter;
mod goals;
mod graph;
mod route;
mod route_request;
mod route_result;
mod search;
mod starts;
mod window;

pub use directions::{
    DirectionsError, SHARP_MIN_DEG, SLIGHT_MAX_DEG, STRAIGHT_MAX_DEG, directions,
};
pub use goals::{goals_for_item, racks_for_item};
pub use graph::{Graph, GraphError};
pub use route::Route;
pub use route_request::RouteRequest;
pub use route_result::RouteResult;
pub use search::find_route;
pub use starts::{StartError, starts_for_rack};
