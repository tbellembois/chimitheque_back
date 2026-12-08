//! The entity handlers, and the stock of a product in the entities, tested
//! through the routes as the profiles of the fixture: see `TESTS.md`.

mod common;

use axum::Router;
use chimitheque_back::appstate::AppState;
use chimitheque_db::test_utils::profiles::*;
use common::{
    MEMBER, PROFILES, RPRODUCTS_READER, check, check_all, count, execute_batch, ids, listing,
    test_app,
};
use rusqlite::OptionalExtension;
use serde_json::{Value, json};

// See the fixture description in chimitheque_db.

// The entities: Physics has a member and no store location, Geology has
// neither.
const CHEMISTRY: u64 = 1;
const BIOLOGY: u64 = 2;
const PHYSICS: u64 = 3;
const GEOLOGY: u64 = 4;

const ALL_ENTITIES: &[u64] = &[1, 2, 3, 4];

// The products of the stock tests.
const ETHANOL: u64 = 2;
const ACETONE: u64 = 4;

/// An entity with its managers, if given.
fn entity(name: &str, managers: Option<&[u64]>) -> Value {
    let mut entity = json!({"entity_name": name, "entity_description": null});
    if let Some(managers) = managers {
        entity["managers"] = managers
            .iter()
            .map(|person_id| json!({"person_id": person_id, "person_email": format!("{person_id}@example.com")}))
            .collect();
    }
    entity
}

/// The sorted ids and the total of the entities listing.
async fn entities(app: &Router, person_id: u64, request: &str) -> (Vec<u64>, u64) {
    listing(app, person_id, request, "entity_id").await
}

/// Checks the entities listing has these entities, and no more.
async fn assert_entities(app: &Router, person_id: u64, request: &str, expected: &[u64]) {
    assert_eq!(
        entities(app, person_id, request).await,
        (expected.to_vec(), expected.len() as u64),
        "{person_id} {request}"
    );
}

/// An entity row of the database.
#[derive(Debug)]
struct Stored {
    name: String,
    description: Option<String>,
}

fn stored(state: &AppState, entity_id: u64) -> Option<Stored> {
    state
        .db_connection_pool
        .get()
        .unwrap()
        .query_row(
            "SELECT entity_name, entity_description FROM entity WHERE entity_id = ?1",
            [entity_id],
            |row| {
                Ok(Stored {
                    name: row.get(0)?,
                    description: row.get(1)?,
                })
            },
        )
        .optional()
        .unwrap()
}

