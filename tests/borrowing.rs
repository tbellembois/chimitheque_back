//! The borrowing handler, tested through the routes as the profiles of the
//! fixture: see `TESTS.md`.
//!
//! `PUT /borrows/{storage}?borrower_id=…` lends a storage, or returns it when
//! it is borrowed.

mod common;

use chimitheque_back::appstate::AppState;
use chimitheque_db::test_utils::profiles::*;
use common::{MEMBER, RPRODUCTS_READER, check_all, execute_batch, test_app};
use rusqlite::OptionalExtension;

// See the fixture description in chimitheque_db: storage 1 (Water, Shelf) is
// lent by chemistry.manager to chemistry.user; storages 2 (Ethanol, Shelf)
// and 5 (the restricted Acetone, Cabinet [CA]) of Chemistry, 6 and 7 of
// Biology are not borrowed; 3 is archived, 4 a history row of 2.

/// The lender, the borrower and the comment of the borrowing of the storage.
fn borrowing(state: &AppState, storage_id: u64) -> Option<(u64, u64, Option<String>)> {
    state
        .db_connection_pool
        .get()
        .unwrap()
        .query_row(
            "SELECT person, borrower, borrowing_comment FROM borrowing WHERE storage = ?1",
            [storage_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()
        .unwrap()
}

#[tokio::test]
async fn test_lend_storage_permissions() {
    let (app, state) = test_app("test_lend_storage_permissions");

    check_all(
        &app,
        &[
            // Reading the storages of the entity is not enough.
            (BIOLOGY_USER, "PUT /borrows/2?borrower_id=3", 403),
            (PHYSICS_MANAGER, "PUT /borrows/6?borrower_id=5", 403),
            (PRODUCT_EDITOR, "PUT /borrows/2?borrower_id=3", 403),
            (MEMBER, "PUT /borrows/2?borrower_id=3", 403),
            (RPRODUCTS_READER, "PUT /borrows/2?borrower_id=3", 403),
            (NEW_USER, "PUT /borrows/2?borrower_id=3", 403),
            // The restricted Acetone, without r on the rproducts.
            (CHEMISTRY_USER, "PUT /borrows/5?borrower_id=8", 403),
            // Not with GET any more.
            (ADMIN, "GET /borrows/6?borrower_id=5", 403),
            // An unknown storage, an unknown or no borrower.
            (ADMIN, "PUT /borrows/999?borrower_id=5", 400),
            (CHEMISTRY_USER, "PUT /borrows/2?borrower_id=999", 400),
            (CHEMISTRY_USER, "PUT /borrows/2", 400),
            // The people who read the storages of the entity.
            (
                CHEMISTRY_BIOLOGY_READER,
                "PUT /borrows/2?borrower_id=3",
                200,
            ),
            (ADMIN, "PUT /borrows/6?borrower_id=5", 200),
            (BIOLOGY_MANAGER, "PUT /borrows/7?borrower_id=9", 200),
            (CHEMISTRY_MANAGER, "PUT /borrows/5?borrower_id=8", 200),
        ],
    )
    .await;

    for (storage_id, lender_id, borrower_id) in [
        (2, CHEMISTRY_BIOLOGY_READER, CHEMISTRY_USER),
        (6, ADMIN, BIOLOGY_USER),
        (7, BIOLOGY_MANAGER, PHYSICS_MANAGER),
        (5, CHEMISTRY_MANAGER, PRODUCT_EDITOR),
    ] {
        assert_eq!(
            borrowing(&state, storage_id),
            Some((lender_id, borrower_id, None)),
            "{storage_id}"
        );
    }
}

#[tokio::test]
async fn test_lend_storage_refused() {
    let (app, state) = test_app("test_lend_storage_refused");

    check_all(
        &app,
        &[
            // A history row, or an archived storage.
            (CHEMISTRY_USER, "PUT /borrows/4?borrower_id=8", 400),
            (CHEMISTRY_USER, "PUT /borrows/3?borrower_id=8", 400),
            // To a person who is not of the entity of the storage: of
            // another entity, with no entity, or managing another one.
            (CHEMISTRY_USER, "PUT /borrows/2?borrower_id=5", 400),
            (CHEMISTRY_USER, "PUT /borrows/2?borrower_id=6", 400),
            (CHEMISTRY_USER, "PUT /borrows/2?borrower_id=9", 400),
        ],
    )
    .await;
    for storage_id in [2, 3, 4] {
        assert_eq!(borrowing(&state, storage_id), None, "{storage_id}");
    }

    // The people of the entity: a manager, and the admin.
    check_all(
        &app,
        &[
            (CHEMISTRY_USER, "PUT /borrows/2?borrower_id=1", 200),
            (BIOLOGY_USER, "PUT /borrows/6?borrower_id=4", 200),
        ],
    )
    .await;
    assert_eq!(borrowing(&state, 2), Some((CHEMISTRY_USER, ADMIN, None)));
    assert_eq!(
        borrowing(&state, 6),
        Some((BIOLOGY_USER, BIOLOGY_MANAGER, None))
    );
}

#[tokio::test]
async fn test_return_storage() {
    let (app, state) = test_app("test_return_storage");

    check_all(
        &app,
        &[
            // Storage 1, lent by chemistry.manager to chemistry.user: not
            // returned by its borrower, nor by another lender, nor for
            // another borrower.
            (CHEMISTRY_USER, "PUT /borrows/1?borrower_id=3", 400),
            (
                CHEMISTRY_BIOLOGY_READER,
                "PUT /borrows/1?borrower_id=3",
                400,
            ),
            (CHEMISTRY_MANAGER, "PUT /borrows/1?borrower_id=8", 400),
        ],
    )
    .await;
    assert_eq!(
        borrowing(&state, 1),
        Some((
            CHEMISTRY_MANAGER,
            CHEMISTRY_USER,
            Some("practical work".to_string())
        ))
    );

    // Returned by its lender, then lent again.
    check_all(
        &app,
        &[
            (CHEMISTRY_MANAGER, "PUT /borrows/1?borrower_id=3", 200),
            (CHEMISTRY_USER, "PUT /borrows/1?borrower_id=8", 200),
        ],
    )
    .await;
    assert_eq!(
        borrowing(&state, 1),
        Some((CHEMISTRY_USER, PRODUCT_EDITOR, None))
    );

    // A storage archived while lent is returned.
    check_all(
        &app,
        &[(CHEMISTRY_USER, "PUT /borrows/2?borrower_id=8", 200)],
    )
    .await;
    execute_batch(
        &state,
        "UPDATE storage SET storage_archive = 1 WHERE storage_id = 2;",
    );
    check_all(
        &app,
        &[(CHEMISTRY_USER, "PUT /borrows/2?borrower_id=8", 200)],
    )
    .await;
    assert_eq!(borrowing(&state, 2), None);
}

#[tokio::test]
async fn test_borrowing_comment() {
    let (app, state) = test_app("test_borrowing_comment");

    // Trimmed, and an empty one stored as none.
    check_all(
        &app,
        &[
            (
                ADMIN,
                "PUT /borrows/7?borrower_id=4&borrowing_comment=%20%20thesis%20",
                200,
            ),
            (
                ADMIN,
                "PUT /borrows/6?borrower_id=5&borrowing_comment=%20",
                200,
            ),
        ],
    )
    .await;
    assert_eq!(
        borrowing(&state, 7),
        Some((ADMIN, BIOLOGY_MANAGER, Some("thesis".to_string())))
    );
    assert_eq!(borrowing(&state, 6), Some((ADMIN, BIOLOGY_USER, None)));
}
