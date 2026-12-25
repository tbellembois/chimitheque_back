use axum::{
    Json,
    extract::{Path, State},
    http::HeaderMap,
};
use chimitheque_db::reference::Reference;
use chimitheque_types::storelocation::StoreLocation;
use serde::{Deserialize, Serialize};
use tracing::info;

use crate::{
    AppState,
    authorization::{refuse_unless_manages_entity, store_location_is_deletable},
    axumrequestfilter::AxumRequestFilter,
    errors::AppError,
    utils::{
        begin_write, commit, get_chimitheque_person_id_from_headers, refuse_if,
        refuse_missing_references, saved_item_id,
    },
};

pub async fn get_store_locations(
    State(state): State<AppState>,
    headers: HeaderMap,
    axum_request_filter: AxumRequestFilter,
) -> Result<Json<(Vec<StoreLocation>, usize)>, AppError> {
    info!("get_store_locations");

    // 1. Check the request parameters: the filter is parsed by the
    // `AxumRequestFilter` extractor, which refuses an invalid one.
    let request_filter = axum_request_filter.0;

    // Get the chimitheque_person_id.
    let chimitheque_person_id = get_chimitheque_person_id_from_headers(&headers)?;

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let db_connection = db_connection_pool.get().unwrap();

    // 2. Check the permissions: the authorize middleware checked the path,
    // and only what the person can read is returned.

    // 3. Sanitize and validate: nothing to save, the request only reads.

    // 4. Get the store locations.
    let mayerr_store_locations = chimitheque_db::storelocation::get_store_locations(
        &db_connection,
        &request_filter,
        chimitheque_person_id,
    );

    match mayerr_store_locations {
        Ok(store_locations) => Ok(Json(store_locations)),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}

#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct GetStoreLocationsOldResponse {
    rows: Vec<StoreLocation>,
    total: usize,
}

pub async fn get_store_locations_old(
    State(state): State<AppState>,
    headers: HeaderMap,
    axum_request_filter: AxumRequestFilter,
) -> Result<Json<Box<dyn erased_serde::Serialize>>, AppError> {
    info!("get_store_locations_old");

    // 1. Check the request parameters: the filter is parsed by the
    // `AxumRequestFilter` extractor, which refuses an invalid one.
    let request_filter = axum_request_filter.0;

    // Get the chimitheque_person_id.
    let chimitheque_person_id = get_chimitheque_person_id_from_headers(&headers)?;

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let db_connection = db_connection_pool.get().unwrap();

    // 2. Check the permissions: the authorize middleware checked the path,
    // and only what the person can read is returned.

    // 3. Sanitize and validate: nothing to save, the request only reads.

    // 4. Get the store locations.
    let mayerr_store_locations = chimitheque_db::storelocation::get_store_locations(
        &db_connection,
        &request_filter.clone(),
        chimitheque_person_id,
    );

    if request_filter.id.is_none() {
        match mayerr_store_locations {
            Ok(store_locations) => Ok(Json(Box::new(GetStoreLocationsOldResponse {
                rows: store_locations.0,
                total: store_locations.1,
            }))),
            Err(err) => Err(AppError::Database(err.to_string())),
        }
    } else {
        match mayerr_store_locations {
            Ok(store_locations) => Ok(Json(Box::new(
                store_locations.0.first().unwrap().to_owned(),
            ))),
            Err(err) => Err(AppError::Database(err.to_string())),
        }
    }
}

#[derive(Deserialize)]
pub struct CreateUpdateStoreLocationPathParameters {
    #[serde(default)]
    id: u64,
}

