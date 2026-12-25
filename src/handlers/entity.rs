use axum::{
    Json,
    extract::{Path, State},
    http::HeaderMap,
};
use chimitheque_db::reference::Reference;
use chimitheque_types::{entity::Entity, stock::Stock};
use serde::{Deserialize, Serialize};
use tracing::info;

use crate::{
    AppState,
    authorization::entity_is_deletable,
    axumrequestfilter::AxumRequestFilter,
    errors::AppError,
    utils::{
        begin_write, commit, get_chimitheque_person_id_from_headers, refuse_if,
        refuse_missing_references, saved_item_id,
    },
};

pub async fn get_entities(
    State(state): State<AppState>,
    headers: HeaderMap,
    axum_request_filter: AxumRequestFilter,
) -> Result<Json<(Vec<Entity>, usize)>, AppError> {
    info!("get_entities");

    // 1. Check the request parameters: the filter is parsed by the
    // `AxumRequestFilter` extractor, which refuses an invalid one.
    let request_filter = axum_request_filter.0;

    // Get the chimitheque_entity_id.
    let chimitheque_person_id = get_chimitheque_person_id_from_headers(&headers)?;

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let db_connection = db_connection_pool.get().unwrap();

    // 2. Check the permissions: the authorize middleware checked the path,
    // and only what the person can read is returned.

    // 3. Sanitize and validate: nothing to save, the request only reads.

    // 4. Get the entities.
    let mayerr_entities =
        chimitheque_db::entity::get_entities(&db_connection, request_filter, chimitheque_person_id);

    match mayerr_entities {
        Ok(entities) => Ok(Json(entities)),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}

#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct GetEntitiesOldResponse {
    rows: Vec<Entity>,
    total: usize,
}

pub async fn get_entities_old(
    State(state): State<AppState>,
    headers: HeaderMap,
    axum_request_filter: AxumRequestFilter,
) -> Result<Json<Box<dyn erased_serde::Serialize>>, AppError> {
    info!("get_entities_old");

    // 1. Check the request parameters: the filter is parsed by the
    // `AxumRequestFilter` extractor, which refuses an invalid one.
    let request_filter = axum_request_filter.0;

    // Get the chimitheque_entity_id.
    let chimitheque_person_id = get_chimitheque_person_id_from_headers(&headers)?;

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let db_connection = db_connection_pool.get().unwrap();

    // 2. Check the permissions: the authorize middleware checked the path,
    // and only what the person can read is returned.

    // 3. Sanitize and validate: nothing to save, the request only reads.

    // 4. Get the entities.
    let mayerr_entities = chimitheque_db::entity::get_entities(
        &db_connection,
        request_filter.clone(),
        chimitheque_person_id,
    );

    if request_filter.id.is_none() {
        match mayerr_entities {
            Ok(entities) => Ok(Json(Box::new(GetEntitiesOldResponse {
                rows: entities.0,
                total: entities.1,
            }))),
            Err(err) => Err(AppError::Database(err.to_string())),
        }
    } else {
        match mayerr_entities {
            Ok(entities) => Ok(Json(Box::new(entities.0.first().unwrap().to_owned()))),
            Err(err) => Err(AppError::Database(err.to_string())),
        }
    }
}

#[derive(Deserialize)]
pub struct CreateUpdateEntityPathParameters {
    #[serde(default)]
    id: u64,
}

pub async fn create_update_entity(
    State(state): State<AppState>,
    Path(path_params): Path<CreateUpdateEntityPathParameters>,
    Json(entity): Json<Entity>,
) -> Result<Json<u64>, AppError> {
    info!("create_update_entity: {}", entity);

    // 1. Check the request parameters.
    //
    // update? The id of the path, `None` for a create.
    let mut entity = entity.clone();
    entity.entity_id = saved_item_id(path_params.id, entity.entity_id)?;

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let mut db_connection = db_connection_pool.get().unwrap();

    // The checks and the write run in one transaction.
    let db_transaction = begin_write(&mut db_connection)?;

    // 2. Check the permissions: the authorize middleware checked the path:
    // only an admin creates or updates an entity, and sets its managers.

    // 3. Sanitize and validate the entity.
    if let Err(err) = entity.sanitize_and_validate() {
        return Err(AppError::InputValidation(err.to_string()));
    }

    // The managers are saved as given: an empty list removes them.
    if entity.managers.is_none() {
        return Err(AppError::InputValidation(
            "managers are required".to_string(),
        ));
    }

    // The name is unique, and the managers exist.
    refuse_if(
        chimitheque_db::entity::entity_name_exists(
            &db_transaction,
            &entity.entity_name,
            entity.entity_id,
        ),
        "an entity with this name already exists",
    )?;
    refuse_missing_references(
        &db_transaction,
        &chimitheque_db::entity::entity_references(&entity),
    )?;

    // An admin has no entity: they can not be a manager.
    for person_id in entity
        .managers
        .iter()
        .flatten()
        .filter_map(|manager| manager.person_id)
    {
        refuse_if(
            chimitheque_db::person::is_person_admin(&db_transaction, person_id),
            "an admin can not be the manager of an entity",
        )?;
    }

    // 4. Save the entity.
    let mayerr_entity_id = chimitheque_db::entity::create_update_entity(&db_transaction, entity);

    commit(db_transaction, mayerr_entity_id).map(Json)
}

pub async fn delete_entity(
    State(state): State<AppState>,
    Path(id): Path<u64>,
) -> Result<(), AppError> {
    info!("delete_entity: {}", id);

    // 1. Check the request parameters: the entity id of the path, checked to
    // exist in 3.

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let mut db_connection = db_connection_pool.get().unwrap();

    // The checks and the write run in one transaction.
    let db_transaction = begin_write(&mut db_connection)?;

    // 2. Check the permissions: the authorize middleware checked the path
    // (`can_delete_entity`, which also refuses an entity with members or store
    // locations).

    // 3. Validate: the entity exists.
    refuse_missing_references(
        &db_transaction,
        &[Reference::new("entity", "entity", Some(id))],
    )?;

    // Checked again in the transaction: the authorize middleware checked it
    // before, outside.
    if !entity_is_deletable(&db_transaction, id)? {
        return Err(AppError::InputValidation(
            "an entity with members or store locations can not be deleted".to_string(),
        ));
    }

    // 4. Delete the entity.
    let written = chimitheque_db::entity::delete_entity(&db_transaction, id);
    commit(db_transaction, written)
}

pub async fn get_entity_stock(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<u64>,
) -> Result<Json<Vec<Stock>>, AppError> {
    info!("get_entity_stock");

    // 1. Check the request parameters: the product id of the path.

    // Get the chimitheque_person_id.
    let chimitheque_person_id = get_chimitheque_person_id_from_headers(&headers)?;

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let db_connection = db_connection_pool.get().unwrap();

    // 2. Check the permissions: the authorize middleware checked the path, and
    // only the storages the person can read are counted.

    // 3. Sanitize and validate: nothing to save, the request only reads.

    // 4. Compute the stock of the product.
    let mayerr_stock =
        chimitheque_db::stock::compute_stock(&db_connection, id, chimitheque_person_id);

    match mayerr_stock {
        Ok(stock) => Ok(Json(stock)),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}
