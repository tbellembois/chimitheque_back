use axum::{
    Json,
    extract::{Path, State},
    http::HeaderMap,
};
use axum_extra::extract::Query;
use chimitheque_db::reference::Reference;
use chimitheque_types::{person::Person, storage::Storage};
use serde::{Deserialize, Serialize};
use tracing::info;

use crate::{
    AppState,
    authorization::{
        refuse_unless_can_store_product, refuse_unless_can_write_storages_in,
        refuse_unless_store_location_can_store,
    },
    axumrequestfilter::AxumRequestFilter,
    errors::AppError,
    utils::{
        begin_write, commit, get_chimitheque_person_id_from_headers, get_unit_types, refuse_if,
        refuse_missing_references, saved_item_id,
    },
};

pub async fn get_storages(
    State(state): State<AppState>,
    headers: HeaderMap,
    axum_request_filter: AxumRequestFilter,
) -> Result<Json<(Vec<Storage>, usize)>, AppError> {
    info!("get_storages");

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

    // 4. Get the storages.
    let mayerr_storages = chimitheque_db::storage::get_storages(
        &db_connection,
        request_filter,
        chimitheque_person_id,
    );

    match mayerr_storages {
        Ok(storages) => Ok(Json(storages)),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}

#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct GetStoragesOldResponse {
    rows: Vec<Storage>,
    total: usize,
}

pub async fn get_storages_old(
    State(state): State<AppState>,
    headers: HeaderMap,
    axum_request_filter: AxumRequestFilter,
) -> Result<Json<Box<dyn erased_serde::Serialize>>, AppError> {
    info!("get_storages_old");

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

    // 4. Get the storages.
    let mayerr_storages = chimitheque_db::storage::get_storages(
        &db_connection,
        request_filter.clone(),
        chimitheque_person_id,
    );

    // hack: request_filter.limit == Some(1) -> QRCode scanner
    if request_filter.id.is_none() || request_filter.limit == Some(1) {
        match mayerr_storages {
            Ok(storages) => Ok(Json(Box::new(GetStoragesOldResponse {
                rows: storages.0,
                total: storages.1,
            }))),
            Err(err) => Err(AppError::Database(err.to_string())),
        }
    } else {
        match mayerr_storages {
            Ok(storages) => Ok(Json(Box::new(storages.0.first().unwrap().to_owned()))),
            Err(err) => Err(AppError::Database(err.to_string())),
        }
    }
}

#[derive(Deserialize)]
pub struct CreateUpdateStorageQueryParameters {
    #[serde(default = "default_nb_items")]
    nb_items: u64,
    #[serde(default)]
    identical_barecode: bool,
}

fn default_nb_items() -> u64 {
    1
}

#[derive(Deserialize)]
pub struct CreateUpdateStoragePathParameters {
    #[serde(default)]
    id: u64,
}

pub async fn create_update_storage(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query_params): Query<CreateUpdateStorageQueryParameters>,
    Path(path_params): Path<CreateUpdateStoragePathParameters>,
    Json(storage): Json<Storage>,
) -> Result<Json<Vec<u64>>, AppError> {
    info!("create_update_storage: {}", storage);

    // 1. Check the request parameters.
    //
    // At least one storage, and one for an update.
    if query_params.nb_items == 0 {
        return Err(AppError::InputValidation(
            "nb_items must be at least 1".to_string(),
        ));
    }
    if path_params.id > 0 && query_params.nb_items > 1 {
        return Err(AppError::InputValidation(
            "nb_items must be 1 to update a storage".to_string(),
        ));
    }

    // update? The id of the path, `None` for a create.
    let mut storage = storage.clone();
    storage.storage_id = saved_item_id(path_params.id, storage.storage_id)?;

    // Get the chimitheque_person_id.
    let chimitheque_person_id = get_chimitheque_person_id_from_headers(&headers)?;

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let mut db_connection = db_connection_pool.get().unwrap();

    // The checks and the write run in one transaction.
    let db_transaction = begin_write(&mut db_connection)?;

    // 2. Check the permissions: the authorize middleware checked the path
    // (`can_access_storage` for an update), the body is checked here.
    //
    // The storage is written in the entity of its store location.
    if let Some(store_location_id) = storage.store_location.store_location_id {
        refuse_unless_can_write_storages_in(
            &db_transaction,
            chimitheque_person_id,
            store_location_id,
        )?;
    }

    // A restricted product is stored by the people who can read it.
    if let Some(product_id) = storage.product.product_id {
        refuse_unless_can_store_product(&db_transaction, chimitheque_person_id, product_id)?;
    }

    // 3. Sanitize and validate the storage.
    if let Err(err) = storage.sanitize_and_validate() {
        return Err(AppError::InputValidation(err.to_string()));
    }

    // Check the unit types against the database, not the request.
    let unit_types = get_unit_types(&db_transaction)?;
    if let Err(err) = storage.validate_unit_types(|unit_id| unit_types.get(&unit_id).copied()) {
        return Err(AppError::InputValidation(err.to_string()));
    }

    // Its product, store location, supplier and units exist.
    refuse_missing_references(
        &db_transaction,
        &chimitheque_db::storage::storage_references(&storage),
    )?;

    // A history row, an earlier version of a storage, can not be changed.
    if let Some(storage_id) = storage.storage_id {
        refuse_if(
            chimitheque_db::storage::storage_is_history(&db_transaction, storage_id),
            "a storage history row can not be changed",
        )?;
    }

    // A new storage, or a storage moved, goes in a store location that can
    // store: a store location that can not store any more keeps its storages.
    if let Some(store_location_id) = storage.store_location.store_location_id {
        let stored_store_location_id = match storage.storage_id {
            Some(storage_id) => {
                chimitheque_db::storage::storage_store_location_id(&db_transaction, storage_id)
                    .map_err(|err| AppError::Database(err.to_string()))?
            }
            None => None,
        };
        if stored_store_location_id != Some(store_location_id) {
            refuse_unless_store_location_can_store(&db_transaction, store_location_id)?;
        }
    }

    // 4. Save the storages, by the person of the request.
    storage.person = Person {
        person_id: Some(chimitheque_person_id),
        ..Default::default()
    };

    let mayerr_storage_id = chimitheque_db::storage::create_update_storage(
        &db_transaction,
        storage,
        query_params.nb_items,
        query_params.identical_barecode,
    );

    commit(db_transaction, mayerr_storage_id).map(Json)
}

