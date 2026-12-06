//! The snapshot of one building: graph, floor plan and catalogue as JSON.

mod length;
mod rows;

use std::collections::HashSet;
use std::hash::Hash;

use serde::{Deserialize, Serialize};

use crate::aisle::Aisle;
use crate::building::Building;
use crate::closure::Closure;
use crate::edge::Edge;
use crate::item::Item;
use crate::key::Key;
use crate::level::Level;
use crate::node::Node;
use crate::ordinal::Ordinal;
use crate::placement::Placement;
use crate::qr_code::QrCode;
use crate::rack::Rack;
use crate::rack_access::RackAccess;
use crate::rack_code;
use crate::route_profile::RouteProfile;
use crate::vertical_connector::VerticalConnector;
use crate::wall::Wall;
use crate::zone::Zone;

/// Errors in a snapshot that make it unusable.
#[derive(Debug, thiserror::Error)]
pub enum SnapshotError {
    /// The text is not valid JSON, or does not have the snapshot's shape.
    #[error("invalid snapshot: {0}")]
    Json(#[from] serde_json::Error),
    /// Two objects of one kind have the same key.
    #[error("two {kind}s have the key {key:?}")]
    DuplicateKey {
        /// The kind of object, such as "node".
        kind: &'static str,
        /// The key that is used twice.
        key: String,
    },
    /// An object refers to a key that does not exist.
    #[error("{owner} refers to unknown {kind} {key:?}")]
    UnknownReference {
        /// The object that holds the reference, such as `edge "f3-k-1"`.
        owner: String,
        /// The kind of object it refers to.
        kind: &'static str,
        /// The key that does not exist.
        key: String,
    },
    /// Two levels have the same ordinal.
    #[error("two levels have ordinal {0}")]
    DuplicateOrdinal(Ordinal),
    /// Two racks or two aisles on one level have the same code.
    #[error("two {kind}s on level {level:?} have the code {code:?}")]
    DuplicateCode {
        /// "rack" or "aisle".
        kind: &'static str,
        /// The key of the level.
        level: String,
        /// The code that is used twice.
        code: String,
    },
    /// Two QR codes, or two route profiles, have the same text.
    #[error("two {kind}s are called {name:?}")]
    DuplicateName {
        /// "QR code" or "route profile".
        kind: &'static str,
        /// The text that is used twice.
        name: String,
    },
    /// One object breaks a rule that the database also enforces.
    #[error("{owner}: {rule}")]
    InvalidRow {
        /// The object that breaks the rule, such as `edge "f2-step"`.
        owner: String,
        /// The rule, such as "a step or stairs edge has steps, other edges none".
        rule: &'static str,
    },
}

/// Everything a client needs about one building, as one JSON document.
///
/// It holds the floor plan, the walking graph, the catalogue, the route
/// profiles, the closures and the QR codes. One format serves three uses
/// ([ADR 0004]): the server publishes it, the PWA routes on it offline, and
/// the hand-made fixtures in `fixtures/` use it too. Objects refer to each
/// other by [`Key`].
///
/// The fields are public, because a snapshot is data that is read, and
/// tests build variants of a fixture by changing a copy. Only
/// [`Snapshot::from_json`] checks a snapshot: code that builds or changes
/// one by hand must call [`Snapshot::validate`] before it relies on it.
///
/// [ADR 0004]: https://github.com/MichaelNeys/find-my-book/blob/main/docs/adr/0004-offline-snapshot.md
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Snapshot {
    /// The building.
    pub building: Building,
    /// Its floors and mezzanines.
    pub levels: Vec<Level>,
    /// Walls on the levels.
    #[serde(default)]
    pub walls: Vec<Wall>,
    /// Named areas on the levels.
    #[serde(default)]
    pub zones: Vec<Zone>,
    /// Aisles between racks.
    #[serde(default)]
    pub aisles: Vec<Aisle>,
    /// Racks, tables and displays.
    #[serde(default)]
    pub racks: Vec<Rack>,
    /// Where visitors stand in front of the racks.
    #[serde(default)]
    pub rack_accesses: Vec<RackAccess>,
    /// Stairwells, elevators and ramps.
    #[serde(default)]
    pub vertical_connectors: Vec<VerticalConnector>,
    /// Points of the walking graph.
    pub nodes: Vec<Node>,
    /// Connections of the walking graph.
    pub edges: Vec<Edge>,
    /// Codes on the stickers, including retired ones.
    #[serde(default)]
    pub qr_codes: Vec<QrCode>,
    /// What visitors search for.
    #[serde(default)]
    pub items: Vec<Item>,
    /// Where the items are.
    #[serde(default)]
    pub placements: Vec<Placement>,
    /// The organisation's route profiles.
    #[serde(default)]
    pub route_profiles: Vec<RouteProfile>,
    /// Closures of edges or areas.
    #[serde(default)]
    pub closures: Vec<Closure>,
}

impl Snapshot {
    /// Reads a snapshot from JSON and checks that it is consistent.
    ///
    /// # Arguments
    ///
    /// * `json` - The snapshot as JSON text.
    ///
    /// # Returns
    ///
    /// The snapshot, with every reference resolvable.
    ///
    /// # Errors
    ///
    /// * [`SnapshotError::Json`] if `json` is not a snapshot: invalid JSON, a
    ///   missing or unknown field, an invalid time or ordinal.
    /// * Any error of [`Snapshot::validate`].
    pub fn from_json(json: &str) -> Result<Self, SnapshotError> {
        let snapshot: Self = serde_json::from_str(json)?;
        snapshot.validate()?;
        Ok(snapshot)
    }

