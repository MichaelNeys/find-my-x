//! Domain types: building, level, rack, node, edge, route profile.
//!
//! This crate must stay free of database, network and file-system code so it
//! compiles to WebAssembly. Its main type is [`Snapshot`]: everything a client
//! needs about one building, in the one JSON format that the server, the PWA
//! and the fixtures share.

#![warn(missing_docs)]
#![warn(clippy::missing_docs_in_private_items)]
#![warn(clippy::missing_errors_doc)]
#![warn(clippy::missing_panics_doc)]
#![warn(clippy::unwrap_used)]
#![deny(unsafe_code)]

mod aisle;
mod building;
mod closure;
mod direction_step;
mod edge;
mod item;
mod key;
mod level;
mod node;
mod ordinal;
mod placement;
mod point;
mod qr_code;
mod rack;
mod rack_access;
pub mod rack_code;
mod route_profile;
mod snapshot;
mod timestamp;
mod vertical_connector;
mod wall;
mod zone;

pub use aisle::Aisle;
pub use building::Building;
pub use closure::Closure;
pub use direction_step::{ArrivalRack, DirectionStep, Landmark, TurnDirection};
pub use edge::{DoorType, Edge, EdgeKind, EdgeStatus};
pub use item::Item;
pub use key::Key;
pub use level::Level;
pub use node::{Node, NodeKind};
pub use ordinal::Ordinal;
pub use placement::Placement;
pub use point::{Point, Vertex};
pub use qr_code::QrCode;
pub use rack::{Rack, RackKind};
pub use rack_access::RackAccess;
pub use route_profile::RouteProfile;
pub use snapshot::{Snapshot, SnapshotError};
pub use timestamp::{Timestamp, TimestampError};
pub use vertical_connector::{ConnectorKind, VerticalConnector};
pub use wall::{Wall, WallKind};
pub use zone::{Zone, ZoneKind};
