//! The bookmark handler, tested through the routes as the profiles of the
//! fixture: see `TESTS.md`.
//!
//! `PUT /bookmarks/{product}` bookmarks a product for the person, or removes
//! the bookmark.

mod common;

use chimitheque_back::appstate::AppState;
use chimitheque_db::test_utils::profiles::*;
use common::{PROFILES, check, check_all, count, ids, test_app};

// See the fixture description in chimitheque_db: chemistry.user bookmarked
// Ethanol, biology.user the bovine serum albumin.
const ETHANOL: u64 = 2;
const SODIUM_CHLORIDE: u64 = 3;
const BSA: u64 = 5;

/// The sorted products the person bookmarked.
fn bookmarks(state: &AppState, person_id: u64) -> Vec<u64> {
    let db_connection = state.db_connection_pool.get().unwrap();
    let mut statement = db_connection
        .prepare("SELECT product FROM bookmark WHERE person = ?1 ORDER BY product")
        .unwrap();
    statement
        .query_map([person_id], |row| row.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

#[tokio::test]
async fn test_bookmark_permissions() {
    let (app, state) = test_app("test_bookmark_permissions");

    // The people who read the products: all but new.user, with no entity.
    for person_id in PROFILES {
        let status = if person_id == NEW_USER { 403 } else { 200 };
        check_all(&app, &[(person_id, "PUT /bookmarks/3", status)]).await;
    }
    assert_eq!(
        count(&state, "SELECT COUNT(*) FROM bookmark WHERE product = 3"),
        10
    );
    assert_eq!(bookmarks(&state, NEW_USER), [0u64; 0]);

    // The restricted Acetone (4): with r on the rproducts, or for a manager
    // by their role.
    check_all(
        &app,
        &[
            (CHEMISTRY_USER, "PUT /bookmarks/4", 403),
            (PRODUCT_EDITOR, "PUT /bookmarks/4", 403),
            (BIOLOGY_USER, "PUT /bookmarks/4", 200),
            (CHEMISTRY_MANAGER, "PUT /bookmarks/4", 200),
        ],
    )
    .await;
    assert_eq!(
        count(&state, "SELECT COUNT(*) FROM bookmark WHERE product = 4"),
        2
    );

    // The permission the frontend asks for, before showing the button.
    check_all(
        &app,
        &[
            (CHEMISTRY_USER, "PUT /f/bookmarks", 200),
            (NEW_USER, "PUT /f/bookmarks", 403),
        ],
    )
    .await;

    // Not with GET any more.
    check_all(&app, &[(CHEMISTRY_USER, "GET /bookmarks/3", 403)]).await;

    // An unknown product, or not an id: refused by the rules, as for the
    // storages.
    check_all(
        &app,
        &[
            (CHEMISTRY_USER, "PUT /bookmarks/999", 400),
            (CHEMISTRY_USER, "PUT /bookmarks/x", 403),
        ],
    )
    .await;
}

#[tokio::test]
async fn test_toggle_bookmark() {
    let (app, state) = test_app("test_toggle_bookmark");

    // A new bookmark, for the person only.
    check_all(&app, &[(CHEMISTRY_USER, "PUT /bookmarks/3", 200)]).await;
    assert_eq!(
        bookmarks(&state, CHEMISTRY_USER),
        [ETHANOL, SODIUM_CHLORIDE]
    );
    assert_eq!(bookmarks(&state, BIOLOGY_USER), [BSA]);

    // In the bookmarked products of the person.
    let body = check(
        &app,
        CHEMISTRY_USER,
        "GET /products?bookmark=true",
        None,
        200,
    )
    .await;
    let mut products = ids(&body, "product_id");
    products.sort_unstable();
    assert_eq!(products, [ETHANOL, SODIUM_CHLORIDE]);

    // Removed by the next toggle, then added again.
    check_all(&app, &[(CHEMISTRY_USER, "PUT /bookmarks/2", 200)]).await;
    assert_eq!(bookmarks(&state, CHEMISTRY_USER), [SODIUM_CHLORIDE]);
    check_all(&app, &[(CHEMISTRY_USER, "PUT /bookmarks/2", 200)]).await;
    assert_eq!(
        bookmarks(&state, CHEMISTRY_USER),
        [ETHANOL, SODIUM_CHLORIDE]
    );

    // Another person's bookmark of the same product is not removed.
    check_all(&app, &[(BIOLOGY_USER, "PUT /bookmarks/2", 200)]).await;
    check_all(&app, &[(BIOLOGY_USER, "PUT /bookmarks/2", 200)]).await;
    assert_eq!(
        bookmarks(&state, CHEMISTRY_USER),
        [ETHANOL, SODIUM_CHLORIDE]
    );
    assert_eq!(bookmarks(&state, BIOLOGY_USER), [BSA]);
}
