use axum::extract::{Path, State};
use axum_extra::extract::Query;
use chimitheque_db::{borrowing::toggle_storage_borrowing, reference::Reference};
use chimitheque_types::{borrowing::Borrowing, person::Person};
use http::HeaderMap;
use serde::Deserialize;

use crate::{
    appstate::AppState,
    errors::AppError,
    utils::{
        begin_write, commit, get_chimitheque_person_id_from_headers, refuse_if,
        refuse_missing_references,
    },
};

#[derive(Deserialize)]
pub struct ToogleBorrowingQueryParameters {
    #[serde(default)]
    borrower_id: u64,
    #[serde(default)]
    borrowing_comment: String,
}

#[derive(Deserialize)]
pub struct ToogleBorrowingPathParameters {
    #[serde(default)]
    id: u64,
}

pub async fn toogle_borrowing(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query_params): Query<ToogleBorrowingQueryParameters>,
    Path(path_params): Path<ToogleBorrowingPathParameters>,
) -> Result<(), AppError> {
    // 1. Check the request parameters: the storage id of the path, the
    // borrower id and the comment of the query; the ids are checked to exist
    // in 3.

    // Get the chimitheque_person_id.
    let chimitheque_person_id = get_chimitheque_person_id_from_headers(&headers)?;

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let mut db_connection = db_connection_pool.get().unwrap();

    // The checks and the write run in one transaction.
    let db_transaction = begin_write(&mut db_connection)?;

    let db = |err: Box<dyn std::error::Error + Send + Sync>| AppError::Database(err.to_string());

    // 2. Check the permissions: the authorize middleware checked the path
    // (`can_access_storage`): the person reads the storage. A borrowed storage
    // is returned by its lender, with its borrower.
    let stored_borrowing =
        chimitheque_db::borrowing::storage_borrowing(&db_transaction, path_params.id)
            .map_err(db)?;
    if let Some((lender_id, borrower_id)) = stored_borrowing
        && (lender_id != chimitheque_person_id || borrower_id != query_params.borrower_id)
    {
        return Err(AppError::InputValidation(
            "the storage is already borrowed: its lender returns it, with its borrower".to_string(),
        ));
    }

    // 3. Sanitize and validate the borrowing: the comment is trimmed, and an
    // empty comment is stored as NULL.
    let mut borrowing = Borrowing {
        borrowing_comment: Some(query_params.borrowing_comment),
        person: chimitheque_person_id,
        storage: path_params.id,
        borrower: Person {
            person_id: Some(query_params.borrower_id),
            ..Default::default()
        },
        ..Default::default()
    };
    if let Err(err) = borrowing.sanitize_and_validate() {
        return Err(AppError::InputValidation(err.to_string()));
    }

    // The storage and the borrower exist.
    refuse_missing_references(
        &db_transaction,
        &[
            Reference::new("storage", "storage", Some(path_params.id)),
            Reference::new("borrower", "person", Some(query_params.borrower_id)),
        ],
    )?;

    // A storage is lent as it is now, not an earlier version, nor once
    // archived, to a person of its entity.
    if stored_borrowing.is_none() {
        refuse_if(
            chimitheque_db::storage::storage_is_history(&db_transaction, path_params.id),
            "a storage history row can not be borrowed",
        )?;
        refuse_if(
            chimitheque_db::storage::storage_is_archived(&db_transaction, path_params.id),
            "an archived storage can not be borrowed",
        )?;
        let entity_id = chimitheque_db::storage::storage_entity_id(&db_transaction, path_params.id)
            .map_err(db)?;
        if !chimitheque_db::permission::person_belongs_to_entity(
            &db_transaction,
            query_params.borrower_id,
            entity_id,
        )
        .map_err(db)?
        {
            return Err(AppError::InputValidation(
                "the borrower is not a person of the entity of the storage".to_string(),
            ));
        }
    }

    // 4. Lend the storage, or return it.
    let written = toggle_storage_borrowing(
        &db_transaction,
        chimitheque_person_id,
        path_params.id,
        query_params.borrower_id,
        borrowing.borrowing_comment,
    );
    commit(db_transaction, written)
}
