use axum::{
    Json,
    extract::{Path, State},
    http::HeaderMap,
};
use chimitheque_db::reference::Reference;
use chimitheque_types::{person::Person, product::Product};
use serde::{Deserialize, Serialize};
use tracing::info;

use crate::{
    AppState,
    authorization::{product_is_deletable, refuse_unless_can_write_product},
    axumrequestfilter::AxumRequestFilter,
    errors::AppError,
    utils::{
        begin_write, commit, get_chimitheque_person_id_from_headers, get_unit_types,
        refuse_missing_references, saved_item_id,
    },
};

pub async fn get_products(
    State(state): State<AppState>,
    headers: HeaderMap,
    axum_request_filter: AxumRequestFilter,
) -> Result<Json<(Vec<Product>, usize)>, AppError> {
    info!("get_products");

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

    // 4. Get the products.
    let mayerr_products = chimitheque_db::product::get_products(
        &db_connection,
        request_filter.clone(),
        chimitheque_person_id,
    );

    match mayerr_products {
        Ok(products) => Ok(Json(products)),
        Err(err) => Err(AppError::Database(err.to_string())),
    }

    // if request_filter.id.is_none() {
    //     match mayerr_products {
    //         Ok(products) => Ok(Json(Box::new(GetProductsOldResponse {
    //             rows: products.0,
    //             total: products.1,
    //         }))),
    //         Err(err) => Err(AppError::Database(err.to_string())),
    //     }
    // } else {
    //     match mayerr_products {
    //         Ok(products) => Ok(Json(Box::new(products.0.first().unwrap().to_owned()))),
    //         Err(err) => Err(AppError::Database(err.to_string())),
    //     }
    // }
}

#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct GetProductsOldResponse {
    rows: Vec<Product>,
    total: usize,
}

pub async fn get_products_old(
    State(state): State<AppState>,
    headers: HeaderMap,
    axum_request_filter: AxumRequestFilter,
) -> Result<Json<GetProductsOldResponse>, AppError> {
    info!("get_products_old");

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

    // 4. Get the products.
    let mayerr_products = chimitheque_db::product::get_products(
        &db_connection,
        request_filter,
        chimitheque_person_id,
    );

    match mayerr_products {
        Ok(products) => Ok(Json(GetProductsOldResponse {
            rows: products.0,
            total: products.1,
        })),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}

#[derive(Deserialize)]
pub struct CreateUpdateProductPathParameters {
    #[serde(default)]
    id: u64,
}

pub async fn create_update_product(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(path_params): Path<CreateUpdateProductPathParameters>,
    Json(product): Json<Product>,
) -> Result<Json<u64>, AppError> {
    info!("create_update_product: {}", product);

    // 1. Check the request parameters.
    //
    // update? The id of the path, `None` for a create.
    let mut product = product.clone();
    product.product_id = saved_item_id(path_params.id, product.product_id)?;

    // Get the chimitheque_person_id.
    let chimitheque_person_id = get_chimitheque_person_id_from_headers(&headers)?;

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let mut db_connection = db_connection_pool.get().unwrap();

    // The checks and the write run in one transaction.
    let db_transaction = begin_write(&mut db_connection)?;

    // 2. Check the permissions: the authorize middleware checked the path
    // (`can_update_product` for an update), the body is checked here: a
    // restricted product is written by the people who can read it.
    refuse_unless_can_write_product(&db_transaction, chimitheque_person_id, &product)?;

    // 3. Sanitize and validate the product.
    if let Err(err) = product.sanitize_and_validate() {
        return Err(AppError::InputValidation(err.to_string()));
    }

    // Check the unit types against the database, not the request.
    let unit_types = get_unit_types(&db_transaction)?;
    if let Err(err) = product.validate_unit_types(|unit_id| unit_types.get(&unit_id).copied()) {
        return Err(AppError::InputValidation(err.to_string()));
    }

    // The items it links to exist.
    refuse_missing_references(
        &db_transaction,
        &chimitheque_db::product::product_references(&product),
    )?;

    // 4. Save the product, by the person of the request.
    product.person = Person {
        person_id: Some(chimitheque_person_id),
        ..Default::default()
    };

    let mayerr_product_id =
        chimitheque_db::product::create_update_product(&db_transaction, product);

    commit(db_transaction, mayerr_product_id).map(Json)
}

pub async fn delete_product(
    State(state): State<AppState>,
    Path(id): Path<u64>,
) -> Result<(), AppError> {
    info!("delete_product: {}", id);

    // 1. Check the request parameters: the product id of the path, checked to
    // exist in 3.

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let mut db_connection = db_connection_pool.get().unwrap();

    // The checks and the write run in one transaction.
    let db_transaction = begin_write(&mut db_connection)?;

    // 2. Check the permissions: the authorize middleware checked the path
    // (`can_delete_product`, which also refuses a product with storages).

    // 3. Validate: the product exists.
    refuse_missing_references(
        &db_transaction,
        &[Reference::new("product", "product", Some(id))],
    )?;

    // Checked again in the transaction: the authorize middleware checked it
    // before, outside.
    if !product_is_deletable(&db_transaction, id)? {
        return Err(AppError::InputValidation(
            "a product with storages can not be deleted".to_string(),
        ));
    }

    // 4. Delete the product.
    let written = chimitheque_db::product::delete_product(&db_transaction, id);
    commit(db_transaction, written)
}

pub async fn export_products(
    State(state): State<AppState>,
    headers: HeaderMap,
    axum_request_filter: AxumRequestFilter,
) -> Result<String, AppError> {
    info!("export_products");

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

    // 4. Export the products.
    let mayerr_products = chimitheque_db::product::export_products(
        &db_connection,
        request_filter,
        chimitheque_person_id,
    );

    match mayerr_products {
        Ok(products) => Ok(products),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}
