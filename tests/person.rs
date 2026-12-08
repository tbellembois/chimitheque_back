//! The person handlers, tested through the routes as the profiles of the
//! fixture: see `TESTS.md`.

mod common;

use axum::Router;
use chimitheque_back::appstate::AppState;
use chimitheque_db::test_utils::profiles::*;
use chimitheque_types::{
    entity::Entity,
    permission::{Permission, PermissionItem, PermissionName},
    person::Person,
};
use common::{MEMBER, PROFILES, RPRODUCTS_READER, check, check_all, count, ids, listing, test_app};
use serde_json::{Value, json};

// See the fixture description in chimitheque_db.

const CHEMISTRY: u64 = 1;
const BIOLOGY: u64 = 2;
const PHYSICS: u64 = 3;

// The people of the entities (as members or managers), and the ones with no
// entity: the admin, and new.user.
const CHEMISTRY_PEOPLE: &[u64] = &[2, 3, 7, 8, 10, 11];
const BIOLOGY_PEOPLE: &[u64] = &[4, 5, 7, 9];
const WITHOUT_ENTITY: &[u64] = &[1, 6];

/// A permission, as (name, item, entity).
type Grant = (&'static str, &'static str, Option<u64>);

const W_STORAGES_CHEMISTRY: Grant = ("w", "storages", Some(CHEMISTRY));
const R_STORAGES_CHEMISTRY: Grant = ("r", "storages", Some(CHEMISTRY));
const R_STORAGES_BIOLOGY: Grant = ("r", "storages", Some(BIOLOGY));
const W_PRODUCTS: Grant = ("w", "products", None);
const R_RPRODUCTS: Grant = ("r", "rproducts", None);

/// A person, member of the entities, with the permissions.
fn person(email: &str, entity_ids: &[u64], grants: &[Grant]) -> Value {
    let person = Person {
        person_email: email.to_string(),
        entities: Some(
            entity_ids
                .iter()
                .map(|entity_id| Entity {
                    entity_id: Some(*entity_id),
                    ..Default::default()
                })
                .collect(),
        ),
        permissions: Some(
            grants
                .iter()
                .map(|(name, item, entity_id)| Permission {
                    permission_name: if *name == "w" {
                        PermissionName::Write
                    } else {
                        PermissionName::Read
                    },
                    permission_item: match *item {
                        "storages" => PermissionItem::Storages,
                        "products" => PermissionItem::Products,
                        _ => PermissionItem::RestrictedProducts,
                    },
                    permission_entity: *entity_id,
                    ..Default::default()
                })
                .collect(),
        ),
        ..Default::default()
    };
    serde_json::to_value(person).unwrap()
}

/// The sorted ids and the total of the people listing.
async fn people(app: &Router, person_id: u64, request: &str) -> (Vec<u64>, u64) {
    listing(app, person_id, request, "person_id").await
}

/// Checks the people listing has these people, and no more.
async fn assert_people(app: &Router, person_id: u64, request: &str, expected: &[u64]) {
    let mut expected = expected.to_vec();
    expected.sort_unstable();
    let total = expected.len() as u64;
    assert_eq!(
        people(app, person_id, request).await,
        (expected, total),
        "{person_id} {request}"
    );
}

/// The ids of the rows of the query, in its order.
fn column(state: &AppState, sql: &str) -> Vec<u64> {
    let db_connection = state.db_connection_pool.get().unwrap();
    let mut statement = db_connection.prepare(sql).unwrap();
    statement
        .query_map([], |row| row.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

fn email(state: &AppState, person_id: u64) -> Option<String> {
    let db_connection = state.db_connection_pool.get().unwrap();
    db_connection
        .query_row(
            "SELECT person_email FROM person WHERE person_id = ?1",
            [person_id],
            |row| row.get(0),
        )
        .ok()
}

fn id_of_email(state: &AppState, email: &str) -> u64 {
    let db_connection = state.db_connection_pool.get().unwrap();
    db_connection
        .query_row(
            "SELECT person_id FROM person WHERE person_email = ?1",
            [email],
            |row| row.get(0),
        )
        .unwrap()
}

/// The sorted entities the person is a member of.
fn memberships(state: &AppState, person_id: u64) -> Vec<u64> {
    column(
        state,
        &format!(
            "SELECT personentities_entity_id FROM personentities
             WHERE personentities_person_id = {person_id} ORDER BY 1"
        ),
    )
}

/// The sorted permissions of the person.
fn grants(state: &AppState, person_id: u64) -> Vec<(String, String, Option<u64>)> {
    let db_connection = state.db_connection_pool.get().unwrap();
    let mut statement = db_connection
        .prepare(
            "SELECT permission_name, permission_item, permission_entity FROM permission
             WHERE person = ?1 ORDER BY 2, 3, 1",
        )
        .unwrap();
    statement
        .query_map([person_id], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?))
        })
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

