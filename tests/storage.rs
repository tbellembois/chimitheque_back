//! The storage handlers, tested through the routes as the profiles of the
//! fixture: see `TESTS.md`.

mod common;

use axum::{
    Router,
    http::{Method, StatusCode},
};
use chimitheque_back::appstate::AppState;
use chimitheque_db::test_utils::profiles::*;
use chimitheque_types::{storage::Storage, unit::Unit};
use common::{
    MEMBER, PROFILES, RPRODUCTS_READER, check, check_all, count, execute_batch, ids, listing, send,
    test_app, test_state, unit,
};
use rusqlite::OptionalExtension;
use serde_json::{Value, json};

#[tokio::test]
async fn test_person_id_header() {
    let state = test_state("test_person_id_header");
    let app = chimitheque_back::api_routes(&state).with_state(state);

    // The admin.
    assert_eq!(
        send(&app, Some("1"), Method::GET, "/storages", None).await,
        (StatusCode::OK, json!([[], 0]))
    );

    // No header: refused by authorize on a protected item, and by the
    // handler on an endpoint that only requires to be logged in.
    for uri in ["/storages", "/connecteduser"] {
        assert_eq!(
            send(&app, None, Method::GET, uri, None).await.0,
            StatusCode::FORBIDDEN,
            "{uri}"
        );
    }

    // A header that is not a number.
    assert_eq!(
        send(&app, Some("abc"), Method::GET, "/storages", None)
            .await
            .0,
        StatusCode::BAD_REQUEST
    );

    // An unknown person has no right.
    assert_eq!(
        send(&app, Some("999"), Method::GET, "/storages", None)
            .await
            .0,
        StatusCode::FORBIDDEN
    );
}

// See the fixture description in chimitheque_db.

// The store locations: Room 101 (can not store), Cabinet [CA] and Shelf of
// Chemistry, Cabinet [CB] of Biology.
const ROOM_101: u64 = 1;
const CABINET_CA: u64 = 2;
const SHELF: u64 = 3;
const CABINET_CB: u64 = 6;

// The products: sodium chloride has no storage, Acetone is restricted.
const SODIUM_CHLORIDE: u64 = 3;
const ACETONE: u64 = 4;

// The current storages: 3 is archived, 5 is of Acetone, and 4 is a history
// row of 2.
const CHEMISTRY_STORAGES: &[u64] = &[1, 2, 3, 5];
const CHEMISTRY_NOT_RESTRICTED: &[u64] = &[1, 2, 3];
const BIOLOGY_STORAGES: &[u64] = &[6, 7];
const ALL_STORAGES: &[u64] = &[1, 2, 3, 5, 6, 7];

/// A liter of the product in the store location.
fn storage_of(product_id: u64, store_location_id: u64) -> Value {
    let mut storage = Storage::default();
    storage.product.product_id = Some(product_id);
    storage.store_location.store_location_id = Some(store_location_id);
    storage.storage_quantity = Some(1.0);
    storage.unit_quantity = Some(Unit {
        unit_id: Some(1),
        ..Default::default()
    });
    serde_json::to_value(storage).unwrap()
}

/// The sorted ids and the total of the storages listing.
async fn storages(app: &Router, person_id: u64, request: &str) -> (Vec<u64>, u64) {
    listing(app, person_id, request, "storage_id").await
}

/// Checks the storages listing has these storages, and no more.
async fn assert_storages(app: &Router, person_id: u64, request: &str, expected: &[u64]) {
    assert_eq!(
        storages(app, person_id, request).await,
        (expected.to_vec(), expected.len() as u64),
        "{person_id} {request}"
    );
}

/// A storage row of the database.
#[derive(Debug)]
struct Stored {
    person: u64,
    product: u64,
    store_location: u64,
    quantity: Option<f64>,
    unit_quantity: Option<u64>,
    barecode: Option<String>,
    archive: bool,
    /// The storage this row is a history row of.
    history_of: Option<u64>,
}

