use axum::extract::{Path, State};
use chimitheque_db::{bookmark::toggle_product_bookmark, reference::Reference};
use http::HeaderMap;
use serde::Deserialize;

use crate::{
    appstate::AppState,
    errors::AppError,
    utils::{
        begin_write, commit, get_chimitheque_person_id_from_headers, refuse_missing_references,
    },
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

    // The checks and the write run in one transaction.
    let db_transaction = begin_write(&mut db_connection)?;

    // 2. Check the permissions: the authorize middleware checked the path
    // (`can_bookmark_product`).

    // 3. Validate: the product exists.
    refuse_missing_references(
        &db_transaction,
        &[Reference::new("product", "product", Some(path_params.id))],
    )?;

    // 4. Bookmark the product, or remove its bookmark.
    let written = toggle_product_bookmark(&db_transaction, chimitheque_person_id, path_params.id);
    commit(db_transaction, written)
}