fn owned(grants: &[Grant]) -> Vec<(String, String, Option<u64>)> {
    grants
        .iter()
        .map(|(name, item, entity_id)| (name.to_string(), item.to_string(), *entity_id))
        .collect()
}

fn all_people(state: &AppState) -> i64 {
    count(state, "SELECT COUNT(*) FROM person")
}

#[tokio::test]
async fn test_people_per_profile() {
    let (app, _) = test_app("test_people_per_profile");
    let with = |a: &[u64], b: &[u64]| [a, b].concat();

    // The people of the entities the person belongs to, all of them for the
    // admin; and, for an admin or a manager, the people with no entity, the
    // admin included.
    let cases: Vec<(u64, Vec<u64>)> = vec![
        (ADMIN, (1..=11).collect()),
        (CHEMISTRY_MANAGER, with(CHEMISTRY_PEOPLE, WITHOUT_ENTITY)),
        (BIOLOGY_MANAGER, with(BIOLOGY_PEOPLE, WITHOUT_ENTITY)),
        // Physics has only its manager, who is a member of Biology.
        (PHYSICS_MANAGER, with(BIOLOGY_PEOPLE, WITHOUT_ENTITY)),
        (CHEMISTRY_USER, CHEMISTRY_PEOPLE.to_vec()),
        (PRODUCT_EDITOR, CHEMISTRY_PEOPLE.to_vec()),
        (MEMBER, CHEMISTRY_PEOPLE.to_vec()),
        (RPRODUCTS_READER, CHEMISTRY_PEOPLE.to_vec()),
        (BIOLOGY_USER, BIOLOGY_PEOPLE.to_vec()),
        (CHEMISTRY_BIOLOGY_READER, vec![2, 3, 4, 5, 7, 8, 9, 10, 11]),
    ];
    for (person_id, expected) in cases {
        assert_people(&app, person_id, "GET /people", &expected).await;
    }

    // No entity: refused.
    check_all(&app, &[(NEW_USER, "GET /people", 403)]).await;
}

#[tokio::test]
async fn test_get_person() {
    let (app, _) = test_app("test_get_person");
    let chemistry_readers = [
        ADMIN,
        CHEMISTRY_MANAGER,
        CHEMISTRY_USER,
        CHEMISTRY_BIOLOGY_READER,
        PRODUCT_EDITOR,
        MEMBER,
        RPRODUCTS_READER,
    ];
    let managers = [ADMIN, CHEMISTRY_MANAGER, BIOLOGY_MANAGER, PHYSICS_MANAGER];

    // chemistry.user, for the people of Chemistry; new.user, with no entity,
    // for the admin and the managers.
    for person_id in PROFILES {
        if chemistry_readers.contains(&person_id) {
            assert_people(&app, person_id, "GET /people/3", &[CHEMISTRY_USER]).await;
        } else {
            check_all(&app, &[(person_id, "GET /people/3", 403)]).await;
        }
        if managers.contains(&person_id) {
            assert_people(&app, person_id, "GET /people/6", &[NEW_USER]).await;
        } else {
            check_all(&app, &[(person_id, "GET /people/6", 403)]).await;
        }
    }

    // Their content: the email, the entities, the permissions, and the
    // managed entities of a manager.
    let body = check(&app, CHEMISTRY_MANAGER, "GET /people/3", None, 200).await;
    let user = &body[0][0];
    assert_eq!(user["person_email"], json!("chemistry.user@example.com"));
    assert_eq!(ids(&json!([user["entities"]]), "entity_id"), [CHEMISTRY]);
    assert_eq!(user["permissions"][0]["permission_name"], json!("w"));
    assert_eq!(user["permissions"][0]["permission_item"], json!("storages"));
    assert_eq!(
        user["permissions"][0]["permission_entity"],
        json!(CHEMISTRY)
    );
    let body = check(&app, ADMIN, "GET /people/9", None, 200).await;
    let manager = &body[0][0];
    assert_eq!(
        ids(&json!([manager["managed_entities"]]), "entity_id"),
        [PHYSICS]
    );
    let mut entities = ids(&json!([manager["entities"]]), "entity_id");
    entities.sort_unstable();
    assert_eq!(entities, [BIOLOGY, PHYSICS]);

    // An unknown person: refused by the rules, even for the admin.
    check_all(
        &app,
        &[
            (ADMIN, "GET /people/999", 403),
            (CHEMISTRY_USER, "GET /people/999", 403),
        ],
    )
    .await;
}

