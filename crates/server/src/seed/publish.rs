//! Publishing the seeded building: its plan as JSON in a published
//! `plan_revision`, so the API can serve it (ADR 0010).

use sqlx::SqliteConnection;

use core_types::{Building, Key, RouteProfile, Snapshot};

use super::ids::Ids;
use super::{SeedError, rejected, to_json};

/// The `author` of the revision that `seed` publishes.
const SEED_AUTHOR: &str = "seed";

/// A route profile as read from its row: name, `allow_steps`,
/// `allow_stairs`, `max_slope_pct`, `min_width_m`, `elevator_penalty_s`,
/// `door_penalty_s`, `manual_door_penalty_s` and `walking_speed_m_s`.
type RouteProfileRow = (
    String,
    bool,
    bool,
    Option<f64>,
    Option<f64>,
    f64,
    f64,
    f64,
    f64,
);

/// Publishes the building that was just seeded as its first revision.
///
/// # Arguments
///
/// * `connection` - The open transaction of the seed.
/// * `tenant_id` - The tenant that owns the building and its route profiles.
/// * `building_id` - The new building.
/// * `snapshot` - The snapshot that was seeded.
/// * `ids` - The IDs of every stored level, aisle, rack, vertical connector,
///   node and edge.
///
/// # Errors
///
/// * [`SeedError::Unresolved`] if a key of the plan has no stored row.
/// * [`SeedError::Snapshot`] if the plan breaks a rule of
///   [`Snapshot::validate`].
/// * [`SeedError::Rejected`] naming the building if the schema refuses the
///   revision, such as for a `plan_version` of 0.
/// * [`SeedError::Database`] if the database fails for another reason.
///
/// # Postconditions
///
/// * The building has a `plan_revision` with `status = published`, `version`
///   the `plan_version` of `snapshot`, `author` [`SEED_AUTHOR`] and `plan`
///   the plan part of the stored building as a [`Snapshot`] in JSON, with
///   database IDs as keys, the stored route profiles of the tenant, and empty
///   `qr_codes`, `items`, `placements` and `closures`.
pub(super) async fn insert_published_plan(
    connection: &mut SqliteConnection,
    tenant_id: i64,
    building_id: i64,
    snapshot: &Snapshot,
    ids: &Ids<'_>,
) -> Result<(), SeedError> {
    let route_profiles = read_route_profiles(connection, tenant_id).await?;
    let plan = published_plan(building_id, snapshot, ids, route_profiles)?;
    plan.validate()?;
    sqlx::query(
        "INSERT INTO plan_revision (building_id, version, status, author, published_at, plan) \
         VALUES (?, ?, 'published', ?, strftime('%Y-%m-%dT%H:%M:%SZ', 'now'), ?)",
    )
    .bind(building_id)
    .bind(plan.building.plan_version)
    .bind(SEED_AUTHOR)
    .bind(to_json(&plan))
    .execute(connection)
    .await
    .map_err(|source| rejected(format!("building {:?}", snapshot.building.key), source))?;
    Ok(())
}

/// Reads the route profiles of a tenant as they are stored.
///
/// # Arguments
///
/// * `connection` - The open transaction of the seed.
/// * `tenant_id` - The tenant.
///
/// # Returns
///
/// Every route profile of the tenant, by database ID.
///
/// # Errors
///
/// * [`SeedError::Database`] if the profiles cannot be read.
async fn read_route_profiles(
    connection: &mut SqliteConnection,
    tenant_id: i64,
) -> Result<Vec<RouteProfile>, SeedError> {
    let rows: Vec<RouteProfileRow> = sqlx::query_as(
        "SELECT name, allow_steps, allow_stairs, max_slope_pct, min_width_m, \
         elevator_penalty_s, door_penalty_s, manual_door_penalty_s, walking_speed_m_s \
         FROM route_profile WHERE tenant_id = ? ORDER BY id",
    )
    .bind(tenant_id)
    .fetch_all(connection)
    .await
    .map_err(SeedError::Database)?;
    let profiles = rows
        .into_iter()
        .map(
            |(
                name,
                allow_steps,
                allow_stairs,
                max_slope_pct,
                min_width_m,
                elevator_penalty_s,
                door_penalty_s,
                manual_door_penalty_s,
                walking_speed_m_s,
            )| RouteProfile {
                name,
                allow_steps,
                allow_stairs,
                max_slope_pct,
                min_width_m,
                elevator_penalty_s,
                door_penalty_s,
                manual_door_penalty_s,
                walking_speed_m_s,
            },
        )
        .collect();
    Ok(profiles)
}