    /// Checks the snapshot against the same rules the database enforces.
    ///
    /// The router tests read fixtures without a database, so the rules of the
    /// schema are checked here too: unique keys, references that resolve,
    /// unique ordinals and codes, and the rules within one object (a step has
    /// steps, a cost factor is at least 1). Rules about the graph as a whole,
    /// such as reachability, belong to validation on publish.
    ///
    /// # Errors
    ///
    /// * [`SnapshotError::DuplicateKey`] if two objects of one kind share a key.
    /// * [`SnapshotError::DuplicateName`] if two QR codes or route profiles
    ///   have one name.
    /// * [`SnapshotError::DuplicateOrdinal`] if two levels have one ordinal.
    /// * [`SnapshotError::DuplicateCode`] if two aisles on one level have one
    ///   code, or two racks on one level have codes that differ at most in
    ///   ASCII case.
    /// * [`SnapshotError::UnknownReference`] if a reference points to nothing.
    /// * [`SnapshotError::InvalidRow`] if one object breaks a rule of the schema.
    pub fn validate(&self) -> Result<(), SnapshotError> {
        let levels = unique_keys("level", self.levels.iter().map(|level| &level.key))?;
        let aisles = unique_keys("aisle", self.aisles.iter().map(|aisle| &aisle.key))?;
        let racks = unique_keys("rack", self.racks.iter().map(|rack| &rack.key))?;
        let connectors = unique_keys(
            "vertical connector",
            self.vertical_connectors
                .iter()
                .map(|connector| &connector.key),
        )?;
        let nodes = unique_keys("node", self.nodes.iter().map(|node| &node.key))?;
        let edges = unique_keys("edge", self.edges.iter().map(|edge| &edge.key))?;
        let items = unique_keys("item", self.items.iter().map(|item| &item.key))?;
        unique_keys("closure", self.closures.iter().map(|closure| &closure.key))?;

        unique_names("QR code", self.qr_codes.iter().map(|qr_code| &qr_code.code))?;
        unique_names(
            "route profile",
            self.route_profiles.iter().map(|profile| &profile.name),
        )?;
        self.check_unique_ordinals()?;
        self.check_unique_codes()?;

        let references = References {
            levels: &levels,
            aisles: &aisles,
            racks: &racks,
            connectors: &connectors,
            nodes: &nodes,
            edges: &edges,
            items: &items,
        };
        self.check_floor_plan_references(&references)?;
        self.check_graph_references(&references)?;
        self.check_content_references(&references)?;
        self.check_rows()
    }

