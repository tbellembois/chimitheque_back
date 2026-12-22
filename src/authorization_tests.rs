#![allow(clippy::unwrap_used)]

use super::*;
use PermissionItem::{Products, RestrictedProducts, Storages};
use PermissionName::{Read, Write};
use chimitheque_types::entity::Entity;

fn permission(name: PermissionName, item: PermissionItem, entity: Option<u64>) -> Permission {
    Permission {
        permission_name: name,
        permission_item: item,
        permission_entity: entity,
        ..Default::default()
    }
}

fn entities(entity_ids: &[u64]) -> Vec<Entity> {
    entity_ids
        .iter()
        .map(|entity_id| Entity {
            entity_id: Some(*entity_id),
            ..Default::default()
        })
        .collect()
}

/// A saved person, member of the entities, with the permissions.
fn person(member_entity_ids: &[u64], permissions: Vec<Permission>) -> Person {
    Person {
        entities: Some(entities(member_entity_ids)),
        permissions: Some(permissions),
        ..Default::default()
    }
}

fn admin() -> Requester {
    Requester {
        is_admin: true,
        managed_entity_ids: vec![],
    }
}

// A manager of entity 1.
fn manager() -> Requester {
    Requester {
        is_admin: false,
        managed_entity_ids: vec![1],
    }
}

/// A stored person, member of the entities, with the permissions.
fn stored(member_entity_ids: &[u64], permissions: Vec<Permission>) -> StoredPerson {
    StoredPerson {
        permissions,
        member_entity_ids: member_entity_ids.to_vec(),
        ..Default::default()
    }
}

#[test]
fn test_only_entities_set_the_managers() {
    let stored = StoredPerson {
        managed_entity_ids: vec![1],
        member_entity_ids: vec![1],
        ..Default::default()
    };
    let with_managed = |managed: Option<&[u64]>| Person {
        managed_entities: managed.map(entities),
        ..person(&[1], vec![])
    };

    // Unchanged, or not sent.
    assert!(check_person_save(&manager(), &stored, &with_managed(Some(&[1]))).is_ok());
    assert!(check_person_save(&manager(), &stored, &with_managed(None)).is_ok());

    // Made or unmade a manager, even by an admin.
    for requester in [manager(), admin()] {
        assert!(check_person_save(&requester, &stored, &with_managed(Some(&[1, 2]))).is_err());
        assert!(check_person_save(&requester, &stored, &with_managed(Some(&[]))).is_err());
    }
    assert!(
        check_person_save(
            &admin(),
            &StoredPerson::default(),
            &with_managed(Some(&[2]))
        )
        .is_err()
    );
}

#[test]
fn test_admins_and_managers_have_no_permission() {
    let stored_manager = StoredPerson {
        managed_entity_ids: vec![2],
        member_entity_ids: vec![2],
        ..Default::default()
    };
    let stored_admin = StoredPerson {
        is_admin: true,
        ..Default::default()
    };

    // An admin has no entity: see test_admins_have_no_entity.
    for (stored, member_entity_ids) in [(stored_manager, &[2][..]), (stored_admin, &[][..])] {
        assert!(check_person_save(&admin(), &stored, &person(member_entity_ids, vec![])).is_ok());
        assert!(
            check_person_save(
                &admin(),
                &stored,
                &person(&[2], vec![permission(Write, Storages, Some(2))])
            )
            .is_err()
        );
        assert!(
            check_person_save(
                &admin(),
                &stored,
                &person(&[2], vec![permission(Read, RestrictedProducts, None)])
            )
            .is_err()
        );
    }
}

#[test]
fn test_admins_have_no_entity() {
    let stored_admin = StoredPerson {
        is_admin: true,
        ..Default::default()
    };

    assert!(check_person_save(&admin(), &stored_admin, &person(&[], vec![])).is_ok());
    assert!(check_person_save(&admin(), &stored_admin, &Person::default()).is_ok());
    assert!(check_person_save(&admin(), &stored_admin, &person(&[2], vec![])).is_err());
    // A regular person can be a member of an entity.
    assert!(check_person_save(&admin(), &stored(&[], vec![]), &person(&[2], vec![])).is_ok());
}

