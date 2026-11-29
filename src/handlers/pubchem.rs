use axum::extract::Path;
use axum::{Json, extract::State};
use chimitheque_db::pubchemproduct::{ImportPubchemProductError, resolve_pick_lists};
use chimitheque_pubchem::pubchem::autocomplete;
use chimitheque_pubchem::pubchem::get_product_by_name;
use chimitheque_types::{person::Person, pubchemproduct::PubchemProduct};
use http::{HeaderMap, HeaderValue};
use serde::Deserialize;
use tracing::info;

use crate::{
    appstate::AppState,
    authorization::refuse_unless_can_write_product,
    errors::AppError,
    utils::{get_chimitheque_person_id_from_headers, get_unit_types, refuse_missing_references},
};

pub async fn pubchem_autocomplete(
    State(state): State<AppState>,
    Path(name): Path<String>,
) -> Result<impl axum::response::IntoResponse, AppError> {
    let rate_limiter = state.rate_limiter;

    match autocomplete(&rate_limiter, name.as_str()) {
        Ok((autocomplete, header)) => {
            let mut response = axum::http::Response::new(axum::body::Body::from(
                serde_json::to_string(&autocomplete).unwrap(),
            ));
            response.headers_mut().insert(
                "X-Throttling-Control",
                HeaderValue::from_str(header.as_str()).unwrap_or(HeaderValue::from_static(
                    "X-Throttling-Control header convertion error",
                )),
            );
            Ok(response)
        }
        Err(err) => Err(AppError::Pubchem(err.clone())),
    }
}

// not used
// pub async fn pubchem_getcompoundbyname(
//     State(state): State<AppState>,
//     Path(name): Path<String>,
// ) -> Result<Json<Record>, AppError> {
//     let rate_limiter = state.rate_limiter;

//     match get_compound_by_name(&rate_limiter, name.as_str()) {
//         Ok(record) => Ok(Json(record)),
//         Err(err) => Err(AppError::Pubchem(err.clone())),
//     }
// }

pub async fn pubchem_getproductbyname(
    State(state): State<AppState>,
    Path(name): Path<String>,
) -> Result<impl axum::response::IntoResponse, AppError> {
    let rate_limiter = state.rate_limiter;

    match get_product_by_name(&rate_limiter, name.as_str()) {
        Ok((maybe_pubchemproduct, header)) => {
            let mut response = axum::http::Response::new(axum::body::Body::from(
                serde_json::to_string(&maybe_pubchemproduct).unwrap(),
            ));
            response.headers_mut().insert(
                "X-Throttling-Control",
                HeaderValue::from_str(header.as_str()).unwrap_or(HeaderValue::from_static(
                    "X-Throttling-Control header convertion error",
                )),
            );
            Ok(response)
        }
        Err(err) => Err(AppError::Pubchem(err.clone())),
    }
}

#[derive(Deserialize)]
pub struct CreateUpdateProductPathParameters {
    #[serde(default)]
    id: u64,
}

pub async fn pubchem_create_update_product(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(path_params): Path<CreateUpdateProductPathParameters>,
    Json(pubchem_product): Json<PubchemProduct>,
) -> Result<Json<u64>, AppError> {
    info!("pubchem_create_update_product");

    // Get the chimitheque_person_id.
    let chimitheque_person_id = get_chimitheque_person_id_from_headers(&headers)?;

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let mut db_connection = db_connection_pool.get().unwrap();

    // Convert the PubChem product into a product and resolve its pick-list
    // fields (symbols, statements, signal word, unit) from the database.
    let mut product = pubchem_product
        .to_product()
        .map_err(|err| AppError::InputValidation(err.to_string()))?;
    if let Err(err) = resolve_pick_lists(&db_connection, &mut product) {
        return Err(if err.is::<ImportPubchemProductError>() {
            AppError::InputValidation(err.to_string())
        } else {
            AppError::Database(err.to_string())
        });
    }

    // Set product person.
    product.person = Person {
        person_id: Some(chimitheque_person_id),
        ..Default::default()
    };

    // update? The imported data replaces the product, which stays restricted:
    // the PubChem data does not say it.
    if path_params.id > 0 {
        product.product_id = Some(path_params.id);
        product.product_restricted =
            chimitheque_db::product::product_is_restricted(&db_connection, path_params.id)
                .map_err(|err| AppError::Database(err.to_string()))?;
    }

    // Then validate and save it like any other product.
    if let Err(err) = product.sanitize_and_validate() {
        return Err(AppError::InputValidation(err.to_string()));
    }
    let unit_types = get_unit_types(&db_connection)?;
    if let Err(err) = product.validate_unit_types(|unit_id| unit_types.get(&unit_id).copied()) {
        return Err(AppError::InputValidation(err.to_string()));
    }

    refuse_missing_references(
        &db_connection,
        &chimitheque_db::product::product_references(&product),
    )?;
    refuse_unless_can_write_product(&db_connection, chimitheque_person_id, &product)?;

    let mayerr_product_id =
        chimitheque_db::product::create_update_product(&mut db_connection, product);

    match mayerr_product_id {
        Ok(product_id) => Ok(Json(product_id)),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}