/// Builds the published plan of a seeded snapshot.
///
/// # Arguments
///
/// * `building_id` - The new building.
/// * `snapshot` - The snapshot that was seeded.
/// * `ids` - The IDs of every stored level, aisle, rack, vertical connector,
///   node and edge.
/// * `route_profiles` - The stored route profiles of the tenant.
///
/// # Returns
///
/// The plan part of `snapshot` with every key replaced by the database ID of
/// its row, `route_profiles` as its profiles and no QR codes, items,
/// placements or closures.
///
/// # Errors
///
/// * [`SeedError::Unresolved`] if a key of the plan has no stored row.
fn published_plan(
    building_id: i64,
    snapshot: &Snapshot,
    ids: &Ids<'_>,
    route_profiles: Vec<RouteProfile>,
) -> Result<Snapshot, SeedError> {
    let mut plan = Snapshot {
        building: Building {
            key: Key::new(building_id.to_string()),
            ..snapshot.building.clone()
        },
        levels: snapshot.levels.clone(),
        walls: snapshot.walls.clone(),
        zones: snapshot.zones.clone(),
        aisles: snapshot.aisles.clone(),
        racks: snapshot.racks.clone(),
        rack_accesses: snapshot.rack_accesses.clone(),
        vertical_connectors: snapshot.vertical_connectors.clone(),
        nodes: snapshot.nodes.clone(),
        edges: snapshot.edges.clone(),
        qr_codes: Vec::new(),
        items: Vec::new(),
        placements: Vec::new(),
        route_profiles,
        closures: Vec::new(),
    };
    replace_floor_plan_keys(&mut plan, ids)?;
    replace_graph_keys(&mut plan, ids)?;
    Ok(plan)
}

/// Replaces the keys of levels, walls, zones, aisles and racks by database IDs.
///
/// # Arguments
///
/// * `plan` - The plan, still with the keys of the seeded snapshot.
/// * `ids` - The IDs of every stored level, aisle and rack.
///
/// # Errors
///
/// * [`SeedError::Unresolved`] if a key has no stored row.
fn replace_floor_plan_keys(plan: &mut Snapshot, ids: &Ids<'_>) -> Result<(), SeedError> {
    for level in &mut plan.levels {
        level.key = ids.levels.to_key(&level.key, || "plan".to_owned())?;
    }
    for wall in &mut plan.walls {
        wall.level = ids.levels.to_key(&wall.level, || "wall".to_owned())?;
    }
    for zone in &mut plan.zones {
        zone.level = ids.levels.to_key(&zone.level, || "zone".to_owned())?;
    }
    for aisle in &mut plan.aisles {
        let key = aisle.key.clone();
        let owner = || format!("aisle {key:?}");
        aisle.level = ids.levels.to_key(&aisle.level, owner)?;
        aisle.key = ids.aisles.to_key(&aisle.key, owner)?;
    }
    for rack in &mut plan.racks {
        let key = rack.key.clone();
        let owner = || format!("rack {key:?}");
        rack.level = ids.levels.to_key(&rack.level, owner)?;
        rack.aisle = rack
            .aisle
            .as_ref()
            .map(|aisle| ids.aisles.to_key(aisle, owner))
            .transpose()?;
        rack.key = ids.racks.to_key(&rack.key, owner)?;
    }
    Ok(())
}

/// Replaces the keys of the connectors, nodes, edges and rack accesses by
/// database IDs.
///
/// # Arguments
///
/// * `plan` - The plan, still with the keys of the seeded snapshot.
/// * `ids` - The IDs of every stored level, rack, vertical connector, node
///   and edge.
///
/// # Errors
///
/// * [`SeedError::Unresolved`] if a key has no stored row.
fn replace_graph_keys(plan: &mut Snapshot, ids: &Ids<'_>) -> Result<(), SeedError> {
    for connector in &mut plan.vertical_connectors {
        let key = connector.key.clone();
        let owner = || format!("vertical connector {key:?}");
        connector.key = ids.connectors.to_key(&connector.key, owner)?;
    }
    for node in &mut plan.nodes {
        let key = node.key.clone();
        let owner = || format!("node {key:?}");
        node.level = ids.levels.to_key(&node.level, owner)?;
        node.connector = node
            .connector
            .as_ref()
            .map(|connector| ids.connectors.to_key(connector, owner))
            .transpose()?;
        node.key = ids.nodes.to_key(&node.key, owner)?;
    }
    for edge in &mut plan.edges {
        let key = edge.key.clone();
        let owner = || format!("edge {key:?}");
        edge.from_node = ids.nodes.to_key(&edge.from_node, owner)?;
        edge.to_node = ids.nodes.to_key(&edge.to_node, owner)?;
        edge.key = ids.edges.to_key(&edge.key, owner)?;
    }
    for access in &mut plan.rack_accesses {
        access.rack = ids
            .racks
            .to_key(&access.rack, || "rack access".to_owned())?;
        access.node = ids
            .nodes
            .to_key(&access.node, || "rack access".to_owned())?;
    }
    Ok(())
}
