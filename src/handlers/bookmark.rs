use axum::extract::{Path, State};
use chimitheque_db::{bookmark::toggle_product_bookmark, reference::Reference};
use http::HeaderMap;
use serde::Deserialize;

use crate::{
    appstate::AppState,
    errors::AppError,
    utils::{get_chimitheque_person_id_from_headers, refuse_missing_references},
};

#[derive(Deserialize)]
pub struct ToogleBookmarkPathParameters {
    #[serde(default)]
    id: u64,
}

pub async fn toogle_bookmark(
    State(state): State<AppState>,
    Path(path_params): Path<ToogleBookmarkPathParameters>,
    headers: HeaderMap,
) -> Result<(), AppError> {
    // 1. Check the request parameters: the product id of the path, checked to
    // exist in 3.

    // Get the chimitheque_person_id.
    let chimitheque_person_id = get_chimitheque_person_id_from_headers(&headers)?;

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let mut db_connection = db_connection_pool.get().unwrap();

    // 2. Check the permissions: the authorize middleware checked the path
    // (`can_bookmark_product`).

    // 3. Validate: the product exists.
    refuse_missing_references(
        &db_connection,
        &[Reference::new("product", "product", Some(path_params.id))],
    )?;

    // 4. Bookmark the product, or remove its bookmark.
    match toggle_product_bookmark(&mut db_connection, chimitheque_person_id, path_params.id) {
        Ok(()) => Ok(()),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}