#[test]
fn test_managers_storages_of_other_entities() {
    // A manager of entity 2, member of entity 3.
    let stored = StoredPerson {
        managed_entity_ids: vec![2],
        member_entity_ids: vec![2, 3],
        ..Default::default()
    };

    // The storages of entity 3, they do not manage.
    for name in [Read, Write] {
        assert!(
            check_person_save(
                &admin(),
                &stored,
                &person(&[2, 3], vec![permission(name, Storages, Some(3))])
            )
            .is_ok()
        );
    }

    // Not with the products.
    assert!(
        check_person_save(
            &admin(),
            &stored,
            &person(
                &[2, 3],
                vec![
                    permission(Write, Storages, Some(3)),
                    permission(Write, Products, None)
                ]
            )
        )
        .is_err()
    );
}

#[test]
fn test_non_admin_storages_on_managed_entities_only() {
    let new_person = StoredPerson::default();
    let storages = |entity_id| permission(Write, Storages, Some(entity_id));

    // On the managed entity 1.
    assert!(check_person_save(&manager(), &new_person, &person(&[1], vec![storages(1)])).is_ok());

    // On another entity, even for a person of the managed entity.
    assert!(
        check_person_save(&manager(), &new_person, &person(&[1, 2], vec![storages(2)])).is_err()
    );

    // An admin can, on any entity.
    assert!(check_person_save(&admin(), &new_person, &person(&[1, 2], vec![storages(2)])).is_ok());
}

#[test]
fn test_non_admin_products_of_the_people_of_managed_entities_only() {
    let products = || {
        vec![
            permission(Write, Products, None),
            permission(Read, RestrictedProducts, None),
        ]
    };

    // A person of the managed entity 1, before or after the save.
    assert!(
        check_person_save(
            &manager(),
            &StoredPerson::default(),
            &person(&[1], products())
        )
        .is_ok()
    );
    assert!(
        check_person_save(
            &manager(),
            &stored(&[1, 2], products()),
            &person(&[2], vec![])
        )
        .is_ok()
    );
    assert!(
        check_person_save(
            &manager(),
            &stored(&[2], vec![]),
            &person(&[1, 2], products())
        )
        .is_ok()
    );

    // A person of another entity only.
    assert!(
        check_person_save(&manager(), &stored(&[2], vec![]), &person(&[2], products())).is_err()
    );
    assert!(
        check_person_save(&manager(), &stored(&[2], products()), &person(&[2], vec![])).is_err()
    );
    // Unchanged.
    assert!(
        check_person_save(
            &manager(),
            &stored(&[2], products()),
            &person(&[2], products())
        )
        .is_ok()
    );
}

#[test]
fn test_non_admin_keeps_the_storages_they_do_not_manage() {
    // A member of entities 1 and 2, writing the storages of entity 2, given
    // by an admin.
    let others = vec![permission(Write, Storages, Some(2))];
    let stored = stored(&[1, 2], others.clone());

    // Kept, with a change on the managed entity 1.
    let mut permissions = others.clone();
    permissions.push(permission(Read, Storages, Some(1)));
    assert!(check_person_save(&manager(), &stored, &person(&[1, 2], permissions)).is_ok());

    // Changed or removed.
    assert!(
        check_person_save(
            &manager(),
            &stored,
            &person(&[1, 2], vec![permission(Read, Storages, Some(2))])
        )
        .is_err()
    );
    assert!(check_person_save(&manager(), &stored, &person(&[1, 2], vec![])).is_err());
}

#[test]
fn test_non_admin_memberships_of_managed_entities_only() {
    // A member of entities 1 and 2.
    let stored = stored(&[1, 2], vec![]);

    // Added to or removed from the managed entity 1.
    assert!(check_person_save(&manager(), &stored, &person(&[2], vec![])).is_ok());
    assert!(check_person_save(&manager(), &StoredPerson::default(), &person(&[1], vec![])).is_ok());

    // Added to or removed from entity 3 or 2.
    assert!(check_person_save(&manager(), &stored, &person(&[1, 2, 3], vec![])).is_err());
    assert!(check_person_save(&manager(), &stored, &person(&[1], vec![])).is_err());
    assert!(check_person_save(&manager(), &stored, &Person::default()).is_err());

    // An admin can.
    assert!(check_person_save(&admin(), &stored, &person(&[3], vec![])).is_ok());
}

