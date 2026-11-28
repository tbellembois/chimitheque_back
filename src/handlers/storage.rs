use axum::{
    Json,
    extract::{Path, State},
    http::HeaderMap,
};
use axum_extra::extract::Query;
use chimitheque_types::{person::Person, storage::Storage};
use serde::{Deserialize, Serialize};
use tracing::info;

use crate::{
    AppState,
    authorization::{
        refuse_unless_can_store_product, refuse_unless_can_write_storages_in,
        refuse_unless_store_location_can_store,
    },
    axumrequestfilter::AxumRequestFilter,
    errors::AppError,
    utils::{
        get_chimitheque_person_id_from_headers, get_unit_types, refuse_if,
        refuse_missing_references,
    },
};

pub async fn get_storages(
    State(state): State<AppState>,
    headers: HeaderMap,
    axum_request_filter: AxumRequestFilter,
) -> Result<Json<(Vec<Storage>, usize)>, AppError> {
    info!("get_storages");

    let request_filter = axum_request_filter.0;

    // Get the chimitheque_person_id.
    let chimitheque_person_id = match get_chimitheque_person_id_from_headers(&headers) {
        Ok(chimitheque_person_id) => chimitheque_person_id,
        Err(err) => return Err(err),
    };

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let db_connection = db_connection_pool.get().unwrap();

    let mayerr_storages = chimitheque_db::storage::get_storages(
        &db_connection,
        request_filter,
        chimitheque_person_id,
    );

    match mayerr_storages {
        Ok(storages) => Ok(Json(storages)),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}

#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct GetStoragesOldResponse {
    rows: Vec<Storage>,
    total: usize,
}

pub async fn get_storages_old(
    State(state): State<AppState>,
    headers: HeaderMap,
    axum_request_filter: AxumRequestFilter,
) -> Result<Json<Box<dyn erased_serde::Serialize>>, AppError> {
    info!("get_storages_old");

    let request_filter = axum_request_filter.0;

    // Get the chimitheque_person_id.
    let chimitheque_person_id = match get_chimitheque_person_id_from_headers(&headers) {
        Ok(chimitheque_person_id) => chimitheque_person_id,
        Err(err) => return Err(err),
    };

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let db_connection = db_connection_pool.get().unwrap();

    let mayerr_storages = chimitheque_db::storage::get_storages(
        &db_connection,
        request_filter.clone(),
        chimitheque_person_id,
    );

    // hack: request_filter.limit == Some(1) -> QRCode scanner
    if request_filter.id.is_none() || request_filter.limit == Some(1) {
        match mayerr_storages {
            Ok(storages) => Ok(Json(Box::new(GetStoragesOldResponse {
                rows: storages.0,
                total: storages.1,
            }))),
            Err(err) => Err(AppError::Database(err.to_string())),
        }
    } else {
        match mayerr_storages {
            Ok(storages) => Ok(Json(Box::new(storages.0.first().unwrap().to_owned()))),
            Err(err) => Err(AppError::Database(err.to_string())),
        }
    }
}

#[derive(Deserialize)]
pub struct CreateUpdateStorageQueryParameters {
    #[serde(default = "default_nb_items")]
    nb_items: u64,
    #[serde(default)]
    identical_barecode: bool,
}

fn default_nb_items() -> u64 {
    1
}

#[derive(Deserialize)]
pub struct CreateUpdateStoragePathParameters {
    #[serde(default)]
    id: u64,
}

