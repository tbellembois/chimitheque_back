use std::collections::HashMap;

use chimitheque_db::reference::{Reference, find_missing_reference};
use chimitheque_types::{requestfilter::RequestFilter, unittype::UnitType};
use http::HeaderMap;
use rusqlite::Connection;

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
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn test_get_unit_types_from_base_data() {
        unsafe {
            std::env::set_var("SQLITE_EXTENSION_DIR", "src/extensions");
        };
        let mut db_connection = chimitheque_db::init::connect_test();
        chimitheque_db::init::create_tables(&mut db_connection).unwrap();
        chimitheque_db::init::populate_db_with_base_data(&mut db_connection).unwrap();

        let unit_types = get_unit_types(&db_connection).unwrap();

        // All base units, by id: L, °C, mg/L and g/mol.
        assert_eq!(unit_types.len(), 23);
        assert_eq!(unit_types.get(&1), Some(&UnitType::Quantity));
        assert_eq!(unit_types.get(&14), Some(&UnitType::Temperature));
        assert_eq!(unit_types.get(&21), Some(&UnitType::Concentration));
        assert_eq!(unit_types.get(&24), Some(&UnitType::MolecularWeight));
    }

    #[test]
    fn test_saved_item_id() {
        // A create, and an update with or without the id in the body.
        assert_eq!(saved_item_id(0, None).unwrap(), None);
        assert_eq!(saved_item_id(5, None).unwrap(), Some(5));
        assert_eq!(saved_item_id(5, Some(5)).unwrap(), Some(5));

        // A create with an id, or an update of another item.
        for (path_id, body_id) in [(0, Some(5)), (5, Some(6))] {
            assert!(
                matches!(
                    saved_item_id(path_id, body_id),
                    Err(AppError::InputValidation(_))
                ),
                "{path_id} {body_id:?}"
            );
        }
    }

    #[test]
    fn test_refuse_if() {
        assert!(refuse_if(Ok(false), "refused").is_ok());
        assert!(matches!(
            refuse_if(Ok(true), "refused"),
            Err(AppError::InputValidation(message)) if message == "refused"
        ));
        assert!(matches!(
            refuse_if(Err("no such table".into()), "refused"),
            Err(AppError::Database(_))
        ));
    }

    #[test]
    fn test_refuse_missing_references() {
        unsafe {
            std::env::set_var("SQLITE_EXTENSION_DIR", "src/extensions");
        };
        let mut db_connection = chimitheque_db::init::connect_test();
        chimitheque_db::init::create_tables(&mut db_connection).unwrap();
        chimitheque_db::init::populate_db_with_base_data(&mut db_connection).unwrap();

        // Unit 1 is a base unit, unit 999 does not exist.
        assert!(
            refuse_missing_references(&db_connection, &[Reference::new("unit", "unit", Some(1))])
                .is_ok()
        );
        assert!(matches!(
            refuse_missing_references(&db_connection, &[Reference::new("unit", "unit", Some(999))]),
            Err(AppError::InputValidation(message)) if message == "unknown unit id 999"
        ));
    }
}
