//! The store location handlers, tested through the routes as the profiles of
//! the fixture: see `TESTS.md`.

mod common;

use axum::Router;
use chimitheque_back::appstate::AppState;
use chimitheque_db::test_utils::profiles::*;
use chimitheque_types::{entity::Entity, storelocation::StoreLocation};
use common::{
    MEMBER, PROFILES, RPRODUCTS_READER, check, check_all, count, execute_batch, ids, listing,
    test_app,
};
use rusqlite::OptionalExtension;
use serde_json::{Value, json};

// See the fixture description in chimitheque_db.

// The entities: Physics has no store location.
const CHEMISTRY: u64 = 1;
const BIOLOGY: u64 = 2;
const PHYSICS: u64 = 3;

// The store locations:
//   Chemistry  1 Room 101 (can not store) > 2 Cabinet [CA] > 3 Shelf
//                                         > 4 Fridge
//   Biology    5 Room 201 (can not store) > 6 Cabinet [CB]
//                                         > 7 Freezer (empty)
const ROOM_101: u64 = 1;
const CABINET_CA: u64 = 2;
const SHELF: u64 = 3;
const FRIDGE: u64 = 4;
const ROOM_201: u64 = 5;
const CABINET_CB: u64 = 6;
const FREEZER: u64 = 7;

const CHEMISTRY_LOCATIONS: &[u64] = &[1, 2, 3, 4];
const BIOLOGY_LOCATIONS: &[u64] = &[5, 6, 7];
const ALL_LOCATIONS: &[u64] = &[1, 2, 3, 4, 5, 6, 7];

/// A store location of the entity, under the parent if any.
fn store_location(name: &str, entity_id: Option<u64>, parent_id: Option<u64>) -> Value {
    let store_location = StoreLocation {
        store_location_name: name.to_string(),
        entity: entity_id.map(|entity_id| Entity {
            entity_id: Some(entity_id),
            ..Default::default()
        }),
        store_location: parent_id.map(|parent_id| {
            Box::new(StoreLocation {
                store_location_id: Some(parent_id),
                ..Default::default()
            })
        }),
        ..Default::default()
    };
    serde_json::to_value(store_location).unwrap()
}

/// The sorted ids and the total of the store locations listing.
async fn store_locations(app: &Router, person_id: u64, request: &str) -> (Vec<u64>, u64) {
    listing(app, person_id, request, "store_location_id").await
}

/// Checks the store locations listing has these store locations, and no more.
async fn assert_store_locations(app: &Router, person_id: u64, request: &str, expected: &[u64]) {
    assert_eq!(
        store_locations(app, person_id, request).await,
        (expected.to_vec(), expected.len() as u64),
        "{person_id} {request}"
    );
}

/// A store location row of the database.
#[derive(Debug)]
struct Stored {
    name: String,
    can_store: bool,
    color: Option<String>,
    full_path: Option<String>,
    entity: u64,
    parent: Option<u64>,
}

fn stored(state: &AppState, store_location_id: u64) -> Option<Stored> {
    state
        .db_connection_pool
        .get()
        .unwrap()
        .query_row(
            "SELECT store_location_name, store_location_can_store, store_location_color,
               store_location_full_path, entity, store_location
             FROM store_location WHERE store_location_id = ?1",
            [store_location_id],
            |row| {
                Ok(Stored {
                    name: row.get(0)?,
                    can_store: row.get(1)?,
                    color: row.get(2)?,
                    full_path: row.get(3)?,
                    entity: row.get(4)?,
                    parent: row.get(5)?,
                })
            },
        )
        .optional()
        .unwrap()
}

fn all_store_locations(state: &AppState) -> i64 {
    count(state, "SELECT COUNT(*) FROM store_location")
}