#[tokio::test]
async fn test_get_people_parameters() {
    let (app, _) = test_app("test_get_people_parameters");

    // (person, request, ids, total)
    let cases: &[(u64, &str, &[u64], u64)] = &[
        // A page, sorted by email: admin@, biology.manager@ (4),
        // biology.user@ (5), chemistry.biology.reader@ (7),
        // chemistry.manager@ (2), chemistry.member@ (10), chemistry.user@ (3),
        // new.user@ (6), physics.manager@ (9), product.editor@ (8),
        // rproducts.reader@ (11). The total is the number of all the people
        // the person reads.
        (ADMIN, "GET /people?limit=3", &[1, 4, 5], 11),
        (ADMIN, "GET /people?limit=3&offset=3", &[2, 7, 10], 11),
        (ADMIN, "GET /people?limit=3&offset=9", &[8, 11], 11),
        (ADMIN, "GET /people?limit=3&offset=11", &[], 11),
        (CHEMISTRY_USER, "GET /people?limit=2&offset=2", &[3, 10], 6),
        // The filters, within what the person reads: an entity, the email, a
        // part of the email.
        (ADMIN, "GET /people?entity=2", &[4, 5, 7, 9], 4),
        // chemistry.biology.reader, whom chemistry.user reads as a person of
        // Chemistry, is a member of Biology too.
        (CHEMISTRY_USER, "GET /people?entity=2", &[7], 1),
        (
            ADMIN,
            "GET /people?person_email=new.user@example.com",
            &[6],
            1,
        ),
        (ADMIN, "GET /people?search=chemistry", &[2, 3, 7, 10], 4),
        (BIOLOGY_USER, "GET /people?search=chemistry", &[7], 1),
    ];
    for (person_id, request, expected, total) in cases {
        assert_eq!(
            people(&app, *person_id, request).await,
            (expected.to_vec(), *total),
            "{person_id} {request}"
        );
    }

    // The order: by email, descending.
    let body = check(&app, ADMIN, "GET /people?order=desc", None, 200).await;
    assert_eq!(ids(&body, "person_id"), [11, 8, 9, 6, 3, 10, 2, 7, 5, 4, 1]);

    // Invalid values.
    check_all(
        &app,
        &[
            (ADMIN, "GET /people?limit=x", 400),
            (ADMIN, "GET /people?offset=-1", 400),
            (ADMIN, "GET /people?order=up", 400),
            (ADMIN, "GET /people?entity=x", 400),
        ],
    )
    .await;
}

#[tokio::test]
async fn test_connected_user() {
    let (app, _) = test_app("test_connected_user");

    // The person of the request, whoever they are, even with no entity.
    for person_id in PROFILES {
        let body = check(&app, person_id, "GET /connecteduser", None, 200).await;
        assert_eq!(body["person_id"], json!(person_id), "{person_id}");
    }
    let body = check(&app, ADMIN, "GET /connecteduser", None, 200).await;
    assert_eq!(body["person_email"], json!("admin@chimitheque.fr"));
    assert_eq!(body["is_admin"], json!(true));

    // An unknown person, which the authentication never sends: no person.
    check_all(&app, &[(999, "GET /connecteduser", 403)]).await;
}