fn stored(state: &AppState, storage_id: u64) -> Option<Stored> {
    state
        .db_connection_pool
        .get()
        .unwrap()
        .query_row(
            "SELECT person, product, store_location, storage_quantity, unit_quantity,
               storage_barecode, storage_archive, storage
             FROM storage WHERE storage_id = ?1",
            [storage_id],
            |row| {
                Ok(Stored {
                    person: row.get(0)?,
                    product: row.get(1)?,
                    store_location: row.get(2)?,
                    quantity: row.get(3)?,
                    unit_quantity: row.get(4)?,
                    barecode: row.get(5)?,
                    archive: row.get(6)?,
                    history_of: row.get(7)?,
                })
            },
        )
        .optional()
        .unwrap()
}

/// The number of current storages (not history rows) of the product.
fn storages_of(state: &AppState, product_id: u64) -> i64 {
    count(
        state,
        &format!("SELECT COUNT(*) FROM storage WHERE product = {product_id} AND storage IS NULL"),
    )
}

/// The number of history rows of the storage.
fn history_rows(state: &AppState, storage_id: u64) -> i64 {
    count(
        state,
        &format!("SELECT COUNT(*) FROM storage WHERE storage = {storage_id}"),
    )
}

/// The ids of the storages created by a request.
fn created(body: &Value) -> Vec<u64> {
    body.as_array()
        .unwrap()
        .iter()
        .map(|id| id.as_u64().unwrap())
        .collect()
}

#[tokio::test]
async fn test_create_storage_permissions() {
    let (app, state) = test_app("test_create_storage_permissions");

    // (person, store location, status)
    for (person_id, store_location_id, status) in [
        // In the entities whose storages the person writes.
        (CHEMISTRY_USER, SHELF, 200),
        (CHEMISTRY_MANAGER, SHELF, 200),
        (ADMIN, CABINET_CB, 200),
        // Allowed to write storages, but not in this entity.
        (CHEMISTRY_USER, CABINET_CB, 400),
        (CHEMISTRY_MANAGER, CABINET_CB, 400),
        // A manager of Physics, member of Biology, can not write there.
        (PHYSICS_MANAGER, CABINET_CB, 400),
        // Reads the storages only, or no storages permission.
        (BIOLOGY_USER, CABINET_CB, 403),
        (CHEMISTRY_BIOLOGY_READER, SHELF, 403),
        (PRODUCT_EDITOR, SHELF, 403),
        (MEMBER, SHELF, 403),
        (RPRODUCTS_READER, SHELF, 403),
        (NEW_USER, SHELF, 403),
        // An unknown store location.
        (ADMIN, 99, 400),
    ] {
        let body = storage_of(SODIUM_CHLORIDE, store_location_id);
        check(&app, person_id, "POST /storages", Some(body), status).await;
    }

    // The three allowed.
    assert_eq!(storages_of(&state, SODIUM_CHLORIDE), 3);
}

#[tokio::test]
async fn test_create_storage_content() {
    let (app, state) = test_app("test_create_storage_content");

    // Written by the person of the request, whatever the person of the
    // body, with a barcode.
    let mut body = storage_of(SODIUM_CHLORIDE, SHELF);
    body["person"]["person_id"] = json!(ADMIN);
    let ids = check(&app, CHEMISTRY_USER, "POST /storages", Some(body), 200).await;
    let storage = stored(&state, created(&ids)[0]).unwrap();
    assert_eq!(storage.person, CHEMISTRY_USER);
    assert_eq!(storage.product, SODIUM_CHLORIDE);
    assert_eq!(storage.store_location, SHELF);
    assert_eq!(storage.quantity, Some(1.0));
    assert_eq!(storage.unit_quantity, Some(1));
    assert!(storage.barecode.is_some());
    assert_eq!(storage.history_of, None);
}