#[test]
fn test_check_permissions_in_entities() {
    let all = vec![
        permission(Write, Storages, Some(1)),
        permission(Read, Storages, Some(2)),
        permission(Write, Products, None),
        permission(Read, RestrictedProducts, None),
    ];
    let products = vec![
        permission(Write, Products, None),
        permission(Read, RestrictedProducts, None),
    ];
    let check = |member_entity_ids: &[u64], permissions: &[Permission]| {
        check_permissions_in_entities(&person(member_entity_ids, permissions.to_vec()))
    };

    // The storages of the entities the person is a member of, and the
    // products for a person with an entity.
    assert!(check(&[1, 2], &all).is_ok());
    assert!(check(&[3], &products).is_ok());
    assert!(check(&[], &[]).is_ok());

    // The storages of another entity, or any permission without entity.
    assert!(check(&[1], &all).is_err());
    assert!(check(&[], &products).is_err());
    let no_entity = Person {
        permissions: Some(products),
        ..Default::default()
    };
    assert!(check_permissions_in_entities(&no_entity).is_err());
}

#[test]
fn test_action_and_path_id() {
    assert_eq!(Action::from_method(&Method::GET), Some(Action::Read));
    assert_eq!(Action::from_method(&Method::POST), Some(Action::Create));
    assert_eq!(Action::from_method(&Method::PUT), Some(Action::Update));
    assert_eq!(Action::from_method(&Method::DELETE), Some(Action::Delete));
    assert_eq!(Action::from_method(&Method::PATCH), None);

    assert_eq!(PathId::parse(None), PathId::NoId);
    assert_eq!(PathId::parse(Some("")), PathId::NoId);
    assert_eq!(PathId::parse(Some("12")), PathId::Number(12));
    assert_eq!(PathId::parse(Some("ethanol")), PathId::Text);
    assert_eq!(PathId::parse(Some("-1")), PathId::Text);
}

/// People:
/// - 1 admin
/// - 2 manager of Chemistry (1), 3 member of Chemistry: writes its storages
/// - 4 manager of Biology (2), 5 member of Biology: reads its storages and
///   the restricted products
/// - 6 no entity
/// - 7 member of Chemistry and Biology: reads their storages
/// - 8 member of Chemistry: writes the products
/// - 9 member of Physics (3), with no permission
/// - 10 member of Chemistry: writes its storages, reads the restricted
///   products
///
/// Entities: 1 Chemistry, 2 Biology, 3 Physics, 4 Geology (a store
/// location, no member), 5 Astronomy (empty).
///
/// Store locations: 1 Room (Chemistry, can not store) > 2 Shelf
/// (Chemistry), 3 Freezer (Biology), 4 Cave (Geology), 5 Empty (Chemistry).
///
/// Products: 1 with storage 10 on the Shelf, 2 without storage, 3
/// restricted, without storage, 4 restricted, with storage 11 on the Shelf.
fn authorize_fixture() -> Connection {
    unsafe {
        std::env::set_var("SQLITE_EXTENSION_DIR", "src/extensions");
    };
    let mut db_connection = chimitheque_db::init::connect_test();
    chimitheque_db::init::create_tables(&mut db_connection).unwrap();
    db_connection
            .execute_batch(
                "INSERT OR IGNORE INTO person (person_id, person_email) VALUES
                   (1, 'admin@example.com'), (2, 'chemistry.manager@example.com'),
                   (3, 'chemistry.user@example.com'), (4, 'biology.manager@example.com'),
                   (5, 'biology.user@example.com'), (6, 'new.user@example.com'),
                   (7, 'all.reader@example.com'), (8, 'product.editor@example.com'),
                   (9, 'physics.user@example.com'), (10, 'chemistry.restricted@example.com');
                 INSERT OR IGNORE INTO admin (admin_person_id) VALUES (1);
                 INSERT INTO entity (entity_id, entity_name) VALUES
                   (1, 'Chemistry'), (2, 'Biology'), (3, 'Physics'), (4, 'Geology'), (5, 'Astronomy');
                 INSERT INTO personentities (personentities_person_id, personentities_entity_id)
                   VALUES (2, 1), (3, 1), (4, 2), (5, 2), (7, 1), (7, 2), (8, 1), (9, 3), (10, 1);
                 INSERT INTO entitypeople (entitypeople_entity_id, entitypeople_person_id)
                   VALUES (1, 2), (2, 4);
                 INSERT INTO permission (person, permission_name, permission_item, permission_entity) VALUES
                   (3, 'w', 'storages', 1),
                   (5, 'r', 'storages', 2), (5, 'r', 'rproducts', NULL),
                   (7, 'r', 'storages', 1), (7, 'r', 'storages', 2),
                   (8, 'w', 'products', NULL),
                   (10, 'w', 'storages', 1), (10, 'r', 'rproducts', NULL);
                 INSERT INTO store_location (store_location_id, store_location_name, entity, store_location, store_location_can_store)
                   VALUES (1, 'Room', 1, NULL, 0), (2, 'Shelf', 1, 1, 1), (3, 'Freezer', 2, NULL, 1),
                          (4, 'Cave', 4, NULL, 1), (5, 'Empty', 1, NULL, 1);
                 INSERT INTO name (name_id, name_label) VALUES (1, 'WATER'), (2, 'ETHANOL'), (3, 'ACETONE'), (4, 'ETHER');
                 INSERT INTO product (product_id, product_type, product_restricted, name, person)
                   VALUES (1, 'chem', 0, 1, 1), (2, 'chem', 0, 2, 1), (3, 'chem', 1, 3, 1), (4, 'chem', 1, 4, 1);
                 INSERT INTO storage (storage_id, storage_creation_date, storage_modification_date,
                                      storage_entry_date, storage_quantity, person, product, store_location)
                   VALUES (10, 1705276800, 1705276800, 1705276800, 1, 3, 1, 2),
                          (11, 1705276800, 1705276800, 1705276800, 1, 10, 4, 2);",
            )
            .unwrap();
    db_connection
}