#[tokio::test]
async fn test_create_person_permissions() {
    let (app, state) = test_app("test_create_person_permissions");
    let before = all_people(&state);

    // (person, entities, status)
    for (person_id, entity_ids, status) in [
        // An admin, or a manager in their entities, or with no entity.
        (ADMIN, &[BIOLOGY][..], 200),
        (CHEMISTRY_MANAGER, &[CHEMISTRY], 200),
        (CHEMISTRY_MANAGER, &[], 200),
        (BIOLOGY_MANAGER, &[BIOLOGY], 200),
        (PHYSICS_MANAGER, &[PHYSICS], 200),
        // A manager, in another entity, even one they are a member of.
        (CHEMISTRY_MANAGER, &[BIOLOGY], 400),
        (PHYSICS_MANAGER, &[BIOLOGY], 400),
        // Not a manager.
        (CHEMISTRY_USER, &[CHEMISTRY], 403),
        (BIOLOGY_USER, &[BIOLOGY], 403),
        (CHEMISTRY_BIOLOGY_READER, &[CHEMISTRY], 403),
        (PRODUCT_EDITOR, &[CHEMISTRY], 403),
        (MEMBER, &[CHEMISTRY], 403),
        (RPRODUCTS_READER, &[CHEMISTRY], 403),
        (NEW_USER, &[], 403),
    ] {
        let email = format!("new.{person_id}.{}@example.com", entity_ids.len());
        let body = person(&email, entity_ids, &[]);
        check(&app, person_id, "POST /people", Some(body), status).await;
    }

    // The five allowed.
    assert_eq!(all_people(&state), before + 5);
}

#[tokio::test]
async fn test_create_person_content() {
    let (app, state) = test_app("test_create_person_content");

    // A member of Chemistry with its permissions, by its manager; the email
    // trimmed and lowercase.
    let body = person(
        "  Alice@Example.com ",
        &[CHEMISTRY],
        &[W_STORAGES_CHEMISTRY, W_PRODUCTS, R_RPRODUCTS],
    );
    let id = check(&app, CHEMISTRY_MANAGER, "POST /people", Some(body), 200).await;
    let alice = id.as_u64().unwrap();
    assert_eq!(email(&state, alice).as_deref(), Some("alice@example.com"));
    assert_eq!(memberships(&state, alice), [CHEMISTRY]);
    assert_eq!(
        grants(&state, alice),
        owned(&[W_PRODUCTS, R_RPRODUCTS, W_STORAGES_CHEMISTRY])
    );
    assert_people(
        &app,
        CHEMISTRY_USER,
        &format!("GET /people/{alice}"),
        &[alice],
    )
    .await;

    // w includes r: one permission per item and entity.
    let body = person(
        "bob@example.com",
        &[CHEMISTRY],
        &[R_STORAGES_CHEMISTRY, W_STORAGES_CHEMISTRY],
    );
    check(&app, ADMIN, "POST /people", Some(body), 200).await;
    let bob = id_of_email(&state, "bob@example.com");
    assert_eq!(grants(&state, bob), owned(&[W_STORAGES_CHEMISTRY]));

    // An entity given twice: one membership.
    let body = person("erin@example.com", &[CHEMISTRY, CHEMISTRY], &[]);
    check(&app, ADMIN, "POST /people", Some(body), 200).await;
    let erin = id_of_email(&state, "erin@example.com");
    assert_eq!(memberships(&state, erin), [CHEMISTRY]);
}

