//! Helpers of the integration tests: an application state on an in-memory database, and requests
//! sent to a router as a person.
//!
//! The tests send requests to [`api_routes`] with the
//! person id header, as `authenticate_middleware` sets it after checking the
//! token: the `authorize` rules and the handlers run as in production.
//!
//! Never set `BYPASS_AUTH` in a test: the environment is shared by the tests
//! running in parallel, and the requests of the others would come from the
//! admin.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Each test file uses some of the helpers.
#![allow(dead_code)]

use std::{num::NonZeroU32, sync::Arc};

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Method, Request, StatusCode},
};
use chimitheque_db::test_utils::profiles::*;
use chimitheque_defines::CHIMITHEQUE_PERSON_ID_HEADER;
use dashmap::DashMap;
use governor::{Quota, RateLimiter};
use r2d2_sqlite::SqliteConnectionManager;
use rusqlite::Connection;
use tokio::sync::Mutex;
use tower::ServiceExt;

use chimitheque_back::{api_routes, appstate::AppState, connection_init};

/// Returns a state on a new in-memory database, with the tables and the base
/// data: person 1 is the admin. `name` must be unique among the tests running
/// at the same time, e.g. the test name: the pool connections share the
/// database by its name.
pub fn test_state(name: &str) -> AppState {
    unsafe {
        std::env::set_var("SQLITE_EXTENSION_DIR", "src/extensions");
    };

    // The database lives as long as one connection is open: the pool keeps
    // them open.
    let manager = SqliteConnectionManager::file(format!("file:{name}?mode=memory&cache=shared"))
        .with_init(|conn: &mut Connection| connection_init(conn, false));
    let db_connection_pool = r2d2::Pool::builder().max_size(4).build(manager).unwrap();

    let mut db_connection = db_connection_pool.get().unwrap();
    chimitheque_db::init::create_tables(&mut db_connection).unwrap();
    chimitheque_db::init::populate_db_with_base_data(&mut db_connection).unwrap();

    AppState {
        db_connection_pool: Arc::new(db_connection_pool),
        rate_limiter: Arc::new(RateLimiter::direct(Quota::per_second(
            NonZeroU32::new(5).unwrap(),
        ))),
        keycloak_base_url: String::new(),
        keycloak_client_id: String::new(),
        keycloak_realm: String::new(),
        pkce_store: Arc::new(Mutex::new(DashMap::new())),
    }
}

/// Returns [`test_state`] with the test fixture of `chimitheque_db`: its
/// entities, people, store locations, products and storages, used with the
/// profiles of `chimitheque_db::test_utils::profiles`.
pub fn test_state_with_fixture(name: &str) -> AppState {
    let state = test_state(name);
    chimitheque_db::test_utils::load_test_fixture(&state.db_connection_pool.get().unwrap());
    state
}

/// Runs the SQL statements on the database of the state, e.g. to add people.
pub fn execute_batch(state: &AppState, sql: &str) {
    state
        .db_connection_pool
        .get()
        .unwrap()
        .execute_batch(sql)
        .unwrap();
}

/// A member of Chemistry with no permission, added by [`test_app`].
pub const MEMBER: u64 = 10;
/// A member of Chemistry with r on the rproducts only, added by [`test_app`].
pub const RPRODUCTS_READER: u64 = 11;

/// The profiles of the fixture, with the ones added by [`test_app`].
pub const PROFILES: [u64; 11] = [
    ADMIN,
    CHEMISTRY_MANAGER,
    CHEMISTRY_USER,
    BIOLOGY_MANAGER,
    BIOLOGY_USER,
    NEW_USER,
    CHEMISTRY_BIOLOGY_READER,
    PRODUCT_EDITOR,
    PHYSICS_MANAGER,
    MEMBER,
    RPRODUCTS_READER,
];

