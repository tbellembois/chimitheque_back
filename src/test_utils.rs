//! Test helpers: an application state on an in-memory database, and requests
//! sent to a router as a person.
//!
//! The tests send requests to [`api_routes`](crate::api_routes) with the
//! person id header, as `authenticate_middleware` sets it after checking the
//! token: the `authorize` rules and the handlers run as in production.
//!
//! Never set `BYPASS_AUTH` in a test: the environment is shared by the tests
//! running in parallel, and the requests of the others would come from the
//! admin.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::{num::NonZeroU32, sync::Arc};

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Method, Request, StatusCode},
};
use chimitheque_defines::CHIMITHEQUE_PERSON_ID_HEADER;
use dashmap::DashMap;
use governor::{Quota, RateLimiter};
use r2d2_sqlite::SqliteConnectionManager;
use rusqlite::Connection;
use tokio::sync::Mutex;
use tower::ServiceExt;

use crate::{appstate::AppState, connection_init};

/// Returns a state on a new in-memory database, with the tables and the base
/// data: person 1 is the admin. `name` must be unique among the tests running
/// at the same time, e.g. the test name: the pool connections share the
/// database by its name.
pub(crate) fn test_state(name: &str) -> AppState {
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
pub(crate) fn test_state_with_fixture(name: &str) -> AppState {
    let state = test_state(name);
    chimitheque_db::test_utils::load_test_fixture(&state.db_connection_pool.get().unwrap());
    state
}

/// Runs the SQL statements on the database of the state, e.g. to add people.
pub(crate) fn execute_batch(state: &AppState, sql: &str) {
    state
        .db_connection_pool
        .get()
        .unwrap()
        .execute_batch(sql)
        .unwrap();
}

/// Sends a request to the router, with the person id header when `person_id`
/// is set (a number, or anything else to test an invalid header), and a JSON
/// body when `body` is set. Returns the status and the JSON body of the
/// response, or its text as a JSON string when it is not JSON, or `Null` when
/// it is empty.
pub(crate) async fn send(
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