#[tokio::test]
async fn test_create_storage_copies() {
    let (app, state) = test_app("test_create_storage_copies");
    let barecodes = |ids: &[u64]| -> Vec<String> {
        ids.iter()
            .map(|id| stored(&state, *id).unwrap().barecode.unwrap())
            .collect()
    };

    // No storage at all.
    let body = storage_of(SODIUM_CHLORIDE, SHELF);
    check(
        &app,
        CHEMISTRY_USER,
        "POST /storages?nb_items=0",
        Some(body),
        400,
    )
    .await;

    // Several copies at once, with their ids.
    let body = storage_of(SODIUM_CHLORIDE, SHELF);
    let ids = check(
        &app,
        CHEMISTRY_USER,
        "POST /storages?nb_items=3",
        Some(body),
        200,
    )
    .await;
    assert_eq!(created(&ids).len(), 3);
    assert_eq!(storages_of(&state, SODIUM_CHLORIDE), 3);

    // With the same barcode, or one each.
    for (request, identical) in [
        ("POST /storages?nb_items=2&identical_barecode=true", true),
        ("POST /storages?nb_items=2", false),
    ] {
        let body = storage_of(SODIUM_CHLORIDE, SHELF);
        let ids = check(&app, CHEMISTRY_USER, request, Some(body), 200).await;
        let barecodes = barecodes(&created(&ids));
        assert_eq!(barecodes.len(), 2, "{request}");
        assert_eq!(
            barecodes[0] == barecodes[1],
            identical,
            "{request}: {barecodes:?}"
        );
    }
}

#[tokio::test]
async fn test_create_storage_invalid_data() {
    let (app, state) = test_app("test_create_storage_invalid_data");
    let all = || count(&state, "SELECT COUNT(*) FROM storage");
    let before = all();

    // The data checks, the unit types and the references, as (case,
    // changes of the body), a change being (field path, value).
    for (case, changes) in [
        ("negative quantity", vec![("storage_quantity", json!(-1.0))]),
        (
            "quantity without unit",
            vec![("unit_quantity", Value::Null)],
        ),
        (
            "concentration without unit",
            vec![("storage_concentration", json!(2.0))],
        ),
        ("no bag", vec![("storage_number_of_bag", json!(0))]),
        (
            "exit before entry",
            vec![
                ("storage_entry_date", json!("2024-01-02T00:00:00Z")),
                ("storage_exit_date", json!("2024-01-01T00:00:00Z")),
            ],
        ),
        (
            "quantity in a temperature unit",
            vec![("unit_quantity", unit(14, "temperature"))],
        ),
        (
            "concentration in a quantity unit",
            vec![
                ("storage_concentration", json!(2.0)),
                ("unit_concentration", unit(1, "quantity")),
            ],
        ),
        (
            "unknown unit",
            vec![("unit_quantity", unit(999, "quantity"))],
        ),
        ("unknown product", vec![("product.product_id", json!(999))]),
        (
            "unknown supplier",
            vec![(
                "supplier",
                json!({"supplier_id": 999, "supplier_label": "x", "match_exact_search": false}),
            )],
        ),
        // An id, which would move storage 6 of Biology to the Shelf.
        ("an id", vec![("storage_id", json!(6))]),
    ] {
        let mut body = storage_of(SODIUM_CHLORIDE, SHELF);
        for (path, value) in changes {
            let field = path
                .split('.')
                .fold(&mut body, |field, key| &mut field[key]);
            *field = value;
        }
        // Printed with the output of the test when it fails.
        println!("{case}");
        check(&app, CHEMISTRY_USER, "POST /storages", Some(body), 400).await;
    }

    // Nothing written.
    assert_eq!(all(), before);
    assert_eq!(stored(&state, 6).unwrap().store_location, CABINET_CB);
}

