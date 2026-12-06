//! The steps of directions: what a visitor is told to do along a route.
//!
//! See `docs/routing.md` ("From node sequence to directions"). The router
//! crate turns a route into these steps; the PWA turns them into text.

use serde::{Deserialize, Serialize};

use crate::key::Key;
use crate::level::Level;
use crate::node::Node;
use crate::ordinal::Ordinal;
use crate::rack::Rack;
use crate::vertical_connector::ConnectorKind;

/// One instruction of the directions along a route.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DirectionStep {
    /// Walk straight on; straight segments are merged into one walk.
    Walk {
        /// Planar length of the walk, in metres.
        distance_m: f64,
        /// The landmarks passed on the way, in walking order; the nodes where
        /// the walk starts and ends are not included.
        passes: Vec<Landmark>,
    },
    /// Turn at a node.
    Turn {
        /// Which way to turn and how far.
        direction: TurnDirection,
        /// The signed angle from the incoming to the outgoing heading, in
        /// degrees in (-180, 180]; positive is to the left.
        angle_deg: f64,
        /// The node of the turn when it is a landmark; `None` otherwise.
        at: Option<Landmark>,
    },
    /// Take a vertical connector to another level.
    ChangeLevel {
        /// Stairs, elevator or ramp: the kind of the edge that changes the
        /// level.
        connector: ConnectorKind,
        /// The level the visitor arrives on.
        level: Key<Level>,
        /// The ordinal of that level.
        ordinal: Ordinal,
        /// The name of that level, as the visitor sees it.
        level_name: String,
    },
    /// Arrive at the goal node.
    Arrive {
        /// The racks reached from the goal node that are active at the
        /// moment of the route, in snapshot order; empty when there are none.
        racks: Vec<ArrivalRack>,
    },
}

/// Which way a turn goes and how sharp it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TurnDirection {
    /// A slight turn to the left.
    SlightLeft,
    /// A turn to the left.
    Left,
    /// A sharp turn to the left, up to turning back.
    SharpLeft,
    /// A slight turn to the right.
    SlightRight,
    /// A turn to the right.
    Right,
    /// A sharp turn to the right.
    SharpRight,
}

/// A node a visitor can recognise: it has a label or a QR code in use.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Landmark {
    /// The node.
    pub node: Key<Node>,
    /// The node's label, such as "Lobby", if it has one.
    pub label: Option<String>,
    /// The codes of the QR codes that point to the node and are not retired
    /// at the moment of the route, in snapshot order.
    pub qr_codes: Vec<String>,
}

/// A rack the visitor reaches at the goal node.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArrivalRack {
    /// The rack.
    pub rack: Key<Rack>,
    /// The code the visitor sees on the rack, such as "K01".
    pub code: String,
    /// The label of the access point, such as "north", if it has one.
    pub side: Option<String>,
}
