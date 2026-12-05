//! Rules within one object of a snapshot, the same ones the database enforces.
//!
//! Each rule mirrors a `CHECK`, `UNIQUE` or primary key in the migrations in
//! `crates/server/migrations/`, so a fixture that passes here also loads into
//! the database.

use std::collections::HashSet;

use super::{Snapshot, SnapshotError};
use crate::edge::{Edge, EdgeKind};
use crate::node::NodeKind;
use crate::timestamp::Timestamp;
use crate::vertical_connector::ConnectorKind;

/// A full turn, in degrees; rotations are below it.
const FULL_TURN_DEG: f64 = 360.0;

impl Snapshot {
    /// Checks every object against the rules within one row.
    ///
    /// # Errors
    ///
    /// * [`SnapshotError::InvalidRow`] for the first object that breaks a rule.
    pub(super) fn check_rows(&self) -> Result<(), SnapshotError> {
        self.check_floor_plan_rows()?;
        self.check_graph_rows()?;
        self.check_content_rows()
    }

    /// Checks walls, aisles and racks.
    ///
    /// # Errors
    ///
    /// * [`SnapshotError::InvalidRow`] for the first object that breaks a rule.
    fn check_floor_plan_rows(&self) -> Result<(), SnapshotError> {
        for (index, wall) in self.walls.iter().enumerate() {
            rule(
                wall.thickness_m > 0.0,
                || format!("wall {index}"),
                "a wall is thicker than 0 m",
            )?;
        }
        for aisle in &self.aisles {
            rule(
                aisle.width_m > 0.0,
                || format!("aisle {}", aisle.key),
                "an aisle is wider than 0 m",
            )?;
        }
        for rack in &self.racks {
            let owner = || format!("rack {}", rack.key);
            rule(
                rack.width_m > 0.0 && rack.depth_m > 0.0,
                owner,
                "a rack is wider and deeper than 0 m",
            )?;
            rule(
                (0.0..FULL_TURN_DEG).contains(&rack.rotation_deg),
                owner,
                "a rotation is from 0 up to 360 degrees",
            )?;
            rule(
                is_ordered(rack.valid_from, rack.valid_to),
                owner,
                "a time window ends after it starts",
            )?;
            rule(
                !rack.code.chars().any(is_code_whitespace),
                owner,
                "a rack code contains no whitespace",
            )?;
        }
        Ok(())
    }

    /// Checks connectors, nodes, edges, access points and QR codes.
    ///
    /// # Errors
    ///
    /// * [`SnapshotError::InvalidRow`] for the first object that breaks a rule.
    fn check_graph_rows(&self) -> Result<(), SnapshotError> {
        for connector in &self.vertical_connectors {
            let owner = || format!("vertical connector {}", connector.key);
            let has_time_per_m = matches!(
                connector.kind,
                ConnectorKind::Stairs | ConnectorKind::Elevator
            );
            rule(
                has_time_per_m
                    == connector
                        .time_per_m_s
                        .is_some_and(|time_per_m_s| time_per_m_s > 0.0),
                owner,
                "stairs and elevators have a time per metre above 0 s, ramps none",
            )?;
            rule(
                (connector.kind == ConnectorKind::Elevator)
                    == connector.wait_time_s.is_some_and(|time_s| time_s >= 0.0),
                owner,
                "an elevator has a waiting time of at least 0 s, other connectors none",
            )?;
        }
        for node in &self.nodes {
            rule(
                (node.kind == NodeKind::Connector) == node.connector.is_some(),
                || format!("node {}", node.key),
                "a connector node names its connector, other nodes none",
            )?;
        }
        for edge in &self.edges {
            check_edge(edge)?;
        }
        let mut accesses = HashSet::new();
        for access in &self.rack_accesses {
            rule(
                accesses.insert((&access.rack, &access.node)),
                || format!("access point of rack {}", access.rack),
                "a rack has each access point once",
            )?;
        }
        for qr_code in &self.qr_codes {
            rule(
                qr_code.retired_at.is_none() || qr_code.node.is_none(),
                || format!("QR code {}", qr_code.code),
                "a retired code points to no node",
            )?;
        }
        Ok(())
    }

