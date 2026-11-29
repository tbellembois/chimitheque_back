//! The `PubChem` handlers, tested through the routes as the profiles of the
//! fixture: see `TESTS.md`.
//!
//! The search handlers (autocomplete, product by name) query `PubChem`: only
//! their refusals are tested, which the rules give before any request. The
//! import of a `PubChem` product into the database is tested in full.

mod common;

use chimitheque_back::appstate::AppState;
use chimitheque_db::test_utils::profiles::*;
use common::{MEMBER, RPRODUCTS_READER, check, check_all, count, test_app};
use rusqlite::OptionalExtension;
use serde_json::{Value, json};

// See the fixture description in chimitheque_db.
const SODIUM_CHLORIDE: u64 = 3;
const ACETONE: u64 = 4;

/// Glycerol, as `PubChem` gives it: the labels of the pick lists in any case,
/// and several signal words.
fn glycerol() -> Value {
    json!({
        "name": "GLYCEROL",
        "cas": "56-81-5",
        "molecular_formula": "C3H8O3",
        "molecular_weight": "92.09",
        "molecular_weight_unit": "g/mol",
        "symbols": ["ghs07"],
        "signal": ["Warning", "Danger"],
        "hs": ["H319"],
        "ps": ["P210"],
    })
}

/// A product row of the database, with the labels of its fields and links.
#[derive(Debug, PartialEq)]
struct Stored {
    person: u64,
    name: String,
    product_type: String,
    restricted: bool,
    cas_number: Option<String>,
    empirical_formula: Option<String>,
    molecular_weight: Option<f64>,
    unit_molecular_weight: Option<String>,
    signal_word: Option<String>,
    symbols: Option<String>,
    hazard_statements: Option<String>,
    precautionary_statements: Option<String>,
}

fn stored(state: &AppState, product_id: u64) -> Option<Stored> {
    state
        .db_connection_pool
        .get()
        .unwrap()
        .query_row(
            "SELECT p.person, n.name_label, p.product_type, p.product_restricted,
               c.cas_number_label, e.empirical_formula_label, p.product_molecular_weight,
               u.unit_label, s.signal_word_label,
               (SELECT GROUP_CONCAT(symbol_label) FROM productsymbols
                  JOIN symbol ON symbol_id = productsymbols_symbol_id
                  WHERE productsymbols_product_id = p.product_id),
               (SELECT GROUP_CONCAT(hazard_statement_reference) FROM producthazardstatements
                  JOIN hazard_statement ON hazard_statement_id = producthazardstatements_hazard_statement_id
                  WHERE producthazardstatements_product_id = p.product_id),
               (SELECT GROUP_CONCAT(precautionary_statement_reference) FROM productprecautionarystatements
                  JOIN precautionary_statement
                    ON precautionary_statement_id = productprecautionarystatements_precautionary_statement_id
                  WHERE productprecautionarystatements_product_id = p.product_id)
             FROM product p
             JOIN name n ON n.name_id = p.name
             LEFT JOIN cas_number c ON c.cas_number_id = p.cas_number
             LEFT JOIN empirical_formula e ON e.empirical_formula_id = p.empirical_formula
             LEFT JOIN unit u ON u.unit_id = p.unit_molecular_weight
             LEFT JOIN signal_word s ON s.signal_word_id = p.signal_word
             WHERE p.product_id = ?1",
            [product_id],
            |row| {
                Ok(Stored {
                    person: row.get(0)?,
                    name: row.get(1)?,
                    product_type: row.get(2)?,
                    restricted: row.get(3)?,
                    cas_number: row.get(4)?,
                    empirical_formula: row.get(5)?,
                    molecular_weight: row.get(6)?,
                    unit_molecular_weight: row.get(7)?,
                    signal_word: row.get(8)?,
                    symbols: row.get(9)?,
                    hazard_statements: row.get(10)?,
                    precautionary_statements: row.get(11)?,
                })
            },
        )
        .optional()
        .unwrap()
}

fn all_products(state: &AppState) -> i64 {
    count(state, "SELECT COUNT(*) FROM product")
}

/// Glycerol, as saved by the person.
fn stored_glycerol(person_id: u64) -> Stored {
    Stored {
        person: person_id,
        name: "GLYCEROL".to_string(),
        product_type: "chem".to_string(),
        restricted: false,
        cas_number: Some("56-81-5".to_string()),
        empirical_formula: Some("C3H8O3".to_string()),
        molecular_weight: Some(92.09),
        unit_molecular_weight: Some("g/mol".to_string()),
        signal_word: Some("danger".to_string()),
        symbols: Some("GHS07".to_string()),
        hazard_statements: Some("H319".to_string()),
        precautionary_statements: Some("P210".to_string()),
    }
}

#[tokio::test]
async fn test_pubchem_search_refused() {
    let (app, _) = test_app("test_pubchem_search_refused");

    // Reading the products is needed: refused for a person with no entity.
    check_all(
        &app,
        &[
            (NEW_USER, "GET /products/pubchemautocomplete/glycerol", 403),
            (
                NEW_USER,
                "GET /products/pubchemgetproductbyname/glycerol",
                403,
            ),
        ],
    )
    .await;
}

