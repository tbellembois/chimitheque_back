#![allow(clippy::unwrap_used)]

use super::*;

#[test]
fn test_get_unit_types_from_base_data() {
    let mut db_connection = chimitheque_db::init::connect_test();
    chimitheque_db::init::create_tables(&mut db_connection).unwrap();
    chimitheque_db::init::populate_db_with_base_data(&mut db_connection).unwrap();

    let unit_types = get_unit_types(&db_connection).unwrap();

    // All base units, by id: L, °C, mg/L, g/mol and item.
    assert_eq!(unit_types.len(), 24);
    assert_eq!(unit_types.get(&1), Some(&UnitType::Quantity));
    assert_eq!(unit_types.get(&14), Some(&UnitType::Temperature));
    assert_eq!(unit_types.get(&21), Some(&UnitType::Concentration));
    assert_eq!(unit_types.get(&24), Some(&UnitType::MolecularWeight));
    assert_eq!(unit_types.get(&25), Some(&UnitType::Quantity));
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

#[test]
fn test_begin_write_and_commit() {
    // A file database: an in-memory one is not shared between connections.
    let path = std::env::temp_dir().join(format!(
        "chimitheque_begin_write_{}.sqlite",
        std::process::id()
    ));
    let _ = std::fs::remove_file(&path);
    let mut first = Connection::open(&path).unwrap();
    let mut second = Connection::open(&path).unwrap();
    second.busy_timeout(std::time::Duration::ZERO).unwrap();
    first.execute("CREATE TABLE t (v INTEGER)", []).unwrap();
    let count = |db_connection: &Connection| -> i64 {
        db_connection
            .query_row("SELECT COUNT(*) FROM t", [], |row| row.get(0))
            .unwrap()
    };

    // The write lock is taken at once, before the checks: no other write
    // comes in between.
    let db_transaction = begin_write(&mut first).unwrap();
    assert!(matches!(
        begin_write(&mut second),
        Err(AppError::Database(_))
    ));

    // A failed write is rolled back, a successful one committed.
    db_transaction
        .execute("INSERT INTO t VALUES (1)", [])
        .unwrap();
    assert!(commit::<()>(db_transaction, Err("refused".into())).is_err());
    assert_eq!(count(&first), 0);

    let db_transaction = begin_write(&mut first).unwrap();
    let written = db_transaction
        .execute("INSERT INTO t VALUES (1)", [])
        .map_err(Into::into);
    assert_eq!(commit(db_transaction, written).unwrap(), 1);
    assert_eq!(count(&second), 1);

    drop((first, second));
    let _ = std::fs::remove_file(&path);
}