#[tokio::test]
async fn test_update_storage() {
    let (app, state) = test_app("test_update_storage");

    // (person, storage, new store location, status)
    for (person_id, storage_id, store_location_id, status) in [
        (CHEMISTRY_USER, 2, SHELF, 200),
        (CHEMISTRY_MANAGER, 1, SHELF, 200),
        (ADMIN, 6, CABINET_CB, 200),
        // A storage of another entity, or no storages write permission.
        (CHEMISTRY_USER, 6, CABINET_CB, 403),
        (PHYSICS_MANAGER, 6, CABINET_CB, 403),
        (BIOLOGY_USER, 6, CABINET_CB, 403),
        (MEMBER, 2, SHELF, 403),
        (NEW_USER, 2, SHELF, 403),
        // Moved to an entity whose storages the person does not write.
        (CHEMISTRY_USER, 2, CABINET_CB, 400),
        // The history row 4 can not be changed, even by the admin.
        (ADMIN, 4, SHELF, 400),
        // An unknown storage: refused, by the rules but for the admin.
        (CHEMISTRY_USER, 999, SHELF, 403),
        (ADMIN, 999, SHELF, 400),
    ] {
        let body = storage_of(SODIUM_CHLORIDE, store_location_id);
        let request = format!("PUT /storages/{storage_id}");
        check(&app, person_id, &request, Some(body), status).await;
    }

    // The id of another storage in the body.
    let mut body = storage_of(SODIUM_CHLORIDE, SHELF);
    body["storage_id"] = json!(1);
    check(&app, CHEMISTRY_USER, "PUT /storages/2", Some(body), 400).await;

    // An update writes one storage.
    let body = storage_of(SODIUM_CHLORIDE, SHELF);
    check(
        &app,
        CHEMISTRY_USER,
        "PUT /storages/2?nb_items=2",
        Some(body),
        400,
    )
    .await;

    // The three allowed: now of sodium chloride, where they were, and
    // their former version is a history row.
    for (storage_id, store_location_id) in [(1, SHELF), (2, SHELF), (6, CABINET_CB)] {
        let storage = stored(&state, storage_id).unwrap();
        assert_eq!(storage.product, SODIUM_CHLORIDE, "{storage_id}");
        assert_eq!(storage.store_location, store_location_id, "{storage_id}");
        assert_eq!(storage.history_of, None, "{storage_id}");
    }
    assert_eq!(history_rows(&state, 6), 1);
}

#[tokio::test]
async fn test_delete_archive_unarchive_storage() {
    let (app, state) = test_app("test_delete_archive_unarchive_storage");

    check_all(
        &app,
        &[
            // Reading the storages of the entity is not enough.
            (BIOLOGY_USER, "DELETE /storages/6/archive", 403),
            (BIOLOGY_USER, "PUT /storages/6/unarchive", 403),
            (BIOLOGY_USER, "DELETE /storages/6", 403),
            // Another entity, or no storages permission.
            (CHEMISTRY_USER, "DELETE /storages/6", 403),
            (CHEMISTRY_USER, "PUT /storages/6/unarchive", 403),
            (PHYSICS_MANAGER, "DELETE /storages/6", 403),
            (MEMBER, "DELETE /storages/1/archive", 403),
            (NEW_USER, "DELETE /storages/1", 403),
            // Allowed.
            (BIOLOGY_MANAGER, "DELETE /storages/6/archive", 200),
            (BIOLOGY_MANAGER, "PUT /storages/6/unarchive", 200),
            (CHEMISTRY_USER, "DELETE /storages/1/archive", 200),
            (CHEMISTRY_MANAGER, "PUT /storages/3/unarchive", 200),
            // The history row 4 can not be changed, even by the admin.
            (ADMIN, "DELETE /storages/4", 400),
            (ADMIN, "DELETE /storages/4/archive", 400),
            (ADMIN, "PUT /storages/4/unarchive", 400),
            // An unknown storage: refused, by the rules but for the admin.
            (CHEMISTRY_USER, "DELETE /storages/999", 403),
            (CHEMISTRY_USER, "DELETE /storages/999/archive", 403),
            (CHEMISTRY_USER, "PUT /storages/999/unarchive", 403),
            (ADMIN, "DELETE /storages/999", 400),
            (ADMIN, "DELETE /storages/999/archive", 400),
            (ADMIN, "PUT /storages/999/unarchive", 400),
            // Deleted, with its history row 4 for storage 2.
            (BIOLOGY_MANAGER, "DELETE /storages/7", 200),
            (ADMIN, "DELETE /storages/2", 200),
        ],
    )
    .await;

    assert!(!stored(&state, 6).unwrap().archive);
    assert!(stored(&state, 1).unwrap().archive);
    assert!(!stored(&state, 3).unwrap().archive);
    for storage_id in [2, 4, 7] {
        assert!(stored(&state, storage_id).is_none(), "{storage_id}");
    }
}

