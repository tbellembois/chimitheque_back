use super::*;

#[test]
fn test_check_store_location_entity() {
    // A new store location, with or without a parent of its entity.
    assert!(check_store_location_entity(None, Some(1), None).is_ok());
    assert!(check_store_location_entity(None, Some(1), Some(1)).is_ok());
    // An update keeping its entity, given or not.
    assert!(check_store_location_entity(Some(1), Some(1), Some(1)).is_ok());
    assert!(check_store_location_entity(Some(1), None, Some(1)).is_ok());

    // Moved to another entity.
    assert_eq!(
        check_store_location_entity(Some(1), Some(2), None),
        Err("a store location can not be moved to another entity".to_string())
    );
    // A parent of another entity: new, or updated with or without entity.
    for (stored, entity) in [(None, Some(1)), (Some(1), Some(1)), (Some(1), None)] {
        assert_eq!(
            check_store_location_entity(stored, entity, Some(2)),
            Err("the parent store location must be in the same entity".to_string()),
            "{stored:?} {entity:?}"
        );
    }
}
