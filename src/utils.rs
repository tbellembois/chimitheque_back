use std::collections::HashMap;

use chimitheque_db::reference::{Reference, find_missing_reference};
use chimitheque_types::{requestfilter::RequestFilter, unittype::UnitType};
use http::HeaderMap;
use rusqlite::{Connection, Transaction, TransactionBehavior};

use chimitheque_defines::CHIMITHEQUE_PERSON_ID_HEADER;

use crate::errors::AppError;

/// Returns the type of every unit, by unit id, as stored in the database.
///
/// Used to validate unit fields: a request may carry only the unit id, so the
/// unit type must not be read from the request.
pub(crate) fn get_unit_types(
    db_connection: &Connection,
) -> Result<HashMap<u64, UnitType>, AppError> {
    let (units, _) = chimitheque_db::unit::get_units(db_connection, RequestFilter::default())
        .map_err(|err| AppError::Database(err.to_string()))?;

    Ok(units
        .into_iter()
        .filter_map(|unit| unit.unit_id.map(|unit_id| (unit_id, unit.unit_type)))
        .collect())
}

/// Begins the transaction of a write request, before its checks: the checks
/// and the write then see the same data. `IMMEDIATE` takes the write lock at
/// once: `SQLite` has one writer, so no other write comes in between a check
/// and the write it allows. The transaction is rolled back when dropped, on a
/// refusal; see [`commit`].
pub(crate) fn begin_write(db_connection: &mut Connection) -> Result<Transaction<'_>, AppError> {
    db_connection
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|err| AppError::Database(err.to_string()))
}

/// Commits the transaction of [`begin_write`] when the write succeeded, and
/// returns its result; it is rolled back otherwise.
pub(crate) fn commit<T>(
    db_transaction: Transaction,
    written: Result<T, Box<dyn std::error::Error + Send + Sync>>,
) -> Result<T, AppError> {
    let value = written.map_err(|err| AppError::Database(err.to_string()))?;
    db_transaction
        .commit()
        .map_err(|err| AppError::Database(err.to_string()))?;
    Ok(value)
}

/// Returns the id of a saved item from the request path, `0` for a create
/// (`POST /items`): `None` for a create, the path id for an update.
///
/// Refuses a body id on a create, which would update that item without the
/// update rules, and a body id that is not the one of the path.
pub(crate) fn saved_item_id(path_id: u64, body_id: Option<u64>) -> Result<Option<u64>, AppError> {
    match (path_id, body_id) {
        (0, None) => Ok(None),
        (0, Some(_)) => Err(AppError::InputValidation(
            "an item to create can not have an id".to_string(),
        )),
        (path_id, Some(body_id)) if body_id != path_id => Err(AppError::InputValidation(format!(
            "the id of the body ({body_id}) is not the one of the path ({path_id})"
        ))),
        (path_id, _) => Ok(Some(path_id)),
    }
}

/// Refuses a request the database would reject: returns
/// `AppError::InputValidation(message)` when `check` is true, or
/// `AppError::Database` when the check itself failed.
pub(crate) fn refuse_if(
    check: Result<bool, Box<dyn std::error::Error + Send + Sync>>,
    message: &str,
) -> Result<(), AppError> {
    match check {
        Ok(true) => Err(AppError::InputValidation(message.to_string())),
        Ok(false) => Ok(()),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}

/// Refuses a request that refers to an id the database does not have: returns
/// `AppError::InputValidation` naming the first missing reference.
pub(crate) fn refuse_missing_references(
    db_connection: &Connection,
    references: &[Reference],
) -> Result<(), AppError> {
    match find_missing_reference(db_connection, references) {
        Ok(None) => Ok(()),
        Ok(Some(message)) => Err(AppError::InputValidation(message)),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}

pub(crate) fn get_chimitheque_person_id_from_headers(headers: &HeaderMap) -> Result<u64, AppError> {
    let Some(chimitheque_person_id_header) = headers.get(CHIMITHEQUE_PERSON_ID_HEADER) else {
        return Err(AppError::ChimithequePersonIdHeaderMissing);
    };

    let chimitheque_person_id_header_str = match chimitheque_person_id_header.to_str() {
        Ok(chimitheque_person_id_header_str) => chimitheque_person_id_header_str,
        Err(err) => return Err(AppError::ChimithequePersonIdHeaderInvalid(err.to_string())),
    };

    let chimitheque_person_id_u64: u64 = match chimitheque_person_id_header_str.parse() {
        Ok(chimitheque_person_id_u64) => chimitheque_person_id_u64,
        Err(err) => return Err(AppError::ChimithequePersonIdHeaderInvalid(err.to_string())),
    };

    Ok(chimitheque_person_id_u64)
}

#[cfg(test)]
#[path = "utils_tests.rs"]
mod tests;