#[tokio::test]
async fn test_create_person_invalid_data() {
    let (app, state) = test_app("test_create_person_invalid_data");
    let before = all_people(&state);

    // The data checks, the references and the saving rules, as (case, body).
    let mut managed = person("alice@example.com", &[CHEMISTRY], &[]);
    managed["managed_entities"] = json!([{"entity_id": CHEMISTRY, "entity_name": ""}]);
    for (case, body) in [
        ("invalid email", person("alice", &[CHEMISTRY], &[])),
        (
            "existing email",
            person("Chemistry.User@example.com", &[CHEMISTRY], &[]),
        ),
        ("unknown entity", person("alice@example.com", &[999], &[])),
        (
            "permission on an unknown entity",
            person(
                "alice@example.com",
                &[CHEMISTRY],
                &[("r", "storages", Some(999))],
            ),
        ),
        (
            "storages without entity",
            person(
                "alice@example.com",
                &[CHEMISTRY],
                &[("r", "storages", None)],
            ),
        ),
        (
            "r on the products",
            person(
                "alice@example.com",
                &[CHEMISTRY],
                &[("r", "products", None)],
            ),
        ),
        (
            "w on the rproducts",
            person(
                "alice@example.com",
                &[CHEMISTRY],
                &[("w", "rproducts", None)],
            ),
        ),
        (
            "products of an entity",
            person(
                "alice@example.com",
                &[CHEMISTRY],
                &[("w", "products", Some(1))],
            ),
        ),
        // Managers are set on the entities.
        ("managed entities", managed),
        // The permissions outside the entities of the person.
        (
            "storages of an entity the person is not a member of",
            person(
                "alice@example.com",
                &[CHEMISTRY],
                &[R_STORAGES_BIOLOGY, W_PRODUCTS],
            ),
        ),
        (
            "a permission without entity",
            person("alice@example.com", &[], &[W_PRODUCTS]),
        ),
        // The memberships and the permissions are required.
        (
            "no entities",
            json!({"person_email": "alice@example.com", "permissions": []}),
        ),
        (
            "no permissions",
            json!({"person_email": "alice@example.com", "entities": []}),
        ),
        // An id, which would update the admin.
        ("an id", {
            let mut body = person("alice@example.com", &[], &[]);
            body["person_id"] = json!(ADMIN);
            body
        }),
    ] {
        // Printed with the output of the test when it fails.
        println!("{case}");
        check(&app, ADMIN, "POST /people", Some(body), 400).await;
    }

    // A body that can not be read into a person: rejected by axum, see
    // TESTS.md.
    let mut body = person("alice@example.com", &[CHEMISTRY], &[W_PRODUCTS]);
    body["permissions"][0]["permission_name"] = json!("x");
    check(&app, ADMIN, "POST /people", Some(body), 422).await;

    // Nothing written: the admin unchanged.
    assert_eq!(all_people(&state), before);
    assert_eq!(
        email(&state, ADMIN).as_deref(),
        Some("admin@chimitheque.fr")
    );
}

#[tokio::test]
async fn test_update_person_permissions() {
    let (app, state) = test_app("test_update_person_permissions");

    // The bodies keep the stored entities and permissions, the checks of the
    // saved data are tested by test_update_person_checks.
    let user = person(
        "chemistry.user@example.com",
        &[CHEMISTRY],
        &[W_STORAGES_CHEMISTRY],
    );
    let editor = person("product.editor@example.com", &[CHEMISTRY], &[W_PRODUCTS]);
    let reader = person(
        "chemistry.biology.reader@example.com",
        &[CHEMISTRY, BIOLOGY],
        &[R_STORAGES_CHEMISTRY, R_STORAGES_BIOLOGY],
    );
    let new_user = person("new.user@example.com", &[], &[]);
    let biology_user = person(
        "biology.user@example.com",
        &[BIOLOGY],
        &[("r", "storages", Some(BIOLOGY)), R_RPRODUCTS],
    );
    let chemistry_manager = person("chemistry.manager@example.com", &[CHEMISTRY], &[]);
    let biology_manager = person("biology.manager@example.com", &[BIOLOGY], &[]);
    let admin = person("admin@chimitheque.fr", &[], &[]);

    // (person, updated person, body, status)
    for (person_id, updated_id, body, status) in [
        // An admin, for anybody but an admin.
        (ADMIN, CHEMISTRY_USER, &user, 200),
        (ADMIN, CHEMISTRY_MANAGER, &chemistry_manager, 200),
        // A manager, for the people of their entities, and the people with
        // no entity.
        (CHEMISTRY_MANAGER, PRODUCT_EDITOR, &editor, 200),
        (CHEMISTRY_MANAGER, CHEMISTRY_BIOLOGY_READER, &reader, 200),
        (BIOLOGY_MANAGER, NEW_USER, &new_user, 200),
        // Not for the people of the other entities, nor another manager.
        (CHEMISTRY_MANAGER, BIOLOGY_USER, &biology_user, 403),
        (PHYSICS_MANAGER, BIOLOGY_USER, &biology_user, 403),
        (CHEMISTRY_MANAGER, BIOLOGY_MANAGER, &biology_manager, 403),
        // Not yourself, nor an admin.
        (
            CHEMISTRY_MANAGER,
            CHEMISTRY_MANAGER,
            &chemistry_manager,
            403,
        ),
        (CHEMISTRY_USER, CHEMISTRY_USER, &user, 403),
        (CHEMISTRY_MANAGER, ADMIN, &admin, 403),
        (ADMIN, ADMIN, &admin, 403),
        // Not a manager.
        (CHEMISTRY_USER, PRODUCT_EDITOR, &editor, 403),
        (CHEMISTRY_BIOLOGY_READER, PRODUCT_EDITOR, &editor, 403),
        (NEW_USER, CHEMISTRY_USER, &user, 403),
        // An unknown person: refused by the rules, even for the admin.
        (ADMIN, 999, &user, 403),
    ] {
        let request = format!("PUT /people/{updated_id}");
        check(&app, person_id, &request, Some(body.clone()), status).await;
    }

    // The allowed updates kept the entities and permissions.
    assert_eq!(
        memberships(&state, CHEMISTRY_BIOLOGY_READER),
        [CHEMISTRY, BIOLOGY]
    );
    assert_eq!(
        grants(&state, CHEMISTRY_BIOLOGY_READER),
        owned(&[R_STORAGES_CHEMISTRY, R_STORAGES_BIOLOGY])
    );
    assert_eq!(grants(&state, PRODUCT_EDITOR), owned(&[W_PRODUCTS]));
    assert_eq!(memberships(&state, CHEMISTRY_MANAGER), [CHEMISTRY]);
}