    /// Checks that no two levels share an ordinal.
    ///
    /// # Errors
    ///
    /// * [`SnapshotError::DuplicateOrdinal`] for the first ordinal used twice.
    fn check_unique_ordinals(&self) -> Result<(), SnapshotError> {
        let mut seen = HashSet::new();
        for level in &self.levels {
            if !seen.insert(level.ordinal) {
                return Err(SnapshotError::DuplicateOrdinal(level.ordinal));
            }
        }
        Ok(())
    }

    /// Checks that rack codes and aisle codes are unique per level.
    ///
    /// Rack codes are compared ignoring ASCII case, like the case-insensitive
    /// unique index in the schema (`COLLATE NOCASE`), so a code typed in any
    /// case finds one rack (`docs/routing.md`, "Start and destination").
    ///
    /// # Errors
    ///
    /// * [`SnapshotError::DuplicateCode`] for the first code used twice, with
    ///   the code as the later object holds it.
    fn check_unique_codes(&self) -> Result<(), SnapshotError> {
        let aisle_codes = self
            .aisles
            .iter()
            .map(|aisle| ("aisle", &aisle.level, aisle.code.clone(), &aisle.code));
        let rack_codes = self.racks.iter().map(|rack| {
            (
                "rack",
                &rack.level,
                rack_code::folded_code(&rack.code),
                &rack.code,
            )
        });
        let mut seen = HashSet::new();
        for (kind, level, compared, code) in aisle_codes.chain(rack_codes) {
            if !seen.insert((kind, level, compared)) {
                return Err(SnapshotError::DuplicateCode {
                    kind,
                    level: level.to_string(),
                    code: code.clone(),
                });
            }
        }
        Ok(())
    }

    /// Checks the references of walls, zones, aisles and racks.
    ///
    /// # Arguments
    ///
    /// * `references` - The keys of every object in the snapshot.
    ///
    /// # Errors
    ///
    /// * [`SnapshotError::UnknownReference`] for the first broken reference.
    fn check_floor_plan_references(
        &self,
        references: &References<'_>,
    ) -> Result<(), SnapshotError> {
        for (index, wall) in self.walls.iter().enumerate() {
            require(references.levels, &wall.level, "level", || {
                format!("wall {index}")
            })?;
        }
        for (index, zone) in self.zones.iter().enumerate() {
            require(references.levels, &zone.level, "level", || {
                format!("zone {index}")
            })?;
        }
        for aisle in &self.aisles {
            require(references.levels, &aisle.level, "level", || {
                format!("aisle {}", aisle.key)
            })?;
        }
        for rack in &self.racks {
            let owner = || format!("rack {}", rack.key);
            require(references.levels, &rack.level, "level", owner)?;
            if let Some(aisle) = &rack.aisle {
                require(references.aisles, aisle, "aisle", owner)?;
            }
        }
        Ok(())
    }

    /// Checks the references of nodes, edges, access points and QR codes.
    ///
    /// # Arguments
    ///
    /// * `references` - The keys of every object in the snapshot.
    ///
    /// # Errors
    ///
    /// * [`SnapshotError::UnknownReference`] for the first broken reference.
    fn check_graph_references(&self, references: &References<'_>) -> Result<(), SnapshotError> {
        for node in &self.nodes {
            let owner = || format!("node {}", node.key);
            require(references.levels, &node.level, "level", owner)?;
            if let Some(connector) = &node.connector {
                require(
                    references.connectors,
                    connector,
                    "vertical connector",
                    owner,
                )?;
            }
        }
        for edge in &self.edges {
            let owner = || format!("edge {}", edge.key);
            require(references.nodes, &edge.from_node, "node", owner)?;
            require(references.nodes, &edge.to_node, "node", owner)?;
        }
        for access in &self.rack_accesses {
            let owner = || format!("access point of rack {}", access.rack);
            require(references.racks, &access.rack, "rack", owner)?;
            require(references.nodes, &access.node, "node", owner)?;
        }
        for qr_code in &self.qr_codes {
            if let Some(node) = &qr_code.node {
                require(references.nodes, node, "node", || {
                    format!("QR code {}", qr_code.code)
                })?;
            }
        }
        Ok(())
    }