#[tokio::test]
async fn test_toggle_borrowing() {
    let (app, state) = test_app("test_toggle_borrowing");
    let borrowings = |storage_id: u64| {
        count(
            &state,
            &format!("SELECT COUNT(*) FROM borrowing WHERE storage = {storage_id}"),
        )
    };

    // Reading the storages of the entity allows borrowing them, for
    // biology.user (5).
    check_all(
        &app,
        &[
            (
                CHEMISTRY_BIOLOGY_READER,
                "GET /borrows/2?borrower_id=5",
                200,
            ),
            (ADMIN, "GET /borrows/6?borrower_id=5", 200),
            (BIOLOGY_MANAGER, "GET /borrows/7?borrower_id=5", 200),
            (CHEMISTRY_MANAGER, "GET /borrows/3?borrower_id=5", 200),
            (BIOLOGY_USER, "GET /borrows/2?borrower_id=5", 403),
            (PHYSICS_MANAGER, "GET /borrows/6?borrower_id=5", 403),
            (MEMBER, "GET /borrows/2?borrower_id=5", 403),
            (NEW_USER, "GET /borrows/2?borrower_id=5", 403),
            // An unknown borrower, or storage.
            (CHEMISTRY_USER, "GET /borrows/1?borrower_id=999", 400),
            (ADMIN, "GET /borrows/999?borrower_id=5", 400),
        ],
    )
    .await;
    for storage_id in [2, 3, 6, 7] {
        assert_eq!(borrowings(storage_id), 1, "{storage_id}");
    }

    // A second toggle returns the storage.
    check_all(
        &app,
        &[(
            CHEMISTRY_BIOLOGY_READER,
            "GET /borrows/2?borrower_id=5",
            200,
        )],
    )
    .await;
    assert_eq!(borrowings(2), 0);
}