pub async fn delete_storage(
    State(state): State<AppState>,
    Path(id): Path<u64>,
) -> Result<(), AppError> {
    info!("delete_storage: {}", id);

    // 1. Check the request parameters: the storage id of the path, checked to
    // exist in 3.

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let mut db_connection = db_connection_pool.get().unwrap();

    // The checks and the write run in one transaction.
    let db_transaction = begin_write(&mut db_connection)?;

    // 2. Check the permissions: the authorize middleware checked the path
    // (`can_access_storage`).

    // 3. Validate: the storage exists.
    refuse_missing_references(
        &db_transaction,
        &[Reference::new("storage", "storage", Some(id))],
    )?;

    // A history row, an earlier version of a storage, can not be changed.
    refuse_if(
        chimitheque_db::storage::storage_is_history(&db_transaction, id),
        "a storage history row can not be changed",
    )?;

    // 4. Delete the storage.
    let written = chimitheque_db::storage::delete_storage(&db_transaction, id);
    commit(db_transaction, written)
}

pub async fn export_storages(
    State(state): State<AppState>,
    headers: HeaderMap,
    axum_request_filter: AxumRequestFilter,
) -> Result<String, AppError> {
    info!("export_storages");

    // 1. Check the request parameters: the filter is parsed by the
    // `AxumRequestFilter` extractor, which refuses an invalid one.
    let request_filter = axum_request_filter.0;

    // Get the chimitheque_person_id.
    let chimitheque_person_id = get_chimitheque_person_id_from_headers(&headers)?;

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let db_connection = db_connection_pool.get().unwrap();

    // 2. Check the permissions: an export only requires to be logged in,
    // and only what the person can read is exported.

    // 3. Sanitize and validate: nothing to save, the request only reads.

    // 4. Export the storages.
    let mayerr_storages = chimitheque_db::storage::export_storages(
        &db_connection,
        request_filter,
        chimitheque_person_id,
    );

    match mayerr_storages {
        Ok(storages) => Ok(storages),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}

pub async fn archive_storage(
    State(state): State<AppState>,
    Path(id): Path<u64>,
) -> Result<(), AppError> {
    info!("archive_storage: {}", id);

    // 1. Check the request parameters: the storage id of the path, checked to
    // exist in 3.

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let mut db_connection = db_connection_pool.get().unwrap();

    // The checks and the write run in one transaction.
    let db_transaction = begin_write(&mut db_connection)?;

    // 2. Check the permissions: the authorize middleware checked the path
    // (`can_access_storage`).

    // 3. Validate: the storage exists.
    refuse_missing_references(
        &db_transaction,
        &[Reference::new("storage", "storage", Some(id))],
    )?;

    // A history row, an earlier version of a storage, can not be changed.
    refuse_if(
        chimitheque_db::storage::storage_is_history(&db_transaction, id),
        "a storage history row can not be changed",
    )?;

    // 4. Archive the storage.
    let written = chimitheque_db::storage::archive_storage(&db_transaction, id);
    commit(db_transaction, written)
}

pub async fn unarchive_storage(
    State(state): State<AppState>,
    Path(id): Path<u64>,
) -> Result<(), AppError> {
    info!("unarchive_storage: {}", id);

    // 1. Check the request parameters: the storage id of the path, checked to
    // exist in 3.

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let mut db_connection = db_connection_pool.get().unwrap();

    // The checks and the write run in one transaction.
    let db_transaction = begin_write(&mut db_connection)?;

    // 2. Check the permissions: the authorize middleware checked the path
    // (`can_access_storage`).

    // 3. Validate: the storage exists.
    refuse_missing_references(
        &db_transaction,
        &[Reference::new("storage", "storage", Some(id))],
    )?;

    // A history row, an earlier version of a storage, can not be changed.
    refuse_if(
        chimitheque_db::storage::storage_is_history(&db_transaction, id),
        "a storage history row can not be changed",
    )?;

    // 4. Unarchive the storage.
    let written = chimitheque_db::storage::unarchive_storage(&db_transaction, id);
    commit(db_transaction, written)
}