    /// Checks the references of placements and closures.
    ///
    /// # Arguments
    ///
    /// * `references` - The keys of every object in the snapshot.
    ///
    /// # Errors
    ///
    /// * [`SnapshotError::UnknownReference`] for the first broken reference.
    fn check_content_references(&self, references: &References<'_>) -> Result<(), SnapshotError> {
        for placement in &self.placements {
            let owner = || format!("placement of item {}", placement.item);
            require(references.items, &placement.item, "item", owner)?;
            require(references.racks, &placement.rack, "rack", owner)?;
        }
        for closure in &self.closures {
            let owner = || format!("closure {}", closure.key);
            require(references.levels, &closure.level, "level", owner)?;
            for edge in &closure.edges {
                require(references.edges, edge, "edge", owner)?;
            }
        }
        Ok(())
    }
}

/// The keys of every object in a snapshot, by kind.
struct References<'a> {
    /// Keys of the levels.
    levels: &'a HashSet<&'a Key<Level>>,
    /// Keys of the aisles.
    aisles: &'a HashSet<&'a Key<Aisle>>,
    /// Keys of the racks.
    racks: &'a HashSet<&'a Key<Rack>>,
    /// Keys of the vertical connectors.
    connectors: &'a HashSet<&'a Key<VerticalConnector>>,
    /// Keys of the nodes.
    nodes: &'a HashSet<&'a Key<Node>>,
    /// Keys of the edges.
    edges: &'a HashSet<&'a Key<Edge>>,
    /// Keys of the items.
    items: &'a HashSet<&'a Key<Item>>,
}

/// Collects keys of one kind and checks that none is used twice.
///
/// # Arguments
///
/// * `kind` - The kind of object, for the error message.
/// * `keys` - The keys of every object of that kind.
///
/// # Returns
///
/// The set of keys.
///
/// # Errors
///
/// * [`SnapshotError::DuplicateKey`] for the first key used twice.
fn unique_keys<'a, T>(
    kind: &'static str,
    keys: impl Iterator<Item = &'a Key<T>>,
) -> Result<HashSet<&'a Key<T>>, SnapshotError>
where
    T: 'a,
{
    let mut seen = HashSet::new();
    for key in keys {
        if !seen.insert(key) {
            return Err(SnapshotError::DuplicateKey {
                kind,
                key: key.to_string(),
            });
        }
    }
    Ok(seen)
}

/// Checks that no name is used twice.
///
/// # Arguments
///
/// * `kind` - What the names belong to, for the error message.
/// * `names` - Every name.
///
/// # Errors
///
/// * [`SnapshotError::DuplicateName`] for the first name used twice.
fn unique_names<'a, N>(
    kind: &'static str,
    names: impl Iterator<Item = &'a N>,
) -> Result<(), SnapshotError>
where
    N: Eq + Hash + ToString + 'a + ?Sized,
{
    let mut seen = HashSet::new();
    for name in names {
        if !seen.insert(name) {
            return Err(SnapshotError::DuplicateName {
                kind,
                name: name.to_string(),
            });
        }
    }
    Ok(())
}

/// Checks that a reference points to an existing object.
///
/// # Arguments
///
/// * `known` - The keys of every object of the referred kind.
/// * `key` - The reference.
/// * `kind` - The referred kind, for the error message.
/// * `owner` - Describes the object holding the reference; only called on error.
///
/// # Errors
///
/// * [`SnapshotError::UnknownReference`] if `key` is not in `known`.
fn require<T>(
    known: &HashSet<&Key<T>>,
    key: &Key<T>,
    kind: &'static str,
    owner: impl FnOnce() -> String,
) -> Result<(), SnapshotError> {
    if known.contains(key) {
        return Ok(());
    }
    Err(SnapshotError::UnknownReference {
        owner: owner(),
        kind,
        key: key.to_string(),
    })
}