#[tokio::test]
async fn test_update_person_checks() {
    let (app, state) = test_app("test_update_person_checks");

    // (person, updated person, body, status), applied in order.
    let mut managed = person("product.editor@example.com", &[CHEMISTRY], &[W_PRODUCTS]);
    managed["managed_entities"] = json!([{"entity_id": CHEMISTRY, "entity_name": ""}]);
    for (case, person_id, updated_id, body, status) in [
        // A manager changes the permissions of a person of their entity, on
        // its storages and on the products.
        (
            "storages and products of a managed entity",
            CHEMISTRY_MANAGER,
            PRODUCT_EDITOR,
            person(
                "product.editor@example.com",
                &[CHEMISTRY],
                &[W_STORAGES_CHEMISTRY, R_RPRODUCTS],
            ),
            200,
        ),
        // Not the memberships or the storages permissions of the other
        // entities.
        (
            "membership of another entity",
            CHEMISTRY_MANAGER,
            PRODUCT_EDITOR,
            person(
                "product.editor@example.com",
                &[CHEMISTRY, BIOLOGY],
                &[W_STORAGES_CHEMISTRY, R_RPRODUCTS],
            ),
            400,
        ),
        (
            "storages of another entity",
            CHEMISTRY_MANAGER,
            CHEMISTRY_BIOLOGY_READER,
            person(
                "chemistry.biology.reader@example.com",
                &[CHEMISTRY, BIOLOGY],
                &[R_STORAGES_CHEMISTRY],
            ),
            400,
        ),
        // The managers are set on the entities, and have no permission on
        // the products.
        ("managed entities", ADMIN, PRODUCT_EDITOR, managed, 400),
        (
            "a manager with a permission on the products",
            ADMIN,
            CHEMISTRY_MANAGER,
            person("chemistry.manager@example.com", &[CHEMISTRY], &[W_PRODUCTS]),
            400,
        ),
        // The email of another person.
        (
            "existing email",
            ADMIN,
            PRODUCT_EDITOR,
            person("chemistry.user@example.com", &[CHEMISTRY], &[]),
            400,
        ),
        // Removed from their entity, by the admin: with their permissions
        // there, not without.
        (
            "removed from the entity, with its permissions",
            ADMIN,
            CHEMISTRY_USER,
            person("chemistry.user@example.com", &[], &[W_STORAGES_CHEMISTRY]),
            400,
        ),
        (
            "removed from the entity",
            ADMIN,
            CHEMISTRY_USER,
            person("chemistry.user@example.com", &[], &[]),
            200,
        ),
        // Without their entities and permissions, or with the id of another
        // person.
        (
            "without entities and permissions",
            CHEMISTRY_MANAGER,
            CHEMISTRY_BIOLOGY_READER,
            json!({"person_email": "chemistry.biology.reader@example.com"}),
            400,
        ),
        (
            "the id of another person",
            ADMIN,
            PRODUCT_EDITOR,
            {
                let mut body = person("product.editor@example.com", &[CHEMISTRY], &[]);
                body["person_id"] = json!(CHEMISTRY_USER);
                body
            },
            400,
        ),
        // A new email.
        (
            "new email",
            ADMIN,
            BIOLOGY_USER,
            person(
                "Biology.User2@example.com",
                &[BIOLOGY],
                &[R_STORAGES_BIOLOGY, R_RPRODUCTS],
            ),
            200,
        ),
        // A manager, member of an entity they do not manage: the storages
        // permissions there, not on their managed entity.
        (
            "a manager, on the storages of another entity",
            ADMIN,
            CHEMISTRY_MANAGER,
            person(
                "chemistry.manager@example.com",
                &[CHEMISTRY, BIOLOGY],
                &[R_STORAGES_BIOLOGY],
            ),
            200,
        ),
        (
            "a manager, on the storages of their entity",
            ADMIN,
            CHEMISTRY_MANAGER,
            person(
                "chemistry.manager@example.com",
                &[CHEMISTRY, BIOLOGY],
                &[R_STORAGES_BIOLOGY, W_STORAGES_CHEMISTRY],
            ),
            400,
        ),
    ] {
        println!("{case}");
        let request = format!("PUT /people/{updated_id}");
        check(&app, person_id, &request, Some(body), status).await;
    }

    assert_eq!(
        grants(&state, PRODUCT_EDITOR),
        owned(&[R_RPRODUCTS, W_STORAGES_CHEMISTRY])
    );
    assert_eq!(memberships(&state, PRODUCT_EDITOR), [CHEMISTRY]);
    assert_eq!(
        email(&state, PRODUCT_EDITOR).as_deref(),
        Some("product.editor@example.com")
    );
    assert_eq!(
        grants(&state, CHEMISTRY_BIOLOGY_READER),
        owned(&[R_STORAGES_CHEMISTRY, R_STORAGES_BIOLOGY])
    );
    assert_eq!(
        grants(&state, CHEMISTRY_MANAGER),
        owned(&[R_STORAGES_BIOLOGY])
    );
    assert_eq!(memberships(&state, CHEMISTRY_MANAGER), [CHEMISTRY, BIOLOGY]);
    assert_eq!(memberships(&state, CHEMISTRY_USER), [0u64; 0]);
    assert_eq!(grants(&state, CHEMISTRY_USER), []);
    assert_eq!(
        email(&state, BIOLOGY_USER).as_deref(),
        Some("biology.user2@example.com")
    );
}