#[test]
fn test_body_checks() {
    let db = authorize_fixture();

    // Writing the storages of the entity of the store location.
    assert!(refuse_unless_can_write_storages_in(&db, 3, 2).is_ok());
    assert!(refuse_unless_can_write_storages_in(&db, 4, 3).is_ok());
    assert!(refuse_unless_can_write_storages_in(&db, 1, 3).is_ok());
    for (person_id, store_location_id) in [(3, 3), (5, 3), (7, 2), (2, 3), (3, 99)] {
        assert!(
            matches!(
                refuse_unless_can_write_storages_in(&db, person_id, store_location_id),
                Err(AppError::InputValidation(_))
            ),
            "{person_id} {store_location_id}"
        );
    }

    // Managing the entity.
    assert!(refuse_unless_manages_entity(&db, 2, 1).is_ok());
    assert!(refuse_unless_manages_entity(&db, 1, 2).is_ok());
    assert!(refuse_unless_manages_entity(&db, 2, 2).is_err());
    assert!(refuse_unless_manages_entity(&db, 3, 1).is_err());

    // Restricted products: by the people who can read them.
    let product = |product_id: Option<u64>, restricted| Product {
        product_id,
        product_restricted: restricted,
        ..Default::default()
    };
    assert!(refuse_unless_can_write_product(&db, 8, &product(None, false)).is_ok());
    assert!(refuse_unless_can_write_product(&db, 8, &product(Some(2), false)).is_ok());
    assert!(refuse_unless_can_write_product(&db, 8, &product(None, true)).is_err());
    assert!(refuse_unless_can_write_product(&db, 8, &product(Some(3), false)).is_err());
    for person_id in [1, 2, 5] {
        assert!(
            refuse_unless_can_write_product(&db, person_id, &product(Some(3), true)).is_ok(),
            "{person_id}"
        );
    }

    // Storing a restricted product (4): by the people who can read it.
    for (person_id, product_id, allowed) in [
        (3, 4, false),
        (7, 4, false),
        (10, 4, true),
        (2, 4, true),
        (1, 4, true),
        (3, 1, true),
    ] {
        assert_eq!(
            refuse_unless_can_store_product(&db, person_id, product_id).is_ok(),
            allowed,
            "{person_id} {product_id}"
        );
    }

    // A store location that can store: the Shelf (2), not the Room (1).
    assert!(refuse_unless_store_location_can_store(&db, 2).is_ok());
    for store_location_id in [1, 99] {
        assert!(
            matches!(
                refuse_unless_store_location_can_store(&db, store_location_id),
                Err(AppError::InputValidation(_))
            ),
            "{store_location_id}"
        );
    }
}