pub async fn create_update_store_location(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(path_params): Path<CreateUpdateStoreLocationPathParameters>,
    Json(store_location): Json<StoreLocation>,
) -> Result<Json<u64>, AppError> {
    info!("create_update_store_location: {}", store_location);

    // 1. Check the request parameters.
    //
    // update? The id of the path, `None` for a create. Set before validating:
    // a store location can not be its own parent.
    let mut store_location = store_location.clone();
    store_location.store_location_id =
        saved_item_id(path_params.id, store_location.store_location_id)?;

    // Get the chimitheque_person_id.
    let chimitheque_person_id = get_chimitheque_person_id_from_headers(&headers)?;

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let mut db_connection = db_connection_pool.get().unwrap();

    // The checks and the write run in one transaction.
    let db_transaction = begin_write(&mut db_connection)?;

    // 2. Check the permissions: the authorize middleware checked the path
    // (`can_update_store_location` for an update), the body is checked here.
    //
    // The store location is written in an entity the person manages.
    if let Some(entity_id) = store_location
        .entity
        .as_ref()
        .and_then(|entity| entity.entity_id)
    {
        refuse_unless_manages_entity(&db_transaction, chimitheque_person_id, entity_id)?;
    }
    // A store location stays in its entity, with a parent of the same entity:
    // an entity the person manages, checked above for a new store location and
    // by the rules for an update.
    let entity_id_of = |store_location_id| {
        chimitheque_db::storelocation::store_location_entity_id(&db_transaction, store_location_id)
            .map_err(|err| AppError::Database(err.to_string()))
    };
    let stored_entity_id = match store_location.store_location_id {
        Some(store_location_id) => entity_id_of(store_location_id)?,
        None => None,
    };
    let parent_entity_id = match store_location
        .store_location
        .as_ref()
        .and_then(|parent| parent.store_location_id)
    {
        Some(parent_id) => entity_id_of(parent_id)?,
        None => None,
    };

    check_store_location_entity(
        stored_entity_id,
        store_location
            .entity
            .as_ref()
            .and_then(|entity| entity.entity_id),
        parent_entity_id,
    )
    .map_err(AppError::InputValidation)?;

    // 3. Sanitize and validate the store location.
    if let Err(err) = store_location.sanitize_and_validate() {
        return Err(AppError::InputValidation(err.to_string()));
    }

    // Its entity and parent exist.
    refuse_missing_references(
        &db_transaction,
        &chimitheque_db::storelocation::store_location_references(&store_location),
    )?;

    // A store location can not be moved inside itself.
    if let Some(store_location_id) = store_location.store_location_id
        && let Some(parent_id) = store_location
            .store_location
            .as_ref()
            .and_then(|parent| parent.store_location_id)
    {
        refuse_if(
            chimitheque_db::storelocation::store_location_is_ancestor_of(
                &db_transaction,
                store_location_id,
                parent_id,
            ),
            "the parent store location is inside this store location",
        )?;
    }

    // 4. Save the store location.
    let mayerr_store_location_id = chimitheque_db::storelocation::create_update_store_location(
        &db_transaction,
        store_location,
    );

    commit(db_transaction, mayerr_store_location_id).map(Json)
}

pub async fn delete_store_location(
    State(state): State<AppState>,
    Path(id): Path<u64>,
) -> Result<(), AppError> {
    info!("delete_store_location: {}", id);

    // 1. Check the request parameters: the store location id of the path,
    // checked to exist in 3.

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let mut db_connection = db_connection_pool.get().unwrap();

    // The checks and the write run in one transaction.
    let db_transaction = begin_write(&mut db_connection)?;

    // 2. Check the permissions: the authorize middleware checked the path
    // (`can_delete_store_location`, which also refuses a store location with
    // storages or children).

    // 3. Validate: the store location exists.
    refuse_missing_references(
        &db_transaction,
        &[Reference::new("store_location", "store_location", Some(id))],
    )?;

    // Checked again in the transaction: the authorize middleware checked it
    // before, outside.
    if !store_location_is_deletable(&db_transaction, id)? {
        return Err(AppError::InputValidation(
            "a store location with children or storages can not be deleted".to_string(),
        ));
    }

    // 4. Delete the store location.
    let written = chimitheque_db::storelocation::delete_store_location(&db_transaction, id);
    commit(db_transaction, written)
}

/// Checks that a store location stays in its entity, and that its parent is in
/// the same entity.
///
/// `stored_entity_id` is the entity of an updated store location, `entity_id`
/// the one of the request (an update without one keeps its entity) and
/// `parent_entity_id` the entity of the parent, if any.
fn check_store_location_entity(
    stored_entity_id: Option<u64>,
    entity_id: Option<u64>,
    parent_entity_id: Option<u64>,
) -> Result<(), String> {
    if let (Some(stored_entity_id), Some(entity_id)) = (stored_entity_id, entity_id)
        && stored_entity_id != entity_id
    {
        return Err("a store location can not be moved to another entity".to_string());
    }

    if let (Some(entity_id), Some(parent_entity_id)) =
        (entity_id.or(stored_entity_id), parent_entity_id)
        && entity_id != parent_entity_id
    {
        return Err("the parent store location must be in the same entity".to_string());
    }

    Ok(())
}

#[cfg(test)]
#[path = "store_location_tests.rs"]
mod tests;