#[tokio::test]
async fn test_delete_person() {
    let (app, state) = test_app("test_delete_person");

    check_all(
        &app,
        &[
            // The admin only.
            (CHEMISTRY_MANAGER, "DELETE /people/3", 403),
            (CHEMISTRY_USER, "DELETE /people/8", 403),
            (NEW_USER, "DELETE /people/3", 403),
            // Not yourself, an admin, or a manager.
            (ADMIN, "DELETE /people/1", 403),
            (ADMIN, "DELETE /people/2", 403),
            // Allowed.
            (ADMIN, "DELETE /people/3", 200),
            (ADMIN, "DELETE /people/6", 200),
            // An unknown person.
            (ADMIN, "DELETE /people/999", 400),
        ],
    )
    .await;

    // chemistry.user deleted, with their memberships and permissions; their
    // storages are given to the admin.
    for person_id in [CHEMISTRY_USER, NEW_USER] {
        assert!(email(&state, person_id).is_none(), "{person_id}");
    }
    assert_eq!(memberships(&state, CHEMISTRY_USER), [0u64; 0]);
    assert_eq!(grants(&state, CHEMISTRY_USER), []);
    assert_eq!(
        count(&state, "SELECT COUNT(*) FROM storage WHERE person = 3"),
        0
    );
    assert_eq!(
        count(
            &state,
            "SELECT COUNT(*) FROM storage WHERE storage_id IN (1, 2, 3) AND person = 1"
        ),
        3
    );
    assert!(email(&state, CHEMISTRY_MANAGER).is_some());
}