pub async fn create_update_storage(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(mut query_params): Query<CreateUpdateStorageQueryParameters>,
    Path(path_params): Path<CreateUpdateStoragePathParameters>,
    Json(storage): Json<Storage>,
) -> Result<Json<Vec<u64>>, AppError> {
    info!("create_update_storage: {}", storage);

    // Get the chimitheque_person_id.
    let chimitheque_person_id = match get_chimitheque_person_id_from_headers(&headers) {
        Ok(chimitheque_person_id) => chimitheque_person_id,
        Err(err) => return Err(err),
    };

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let mut db_connection = db_connection_pool.get().unwrap();

    // Sanitize and validate the storage.
    let mut storage = storage.clone();
    if let Err(err) = storage.sanitize_and_validate() {
        return Err(AppError::InputValidation(err.to_string()));
    }

    // Check the unit types against the database, not the request.
    let unit_types = get_unit_types(&db_connection)?;
    if let Err(err) = storage.validate_unit_types(|unit_id| unit_types.get(&unit_id).copied()) {
        return Err(AppError::InputValidation(err.to_string()));
    }

    // Set storage person.
    storage.person = Person {
        person_id: Some(chimitheque_person_id),
        ..Default::default()
    };

    // update?
    if path_params.id > 0 {
        storage.storage_id = Some(path_params.id);
        refuse_history(&db_connection, path_params.id)?;
    }

    // Ensure nb_items not zero.
    if query_params.nb_items == 0 {
        query_params.nb_items = 1;
    }
    check_nb_items(path_params.id > 0, query_params.nb_items)?;

    refuse_missing_references(
        &db_connection,
        &chimitheque_db::storage::storage_references(&storage),
    )?;

    // The storage is written in the entity of its store location.
    if let Some(store_location_id) = storage.store_location.store_location_id {
        refuse_unless_can_write_storages_in(
            &db_connection,
            chimitheque_person_id,
            store_location_id,
        )?;

        // A new storage, or a storage moved, goes in a store location that can
        // store: a store location that can not store any more keeps its
        // storages.
        let stored_store_location_id = match storage.storage_id {
            Some(storage_id) => {
                chimitheque_db::storage::storage_store_location_id(&db_connection, storage_id)
                    .map_err(|err| AppError::Database(err.to_string()))?
            }
            None => None,
        };
        if stored_store_location_id != Some(store_location_id) {
            refuse_unless_store_location_can_store(&db_connection, store_location_id)?;
        }
    }

    // A restricted product is stored by the people who can read it.
    if let Some(product_id) = storage.product.product_id {
        refuse_unless_can_store_product(&db_connection, chimitheque_person_id, product_id)?;
    }

    let mayerr_storage_id = chimitheque_db::storage::create_update_storage(
        &mut db_connection,
        storage,
        query_params.nb_items,
        query_params.identical_barecode,
    );

    match mayerr_storage_id {
        Ok(storage_id) => Ok(Json(storage_id)),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}

pub async fn delete_storage(
    State(state): State<AppState>,
    Path(id): Path<u64>,
) -> Result<(), AppError> {
    info!("delete_storage: {}", id);

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let mut db_connection = db_connection_pool.get().unwrap();

    refuse_history(&db_connection, id)?;

    match chimitheque_db::storage::delete_storage(&mut db_connection, id) {
        Ok(()) => Ok(()),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}

pub async fn export_storages(
    State(state): State<AppState>,
    headers: HeaderMap,
    axum_request_filter: AxumRequestFilter,
) -> Result<String, AppError> {
    info!("export_storages");

    let request_filter = axum_request_filter.0;

    // Get the chimitheque_person_id.
    let chimitheque_person_id = match get_chimitheque_person_id_from_headers(&headers) {
        Ok(chimitheque_person_id) => chimitheque_person_id,
        Err(err) => return Err(err),
    };

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let db_connection = db_connection_pool.get().unwrap();

    let mayerr_storages = chimitheque_db::storage::export_storages(
        &db_connection,
        request_filter,
        chimitheque_person_id,
    );

    match mayerr_storages {
        Ok(storages) => Ok(storages),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}

pub async fn archive_storage(
    State(state): State<AppState>,
    Path(id): Path<u64>,
) -> Result<(), AppError> {
    info!("archive_storage: {}", id);

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let mut db_connection = db_connection_pool.get().unwrap();

    refuse_history(&db_connection, id)?;

    match chimitheque_db::storage::archive_storage(&mut db_connection, id) {
        Ok(()) => Ok(()),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}

pub async fn unarchive_storage(
    State(state): State<AppState>,
    Path(id): Path<u64>,
) -> Result<(), AppError> {
    info!("unarchive_storage: {}", id);

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let mut db_connection = db_connection_pool.get().unwrap();

    refuse_history(&db_connection, id)?;

    match chimitheque_db::storage::unarchive_storage(&mut db_connection, id) {
        Ok(()) => Ok(()),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}

/// Refuses a change of a history row: an earlier version of a storage.
fn refuse_history(db_connection: &rusqlite::Connection, storage_id: u64) -> Result<(), AppError> {
    refuse_if(
        chimitheque_db::storage::storage_is_history(db_connection, storage_id),
        "a storage history row can not be changed",
    )
}

/// Refuses several copies of an updated storage: an update writes one storage.
fn check_nb_items(is_update: bool, nb_items: u64) -> Result<(), AppError> {
    if is_update && nb_items > 1 {
        return Err(AppError::InputValidation(
            "nb_items must be 1 to update a storage".to_string(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::{
        api_routes,
        test_utils::{execute_batch, send, test_state_with_fixture},
    };
    use axum::{
        Router,
        http::{Method, StatusCode},
    };
    use chimitheque_db::test_utils::profiles::*;
    use chimitheque_types::unit::Unit;
    use serde_json::{Value, json};

    // See the fixture description in chimitheque_db: the store locations
    // Shelf (3) of Chemistry, Cabinet [CB] (6) of Biology; the storages 1 to 3
    // and 5 of Chemistry, 6 and 7 of Biology, 4 a history row of storage 2.
    const ROOM_101: u64 = 1;
    const CABINET_CA: u64 = 2;
    const SHELF: u64 = 3;
    const CABINET_CB: u64 = 6;
    // The restricted Acetone, stored in Cabinet [CA] (storage 5).
    const ACETONE: u64 = 4;

    #[test]
    fn test_check_nb_items() {
        assert!(check_nb_items(false, 5).is_ok());
        assert!(check_nb_items(true, 1).is_ok());
        assert!(matches!(
            check_nb_items(true, 2),
            Err(AppError::InputValidation(_))
        ));
    }

    /// The router on a new database with the fixture.
    fn app(name: &str) -> (Router, AppState) {
        let state = test_state_with_fixture(name);
        (api_routes(&state).with_state(state.clone()), state)
    }

    /// Sends a request as the person.
    async fn as_person(
        app: &Router,
        person_id: u64,
        method: Method,
        uri: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        send(app, Some(&person_id.to_string()), method, uri, body).await
    }

    /// A liter of sodium chloride (3), which has no storage in the fixture, in
    /// the store location.
    fn storage_body(store_location_id: u64) -> Value {
        storage_of(3, store_location_id)
    }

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

    fn count(state: &AppState, sql: &str) -> i64 {
        state
            .db_connection_pool
            .get()
            .unwrap()
            .query_row(sql, [], |row| row.get(0))
            .unwrap()
    }

    #[tokio::test]
    async fn test_create_storage() {
        let (app, state) = app("test_create_storage");

        // (person, store location, status)
        for (person_id, store_location_id, status) in [
            // Written in the entities whose storages the person writes.
            (CHEMISTRY_USER, SHELF, StatusCode::OK),
            (CHEMISTRY_MANAGER, SHELF, StatusCode::OK),
            (ADMIN, CABINET_CB, StatusCode::OK),
            // Allowed to write storages, but not in this entity.
            (CHEMISTRY_USER, CABINET_CB, StatusCode::BAD_REQUEST),
            (CHEMISTRY_MANAGER, CABINET_CB, StatusCode::BAD_REQUEST),
            // A manager of Physics, member of Biology, can not write there.
            (PHYSICS_MANAGER, CABINET_CB, StatusCode::BAD_REQUEST),
            // Reads the storages only, or no storages permission.
            (BIOLOGY_USER, CABINET_CB, StatusCode::FORBIDDEN),
            (CHEMISTRY_BIOLOGY_READER, SHELF, StatusCode::FORBIDDEN),
            (PRODUCT_EDITOR, SHELF, StatusCode::FORBIDDEN),
            (NEW_USER, SHELF, StatusCode::FORBIDDEN),
            // An unknown store location.
            (ADMIN, 99, StatusCode::BAD_REQUEST),
        ] {
            let (response_status, body) = as_person(
                &app,
                person_id,
                Method::POST,
                "/storages",
                Some(storage_body(store_location_id)),
            )
            .await;
            assert_eq!(
                response_status, status,
                "{person_id} {store_location_id}: {body}"
            );
        }
        // The three created storages, of sodium chloride.
        assert_eq!(
            count(&state, "SELECT COUNT(*) FROM storage WHERE product = 3"),
            3
        );

        // Several copies at once, with their ids.
        let (status, body) = as_person(
            &app,
            CHEMISTRY_USER,
            Method::POST,
            "/storages?nb_items=3",
            Some(storage_body(SHELF)),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body.as_array().unwrap().len(), 3);
    }

    #[tokio::test]
    async fn test_update_storage() {
        let (app, state) = app("test_update_storage");

        // (person, storage, store location, status)
        for (person_id, storage_id, store_location_id, status) in [
            (CHEMISTRY_USER, 2, SHELF, StatusCode::OK),
            // A storage of another entity.
            (CHEMISTRY_USER, 6, CABINET_CB, StatusCode::FORBIDDEN),
            (PHYSICS_MANAGER, 6, CABINET_CB, StatusCode::FORBIDDEN),
            // Moved to an entity whose storages the person does not write.
            (CHEMISTRY_USER, 2, CABINET_CB, StatusCode::BAD_REQUEST),
            // A history row can not be changed, even by the admin.
            (ADMIN, 4, SHELF, StatusCode::BAD_REQUEST),
        ] {
            let (response_status, body) = as_person(
                &app,
                person_id,
                Method::PUT,
                &format!("/storages/{storage_id}"),
                Some(storage_body(store_location_id)),
            )
            .await;
            assert_eq!(
                response_status, status,
                "{person_id} {storage_id} {store_location_id}: {body}"
            );
        }

        // An update writes one storage.
        let (status, _) = as_person(
            &app,
            CHEMISTRY_USER,
            Method::PUT,
            "/storages/2?nb_items=2",
            Some(storage_body(SHELF)),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);

        // Storage 2 is now of sodium chloride, still on the Shelf.
        assert_eq!(
            count(
                &state,
                "SELECT COUNT(*) FROM storage WHERE storage_id = 2 AND product = 3 AND store_location = 3"
            ),
            1
        );
    }

    #[tokio::test]
    async fn test_delete_archive_unarchive_storage() {
        let (app, state) = app("test_delete_archive_unarchive_storage");
        let archived = |storage_id: u64| {
            count(
                &state,
                &format!("SELECT storage_archive FROM storage WHERE storage_id = {storage_id}"),
            ) == 1
        };

        // (person, method, uri, status)
        for (person_id, method, uri, status) in [
            // Reading the storages of the entity is not enough.
            (
                BIOLOGY_USER,
                Method::DELETE,
                "/storages/6/archive",
                StatusCode::FORBIDDEN,
            ),
            (
                CHEMISTRY_USER,
                Method::DELETE,
                "/storages/6",
                StatusCode::FORBIDDEN,
            ),
            (
                PHYSICS_MANAGER,
                Method::DELETE,
                "/storages/6",
                StatusCode::FORBIDDEN,
            ),
            (
                BIOLOGY_MANAGER,
                Method::DELETE,
                "/storages/6/archive",
                StatusCode::OK,
            ),
            (
                BIOLOGY_MANAGER,
                Method::PUT,
                "/storages/6/unarchive",
                StatusCode::OK,
            ),
            (
                CHEMISTRY_USER,
                Method::DELETE,
                "/storages/1/archive",
                StatusCode::OK,
            ),
            // A history row can not be changed, even by the admin.
            (
                ADMIN,
                Method::DELETE,
                "/storages/4",
                StatusCode::BAD_REQUEST,
            ),
            (
                ADMIN,
                Method::DELETE,
                "/storages/4/archive",
                StatusCode::BAD_REQUEST,
            ),
            (
                BIOLOGY_MANAGER,
                Method::DELETE,
                "/storages/7",
                StatusCode::OK,
            ),
        ] {
            let (response_status, body) = as_person(&app, person_id, method, uri, None).await;
            assert_eq!(response_status, status, "{person_id} {uri}: {body}");
        }

        assert!(!archived(6));
        assert!(archived(1));
        assert_eq!(
            count(&state, "SELECT COUNT(*) FROM storage WHERE storage_id = 7"),
            0
        );
    }

    #[tokio::test]
    async fn test_toggle_borrowing() {
        let (app, state) = app("test_toggle_borrowing");
        let borrowings = |storage_id: u64| {
            count(
                &state,
                &format!("SELECT COUNT(*) FROM borrowing WHERE storage = {storage_id}"),
            )
        };

        // Reading the storages of the entity allows borrowing them.
        for (person_id, uri, status) in [
            (
                CHEMISTRY_BIOLOGY_READER,
                "/borrows/2?borrower_id=5",
                StatusCode::OK,
            ),
            (
                BIOLOGY_USER,
                "/borrows/2?borrower_id=5",
                StatusCode::FORBIDDEN,
            ),
            (
                PHYSICS_MANAGER,
                "/borrows/6?borrower_id=5",
                StatusCode::FORBIDDEN,
            ),
            // An unknown borrower.
            (
                CHEMISTRY_USER,
                "/borrows/3?borrower_id=999",
                StatusCode::BAD_REQUEST,
            ),
        ] {
            let (response_status, body) = as_person(&app, person_id, Method::GET, uri, None).await;
            assert_eq!(response_status, status, "{person_id} {uri}: {body}");
        }
        assert_eq!(borrowings(2), 1);
        assert_eq!(borrowings(3), 0);

        // A second toggle returns the storage.
        let (status, _) = as_person(
            &app,
            CHEMISTRY_BIOLOGY_READER,
            Method::GET,
            "/borrows/2?borrower_id=5",
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(borrowings(2), 0);
    }

    #[tokio::test]
    async fn test_get_and_export_storages() {
        let (app, _) = app("test_get_and_export_storages");

        // One storage, of an entity whose storages the person reads.
        let (status, body) = as_person(&app, BIOLOGY_USER, Method::GET, "/storages/6", None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body[0][0]["storage_id"], json!(6));
        for person_id in [CHEMISTRY_USER, PHYSICS_MANAGER] {
            let (status, _) = as_person(&app, person_id, Method::GET, "/storages/6", None).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{person_id}");
        }

        // The _old endpoint returns the same storages in another format.
        let (_, storages) = as_person(
            &app,
            CHEMISTRY_BIOLOGY_READER,
            Method::GET,
            "/storages",
            None,
        )
        .await;
        let (status, old) = as_person(
            &app,
            CHEMISTRY_BIOLOGY_READER,
            Method::GET,
            "/storages_old",
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(old["rows"], storages[0]);
        assert_eq!(old["total"], storages[1]);

        // The export: a header, and a line per storage the person reads.
        for (person_id, lines) in [(CHEMISTRY_USER, 4), (NEW_USER, 1)] {
            let (status, csv) =
                as_person(&app, person_id, Method::GET, "/exportstorages", None).await;
            assert_eq!(status, StatusCode::OK, "{person_id}");
            assert_eq!(csv.as_str().unwrap().lines().count(), lines, "{person_id}");
        }
    }

    #[tokio::test]
    async fn test_restricted_product_storages() {
        let (app, state) = app("test_restricted_product_storages");
        let requests = || {
            [
                (
                    Method::POST,
                    "/storages".to_string(),
                    Some(storage_of(ACETONE, SHELF)),
                ),
                // Another product changed to the restricted one.
                (
                    Method::PUT,
                    "/storages/2".to_string(),
                    Some(storage_of(ACETONE, SHELF)),
                ),
                // The storage 5 of the restricted product.
                (Method::GET, "/storages/5".to_string(), None),
                (
                    Method::PUT,
                    "/storages/5".to_string(),
                    Some(storage_of(ACETONE, CABINET_CA)),
                ),
                (Method::GET, "/borrows/5?borrower_id=3".to_string(), None),
                (Method::DELETE, "/storages/5/archive".to_string(), None),
                (Method::PUT, "/storages/5/unarchive".to_string(), None),
            ]
        };

        // Writing the storages of Chemistry is not enough: refused by the
        // rules (403) for the storage 5, by the body check (400) otherwise.
        let delete = (Method::DELETE, "/storages/5".to_string(), None);
        for (method, uri, body) in requests().into_iter().chain([delete.clone()]) {
            let (status, response) =
                as_person(&app, CHEMISTRY_USER, method.clone(), &uri, body).await;
            let expected = if uri.starts_with("/storages/5") || uri.starts_with("/borrows/5") {
                StatusCode::FORBIDDEN
            } else {
                StatusCode::BAD_REQUEST
            };
            assert_eq!(status, expected, "{method} {uri}: {response}");
        }
        assert_eq!(
            count(&state, "SELECT COUNT(*) FROM storage WHERE product = 4"),
            1
        );

        // With r on the rproducts, and for a manager by their role: allowed.
        execute_batch(
            &state,
            "INSERT INTO permission (person, permission_name, permission_item, permission_entity)
             VALUES (3, 'r', 'rproducts', NULL);",
        );
        for person_id in [CHEMISTRY_USER, CHEMISTRY_MANAGER] {
            // A storage borrowed is returned by the next toggle.
            execute_batch(&state, "DELETE FROM borrowing WHERE storage = 5;");
            for (method, uri, body) in requests() {
                let (status, response) =
                    as_person(&app, person_id, method.clone(), &uri, body).await;
                assert_eq!(
                    status,
                    StatusCode::OK,
                    "{person_id} {method} {uri}: {response}"
                );
            }
        }
        let (method, uri, body) = delete;
        let (status, response) = as_person(&app, CHEMISTRY_USER, method, &uri, body).await;
        assert_eq!(status, StatusCode::OK, "{response}");

        // The two Acetone storages created, storage 2 changed to it, and
        // storage 5 deleted.
        assert_eq!(
            count(
                &state,
                "SELECT COUNT(*) FROM storage WHERE product = 4 AND storage IS NULL"
            ),
            3
        );
        assert_eq!(
            count(&state, "SELECT COUNT(*) FROM storage WHERE storage_id = 5"),
            0
        );
    }

    #[tokio::test]
    async fn test_store_location_can_store() {
        let (app, state) = app("test_store_location_can_store");
        let storages = || count(&state, "SELECT COUNT(*) FROM storage");
        let before = storages();

        // Room 101 can not store: no new storage there, and no storage moved
        // there, even by the admin.
        for (person_id, method, uri) in [
            (ADMIN, Method::POST, "/storages"),
            (CHEMISTRY_USER, Method::POST, "/storages"),
            (CHEMISTRY_USER, Method::PUT, "/storages/2"),
        ] {
            let (status, body) = as_person(
                &app,
                person_id,
                method.clone(),
                uri,
                Some(storage_body(ROOM_101)),
            )
            .await;
            assert_eq!(
                status,
                StatusCode::BAD_REQUEST,
                "{person_id} {method} {uri}: {body}"
            );
        }
        assert_eq!(storages(), before);

        // The Shelf can not store any more: its storages stay, and are updated
        // there, but no new storage is stored there.
        execute_batch(
            &state,
            "UPDATE store_location SET store_location_can_store = 0 WHERE store_location_id = 3;",
        );
        let (status, body) = as_person(
            &app,
            CHEMISTRY_USER,
            Method::PUT,
            "/storages/2",
            Some(storage_body(SHELF)),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let (status, _) = as_person(
            &app,
            CHEMISTRY_USER,
            Method::POST,
            "/storages",
            Some(storage_body(SHELF)),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(
            count(
                &state,
                "SELECT COUNT(*) FROM storage WHERE storage_id = 2 AND product = 3 AND store_location = 3"
            ),
            1
        );
    }
}
