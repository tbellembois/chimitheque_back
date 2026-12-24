use super::*;
use crate::test_utils::{execute_batch, send, test_state};
use axum::http::{Method, StatusCode};
use serde_json::json;

#[test]
fn test_checkpoint_wal() {
    let dir = env::temp_dir().join(format!("chimitheque_{}", Uuid::new_v4()));
    std::fs::create_dir(&dir).unwrap();
    let db_path = dir.join("test.sqlite");
    let wal_size = || {
        std::fs::metadata(dir.join("test.sqlite-wal"))
            .unwrap()
            .len()
    };

    let conn = Connection::open(&db_path).unwrap();
    conn.execute_batch("PRAGMA journal_mode = WAL; CREATE TABLE t (id INTEGER);")
        .unwrap();
    assert!(wal_size() > 0);

    // A running read transaction prevents the merge.
    let reader = Connection::open(&db_path).unwrap();
    reader
        .execute_batch("BEGIN; SELECT count(*) FROM t;")
        .unwrap();
    conn.execute_batch("INSERT INTO t VALUES (1);").unwrap();
    assert!(!checkpoint_wal(&conn).unwrap());

    reader.execute_batch("COMMIT;").unwrap();
    assert!(checkpoint_wal(&conn).unwrap());
    assert_eq!(wal_size(), 0);

    drop((reader, conn));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[tokio::test]
async fn test_authenticate_middleware() {
    let state = test_state("test_authenticate_middleware");
    execute_batch(
        &state,
        "INSERT INTO person (person_id, person_email) VALUES (3, 'chemistry.user@example.com');",
    );
    // authenticate_middleware after jwt_middleware, which gives the email
    // of the checked token; the route returns the person id it gets.
    let app = |email: &str| {
        Router::new()
            .route(
                "/whoami",
                get(|headers: HeaderMap| async move {
                    headers[CHIMITHEQUE_PERSON_ID_HEADER]
                        .to_str()
                        .unwrap()
                        .to_string()
                }),
            )
            .layer(middleware::from_fn_with_state(
                state.clone(),
                authenticate_middleware,
            ))
            .layer(Extension(AuthContext {
                sub: String::new(),
                email: email.to_string(),
            }))
            .with_state(state.clone())
    };

    // The person of the token, whatever the header the client sends.
    for header in [None, Some("1")] {
        assert_eq!(
            send(
                &app("chemistry.user@example.com"),
                header,
                Method::GET,
                "/whoami",
                None
            )
            .await,
            (StatusCode::OK, json!(3)),
            "{header:?}"
        );
    }

    // An unknown email: a new person, created at their first login, with
    // no right.
    assert_eq!(
        send(
            &app("new.user@example.com"),
            None,
            Method::GET,
            "/whoami",
            None
        )
        .await,
        (StatusCode::OK, json!(4))
    );
    assert_eq!(
        send(
            &app("new.user@example.com"),
            None,
            Method::GET,
            "/whoami",
            None
        )
        .await,
        (StatusCode::OK, json!(4))
    );
    let db_connection = state.db_connection_pool.get().unwrap();
    assert!(
        !chimitheque_db::permission::person_belongs_to_entity(&db_connection, 4, None).unwrap()
    );

    // A token with no email.
    assert_eq!(
        send(&app(""), None, Method::GET, "/whoami", None).await.0,
        StatusCode::BAD_REQUEST
    );
}

fn set_extension_dir() {
    unsafe {
        std::env::set_var("SQLITE_EXTENSION_DIR", "src/extensions");
    };
}

#[test]
fn test_connection_init() {
    set_extension_dir();

    let mut db_connection = Connection::open_in_memory().unwrap();
    connection_init(&mut db_connection, false).unwrap();

    // The foreign keys and the regex extension.
    let foreign_keys: i64 = db_connection
        .query_row("PRAGMA foreign_keys", [], |row| row.get(0))
        .unwrap();
    assert_eq!(foreign_keys, 1);
    let matches: bool = db_connection
        .query_row("SELECT 'H350' REGEXP '^H[0-9]+$'", [], |row| row.get(0))
        .unwrap();
    assert!(matches);

    // A double-quoted unknown column is an error, not a string.
    assert!(
        db_connection
            .query_row(r#"SELECT 1 WHERE "no_such_column" = 1"#, [], |row| row
                .get::<_, i64>(0))
            .is_err()
    );

    // An in-memory database keeps its journal mode, and refuses WAL.
    let journal_mode: String = db_connection
        .query_row("PRAGMA journal_mode", [], |row| row.get(0))
        .unwrap();
    assert_eq!(journal_mode, "memory");
    let mut db_connection = Connection::open_in_memory().unwrap();
    assert!(connection_init(&mut db_connection, true).is_err());
}

#[test]
fn test_sync_admins() {
    set_extension_dir();
    let mut db_connection = chimitheque_db::init::connect_test();
    create_tables(&mut db_connection).unwrap();
    populate_db_with_base_data(&mut db_connection).unwrap();
    // alice, a member of the lab, writes the products; bob is an admin.
    db_connection
            .execute_batch(
                "INSERT INTO person (person_id, person_email) VALUES
                   (2, 'alice@example.com'), (3, 'bob@example.com');
                 INSERT INTO admin (admin_person_id) VALUES (3);
                 INSERT INTO entity (entity_id, entity_name) VALUES (1, 'lab');
                 INSERT INTO personentities (personentities_person_id, personentities_entity_id) VALUES (2, 1);
                 INSERT INTO permission (person, permission_name, permission_item, permission_entity)
                   VALUES (2, 'w', 'products', NULL);",
            )
            .unwrap();
    let admins = |db_connection: &Connection| -> Vec<String> {
        get_admins(db_connection)
            .unwrap()
            .into_iter()
            .map(|admin| admin.person_email)
            .collect()
    };

    // alice becomes an admin, and loses her entity and permission; bob is not one
    // any more; carol, who never logged in, is skipped; the default admin
    // stays.
    for _ in 0..2 {
        sync_admins(&mut db_connection, "alice@example.com, carol@example.com").unwrap();
        assert_eq!(
            admins(&db_connection),
            ["admin@chimitheque.fr", "alice@example.com"]
        );
    }
    let permissions: i64 = db_connection
        .query_row(
            "SELECT COUNT(*) FROM permission WHERE person = 2",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(permissions, 0);

    // An empty list: the default admin only.
    sync_admins(&mut db_connection, "").unwrap();
    assert_eq!(admins(&db_connection), ["admin@chimitheque.fr"]);
}

#[test]
fn test_protected_item() {
    assert_eq!(protected_item("people"), Some(ProtectedItem::People));
    assert_eq!(protected_item("stocks"), Some(ProtectedItem::Stocks));

    // The _old endpoints are checked as their counterpart.
    for (item, expected) in [
        ("products_old", ProtectedItem::Products),
        ("storages_old", ProtectedItem::Storages),
        ("store_locations_old", ProtectedItem::StoreLocations),
        ("people_old", ProtectedItem::People),
        ("entities_old", ProtectedItem::Entities),
    ] {
        assert_eq!(protected_item(item), Some(expected), "{item}");
    }
    // Logged-in users only.
    for item in [
        "exportproducts",
        "exportstorages",
        "connecteduser",
        "validate",
        "versioninfo",
        "rproducts",
        "old",
    ] {
        assert_eq!(protected_item(item), None, "{item}");
    }
}
