//! Seeding the organisation rows: the demo tenant, its route profiles and the
//! building itself.

use sqlx::SqliteConnection;

use core_types::{Building, RouteProfile};

use super::{DEMO_TENANT_NAME, SeedError, rejected};

/// Returns the demo tenant, and creates it when it does not exist yet.
///
/// # Arguments
///
/// * `connection` - The open transaction of the seed.
///
/// # Returns
///
/// The database ID of the tenant [`DEMO_TENANT_NAME`]; the oldest one when
/// there are several.
///
/// # Errors
///
/// * [`SeedError::Database`] if the tenant cannot be read or created.
///
/// # Postconditions
///
/// * The tenant [`DEMO_TENANT_NAME`] exists.
pub(super) async fn find_or_create_demo_tenant(
    connection: &mut SqliteConnection,
) -> Result<i64, SeedError> {
    let existing = sqlx::query_scalar!(
        "SELECT id FROM tenant WHERE name = ? ORDER BY id LIMIT 1",
        DEMO_TENANT_NAME
    )
    .fetch_optional(&mut *connection)
    .await
    .map_err(SeedError::Database)?;
    if let Some(tenant_id) = existing {
        return Ok(tenant_id);
    }

    sqlx::query_scalar!(
        r#"INSERT INTO tenant (name) VALUES (?) RETURNING id AS "id!""#,
        DEMO_TENANT_NAME
    )
    .fetch_one(&mut *connection)
    .await
    .map_err(SeedError::Database)
}

/// Creates the route profiles a tenant does not have yet.
///
/// # Arguments
///
/// * `connection` - The open transaction of the seed.
/// * `tenant_id` - The tenant that owns the profiles.
/// * `route_profiles` - The profiles of the snapshot.
///
/// # Errors
///
/// * [`SeedError::Rejected`] if the schema refuses a profile, naming it as
///   `route profile "<name>"`.
/// * [`SeedError::Database`] if the database fails for another reason.
///
/// # Postconditions
///
/// * The tenant has a profile with the name of every profile in
///   `route_profiles`; a profile it already had is left unchanged.
pub(super) async fn insert_route_profiles(
    connection: &mut SqliteConnection,
    tenant_id: i64,
    route_profiles: &[RouteProfile],
) -> Result<(), SeedError> {
    for profile in route_profiles {
        // The tenant's own profile wins: the UNIQUE (tenant_id, name) conflict
        // keeps the existing row instead of overwriting it.
        sqlx::query!(
            "INSERT INTO route_profile (tenant_id, name, allow_steps, allow_stairs, \
             max_slope_pct, min_width_m, elevator_penalty_s, door_penalty_s, \
             manual_door_penalty_s, walking_speed_m_s) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?) \
             ON CONFLICT (tenant_id, name) DO NOTHING",
            tenant_id,
            profile.name,
            profile.allow_steps,
            profile.allow_stairs,
            profile.max_slope_pct,
            profile.min_width_m,
            profile.elevator_penalty_s,
            profile.door_penalty_s,
            profile.manual_door_penalty_s,
            profile.walking_speed_m_s,
        )
        .execute(&mut *connection)
        .await
        .map_err(|source| rejected(format!("route profile {:?}", profile.name), source))?;
    }
    Ok(())
}

/// Creates the building for a tenant, unless the tenant already has one with
/// that name.
///
/// # Arguments
///
/// * `connection` - The open transaction of the seed.
/// * `tenant_id` - The tenant that owns the building.
/// * `building` - The building of the snapshot.
///
/// # Returns
///
/// The database ID of the new building.
///
/// # Errors
///
/// * [`SeedError::BuildingExists`] if the tenant already has a building with
///   the name of `building`.
/// * [`SeedError::Rejected`] if the schema refuses the building, naming it by
///   its key.
/// * [`SeedError::Database`] if the database fails for another reason.
///
/// # Postconditions
///
/// * The new building has the name, timezone and `plan_version` of
///   `building`; its published `plan_revision` is written later, by
///   [`super::publish::insert_published_plan`].
pub(super) async fn insert_building(
    connection: &mut SqliteConnection,
    tenant_id: i64,
    building: &Building,
) -> Result<i64, SeedError> {
    let existing = sqlx::query_scalar!(
        "SELECT id FROM building WHERE tenant_id = ? AND name = ? LIMIT 1",
        tenant_id,
        building.name
    )
    .fetch_optional(&mut *connection)
    .await
    .map_err(SeedError::Database)?;
    if existing.is_some() {
        return Err(SeedError::BuildingExists {
            name: building.name.clone(),
        });
    }

    sqlx::query_scalar!(
        r#"INSERT INTO building (tenant_id, name, timezone, plan_version)
           VALUES (?, ?, ?, ?) RETURNING id AS "id!""#,
        tenant_id,
        building.name,
        building.timezone,
        building.plan_version,
    )
    .fetch_one(&mut *connection)
    .await
    .map_err(|source| rejected(format!("building {:?}", building.key), source))
}