#[tokio::test]
async fn test_import_product_permissions() {
    let (app, state) = test_app("test_import_product_permissions");
    let before = all_products(&state);

    // An admin, a manager, or a person with w on the products.
    for (person_id, status) in [
        (ADMIN, 200),
        (CHEMISTRY_MANAGER, 200),
        (BIOLOGY_MANAGER, 200),
        (PHYSICS_MANAGER, 200),
        (PRODUCT_EDITOR, 200),
        (CHEMISTRY_USER, 403),
        (BIOLOGY_USER, 403),
        (CHEMISTRY_BIOLOGY_READER, 403),
        (MEMBER, 403),
        (RPRODUCTS_READER, 403),
        (NEW_USER, 403),
    ] {
        check(
            &app,
            person_id,
            "POST /products/pubchemproduct",
            Some(glycerol()),
            status,
        )
        .await;
    }

    // The five allowed.
    assert_eq!(all_products(&state), before + 5);
}

#[tokio::test]
async fn test_import_product_content() {
    let (app, state) = test_app("test_import_product_content");

    // The pick lists matched ignoring case, the most severe signal word, and
    // the requester as person.
    let id = check(
        &app,
        PRODUCT_EDITOR,
        "POST /products/pubchemproduct",
        Some(glycerol()),
        200,
    )
    .await;
    assert_eq!(
        stored(&state, id.as_u64().unwrap()),
        Some(stored_glycerol(PRODUCT_EDITOR))
    );

    // The CAS number of an existing product is reused, not created again.
    let mut body = glycerol();
    body["name"] = json!("ETHANOL");
    body["cas"] = json!("64-17-5");
    check(
        &app,
        PRODUCT_EDITOR,
        "POST /products/pubchemproduct",
        Some(body),
        200,
    )
    .await;
    assert_eq!(
        count(
            &state,
            "SELECT COUNT(*) FROM cas_number WHERE cas_number_label = '64-17-5'"
        ),
        1
    );
}

#[tokio::test]
async fn test_import_product_invalid_data() {
    let (app, state) = test_app("test_import_product_invalid_data");
    let before = all_products(&state);

    // The conversion, the pick lists and the product checks, as (case,
    // field, value).
    for (case, field, value) in [
        (
            "molecular weight not a number",
            "molecular_weight",
            json!("heavy"),
        ),
        ("unknown unit", "molecular_weight_unit", json!("furlong")),
        ("unknown symbol", "symbols", json!(["GHS99"])),
        ("unknown signal word", "signal", json!(["Maybe"])),
        ("unknown hazard statement", "hs", json!(["H999"])),
        ("unknown precautionary statement", "ps", json!(["P999"])),
        ("no name", "name", json!("  ")),
        ("invalid InChI", "inchi", json!("x")),
    ] {
        // Printed with the output of the test when it fails.
        println!("{case}");
        let mut body = glycerol();
        body[field] = value;
        check(
            &app,
            PRODUCT_EDITOR,
            "POST /products/pubchemproduct",
            Some(body),
            400,
        )
        .await;
    }

    // A body that can not be read into a PubChem product: rejected by axum,
    // see TESTS.md.
    let mut body = glycerol();
    body["symbols"] = json!(5);
    check(
        &app,
        PRODUCT_EDITOR,
        "POST /products/pubchemproduct",
        Some(body),
        422,
    )
    .await;

    // Nothing written.
    assert_eq!(all_products(&state), before);
}

#[tokio::test]
async fn test_import_product_update() {
    let (app, state) = test_app("test_import_product_update");

    for (person_id, product_id, status) in [
        // Writing the products is needed.
        (CHEMISTRY_USER, SODIUM_CHLORIDE, 403),
        (NEW_USER, SODIUM_CHLORIDE, 403),
        // The restricted Acetone, without r on the rproducts.
        (PRODUCT_EDITOR, ACETONE, 403),
        // An unknown product.
        (PRODUCT_EDITOR, 999, 400),
        // The imported data replaces sodium chloride.
        (PRODUCT_EDITOR, SODIUM_CHLORIDE, 200),
    ] {
        let request = format!("POST /products/pubchemproduct/{product_id}");
        check(&app, person_id, &request, Some(glycerol()), status).await;
    }

    assert_eq!(
        stored(&state, SODIUM_CHLORIDE),
        Some(stored_glycerol(PRODUCT_EDITOR))
    );
    assert_eq!(stored(&state, ACETONE).unwrap().name, "ACETONE");
    assert_eq!(stored(&state, 999), None);

    // A manager replaces Acetone, which stays restricted: hidden from
    // chemistry.user.
    let mut body = glycerol();
    body["name"] = json!("ACETONE");
    check(
        &app,
        CHEMISTRY_MANAGER,
        "POST /products/pubchemproduct/4",
        Some(body),
        200,
    )
    .await;
    assert!(stored(&state, ACETONE).unwrap().restricted);
    let body = check(&app, CHEMISTRY_USER, "GET /products/4", None, 200).await;
    assert_eq!(body[1], json!(0));
}
