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
    axumrequestfilter::AxumRequestFilter,
    errors::AppError,
    utils::{
        get_chimitheque_person_id_from_headers, refuse_if, refuse_missing_references, saved_item_id,
    },
};

pub async fn get_entities(
    State(state): State<AppState>,
    headers: HeaderMap,
    axum_request_filter: AxumRequestFilter,
) -> Result<Json<(Vec<Entity>, usize)>, AppError> {
    info!("get_entities");

    let request_filter = axum_request_filter.0;

    // Get the chimitheque_entity_id.
    let chimitheque_person_id = get_chimitheque_person_id_from_headers(&headers)?;

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let db_connection = db_connection_pool.get().unwrap();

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

    let request_filter = axum_request_filter.0;

    // Get the chimitheque_entity_id.
    let chimitheque_person_id = get_chimitheque_person_id_from_headers(&headers)?;

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let db_connection = db_connection_pool.get().unwrap();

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

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let mut db_connection = db_connection_pool.get().unwrap();

    // Sanitize and validate the entity.
    let mut entity = entity.clone();
    if let Err(err) = entity.sanitize_and_validate() {
        return Err(AppError::InputValidation(err.to_string()));
    }

    // update? The id of the path.
    entity.entity_id = saved_item_id(path_params.id, entity.entity_id)?;

    // The managers are saved as given: an empty list removes them.
    if entity.managers.is_none() {
        return Err(AppError::InputValidation(
            "managers are required".to_string(),
        ));
    }

    refuse_if(
        chimitheque_db::entity::entity_name_exists(
            &db_connection,
            &entity.entity_name,
            entity.entity_id,
        ),
        "an entity with this name already exists",
    )?;
    refuse_missing_references(
        &db_connection,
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
            chimitheque_db::person::is_person_admin(&db_connection, person_id),
            "an admin can not be the manager of an entity",
        )?;
    }

    let mayerr_entity_id = chimitheque_db::entity::create_update_entity(&mut db_connection, entity);

    match mayerr_entity_id {
        Ok(entity_id) => Ok(Json(entity_id)),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}

pub async fn delete_entity(
    State(state): State<AppState>,
    Path(id): Path<u64>,
) -> Result<(), AppError> {
    info!("delete_entity: {}", id);

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let mut db_connection = db_connection_pool.get().unwrap();

    refuse_missing_references(
        &db_connection,
        &[Reference::new("entity", "entity", Some(id))],
    )?;
    // Without members or store locations: checked by the rules, see
    // `can_delete_entity`.

    match chimitheque_db::entity::delete_entity(&mut db_connection, id) {
        Ok(()) => Ok(()),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}

pub async fn get_entity_stock(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<u64>,
) -> Result<Json<Vec<Stock>>, AppError> {
    info!("get_entity_stock");

    // Get the chimitheque_entity_id.
    let chimitheque_person_id = get_chimitheque_person_id_from_headers(&headers)?;

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let db_connection = db_connection_pool.get().unwrap();

    let mayerr_stock =
        chimitheque_db::stock::compute_stock(&db_connection, id, chimitheque_person_id);

    match mayerr_stock {
        Ok(stock) => Ok(Json(stock)),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}