/// Returns the router and its state on a new database with the fixture, and
/// the user permissions the fixture has no profile for: [`MEMBER`] and
/// [`RPRODUCTS_READER`]. `name` must be unique, as for [`test_state`].
pub fn test_app(name: &str) -> (Router, AppState) {
    let state = test_state_with_fixture(name);
    execute_batch(
        &state,
        &format!(
            "INSERT INTO person (person_id, person_email) VALUES
               ({MEMBER}, 'chemistry.member@example.com'),
               ({RPRODUCTS_READER}, 'rproducts.reader@example.com');
             INSERT INTO personentities (personentities_person_id, personentities_entity_id)
               VALUES ({MEMBER}, 1), ({RPRODUCTS_READER}, 1);
             INSERT INTO permission (person, permission_name, permission_item, permission_entity)
               VALUES ({RPRODUCTS_READER}, 'r', 'rproducts', NULL);"
        ),
    );
    (api_routes(&state).with_state(state.clone()), state)
}

/// Returns the first column of the first row of the query, e.g. a count.
pub fn count(state: &AppState, sql: &str) -> i64 {
    state
        .db_connection_pool
        .get()
        .unwrap()
        .query_row(sql, [], |row| row.get(0))
        .unwrap()
}

/// Returns the id selected by the query, e.g. of a base data row by its label.
pub fn id_of(state: &AppState, sql: &str) -> u64 {
    state
        .db_connection_pool
        .get()
        .unwrap()
        .query_row(sql, [], |row| row.get(0))
        .unwrap()
}

/// A unit, as a client sends it: its type is read from the database by the
/// handlers, whatever the body says.
pub fn unit(unit_id: u64, unit_type: &str) -> serde_json::Value {
    serde_json::json!({"unit_id": unit_id, "unit_label": "x", "unit_multiplier": 1.0, "unit_type": unit_type, "unit": null})
}

/// Sends the request, written as "METHOD /uri", as the person, and checks the
/// status of the response. Returns its body.
pub async fn check(
    app: &Router,
    person_id: u64,
    request: &str,
    body: Option<serde_json::Value>,
    status: u16,
) -> serde_json::Value {
    let (method, uri) = request.split_once(' ').unwrap();
    let method = Method::from_bytes(method.as_bytes()).unwrap();
    let (response_status, response) =
        send(app, Some(&person_id.to_string()), method, uri, body).await;
    assert_eq!(
        response_status.as_u16(),
        status,
        "{person_id} {request}: {response}"
    );
    response
}

/// [`check`] for requests with no body, as (person, request, status).
pub async fn check_all(app: &Router, cases: &[(u64, &str, u16)]) {
    for (person_id, request, status) in cases {
        check(app, *person_id, request, None, *status).await;
    }
}

/// The ids of the items of a listing `[items, total]`, in its order.
pub fn ids(body: &serde_json::Value, id_field: &str) -> Vec<u64> {
    body[0]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item[id_field].as_u64().unwrap())
        .collect()
}

/// Gets the listing as the person, checking it is allowed. Returns the sorted
/// ids of its items and its total.
pub async fn listing(
    app: &Router,
    person_id: u64,
    request: &str,
    id_field: &str,
) -> (Vec<u64>, u64) {
    let body = check(app, person_id, request, None, 200).await;
    let mut ids = ids(&body, id_field);
    ids.sort_unstable();
    (ids, body[1].as_u64().unwrap())
}

/// Sends a request to the router, with the person id header when `person_id`
/// is set (a number, or anything else to test an invalid header), and a JSON
/// body when `body` is set. Returns the status and the JSON body of the
/// response, or its text as a JSON string when it is not JSON, or `Null` when
/// it is empty.
pub async fn send(
    app: &Router,
    person_id: Option<&str>,
    method: Method,
    uri: &str,
    body: Option<serde_json::Value>,
) -> (StatusCode, serde_json::Value) {
    let mut request = Request::builder().method(method).uri(uri);
    if let Some(person_id) = person_id {
        request = request.header(CHIMITHEQUE_PERSON_ID_HEADER, person_id);
    }
    let request = match body {
        Some(body) => request
            .header("content-type", "application/json")
            .body(Body::from(body.to_string())),
        None => request.body(Body::empty()),
    }
    .unwrap();

    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let body = if bytes.is_empty() {
        serde_json::Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap_or_else(|_| {
            serde_json::Value::String(String::from_utf8_lossy(&bytes).into_owned())
        })
    };

    (status, body)
}