/// The sorted ids of the managers of the entity.
fn managers(state: &AppState, entity_id: u64) -> Vec<u64> {
    let db_connection = state.db_connection_pool.get().unwrap();
    let mut statement = db_connection
        .prepare(
            "SELECT entitypeople_person_id FROM entitypeople WHERE entitypeople_entity_id = ?1
             ORDER BY entitypeople_person_id",
        )
        .unwrap();
    statement
        .query_map([entity_id], |row| row.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

fn is_member(state: &AppState, person_id: u64, entity_id: u64) -> bool {
    count(
        state,
        &format!(
            "SELECT COUNT(*) FROM personentities
             WHERE personentities_person_id = {person_id} AND personentities_entity_id = {entity_id}"
        ),
    ) == 1
}

fn permissions(state: &AppState, person_id: u64) -> i64 {
    count(
        state,
        &format!("SELECT COUNT(*) FROM permission WHERE person = {person_id}"),
    )
}

fn all_entities(state: &AppState) -> i64 {
    count(state, "SELECT COUNT(*) FROM entity")
}

#[tokio::test]
async fn test_entities_per_profile() {
    let (app, _) = test_app("test_entities_per_profile");

    // The entities the person is a member or a manager of, all of them for
    // the admin.
    let cases: &[(u64, &[u64])] = &[
        (ADMIN, ALL_ENTITIES),
        (CHEMISTRY_MANAGER, &[CHEMISTRY]),
        (CHEMISTRY_USER, &[CHEMISTRY]),
        (BIOLOGY_MANAGER, &[BIOLOGY]),
        (BIOLOGY_USER, &[BIOLOGY]),
        (CHEMISTRY_BIOLOGY_READER, &[CHEMISTRY, BIOLOGY]),
        (PRODUCT_EDITOR, &[CHEMISTRY]),
        (PHYSICS_MANAGER, &[BIOLOGY, PHYSICS]),
        (MEMBER, &[CHEMISTRY]),
        (RPRODUCTS_READER, &[CHEMISTRY]),
    ];
    for (person_id, expected) in cases {
        assert_entities(&app, *person_id, "GET /entities", expected).await;
    }

    // No entity: refused.
    check_all(&app, &[(NEW_USER, "GET /entities", 403)]).await;
}

#[tokio::test]
async fn test_get_entity() {
    let (app, _) = test_app("test_get_entity");
    let chemistry_people = [
        ADMIN,
        CHEMISTRY_MANAGER,
        CHEMISTRY_USER,
        CHEMISTRY_BIOLOGY_READER,
        PRODUCT_EDITOR,
        MEMBER,
        RPRODUCTS_READER,
    ];

    // Chemistry: only it, for its people and the admin.
    for person_id in PROFILES {
        if chemistry_people.contains(&person_id) {
            assert_entities(&app, person_id, "GET /entities/1", &[CHEMISTRY]).await;
        } else {
            check_all(&app, &[(person_id, "GET /entities/1", 403)]).await;
        }
    }
    // Geology, with nobody: the admin only.
    assert_entities(&app, ADMIN, "GET /entities/4", &[GEOLOGY]).await;
    check_all(&app, &[(CHEMISTRY_MANAGER, "GET /entities/4", 403)]).await;

    // Its content: 4 store locations, 6 people (with the two profiles of
    // test_app), and its manager.
    let body = check(&app, CHEMISTRY_USER, "GET /entities/1", None, 200).await;
    let chemistry = &body[0][0];
    assert_eq!(chemistry["entity_name"], json!("Chemistry"));
    assert_eq!(
        chemistry["entity_description"],
        json!("Chemistry laboratory")
    );
    assert_eq!(chemistry["entity_nb_store_locations"], json!(4));
    assert_eq!(chemistry["entity_nb_people"], json!(6));
    let managers = ids(&json!([chemistry["managers"]]), "person_id");
    assert_eq!(managers, [CHEMISTRY_MANAGER]);

    // An unknown entity: refused by the rules, even for the admin, who
    // belongs to the existing entities only.
    check_all(
        &app,
        &[
            (ADMIN, "GET /entities/999", 403),
            (CHEMISTRY_USER, "GET /entities/999", 403),
        ],
    )
    .await;
}

#[tokio::test]
async fn test_get_entities_parameters() {
    let (app, _) = test_app("test_get_entities_parameters");

    // (person, request, ids, total)
    let cases: &[(u64, &str, &[u64], u64)] = &[
        // A page, sorted by name: Biology, Chemistry, Geology, Physics. The
        // total is the number of all the entities the person reads.
        (ADMIN, "GET /entities?limit=2", &[1, 2], 4),
        (ADMIN, "GET /entities?limit=2&offset=2", &[3, 4], 4),
        (ADMIN, "GET /entities?limit=2&offset=4", &[], 4),
        (
            CHEMISTRY_BIOLOGY_READER,
            "GET /entities?limit=1&offset=1",
            &[1],
            2,
        ),
        // The filters, within what the person reads: a part of the name, or
        // the name.
        (ADMIN, "GET /entities?search=ology", &[2, 4], 2),
        (BIOLOGY_USER, "GET /entities?search=ology", &[2], 1),
        (ADMIN, "GET /entities?entity_name=Physics", &[3], 1),
        (CHEMISTRY_USER, "GET /entities?entity_name=Physics", &[], 0),
    ];
    for (person_id, request, expected, total) in cases {
        assert_eq!(
            entities(&app, *person_id, request).await,
            (expected.to_vec(), *total),
            "{person_id} {request}"
        );
    }

    // The order: by name, descending.
    let body = check(&app, ADMIN, "GET /entities?order=desc", None, 200).await;
    assert_eq!(ids(&body, "entity_id"), [3, 4, 1, 2]);

    // Invalid values.
    check_all(
        &app,
        &[
            (ADMIN, "GET /entities?limit=x", 400),
            (ADMIN, "GET /entities?offset=-1", 400),
            (ADMIN, "GET /entities?order=up", 400),
        ],
    )
    .await;
}

#[tokio::test]
async fn test_create_entity_permissions() {
    let (app, state) = test_app("test_create_entity_permissions");
    let before = all_entities(&state);

    // The admin only: not even a manager.
    for person_id in PROFILES {
        let status = if person_id == ADMIN { 200 } else { 403 };
        let body = entity(&format!("Entity {person_id}"), Some(&[]));
        check(&app, person_id, "POST /entities", Some(body), status).await;
    }

    assert_eq!(all_entities(&state), before + 1);
}

#[tokio::test]
async fn test_create_entity_content() {
    let (app, state) = test_app("test_create_entity_content");

    // With a description, and chemistry.user as manager: a member of the new
    // entity, who keeps their storages permission on Chemistry, they do not
    // manage.
    let mut body = entity("  Botany  ", Some(&[CHEMISTRY_USER]));
    body["entity_description"] = json!("Plants");
    let id = check(&app, ADMIN, "POST /entities", Some(body), 200).await;
    let botany = id.as_u64().unwrap();
    let stored = stored(&state, botany).unwrap();
    assert_eq!(stored.name, "Botany");
    assert_eq!(stored.description.as_deref(), Some("Plants"));
    assert_eq!(managers(&state, botany), [CHEMISTRY_USER]);
    assert!(is_member(&state, CHEMISTRY_USER, botany));
    assert_eq!(permissions(&state, CHEMISTRY_USER), 1);
    assert_entities(&app, CHEMISTRY_USER, "GET /entities", &[CHEMISTRY, botany]).await;
}

#[tokio::test]
async fn test_create_entity_invalid_data() {
    let (app, state) = test_app("test_create_entity_invalid_data");
    let before = all_entities(&state);

    // The data checks and the references, as (case, body).
    for (case, body) in [
        ("empty name", entity("  ", Some(&[]))),
        ("existing name", entity("Chemistry", Some(&[]))),
        ("no managers", entity("Botany", None)),
        ("an id, which would update Biology", {
            let mut body = entity("Botany", Some(&[]));
            body["entity_id"] = json!(BIOLOGY);
            body
        }),
        ("unknown manager", entity("Botany", Some(&[999]))),
        ("admin as manager", entity("Botany", Some(&[ADMIN]))),
    ] {
        // Printed with the output of the test when it fails.
        println!("{case}");
        check(&app, ADMIN, "POST /entities", Some(body), 400).await;
    }

    // A body that can not be read into an entity: rejected by axum, see
    // TESTS.md.
    let body = json!({"entity_name": 5});
    check(&app, ADMIN, "POST /entities", Some(body), 422).await;

    // Nothing written.
    assert_eq!(all_entities(&state), before);
}

#[tokio::test]
async fn test_update_entity() {
    let (app, state) = test_app("test_update_entity");

    // (person, entity, body, status)
    for (person_id, entity_id, body, status) in [
        // The admin only: not even a manager of the entity.
        (
            ADMIN,
            PHYSICS,
            entity("Physics lab", Some(&[PHYSICS_MANAGER, BIOLOGY_USER])),
            200,
        ),
        (ADMIN, CHEMISTRY, entity("Chemistry", Some(&[])), 200),
        (
            CHEMISTRY_MANAGER,
            CHEMISTRY,
            entity("x", Some(&[CHEMISTRY_MANAGER])),
            403,
        ),
        (CHEMISTRY_USER, CHEMISTRY, entity("x", Some(&[])), 403),
        (NEW_USER, CHEMISTRY, entity("x", Some(&[])), 403),
        // The name of another entity, or an unknown manager.
        (
            ADMIN,
            BIOLOGY,
            entity("Chemistry", Some(&[BIOLOGY_MANAGER])),
            400,
        ),
        (ADMIN, BIOLOGY, entity("Biology", Some(&[999])), 400),
        // An admin as manager: an admin has no entity.
        (ADMIN, GEOLOGY, entity("Geology", Some(&[ADMIN])), 400),
        // Without its managers, or with the id of another entity.
        (ADMIN, BIOLOGY, entity("Biology lab", None), 400),
        (
            ADMIN,
            BIOLOGY,
            {
                let mut body = entity("Biology lab", Some(&[BIOLOGY_MANAGER]));
                body["entity_id"] = json!(PHYSICS);
                body
            },
            400,
        ),
        // An unknown entity.
        (ADMIN, 999, entity("x", Some(&[])), 400),
    ] {
        let request = format!("PUT /entities/{entity_id}");
        check(&app, person_id, &request, Some(body), status).await;
    }

    // Physics renamed, with biology.user as a new manager: a member of
    // Physics, who loses their products permission, and keeps their storages
    // permission on Biology, they do not manage.
    assert_eq!(stored(&state, PHYSICS).unwrap().name, "Physics lab");
    assert_eq!(managers(&state, PHYSICS), [BIOLOGY_USER, PHYSICS_MANAGER]);
    assert!(is_member(&state, BIOLOGY_USER, PHYSICS));
    assert_eq!(permissions(&state, BIOLOGY_USER), 1);

    // Chemistry without manager: chemistry.manager stays a member.
    assert_eq!(managers(&state, CHEMISTRY), [0u64; 0]);
    assert!(is_member(&state, CHEMISTRY_MANAGER, CHEMISTRY));

    // Biology unchanged, and Physics not renamed again.
    assert_eq!(stored(&state, BIOLOGY).unwrap().name, "Biology");
    assert_eq!(managers(&state, BIOLOGY), [BIOLOGY_MANAGER]);

    // Geology without manager, and the admin in no entity.
    assert_eq!(managers(&state, GEOLOGY), [0u64; 0]);
    assert!(!is_member(&state, ADMIN, GEOLOGY));
}

#[tokio::test]
async fn test_delete_entity() {
    let (app, state) = test_app("test_delete_entity");

    // Mineralogy (5), with a store location and no member.
    execute_batch(
        &state,
        "INSERT INTO entity (entity_id, entity_name) VALUES (5, 'Mineralogy');
         INSERT INTO store_location (store_location_id, store_location_name, store_location_full_path, entity)
           VALUES (8, 'Room 501', 'Room 501', 5);",
    );
    check_all(
        &app,
        &[
            // The admin only: not even a manager.
            (CHEMISTRY_MANAGER, "DELETE /entities/4", 403),
            (CHEMISTRY_USER, "DELETE /entities/4", 403),
            (NEW_USER, "DELETE /entities/4", 403),
            // With members, or store locations.
            (ADMIN, "DELETE /entities/1", 403),
            (ADMIN, "DELETE /entities/3", 403),
            (ADMIN, "DELETE /entities/5", 403),
            // Allowed: Geology, empty.
            (ADMIN, "DELETE /entities/4", 200),
            // An unknown entity.
            (ADMIN, "DELETE /entities/999", 400),
        ],
    )
    .await;

    assert!(stored(&state, GEOLOGY).is_none());
    for entity_id in [CHEMISTRY, PHYSICS, 5] {
        assert!(stored(&state, entity_id).is_some(), "{entity_id}");
    }
}

/// The stock lines of the product for the person, as sorted (store location,
/// unit, quantity).
async fn stock(app: &Router, person_id: u64, product_id: u64) -> Vec<(String, String, f64)> {
    let body = check(
        app,
        person_id,
        &format!("GET /stocks/{product_id}"),
        None,
        200,
    )
    .await;
    let mut lines: Vec<(String, String, f64)> = body
        .as_array()
        .unwrap()
        .iter()
        .map(|line| {
            (
                line["store_location"]["store_location_name"]
                    .as_str()
                    .unwrap()
                    .to_string(),
                line["unit"]["unit_label"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string(),
                line["quantity"].as_f64().unwrap(),
            )
        })
        .collect();
    lines.sort_by(|a, b| a.0.cmp(&b.0));
    lines
}

#[tokio::test]
async fn test_stock() {
    let (app, _) = test_app("test_stock");
    let line =
        |store_location: &str, quantity| (store_location.to_string(), "L".to_string(), quantity);

    // The current storages of Ethanol in the store locations of the entities
    // whose storages the person reads: 1 L in Cabinet [CB] (Biology), 500 mL
    // on the Shelf (Chemistry); not the archived 2 L in the Fridge, nor the
    // history row.
    let all = vec![line("Cabinet [CB]", 1.0), line("Shelf", 0.5)];
    let chemistry = vec![line("Shelf", 0.5)];
    let biology = vec![line("Cabinet [CB]", 1.0)];
    for (person_id, expected) in [
        (ADMIN, all.clone()),
        (CHEMISTRY_MANAGER, chemistry.clone()),
        (CHEMISTRY_USER, chemistry),
        (BIOLOGY_MANAGER, biology.clone()),
        (BIOLOGY_USER, biology),
        (CHEMISTRY_BIOLOGY_READER, all),
        (PHYSICS_MANAGER, vec![]),
    ] {
        assert_eq!(
            stock(&app, person_id, ETHANOL).await,
            expected,
            "{person_id}"
        );
    }

    // The restricted Acetone, in Cabinet [CA]: with r on the rproducts, or
    // for a manager by their role.
    assert_eq!(
        stock(&app, CHEMISTRY_MANAGER, ACETONE).await,
        [line("Cabinet [CA]", 1.0)]
    );
    assert_eq!(stock(&app, CHEMISTRY_USER, ACETONE).await, []);

    // An unknown product: no stock.
    assert_eq!(stock(&app, ADMIN, 999).await, []);

    // No storages permission: refused.
    for person_id in [PRODUCT_EDITOR, MEMBER, RPRODUCTS_READER, NEW_USER] {
        check_all(&app, &[(person_id, "GET /stocks/2", 403)]).await;
    }
}