#[tokio::test]
async fn test_storages_per_profile() {
    let (app, _) = test_app("test_storages_per_profile");

    // The current storages of the entities whose storages the person
    // reads, in all of them or in one with the entity filter, which does
    // not give more. The restricted storage 5 needs r on the rproducts.
    let cases: &[(u64, &str, &[u64])] = &[
        (ADMIN, "GET /storages", ALL_STORAGES),
        (ADMIN, "GET /storages?entity=1", CHEMISTRY_STORAGES),
        (ADMIN, "GET /storages?entity=2", BIOLOGY_STORAGES),
        (CHEMISTRY_MANAGER, "GET /storages", CHEMISTRY_STORAGES),
        (
            CHEMISTRY_MANAGER,
            "GET /storages?entity=1",
            CHEMISTRY_STORAGES,
        ),
        (CHEMISTRY_MANAGER, "GET /storages?entity=2", &[]),
        (CHEMISTRY_USER, "GET /storages", CHEMISTRY_NOT_RESTRICTED),
        (
            CHEMISTRY_USER,
            "GET /storages?entity=1",
            CHEMISTRY_NOT_RESTRICTED,
        ),
        (CHEMISTRY_USER, "GET /storages?entity=2", &[]),
        (BIOLOGY_MANAGER, "GET /storages", BIOLOGY_STORAGES),
        (BIOLOGY_MANAGER, "GET /storages?entity=1", &[]),
        (BIOLOGY_MANAGER, "GET /storages?entity=2", BIOLOGY_STORAGES),
        (BIOLOGY_USER, "GET /storages", BIOLOGY_STORAGES),
        (BIOLOGY_USER, "GET /storages?entity=1", &[]),
        (BIOLOGY_USER, "GET /storages?entity=2", BIOLOGY_STORAGES),
        (CHEMISTRY_BIOLOGY_READER, "GET /storages", &[1, 2, 3, 6, 7]),
        (
            CHEMISTRY_BIOLOGY_READER,
            "GET /storages?entity=1",
            CHEMISTRY_NOT_RESTRICTED,
        ),
        (
            CHEMISTRY_BIOLOGY_READER,
            "GET /storages?entity=2",
            BIOLOGY_STORAGES,
        ),
        // A manager of Physics, which has no storage, member of Biology:
        // allowed, but not the Biology storages.
        (PHYSICS_MANAGER, "GET /storages", &[]),
        (PHYSICS_MANAGER, "GET /storages?entity=1", &[]),
        (PHYSICS_MANAGER, "GET /storages?entity=2", &[]),
    ];
    for (person_id, request, expected) in cases {
        assert_storages(&app, *person_id, request, expected).await;
    }

    // No storages permission: refused.
    for person_id in [PRODUCT_EDITOR, MEMBER, RPRODUCTS_READER, NEW_USER] {
        for request in [
            "GET /storages",
            "GET /storages?entity=1",
            "GET /storages?entity=2",
        ] {
            check_all(&app, &[(person_id, request, 403)]).await;
        }
    }
}

#[tokio::test]
async fn test_get_storages_parameters() {
    let (app, _) = test_app("test_get_storages_parameters");

    // (person, request, ids, total)
    let cases: &[(u64, &str, &[u64], u64)] = &[
        // A page, sorted by id: the total is the number of all the storages
        // the person reads.
        (ADMIN, "GET /storages?limit=2", &[1, 2], 6),
        (ADMIN, "GET /storages?limit=2&offset=2", &[3, 5], 6),
        (ADMIN, "GET /storages?limit=2&offset=4", &[6, 7], 6),
        (ADMIN, "GET /storages?limit=2&offset=6", &[], 6),
        (ADMIN, "GET /storages?limit=10", ALL_STORAGES, 6),
        (CHEMISTRY_USER, "GET /storages?limit=2", &[1, 2], 3),
        (CHEMISTRY_USER, "GET /storages?limit=2&offset=2", &[3], 3),
        (BIOLOGY_USER, "GET /storages?limit=1", &[6], 2),
        (ADMIN, "GET /storages?entity=2&limit=1&offset=1", &[7], 2),
        // The filters, within what the person reads.
        (ADMIN, "GET /storages?store_location=3", &[1, 2], 2),
        (ADMIN, "GET /storages?product=2", &[2, 3, 7], 3),
        (CHEMISTRY_USER, "GET /storages?product=2", &[2, 3], 2),
        (ADMIN, "GET /storages?storages=1,6", &[1, 6], 2),
        (CHEMISTRY_USER, "GET /storages?storages=1,6", &[1], 1),
        (ADMIN, "GET /storages?storage_archive=true", &[3], 1),
        (
            ADMIN,
            "GET /storages?storage_archive=false",
            &[1, 2, 5, 6, 7],
            5,
        ),
        (ADMIN, "GET /storages?storage_barecode=CB", &[6, 7], 2),
        // The history rows: storage 2 and its earlier version 4.
        (ADMIN, "GET /storages?history=true&id=2", &[2, 4], 2),
        (
            CHEMISTRY_USER,
            "GET /storages?history=true&id=2",
            &[2, 4],
            2,
        ),
        // The storages the person borrowed, and of the products they
        // bookmarked (Ethanol for chemistry.user).
        (CHEMISTRY_USER, "GET /storages?borrowing=true", &[1], 1),
        (CHEMISTRY_USER, "GET /storages?bookmark=true", &[2, 3], 2),
    ];
    for (person_id, request, expected, total) in cases {
        assert_eq!(
            storages(&app, *person_id, request).await,
            (expected.to_vec(), *total),
            "{person_id} {request}"
        );
    }

    // The order: by id, descending, or by product name, Acetone (storage
    // 5) first and Water (storage 1) last.
    let body = check(&app, ADMIN, "GET /storages?order=desc", None, 200).await;
    assert_eq!(ids(&body, "storage_id"), [7, 6, 5, 3, 2, 1]);
    let body = check(
        &app,
        ADMIN,
        "GET /storages?order_by=product&order=asc",
        None,
        200,
    )
    .await;
    let ordered = ids(&body, "storage_id");
    assert_eq!((ordered[0], ordered[5]), (5, 1), "{ordered:?}");

    // Invalid values.
    check_all(
        &app,
        &[
            (ADMIN, "GET /storages?limit=x", 400),
            (ADMIN, "GET /storages?offset=-1", 400),
            (ADMIN, "GET /storages?storage_archive=maybe", 400),
            (ADMIN, "GET /storages?order=up", 400),
            (ADMIN, "GET /storages?entity=x", 400),
        ],
    )
    .await;
}