#[tokio::test]
async fn test_store_locations_per_profile() {
    let (app, _) = test_app("test_store_locations_per_profile");

    // The store locations of the entities whose storages the person reads,
    // in all of them or in one with the entity filter, which does not give
    // more.
    let cases: &[(u64, &str, &[u64])] = &[
        (ADMIN, "GET /store_locations", ALL_LOCATIONS),
        (ADMIN, "GET /store_locations?entity=1", CHEMISTRY_LOCATIONS),
        (ADMIN, "GET /store_locations?entity=2", BIOLOGY_LOCATIONS),
        (
            CHEMISTRY_MANAGER,
            "GET /store_locations",
            CHEMISTRY_LOCATIONS,
        ),
        (CHEMISTRY_MANAGER, "GET /store_locations?entity=2", &[]),
        (CHEMISTRY_USER, "GET /store_locations", CHEMISTRY_LOCATIONS),
        (CHEMISTRY_USER, "GET /store_locations?entity=2", &[]),
        (BIOLOGY_MANAGER, "GET /store_locations", BIOLOGY_LOCATIONS),
        (BIOLOGY_MANAGER, "GET /store_locations?entity=1", &[]),
        (BIOLOGY_USER, "GET /store_locations", BIOLOGY_LOCATIONS),
        (BIOLOGY_USER, "GET /store_locations?entity=1", &[]),
        (
            CHEMISTRY_BIOLOGY_READER,
            "GET /store_locations",
            ALL_LOCATIONS,
        ),
        (
            CHEMISTRY_BIOLOGY_READER,
            "GET /store_locations?entity=1",
            CHEMISTRY_LOCATIONS,
        ),
        (
            CHEMISTRY_BIOLOGY_READER,
            "GET /store_locations?entity=2",
            BIOLOGY_LOCATIONS,
        ),
        // A manager of Physics, which has no store location, member of
        // Biology: allowed, but not the Biology store locations.
        (PHYSICS_MANAGER, "GET /store_locations", &[]),
        (PHYSICS_MANAGER, "GET /store_locations?entity=2", &[]),
    ];
    for (person_id, request, expected) in cases {
        assert_store_locations(&app, *person_id, request, expected).await;
    }

    // No storages permission: refused.
    for person_id in [PRODUCT_EDITOR, MEMBER, RPRODUCTS_READER, NEW_USER] {
        check_all(&app, &[(person_id, "GET /store_locations", 403)]).await;
    }
}

#[tokio::test]
async fn test_get_store_location() {
    let (app, _) = test_app("test_get_store_location");

    // Cabinet [CB], of Biology: only it, for the people who read the storages
    // of Biology.
    for person_id in PROFILES {
        if [
            ADMIN,
            BIOLOGY_MANAGER,
            BIOLOGY_USER,
            CHEMISTRY_BIOLOGY_READER,
        ]
        .contains(&person_id)
        {
            assert_store_locations(&app, person_id, "GET /store_locations/6", &[CABINET_CB]).await;
        } else {
            check_all(&app, &[(person_id, "GET /store_locations/6", 403)]).await;
        }
    }

    // Its content: Cabinet [CA] holds the storage 5 (the history rows do not
    // count) and the Shelf.
    let body = check(&app, ADMIN, "GET /store_locations/2", None, 200).await;
    let cabinet = &body[0][0];
    assert_eq!(cabinet["store_location_name"], json!("Cabinet [CA]"));
    assert_eq!(
        cabinet["store_location_full_path"],
        json!("Room 101/Cabinet [CA]")
    );
    assert_eq!(cabinet["store_location_nb_storages"], json!(1));
    assert_eq!(cabinet["store_location_nb_children"], json!(1));
    assert_eq!(cabinet["entity"]["entity_id"], json!(CHEMISTRY));
    assert_eq!(
        cabinet["store_location"]["store_location_id"],
        json!(ROOM_101)
    );

    // An unknown store location: the admin only, with no result.
    assert_store_locations(&app, ADMIN, "GET /store_locations/999", &[]).await;
    check_all(&app, &[(CHEMISTRY_USER, "GET /store_locations/999", 403)]).await;
}