#[test]
fn test_authorize() {
    use Action::{Create, Delete, Update};
    use PathId::{NoId, Number, Text};

    let db_connection = authorize_fixture();
    let allowed = |person_id: u64, item: &str, action: Action, id: PathId| {
        let ctx = Ctx {
            db: &db_connection,
            person_id,
        };
        authorize(&ctx, item.parse().unwrap(), action, id).unwrap()
    };
    let read = Action::Read;

    // (person, item, action, id, allowed)
    let cases = [
        // Products: read by the people with an entity, written by the
        // managers and product.editor.
        (6, "products", read, NoId, false),
        (9, "products", read, NoId, true),
        (3, "products", read, Number(1), true),
        (3, "products", read, Text, true),
        (3, "products", Create, NoId, false),
        (3, "products", Update, Number(2), false),
        (8, "products", Create, NoId, true),
        (8, "products", Create, Number(1), true),
        // A create with an id updates the product, e.g. an import of a
        // PubChem product: a restricted one by the people who read it.
        (8, "products", Create, Number(3), false),
        (2, "products", Create, Number(3), true),
        (8, "products", Update, Number(2), true),
        (8, "products", Delete, Number(2), true),
        (2, "products", Update, Number(2), true),
        (1, "products", Update, Number(2), true),
        (8, "products", Update, NoId, false),
        // A product with storages can not be deleted.
        (8, "products", Delete, Number(1), false),
        (1, "products", Delete, Number(1), false),
        // A restricted product, by the people who can read it.
        (8, "products", Update, Number(3), false),
        (8, "products", Delete, Number(3), false),
        (2, "products", Update, Number(3), true),
        (1, "products", Delete, Number(3), true),
        // Storages: on the entity of their store location, given by a
        // role or a permission.
        (3, "storages", read, NoId, true),
        (3, "storages", Create, NoId, true),
        (3, "storages", read, Number(10), true),
        (3, "storages", Update, Number(10), true),
        (3, "storages", Delete, Number(10), true),
        (5, "storages", read, NoId, true),
        (5, "storages", read, Number(10), false),
        (5, "storages", Update, Number(10), false),
        (7, "storages", read, Number(10), true),
        (7, "storages", Update, Number(10), false),
        (6, "storages", read, NoId, false),
        (9, "storages", read, NoId, false),
        (8, "storages", Create, NoId, false),
        (2, "storages", Delete, Number(10), true),
        // A manager has no access to the storages of another entity.
        (4, "storages", read, Number(10), false),
        (4, "storages", Delete, Number(10), false),
        // An unknown storage: the admin only.
        (3, "storages", read, Number(999), false),
        (7, "storages", read, Number(999), false),
        (1, "storages", read, Number(999), true),
        // A storage of a restricted product (11): also reading the
        // restricted products, for any action, borrowing included.
        (3, "storages", read, Number(11), false),
        (3, "storages", Update, Number(11), false),
        (3, "storages", Delete, Number(11), false),
        (3, "borrows", Update, Number(11), false),
        (7, "storages", read, Number(11), false),
        (10, "storages", read, Number(11), true),
        (10, "storages", Update, Number(11), true),
        (10, "storages", Delete, Number(11), true),
        (10, "borrows", Update, Number(11), true),
        (2, "storages", Delete, Number(11), true),
        (4, "storages", read, Number(11), false),
        // An id is required, and must be a number.
        (1, "storages", Update, NoId, false),
        (1, "storages", read, Text, false),
        // Reading the storages allows toggling a borrowing, with PUT.
        (3, "borrows", Update, Number(10), true),
        (7, "borrows", Update, Number(10), true),
        (5, "borrows", Update, Number(10), false),
        (3, "borrows", Update, NoId, false),
        (3, "borrows", read, Number(10), false),
        // Store locations: read with the storages of their entity, written
        // by its managers.
        (3, "store_locations", read, NoId, true),
        (3, "store_locations", read, Number(1), true),
        (3, "store_locations", read, Number(3), false),
        (3, "store_locations", Create, NoId, false),
        (3, "store_locations", Update, Number(1), false),
        (9, "store_locations", read, NoId, false),
        (6, "store_locations", read, NoId, false),
        (2, "store_locations", Create, NoId, true),
        (2, "store_locations", read, Number(1), true),
        (2, "store_locations", Update, Number(1), true),
        (2, "store_locations", read, Number(3), false),
        (2, "store_locations", Update, Number(3), false),
        (2, "store_locations", Delete, Number(5), true),
        (2, "store_locations", Delete, Number(3), false),
        (2, "store_locations", Update, Number(999), false),
        (1, "store_locations", Update, Number(999), true),
        // A store location with children or storages can not be deleted.
        (2, "store_locations", Delete, Number(1), false),
        (2, "store_locations", Delete, Number(2), false),
        (1, "store_locations", Delete, Number(2), false),
        // People: read by the people of their entities; a person with no
        // entity by the admins and the managers.
        (2, "people", read, NoId, true),
        (2, "people", Create, NoId, true),
        (2, "people", read, Number(3), true),
        (2, "people", read, Number(5), false),
        (2, "people", read, Number(6), true),
        (2, "people", read, Number(7), true),
        (3, "people", read, NoId, true),
        (3, "people", read, Number(2), true),
        (3, "people", read, Number(6), false),
        (3, "people", Create, NoId, false),
        (3, "people", Update, Number(8), false),
        (9, "people", read, NoId, true),
        (9, "people", read, Number(3), false),
        (6, "people", read, NoId, false),
        // An unknown person.
        (2, "people", read, Number(999), false),
        (1, "people", read, Number(999), false),
        (1, "people", Update, Number(999), false),
        // Updated by an admin, or a manager of one of their entities; not
        // yourself, nor an admin; a manager by an admin only.
        (2, "people", Update, Number(3), true),
        (2, "people", Update, Number(6), true),
        (2, "people", Update, Number(7), true),
        (4, "people", Update, Number(7), true),
        (2, "people", Update, Number(5), false),
        (2, "people", Update, Number(2), false),
        (2, "people", Update, Number(4), false),
        (2, "people", Update, Number(1), false),
        (1, "people", Update, Number(4), true),
        (1, "people", Update, Number(1), false),
        // Deleted by an admin, not yourself, a manager or an admin.
        (1, "people", Delete, Number(3), true),
        (1, "people", Delete, Number(4), false),
        (1, "people", Delete, Number(1), false),
        (2, "people", Delete, Number(3), false),
        // Entities: read by their people, written by an admin.
        (1, "entities", Create, NoId, true),
        (1, "entities", Update, Number(1), true),
        (2, "entities", Create, NoId, false),
        (2, "entities", Update, Number(1), false),
        (2, "entities", read, NoId, true),
        (2, "entities", read, Number(1), true),
        (2, "entities", read, Number(2), false),
        (7, "entities", read, Number(2), true),
        (9, "entities", read, Number(3), true),
        (9, "entities", read, Number(1), false),
        (1, "entities", read, Number(2), true),
        (6, "entities", read, NoId, false),
        (1, "entities", Delete, Number(5), true),
        (2, "entities", Delete, Number(5), false),
        // An entity with members or store locations can not be deleted.
        (1, "entities", Delete, Number(1), false),
        (1, "entities", Delete, Number(3), false),
        (1, "entities", Delete, Number(4), false),
        // Reading the products allows bookmarks; of a restricted
        // product, reading the restricted products too.
        // Toggled with PUT; without id, the frontend asks whether the
        // person can bookmark.
        (9, "bookmarks", Update, Number(1), true),
        (6, "bookmarks", Update, Number(1), false),
        (9, "bookmarks", Update, Number(3), false),
        (10, "bookmarks", Update, Number(3), true),
        (2, "bookmarks", Update, Number(3), true),
        (9, "bookmarks", Update, NoId, true),
        (6, "bookmarks", Update, NoId, false),
        (9, "bookmarks", read, Number(1), false),
        // Reading storages allows the stocks.
        (5, "stocks", read, Number(1), true),
        (7, "stocks", read, Number(1), true),
        (2, "stocks", read, Number(1), true),
        (9, "stocks", read, Number(1), false),
        (6, "stocks", read, Number(1), false),
        // Not listed: refused.
        (1, "bookmarks", Create, NoId, false),
        (1, "stocks", Delete, Number(1), true),
        (1, "people", Create, Number(1), true),
        (1, "entities", Delete, NoId, false),
        (1, "people", read, Text, false),
    ];

    for (person_id, item, action, id, expected) in cases {
        assert_eq!(
            allowed(person_id, item, action, id),
            expected,
            "{person_id} {item} {action:?} {id:?}"
        );
    }

    // The admin can do everything else.
    for (item, action, id) in [
        ("products", Create, NoId),
        ("storages", Delete, Number(10)),
        ("store_locations", Delete, Number(5)),
        ("people", read, Number(6)),
    ] {
        assert!(allowed(1, item, action, id), "{item} {action:?} {id:?}");
    }
}