#[tokio::test]
async fn test_get_storage() {
    let (app, _) = test_app("test_get_storage");

    // Storage 6, of Biology: only it, for the people who read the storages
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
            assert_storages(&app, person_id, "GET /storages/6", &[6]).await;
        } else {
            check_all(&app, &[(person_id, "GET /storages/6", 403)]).await;
        }
    }

    // An unknown storage: the admin only, with no result.
    assert_storages(&app, ADMIN, "GET /storages/999", &[]).await;
    check_all(&app, &[(CHEMISTRY_USER, "GET /storages/999", 403)]).await;
}

#[tokio::test]
async fn test_export_storages() {
    let (app, _) = test_app("test_export_storages");

    // A header, and a line per storage the person reads: only to be
    // logged in.
    for (person_id, storages) in [
        (ADMIN, 6),
        (CHEMISTRY_MANAGER, 4),
        (CHEMISTRY_USER, 3),
        (BIOLOGY_MANAGER, 2),
        (BIOLOGY_USER, 2),
        (CHEMISTRY_BIOLOGY_READER, 5),
        (PHYSICS_MANAGER, 0),
        (PRODUCT_EDITOR, 0),
        (MEMBER, 0),
        (RPRODUCTS_READER, 0),
        (NEW_USER, 0),
    ] {
        let csv = check(&app, person_id, "GET /exportstorages", None, 200).await;
        let lines = csv.as_str().unwrap().lines().count();
        assert_eq!(lines, storages + 1, "{person_id}");
    }
}

#[tokio::test]
async fn test_restricted_storage_in_biology() {
    let (app, _) = test_app("test_restricted_storage_in_biology");

    // The admin stores Acetone in Cabinet [CB], of Biology.
    let body = storage_of(ACETONE, CABINET_CB);
    let acetone = created(&check(&app, ADMIN, "POST /storages", Some(body), 200).await)[0];

    // Read with the storages of Biology and the restricted products.
    assert_storages(
        &app,
        BIOLOGY_USER,
        "GET /storages?entity=2",
        &[6, 7, acetone],
    )
    .await;
    assert_storages(
        &app,
        BIOLOGY_MANAGER,
        "GET /storages?entity=2",
        &[6, 7, acetone],
    )
    .await;
    assert_storages(
        &app,
        CHEMISTRY_BIOLOGY_READER,
        "GET /storages?entity=2",
        &[6, 7],
    )
    .await;
    let request = format!("GET /storages/{acetone}");
    assert_storages(&app, BIOLOGY_USER, &request, &[acetone]).await;
    check_all(&app, &[(CHEMISTRY_BIOLOGY_READER, request.as_str(), 403)]).await;
}