#[tokio::test]
async fn test_get_store_locations_parameters() {
    let (app, _) = test_app("test_get_store_locations_parameters");

    // (person, request, ids, total)
    let cases: &[(u64, &str, &[u64], u64)] = &[
        // A page, sorted by name: Cabinet [CA], Cabinet [CB], Freezer,
        // Fridge, Room 101, Room 201, Shelf. The total is the number of all
        // the store locations the person reads.
        (ADMIN, "GET /store_locations?limit=2", &[2, 6], 7),
        (ADMIN, "GET /store_locations?limit=2&offset=2", &[4, 7], 7),
        (ADMIN, "GET /store_locations?limit=2&offset=4", &[1, 5], 7),
        (ADMIN, "GET /store_locations?limit=2&offset=6", &[3], 7),
        (ADMIN, "GET /store_locations?limit=2&offset=8", &[], 7),
        (
            CHEMISTRY_USER,
            "GET /store_locations?limit=2&offset=2",
            &[1, 3],
            4,
        ),
        (
            ADMIN,
            "GET /store_locations?entity=2&limit=1&offset=1",
            &[7],
            3,
        ),
        // The filters, within what the person reads: the name or the entity
        // name, the children of a store location, the ones that can store.
        (ADMIN, "GET /store_locations?search=Cabinet", &[2, 6], 2),
        (ADMIN, "GET /store_locations?search=Biology", &[5, 6, 7], 3),
        (
            CHEMISTRY_USER,
            "GET /store_locations?search=Cabinet",
            &[2],
            1,
        ),
        (ADMIN, "GET /store_locations?store_location=1", &[2, 4], 2),
        (
            ADMIN,
            "GET /store_locations?store_location_can_store=true",
            &[2, 3, 4, 6, 7],
            5,
        ),
        (
            BIOLOGY_USER,
            "GET /store_locations?store_location_can_store=true",
            &[6, 7],
            2,
        ),
    ];
    for (person_id, request, expected, total) in cases {
        assert_eq!(
            store_locations(&app, *person_id, request).await,
            (expected.to_vec(), *total),
            "{person_id} {request}"
        );
    }

    // The order: by name, descending.
    let body = check(&app, ADMIN, "GET /store_locations?order=desc", None, 200).await;
    assert_eq!(ids(&body, "store_location_id"), [3, 5, 1, 4, 7, 6, 2]);

    // Invalid values.
    check_all(
        &app,
        &[
            (ADMIN, "GET /store_locations?limit=x", 400),
            (ADMIN, "GET /store_locations?offset=-1", 400),
            (
                ADMIN,
                "GET /store_locations?store_location_can_store=maybe",
                400,
            ),
            (ADMIN, "GET /store_locations?order=up", 400),
            (ADMIN, "GET /store_locations?entity=x", 400),
        ],
    )
    .await;
}

#[tokio::test]
async fn test_create_store_location_permissions() {
    let (app, state) = test_app("test_create_store_location_permissions");
    let before = all_store_locations(&state);

    // (person, entity, parent, status)
    for (person_id, entity_id, parent_id, status) in [
        // An admin, or a manager in their entity.
        (ADMIN, BIOLOGY, None, 200),
        (CHEMISTRY_MANAGER, CHEMISTRY, Some(ROOM_101), 200),
        (BIOLOGY_MANAGER, BIOLOGY, None, 200),
        (PHYSICS_MANAGER, PHYSICS, None, 200),
        // A manager, in another entity, even one they are a member of.
        (CHEMISTRY_MANAGER, BIOLOGY, None, 400),
        (PHYSICS_MANAGER, BIOLOGY, None, 400),
        // Under a parent of an entity the manager does not manage.
        (CHEMISTRY_MANAGER, CHEMISTRY, Some(CABINET_CB), 400),
        // Not a manager.
        (CHEMISTRY_USER, CHEMISTRY, None, 403),
        (BIOLOGY_USER, BIOLOGY, None, 403),
        (CHEMISTRY_BIOLOGY_READER, CHEMISTRY, None, 403),
        (PRODUCT_EDITOR, CHEMISTRY, None, 403),
        (MEMBER, CHEMISTRY, None, 403),
        (RPRODUCTS_READER, CHEMISTRY, None, 403),
        (NEW_USER, CHEMISTRY, None, 403),
        // An unknown entity or parent.
        (ADMIN, 99, None, 400),
        (ADMIN, CHEMISTRY, Some(999), 400),
    ] {
        let body = store_location(&format!("Drawer {person_id}"), Some(entity_id), parent_id);
        check(&app, person_id, "POST /store_locations", Some(body), status).await;
    }

    // The four allowed.
    assert_eq!(all_store_locations(&state), before + 4);
}

#[tokio::test]
async fn test_create_store_location_content() {
    let (app, state) = test_app("test_create_store_location_content");

    // Under the Shelf, with its full path.
    let mut body = store_location("Drawer", Some(CHEMISTRY), Some(SHELF));
    body["store_location_color"] = json!("#ff0000");
    body["store_location_can_store"] = json!(true);
    let id = check(
        &app,
        CHEMISTRY_MANAGER,
        "POST /store_locations",
        Some(body),
        200,
    )
    .await;
    let drawer = stored(&state, id.as_u64().unwrap()).unwrap();
    assert_eq!(drawer.name, "Drawer");
    assert_eq!(drawer.color.as_deref(), Some("#ff0000"));
    assert!(drawer.can_store);
    assert_eq!(drawer.entity, CHEMISTRY);
    assert_eq!(drawer.parent, Some(SHELF));
    assert_eq!(
        drawer.full_path.as_deref(),
        Some("Room 101/Cabinet [CA]/Shelf/Drawer")
    );

    // Without a parent, and that can not store by default.
    let body = store_location("Room 301", Some(PHYSICS), None);
    let id = check(
        &app,
        PHYSICS_MANAGER,
        "POST /store_locations",
        Some(body),
        200,
    )
    .await;
    let room = stored(&state, id.as_u64().unwrap()).unwrap();
    assert!(!room.can_store);
    assert_eq!(room.parent, None);
    assert_eq!(room.full_path.as_deref(), Some("Room 301"));
}