    /// Checks placements, route profiles and closures.
    ///
    /// # Errors
    ///
    /// * [`SnapshotError::InvalidRow`] for the first object that breaks a rule.
    fn check_content_rows(&self) -> Result<(), SnapshotError> {
        for placement in &self.placements {
            let owner = || format!("placement of item {}", placement.item);
            rule(
                placement.copies >= 1,
                owner,
                "a placement has at least 1 copy",
            )?;
            rule(
                is_ordered(placement.valid_from, placement.valid_to),
                owner,
                "a time window ends after it starts",
            )?;
        }
        for profile in &self.route_profiles {
            let owner = || format!("route profile {}", profile.name);
            rule(
                profile.walking_speed_m_s > 0.0,
                owner,
                "a walking speed is above 0 m/s",
            )?;
            rule(
                profile
                    .max_slope_pct
                    .is_none_or(|slope_pct| slope_pct >= 0.0),
                owner,
                "a maximum slope is at least 0 %",
            )?;
            rule(
                profile.min_width_m.is_none_or(|width_m| width_m > 0.0),
                owner,
                "a minimum width is above 0 m",
            )?;
            rule(
                profile.elevator_penalty_s >= 0.0,
                owner,
                "an elevator penalty is at least 0 s",
            )?;
            rule(
                profile.door_penalty_s >= 0.0 && profile.manual_door_penalty_s >= 0.0,
                owner,
                "a door penalty is at least 0 s",
            )?;
        }
        for closure in &self.closures {
            let owner = || format!("closure {}", closure.key);
            rule(
                closure.valid_to > closure.valid_from,
                owner,
                "a time window ends after it starts",
            )?;
            let mut edges = HashSet::new();
            rule(
                closure.edges.iter().all(|edge| edges.insert(edge)),
                owner,
                "a closure lists each edge once",
            )?;
        }
        Ok(())
    }
}

/// Checks one edge against the rules of the `edge` table.
///
/// # Arguments
///
/// * `edge` - The edge to check.
///
/// # Errors
///
/// * [`SnapshotError::InvalidRow`] for the first rule the edge breaks.
fn check_edge(edge: &Edge) -> Result<(), SnapshotError> {
    let owner = || format!("edge {}", edge.key);
    rule(
        edge.from_node != edge.to_node,
        owner,
        "an edge connects two different nodes",
    )?;
    rule(
        matches!(edge.kind, EdgeKind::Step | EdgeKind::Stairs) == (edge.step_count > 0),
        owner,
        "a step or stairs edge has steps, other edges none",
    )?;
    rule(
        (edge.kind == EdgeKind::Door) == edge.door_type.is_some(),
        owner,
        "a door edge says how the door opens, other edges nothing",
    )?;
    rule(
        edge.length_override_m.is_none_or(|length_m| {
            length_m >= 0.0 && matches!(edge.kind, EdgeKind::Stairs | EdgeKind::Elevator)
        }),
        owner,
        "only stairs and elevator edges have a length of their own, of at least 0 m",
    )?;
    rule(edge.width_m > 0.0, owner, "an edge is wider than 0 m")?;
    rule(edge.slope_pct >= 0.0, owner, "a slope is at least 0 %")?;
    rule(
        edge.cost_factor >= 1.0,
        owner,
        "a cost factor is at least 1",
    )
}

/// Returns whether an optional time window ends after it starts.
///
/// # Arguments
///
/// * `from` - The start, if any.
/// * `to` - The end, if any.
///
/// # Returns
///
/// `true` when either end is open, or when `to` is after `from`.
fn is_ordered(from: Option<Timestamp>, to: Option<Timestamp>) -> bool {
    match (from, to) {
        (Some(from), Some(to)) => to > from,
        _ => true,
    }
}

/// Returns whether a character is whitespace that a rack code may not hold.
///
/// The set is the ASCII whitespace the schema's `CHECK` rejects: space, tab,
/// line feed, carriage return, form feed and vertical tab.
/// [`char::is_ascii_whitespace`] leaves out the vertical tab.
///
/// # Arguments
///
/// * `c` - The character.
///
/// # Returns
///
/// `true` when `c` is one of those characters.
fn is_code_whitespace(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0C' | '\x0B')
}

/// Turns a rule that does not hold into an error.
///
/// # Arguments
///
/// * `holds` - Whether the object follows the rule.
/// * `owner` - Describes the object; only called when the rule does not hold.
/// * `description` - The rule, for the error message.
///
/// # Errors
///
/// * [`SnapshotError::InvalidRow`] if `holds` is `false`.
fn rule(
    holds: bool,
    owner: impl FnOnce() -> String,
    description: &'static str,
) -> Result<(), SnapshotError> {
    if holds {
        return Ok(());
    }
    Err(SnapshotError::InvalidRow {
        owner: owner(),
        rule: description,
    })
}
