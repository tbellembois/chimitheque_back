use axum::extract::{Path, State};
use axum_extra::extract::Query;
use chimitheque_db::{borrowing::toggle_storage_borrowing, reference::Reference};
use chimitheque_types::{borrowing::Borrowing, person::Person};
use http::HeaderMap;
use serde::Deserialize;

use crate::{
    appstate::AppState,
    errors::AppError,
    utils::{get_chimitheque_person_id_from_headers, refuse_if, refuse_missing_references},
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
    // Get the chimitheque_person_id.
    let chimitheque_person_id = get_chimitheque_person_id_from_headers(&headers)?;

    // Sanitize the borrowing: the comment is trimmed, and an empty comment
    // is stored as NULL.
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

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let mut db_connection = db_connection_pool.get().unwrap();

    refuse_missing_references(
        &db_connection,
        &[
            Reference::new("storage", "storage", Some(path_params.id)),
            Reference::new("borrower", "person", Some(query_params.borrower_id)),
        ],
    )?;

    let db = |err: Box<dyn std::error::Error + Send + Sync>| AppError::Database(err.to_string());
    match chimitheque_db::borrowing::storage_borrowing(&db_connection, path_params.id)
        .map_err(db)?
    {
        // A borrowed storage is returned by its lender, with its borrower.
        Some((lender_id, borrower_id))
            if lender_id == chimitheque_person_id && borrower_id == query_params.borrower_id => {}
        Some(_) => {
            return Err(AppError::InputValidation(
                "the storage is already borrowed: its lender returns it, with its borrower"
                    .to_string(),
            ));
        }
        // A storage is lent as it is now, not an earlier version, nor once
        // archived, to a person of its entity.
        None => {
            refuse_if(
                chimitheque_db::storage::storage_is_history(&db_connection, path_params.id),
                "a storage history row can not be borrowed",
            )?;
            refuse_if(
                chimitheque_db::storage::storage_is_archived(&db_connection, path_params.id),
                "an archived storage can not be borrowed",
            )?;
            let entity_id =
                chimitheque_db::storage::storage_entity_id(&db_connection, path_params.id)
                    .map_err(db)?;
            if !chimitheque_db::permission::person_belongs_to_entity(
                &db_connection,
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
    }

    match toggle_storage_borrowing(
        &mut db_connection,
        chimitheque_person_id,
        path_params.id,
        query_params.borrower_id,
        borrowing.borrowing_comment,
    ) {
        Ok(()) => Ok(()),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}