#[tokio::test]
async fn test_create_store_location_invalid_data() {
    let (app, state) = test_app("test_create_store_location_invalid_data");
    let before = all_store_locations(&state);

    // The data checks and the references, as (case, body).
    for (case, body) in [
        ("empty name", store_location("  ", Some(CHEMISTRY), None)),
        ("no entity", store_location("Drawer", None, None)),
        (
            "parent of another entity",
            store_location("Drawer", Some(CHEMISTRY), Some(CABINET_CB)),
        ),
        ("unknown entity", store_location("Drawer", Some(99), None)),
        (
            "unknown parent",
            store_location("Drawer", Some(CHEMISTRY), Some(999)),
        ),
        // An id, which would update the Freezer.
        ("an id", {
            let mut body = store_location("Drawer", Some(BIOLOGY), Some(ROOM_201));
            body["store_location_id"] = json!(FREEZER);
            body
        }),
        ("invalid color", {
            let mut body = store_location("Drawer", Some(CHEMISTRY), None);
            body["store_location_color"] = json!("red");
            body
        }),
    ] {
        // Printed with the output of the test when it fails.
        println!("{case}");
        check(&app, ADMIN, "POST /store_locations", Some(body), 400).await;
    }

    // A body that can not be read into a store location: rejected by axum,
    // see TESTS.md.
    let mut body = store_location("Drawer", Some(CHEMISTRY), None);
    body["store_location_can_store"] = json!("maybe");
    check(&app, ADMIN, "POST /store_locations", Some(body), 422).await;

    // Nothing written.
    assert_eq!(all_store_locations(&state), before);
    assert_eq!(stored(&state, FREEZER).unwrap().name, "Freezer");
}