/// The requests on the restricted Acetone, in the order they can be sent,
/// with the status for a person writing the storages of Chemistry without
/// r on the rproducts: refused by the rules for storage 5, by the body
/// check otherwise.
fn acetone_requests() -> [(&'static str, Option<Value>, u16); 8] {
    [
        ("POST /storages", Some(storage_of(ACETONE, SHELF)), 400),
        // Another product changed to Acetone.
        ("PUT /storages/2", Some(storage_of(ACETONE, SHELF)), 400),
        // Storage 5, of Acetone.
        ("GET /storages/5", None, 403),
        (
            "PUT /storages/5",
            Some(storage_of(ACETONE, CABINET_CA)),
            403,
        ),
        ("GET /borrows/5?borrower_id=3", None, 403),
        ("DELETE /storages/5/archive", None, 403),
        ("PUT /storages/5/unarchive", None, 403),
        ("DELETE /storages/5", None, 403),
    ]
}

#[tokio::test]
async fn test_restricted_product_storages_refused() {
    let (app, state) = test_app("test_restricted_product_storages_refused");

    for (request, body, status) in acetone_requests() {
        check(&app, CHEMISTRY_USER, request, body, status).await;
    }

    // Only storage 5.
    assert_eq!(storages_of(&state, ACETONE), 1);
}

#[tokio::test]
async fn test_restricted_product_storages_allowed() {
    // With r on the rproducts, or for a manager by their role.
    for person_id in [CHEMISTRY_USER, CHEMISTRY_MANAGER] {
        let (app, state) = test_app(&format!(
            "test_restricted_product_storages_allowed_{person_id}"
        ));
        execute_batch(
            &state,
            &format!(
                "INSERT INTO permission (person, permission_name, permission_item, permission_entity)
                 VALUES ({CHEMISTRY_USER}, 'r', 'rproducts', NULL);"
            ),
        );

        for (request, body, _) in acetone_requests() {
            check(&app, person_id, request, body, 200).await;
        }

        // Acetone created and storage 2 changed to it, storage 5 deleted.
        assert_eq!(storages_of(&state, ACETONE), 2, "{person_id}");
        assert_eq!(stored(&state, 2).unwrap().product, ACETONE, "{person_id}");
        assert!(stored(&state, 5).is_none(), "{person_id}");
    }
}

#[tokio::test]
async fn test_store_location_can_store() {
    let (app, state) = test_app("test_store_location_can_store");
    let all = || count(&state, "SELECT COUNT(*) FROM storage");
    let before = all();

    // Room 101 can not store: no new storage there, and no storage moved
    // there, even by the admin.
    for (person_id, request) in [
        (ADMIN, "POST /storages"),
        (CHEMISTRY_USER, "POST /storages"),
        (CHEMISTRY_USER, "PUT /storages/2"),
    ] {
        let body = storage_of(SODIUM_CHLORIDE, ROOM_101);
        check(&app, person_id, request, Some(body), 400).await;
    }
    assert_eq!(all(), before);

    // The Shelf can not store any more: its storages stay, and are updated
    // there, but no new storage is stored there.
    execute_batch(
        &state,
        &format!(
            "UPDATE store_location SET store_location_can_store = 0
             WHERE store_location_id = {SHELF};"
        ),
    );
    let body = storage_of(SODIUM_CHLORIDE, SHELF);
    check(
        &app,
        CHEMISTRY_USER,
        "PUT /storages/2",
        Some(body.clone()),
        200,
    )
    .await;
    check(&app, CHEMISTRY_USER, "POST /storages", Some(body), 400).await;
    let storage = stored(&state, 2).unwrap();
    assert_eq!(
        (storage.product, storage.store_location),
        (SODIUM_CHLORIDE, SHELF)
    );
}