#[tokio::test]
async fn test_update_store_location() {
    let (app, state) = test_app("test_update_store_location");

    // (person, store location, new name, entity, parent, status)
    for (person_id, store_location_id, name, entity_id, parent_id, status) in [
        // An admin, or a manager of its entity.
        (
            CHEMISTRY_MANAGER,
            CABINET_CA,
            "Cabinet [CA2]",
            Some(CHEMISTRY),
            Some(ROOM_101),
            200,
        ),
        (
            ADMIN,
            FREEZER,
            "Freezer -80",
            Some(BIOLOGY),
            Some(ROOM_201),
            200,
        ),
        // Without the entity: it keeps its entity.
        (
            BIOLOGY_MANAGER,
            CABINET_CB,
            "Cabinet [CB2]",
            None,
            Some(ROOM_201),
            200,
        ),
        // Not a manager of its entity.
        (
            BIOLOGY_MANAGER,
            SHELF,
            "x",
            Some(CHEMISTRY),
            Some(CABINET_CA),
            403,
        ),
        (
            PHYSICS_MANAGER,
            CABINET_CB,
            "x",
            Some(BIOLOGY),
            Some(ROOM_201),
            403,
        ),
        (
            CHEMISTRY_USER,
            SHELF,
            "x",
            Some(CHEMISTRY),
            Some(CABINET_CA),
            403,
        ),
        (
            BIOLOGY_USER,
            CABINET_CB,
            "x",
            Some(BIOLOGY),
            Some(ROOM_201),
            403,
        ),
        (
            CHEMISTRY_BIOLOGY_READER,
            SHELF,
            "x",
            Some(CHEMISTRY),
            Some(CABINET_CA),
            403,
        ),
        (NEW_USER, SHELF, "x", Some(CHEMISTRY), Some(CABINET_CA), 403),
        // Moved to another entity, even by the admin.
        (ADMIN, SHELF, "x", Some(BIOLOGY), None, 400),
        // Under a parent of another entity, given its entity or not.
        (
            CHEMISTRY_MANAGER,
            SHELF,
            "x",
            Some(CHEMISTRY),
            Some(CABINET_CB),
            400,
        ),
        (ADMIN, SHELF, "x", None, Some(CABINET_CB), 400),
        // Under itself, or inside itself.
        (
            CHEMISTRY_MANAGER,
            SHELF,
            "x",
            Some(CHEMISTRY),
            Some(SHELF),
            400,
        ),
        (
            CHEMISTRY_MANAGER,
            ROOM_101,
            "x",
            Some(CHEMISTRY),
            Some(SHELF),
            400,
        ),
        // An unknown store location: refused, by the rules but for the admin.
        (CHEMISTRY_MANAGER, 999, "x", Some(CHEMISTRY), None, 403),
        (ADMIN, 999, "x", Some(CHEMISTRY), None, 400),
    ] {
        let body = store_location(name, entity_id, parent_id);
        let request = format!("PUT /store_locations/{store_location_id}");
        check(&app, person_id, &request, Some(body), status).await;
    }

    // The id of another store location in the body.
    let mut body = store_location("x", Some(CHEMISTRY), Some(CABINET_CA));
    body["store_location_id"] = json!(FRIDGE);
    check(
        &app,
        CHEMISTRY_MANAGER,
        "PUT /store_locations/3",
        Some(body),
        400,
    )
    .await;

    // The three allowed are renamed, with their full path and the ones of
    // their descendants; the others are unchanged.
    for (store_location_id, name, full_path, entity_id) in [
        (
            CABINET_CA,
            "Cabinet [CA2]",
            "Room 101/Cabinet [CA2]",
            CHEMISTRY,
        ),
        (SHELF, "Shelf", "Room 101/Cabinet [CA2]/Shelf", CHEMISTRY),
        (FREEZER, "Freezer -80", "Room 201/Freezer -80", BIOLOGY),
        (
            CABINET_CB,
            "Cabinet [CB2]",
            "Room 201/Cabinet [CB2]",
            BIOLOGY,
        ),
        (ROOM_101, "Room 101", "Room 101", CHEMISTRY),
    ] {
        let store_location = stored(&state, store_location_id).unwrap();
        assert_eq!(store_location.name, name, "{store_location_id}");
        assert_eq!(
            store_location.full_path.as_deref(),
            Some(full_path),
            "{store_location_id}"
        );
        assert_eq!(store_location.entity, entity_id, "{store_location_id}");
    }
    assert_eq!(stored(&state, SHELF).unwrap().parent, Some(CABINET_CA));
    assert_eq!(stored(&state, ROOM_101).unwrap().parent, None);
}

#[tokio::test]
async fn test_delete_store_location() {
    let (app, state) = test_app("test_delete_store_location");

    // An empty Drawer (8) in Chemistry, next to the empty Freezer of Biology.
    execute_batch(
        &state,
        "INSERT INTO store_location (store_location_id, store_location_name, store_location_can_store,
           store_location_full_path, entity, store_location)
         VALUES (8, 'Drawer', 1, 'Room 101/Drawer', 1, 1);",
    );
    check_all(
        &app,
        &[
            // Not a manager of its entity.
            (BIOLOGY_USER, "DELETE /store_locations/7", 403),
            (CHEMISTRY_MANAGER, "DELETE /store_locations/7", 403),
            (PHYSICS_MANAGER, "DELETE /store_locations/7", 403),
            (CHEMISTRY_USER, "DELETE /store_locations/8", 403),
            (NEW_USER, "DELETE /store_locations/8", 403),
            // With children, or storages (archived ones included: storage 3
            // in the Fridge), even by the admin.
            (ADMIN, "DELETE /store_locations/1", 403),
            (ADMIN, "DELETE /store_locations/3", 403),
            (ADMIN, "DELETE /store_locations/4", 403),
            // Allowed.
            (BIOLOGY_MANAGER, "DELETE /store_locations/7", 200),
            (CHEMISTRY_MANAGER, "DELETE /store_locations/8", 200),
            // An unknown store location: refused, by the rules but for the
            // admin.
            (CHEMISTRY_MANAGER, "DELETE /store_locations/999", 403),
            (ADMIN, "DELETE /store_locations/999", 400),
        ],
    )
    .await;

    assert!(stored(&state, FREEZER).is_none());
    assert!(stored(&state, 8).is_none());
    for store_location_id in [ROOM_101, SHELF, FRIDGE] {
        assert!(
            stored(&state, store_location_id).is_some(),
            "{store_location_id}"
        );
    }
}
