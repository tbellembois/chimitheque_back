//! The product handlers, tested through the routes as the profiles of the
//! fixture: see `TESTS.md`.

mod common;

use axum::Router;
use chimitheque_back::appstate::AppState;
use chimitheque_db::test_utils::profiles::*;
use chimitheque_types::product::Product;
use common::{
    MEMBER, PROFILES, RPRODUCTS_READER, check, check_all, count, execute_batch, id_of, ids,
    listing, test_app, unit,
};
use rusqlite::OptionalExtension;
use serde_json::{Value, json};

// See the fixture description in chimitheque_db.

// The products: Acetone is restricted, sodium chloride and the pipette tips
// have no storage.
const WATER: u64 = 1;
const ETHANOL: u64 = 2;
const SODIUM_CHLORIDE: u64 = 3;
const ACETONE: u64 = 4;
const BSA: u64 = 5;
const PIPETTE_TIPS: u64 = 6;

// An id beyond the base data, which holds thousands of CAS numbers, for
// example: 999 would be a known CAS number.
const UNKNOWN_ID: u64 = 999_999_999;

const ALL_PRODUCTS: &[u64] = &[1, 2, 3, 4, 5, 6];
const NOT_RESTRICTED: &[u64] = &[1, 2, 3, 5, 6];

/// A new chemical product, with a new name.
fn product_named(name_label: &str) -> Value {
    let mut product = serde_json::to_value(Product::default()).unwrap();
    product["name"] = json!({"name_id": null, "name_label": name_label});
    product
}

/// Sets the fields of the body, a field being a path such as
/// `cas_number.cas_number_id` or `symbols.0.symbol_id`.
/// The `ETOH-96` producer reference of the test fixture.
fn producer_ref_etoh_96(state: &AppState) -> Value {
    let producer_id = id_of(
        state,
        "SELECT producer_id FROM producer WHERE producer_label = 'Acros Organics'",
    );
    json!({
        "producer_ref_id": 1,
        "producer_ref_label": "ETOH-96",
        "producer": {"producer_id": producer_id, "producer_label": "Acros Organics"},
    })
}

fn with(mut body: Value, changes: Vec<(&str, Value)>) -> Value {
    for (path, value) in changes {
        let field = path
            .split('.')
            .fold(&mut body, |field, key| match key.parse::<usize>() {
                Ok(index) => &mut field[index],
                Err(_) => &mut field[key],
            });
        *field = value;
    }
    body
}

/// The sorted ids and the total of the products listing.
async fn products(app: &Router, person_id: u64, request: &str) -> (Vec<u64>, u64) {
    listing(app, person_id, request, "product_id").await
}

/// Checks the products listing has these products, and no more.
async fn assert_products(app: &Router, person_id: u64, request: &str, expected: &[u64]) {
    assert_eq!(
        products(app, person_id, request).await,
        (expected.to_vec(), expected.len() as u64),
        "{person_id} {request}"
    );
}

/// A product row of the database, with its name.
#[derive(Debug)]
struct Stored {
    person: u64,
    name: String,
    product_type: String,
    restricted: bool,
    specificity: Option<String>,
    molecular_weight: Option<f64>,
    unit_molecular_weight: Option<u64>,
}

fn stored(state: &AppState, product_id: u64) -> Option<Stored> {
    state
        .db_connection_pool
        .get()
        .unwrap()
        .query_row(
            "SELECT person, name_label, product_type, product_restricted, product_specificity,
               product_molecular_weight, unit_molecular_weight
             FROM product JOIN name ON name_id = name WHERE product_id = ?1",
            [product_id],
            |row| {
                Ok(Stored {
                    person: row.get(0)?,
                    name: row.get(1)?,
                    product_type: row.get(2)?,
                    restricted: row.get(3)?,
                    specificity: row.get(4)?,
                    molecular_weight: row.get(5)?,
                    unit_molecular_weight: row.get(6)?,
                })
            },
        )
        .optional()
        .unwrap()
}

fn all_products(state: &AppState) -> i64 {
    count(state, "SELECT COUNT(*) FROM product")
}

#[tokio::test]
async fn test_products_per_profile() {
    let (app, _) = test_app("test_products_per_profile");

    // The people with an entity, and the admin, read the products; the
    // restricted Acetone with r on the rproducts, or for an admin or a
    // manager by their role.
    let cases: &[(u64, &[u64])] = &[
        (ADMIN, ALL_PRODUCTS),
        (CHEMISTRY_MANAGER, ALL_PRODUCTS),
        (BIOLOGY_MANAGER, ALL_PRODUCTS),
        (PHYSICS_MANAGER, ALL_PRODUCTS),
        (BIOLOGY_USER, ALL_PRODUCTS),
        (RPRODUCTS_READER, ALL_PRODUCTS),
        (CHEMISTRY_USER, NOT_RESTRICTED),
        (CHEMISTRY_BIOLOGY_READER, NOT_RESTRICTED),
        (PRODUCT_EDITOR, NOT_RESTRICTED),
        (MEMBER, NOT_RESTRICTED),
    ];
    for (person_id, expected) in cases {
        assert_products(&app, *person_id, "GET /products", expected).await;
    }

    // No entity: refused.
    check_all(&app, &[(NEW_USER, "GET /products", 403)]).await;
}

#[tokio::test]
async fn test_get_product() {
    let (app, _) = test_app("test_get_product");
    let reads_restricted = [
        ADMIN,
        CHEMISTRY_MANAGER,
        BIOLOGY_MANAGER,
        PHYSICS_MANAGER,
        BIOLOGY_USER,
        RPRODUCTS_READER,
    ];

    // Water for the people who read the products, and the restricted Acetone
    // for those who read the restricted products: no result for the others.
    for person_id in PROFILES {
        if person_id == NEW_USER {
            check_all(
                &app,
                &[
                    (person_id, "GET /products/1", 403),
                    (person_id, "GET /products/4", 403),
                ],
            )
            .await;
            continue;
        }
        assert_products(&app, person_id, "GET /products/1", &[WATER]).await;
        let acetone: &[u64] = if reads_restricted.contains(&person_id) {
            &[ACETONE]
        } else {
            &[]
        };
        assert_products(&app, person_id, "GET /products/4", acetone).await;
    }

    // An unknown product: no result.
    assert_products(&app, ADMIN, "GET /products/999", &[]).await;
}

#[tokio::test]
async fn test_get_products_parameters() {
    let (app, state) = test_app("test_get_products_parameters");
    let id = |sql: &str| id_of(&state, sql);
    let ethanol_cas = id("SELECT cas_number_id FROM cas_number WHERE cas_number_label = '64-17-5'");
    let antibody = id("SELECT category_id FROM category WHERE category_label = 'Antibody'");
    let danger = id("SELECT signal_word_id FROM signal_word WHERE signal_word_label = 'danger'");
    let solvent = id("SELECT tag_id FROM tag WHERE tag_label = 'Solvent'");
    let ghs02 = id("SELECT symbol_id FROM symbol WHERE symbol_label = 'GHS02'");
    let h225 = id(
        "SELECT hazard_statement_id FROM hazard_statement WHERE hazard_statement_reference = 'H225'",
    );
    let p210 = id(
        "SELECT precautionary_statement_id FROM precautionary_statement
         WHERE precautionary_statement_reference = 'P210'",
    );

    // (person, request, ids, total)
    let cases: Vec<(u64, String, &[u64], u64)> = vec![
        // A page, sorted by id: the total is the number of all the products
        // the person reads.
        (ADMIN, "GET /products?limit=2".into(), &[1, 2], 6),
        (ADMIN, "GET /products?limit=2&offset=2".into(), &[3, 4], 6),
        (ADMIN, "GET /products?limit=2&offset=4".into(), &[5, 6], 6),
        (ADMIN, "GET /products?limit=2&offset=6".into(), &[], 6),
        (
            CHEMISTRY_USER,
            "GET /products?limit=2&offset=2".into(),
            &[3, 5],
            5,
        ),
        (
            ADMIN,
            "GET /products?show_chem=true&limit=1&offset=1".into(),
            &[2],
            4,
        ),
        // The product types.
        (
            ADMIN,
            "GET /products?show_chem=true".into(),
            &[1, 2, 3, 4],
            4,
        ),
        (
            CHEMISTRY_USER,
            "GET /products?show_chem=true".into(),
            &[1, 2, 3],
            3,
        ),
        (ADMIN, "GET /products?show_bio=true".into(), &[5], 1),
        (ADMIN, "GET /products?show_consu=true".into(), &[6], 1),
        // The names: the name, or a synonym (ETHYL ALCOHOL, 7, of Ethanol).
        (ADMIN, "GET /products?name=2".into(), &[2], 1),
        (ADMIN, "GET /products?name=7".into(), &[2], 1),
        (
            ADMIN,
            "GET /products?custom_name_part_of=CHLOR".into(),
            &[3],
            1,
        ),
        (
            ADMIN,
            "GET /products?product_specificity=dist".into(),
            &[1],
            1,
        ),
        // The fields.
        (
            ADMIN,
            format!("GET /products?cas_number={ethanol_cas}"),
            &[2],
            1,
        ),
        (
            ADMIN,
            "GET /products?cas_number_string=64-17-5".into(),
            &[2],
            1,
        ),
        (ADMIN, "GET /products?empirical_formula=3".into(), &[3], 1),
        (ADMIN, format!("GET /products?category={antibody}"), &[5], 1),
        (
            ADMIN,
            format!("GET /products?signal_word={danger}"),
            &[2, 4],
            2,
        ),
        (
            CHEMISTRY_USER,
            format!("GET /products?signal_word={danger}"),
            &[2],
            1,
        ),
        (ADMIN, "GET /products?producer_ref=1".into(), &[2], 1),
        // The links.
        (ADMIN, format!("GET /products?tags={solvent}"), &[2], 1),
        (ADMIN, format!("GET /products?symbols={ghs02}"), &[2, 4], 2),
        (
            ADMIN,
            format!("GET /products?hazard_statements={h225}"),
            &[2, 4],
            2,
        ),
        (
            ADMIN,
            format!("GET /products?precautionary_statements={p210}"),
            &[2],
            1,
        ),
        // The products the person bookmarked, and of the storages they
        // borrowed (storage 1, of Water, for chemistry.user).
        (
            CHEMISTRY_USER,
            "GET /products?bookmark=true".into(),
            &[2],
            1,
        ),
        (BIOLOGY_USER, "GET /products?bookmark=true".into(), &[5], 1),
        (
            CHEMISTRY_USER,
            "GET /products?borrowing=true".into(),
            &[1],
            1,
        ),
        // The products of the storages: of an entity, a store location, a
        // storage, a barcode or a batch number.
        (ADMIN, "GET /products?entity=2".into(), &[2, 5], 2),
        (ADMIN, "GET /products?store_location=3".into(), &[1, 2], 2),
        (ADMIN, "GET /products?storage=5".into(), &[4], 1),
        (
            ADMIN,
            "GET /products?storage_barecode=CB".into(),
            &[2, 5],
            2,
        ),
        (
            ADMIN,
            "GET /products?storage_batch_number=B-001".into(),
            &[1],
            1,
        ),
    ];
    for (person_id, request, expected, total) in cases {
        assert_eq!(
            products(&app, person_id, &request).await,
            (expected.to_vec(), total),
            "{person_id} {request}"
        );
    }

    // The order: by id, descending, or by name.
    let body = check(&app, ADMIN, "GET /products?order=desc", None, 200).await;
    assert_eq!(ids(&body, "product_id"), [6, 5, 4, 3, 2, 1]);
    let body = check(
        &app,
        ADMIN,
        "GET /products?order_by=name&order=asc",
        None,
        200,
    )
    .await;
    assert_eq!(ids(&body, "product_id"), [4, 5, 2, 6, 3, 1]);

    // Invalid values.
    check_all(
        &app,
        &[
            (ADMIN, "GET /products?limit=x", 400),
            (ADMIN, "GET /products?offset=-1", 400),
            (ADMIN, "GET /products?show_chem=maybe", 400),
            (ADMIN, "GET /products?order=up", 400),
            (ADMIN, "GET /products?name=x", 400),
        ],
    )
    .await;
}

#[tokio::test]
async fn test_create_product_permissions() {
    let (app, state) = test_app("test_create_product_permissions");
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
        let body = product_named(&format!("PRODUCT {person_id}"));
        check(&app, person_id, "POST /products", Some(body), status).await;
    }

    // The five allowed.
    assert_eq!(all_products(&state), before + 5);
}

#[tokio::test]
async fn test_create_product_content() {
    let (app, state) = test_app("test_create_product_content");
    let g_mol = id_of(
        &state,
        "SELECT unit_id FROM unit WHERE unit_label = 'g/mol'",
    );

    // Written by the person of the request, whatever the person of the body,
    // with a new name. A biological product needs a producer reference.
    let body = with(
        product_named("GLYCEROL"),
        vec![
            ("product_type", json!("bio")),
            ("producer_ref", producer_ref_etoh_96(&state)),
            ("product_specificity", json!("pure")),
            ("product_molecular_weight", json!(92.09)),
            ("unit_molecular_weight", unit(g_mol, "molecular_weight")),
            ("person.person_id", json!(ADMIN)),
        ],
    );
    let id = check(&app, PRODUCT_EDITOR, "POST /products", Some(body), 200).await;
    let product = stored(&state, id.as_u64().unwrap()).unwrap();
    assert_eq!(product.person, PRODUCT_EDITOR);
    assert_eq!(product.name, "GLYCEROL");
    assert_eq!(product.product_type, "bio");
    assert!(!product.restricted);
    assert_eq!(product.specificity.as_deref(), Some("pure"));
    assert_eq!(product.molecular_weight, Some(92.09));
    assert_eq!(product.unit_molecular_weight, Some(g_mol));

    // With an existing name.
    let body = with(
        product_named(""),
        vec![("name", json!({"name_id": WATER, "name_label": "WATER"}))],
    );
    let id = check(&app, PRODUCT_EDITOR, "POST /products", Some(body), 200).await;
    assert_eq!(stored(&state, id.as_u64().unwrap()).unwrap().name, "WATER");

    // A copy of the most complete product, with all its links.
    let ethanol = check(&app, ADMIN, "GET /products/2", None, 200).await[0][0].clone();
    let body = with(ethanol, vec![("product_id", Value::Null)]);
    let id = check(&app, CHEMISTRY_MANAGER, "POST /products", Some(body), 200).await;
    assert_eq!(
        stored(&state, id.as_u64().unwrap()).unwrap().name,
        "ETHANOL"
    );
}

#[tokio::test]
async fn test_create_restricted_product() {
    let (app, state) = test_app("test_create_restricted_product");
    let restricted = || {
        count(
            &state,
            "SELECT COUNT(*) FROM product WHERE product_restricted = 1",
        )
    };
    let body = |name: &str| {
        with(
            product_named(name),
            vec![("product_restricted", json!(true))],
        )
    };

    // Writing the products is not enough: r on the rproducts too, or a
    // manager by their role.
    check(
        &app,
        PRODUCT_EDITOR,
        "POST /products",
        Some(body("R1")),
        400,
    )
    .await;
    check(
        &app,
        CHEMISTRY_MANAGER,
        "POST /products",
        Some(body("R2")),
        200,
    )
    .await;
    execute_batch(
        &state,
        &format!(
            "INSERT INTO permission (person, permission_name, permission_item, permission_entity)
             VALUES ({PRODUCT_EDITOR}, 'r', 'rproducts', NULL);"
        ),
    );
    check(
        &app,
        PRODUCT_EDITOR,
        "POST /products",
        Some(body("R3")),
        200,
    )
    .await;

    // Acetone, and the two allowed.
    assert_eq!(restricted(), 3);
}

#[tokio::test]
async fn test_create_product_invalid_data() {
    let (app, state) = test_app("test_create_product_invalid_data");
    let id = |sql: &str| id_of(&state, sql);
    let g_mol = id("SELECT unit_id FROM unit WHERE unit_label = 'g/mol'");
    let celsius = id("SELECT unit_id FROM unit WHERE unit_label = '°C'");
    let percent = id("SELECT unit_id FROM unit WHERE unit_label = '%'");
    let before = all_products(&state);

    // The data checks and the unit types, as (case, changes of the body).
    let data_cases: Vec<(&str, Vec<(&str, Value)>)> = vec![
        ("invalid InChI", vec![("product_inchi", json!("x"))]),
        ("invalid InChIKey", vec![("product_inchikey", json!("x"))]),
        (
            "invalid SMILES",
            vec![("product_canonical_smiles", json!("(("))],
        ),
        (
            "negative molecular weight",
            vec![
                ("product_molecular_weight", json!(-1.0)),
                ("unit_molecular_weight", unit(g_mol, "molecular_weight")),
            ],
        ),
        (
            "molecular weight without unit",
            vec![("product_molecular_weight", json!(92.0))],
        ),
        (
            "temperature without unit",
            vec![("product_temperature", json!(20.0))],
        ),
        (
            "negative concentration",
            vec![
                ("product_concentration", json!(-1.0)),
                ("unit_concentration", unit(percent, "concentration")),
            ],
        ),
        (
            "concentration without unit",
            vec![("product_concentration", json!(2.0))],
        ),
        (
            "no item per bag",
            vec![("product_number_per_bag", json!(0))],
        ),
        (
            "no item per carton",
            vec![("product_number_per_carton", json!(0))],
        ),
        ("empty name", vec![("name.name_label", json!("  "))]),
        // An id, which would update Water.
        ("an id", vec![("product_id", json!(WATER))]),
        (
            "molecular weight in a temperature unit",
            vec![
                ("product_molecular_weight", json!(92.0)),
                ("unit_molecular_weight", unit(celsius, "temperature")),
            ],
        ),
        (
            "temperature in a molecular weight unit",
            vec![
                ("product_temperature", json!(20.0)),
                ("unit_temperature", unit(g_mol, "molecular_weight")),
            ],
        ),
        (
            "unknown unit",
            vec![
                ("product_temperature", json!(20.0)),
                ("unit_temperature", unit(999, "temperature")),
            ],
        ),
    ];
    for (case, changes) in data_cases {
        // Printed with the output of the test when it fails.
        println!("{case}");
        let body = with(product_named("GLYCEROL"), changes);
        check(&app, PRODUCT_EDITOR, "POST /products", Some(body), 400).await;
    }

    // A body that can not be read into a product: rejected by axum, see
    // TESTS.md.
    let body = with(
        product_named("GLYCEROL"),
        vec![("product_type", json!("x"))],
    );
    check(&app, PRODUCT_EDITOR, "POST /products", Some(body), 422).await;

    // The references, on a copy of the most complete product.
    let ethanol = check(&app, ADMIN, "GET /products/2", None, 200).await[0][0].clone();
    for path in [
        "name.name_id",
        "cas_number.cas_number_id",
        "ce_number.ce_number_id",
        "empirical_formula.empirical_formula_id",
        "linear_formula.linear_formula_id",
        "physical_state.physical_state_id",
        "signal_word.signal_word_id",
        "producer_ref.producer_ref_id",
        "supplier_refs.0.supplier_ref_id",
        "synonyms.0.name_id",
        "symbols.0.symbol_id",
        "hazard_statements.0.hazard_statement_id",
        "precautionary_statements.0.precautionary_statement_id",
        "classes_of_compound.0.class_of_compound_id",
        "tags.0.tag_id",
    ] {
        println!("unknown {path}");
        let body = with(
            ethanol.clone(),
            vec![("product_id", Value::Null), (path, json!(UNKNOWN_ID))],
        );
        check(&app, PRODUCT_EDITOR, "POST /products", Some(body), 400).await;
    }

    // Nothing written.
    assert_eq!(all_products(&state), before);
    assert_eq!(stored(&state, WATER).unwrap().name, "WATER");
}

#[tokio::test]
async fn test_update_product() {
    let (app, state) = test_app("test_update_product");

    // (person, product, status)
    for (person_id, product_id, status) in [
        (PRODUCT_EDITOR, WATER, 200),
        (CHEMISTRY_MANAGER, ETHANOL, 200),
        (ADMIN, BSA, 200),
        // No w on the products.
        (CHEMISTRY_USER, WATER, 403),
        (BIOLOGY_USER, WATER, 403),
        (MEMBER, WATER, 403),
        (RPRODUCTS_READER, WATER, 403),
        (NEW_USER, WATER, 403),
        // The restricted Acetone, without r on the rproducts.
        (PRODUCT_EDITOR, ACETONE, 403),
        // An unknown product.
        (PRODUCT_EDITOR, 999, 400),
        (ADMIN, 999, 400),
    ] {
        let body = product_named(&format!("UPDATED {product_id}"));
        let request = format!("PUT /products/{product_id}");
        check(&app, person_id, &request, Some(body), status).await;
    }

    // The id of another product in the body.
    let body = with(
        product_named("UPDATED 3"),
        vec![("product_id", json!(WATER))],
    );
    check(&app, PRODUCT_EDITOR, "PUT /products/3", Some(body), 400).await;

    // Restricting a product needs r on the rproducts too, or a manager.
    let restricted = |name: &str| {
        with(
            product_named(name),
            vec![("product_restricted", json!(true))],
        )
    };
    let body = restricted("RESTRICTED 3");
    check(&app, PRODUCT_EDITOR, "PUT /products/3", Some(body), 400).await;
    let body = restricted("RESTRICTED 4");
    check(&app, CHEMISTRY_MANAGER, "PUT /products/4", Some(body), 200).await;

    // The four allowed are updated, the others are not.
    for (product_id, name) in [
        (WATER, "UPDATED 1"),
        (ETHANOL, "UPDATED 2"),
        (BSA, "UPDATED 5"),
        (ACETONE, "RESTRICTED 4"),
        (SODIUM_CHLORIDE, "SODIUM CHLORIDE"),
    ] {
        assert_eq!(
            stored(&state, product_id).unwrap().name,
            name,
            "{product_id}"
        );
    }
    assert!(stored(&state, ACETONE).unwrap().restricted);
    assert!(!stored(&state, SODIUM_CHLORIDE).unwrap().restricted);
}

#[tokio::test]
async fn test_delete_product() {
    let (app, state) = test_app("test_delete_product");

    // Sodium chloride and the pipette tips have no storage; sodium chloride
    // is restricted for the test.
    execute_batch(
        &state,
        &format!("UPDATE product SET product_restricted = 1 WHERE product_id = {SODIUM_CHLORIDE};"),
    );
    check_all(
        &app,
        &[
            // No w on the products.
            (CHEMISTRY_USER, "DELETE /products/6", 403),
            (BIOLOGY_USER, "DELETE /products/6", 403),
            (NEW_USER, "DELETE /products/6", 403),
            // A product with storages, even by the admin.
            (ADMIN, "DELETE /products/1", 403),
            (ADMIN, "DELETE /products/4", 403),
            // A restricted product, without r on the rproducts.
            (PRODUCT_EDITOR, "DELETE /products/3", 403),
            // Allowed.
            (CHEMISTRY_MANAGER, "DELETE /products/3", 200),
            (PRODUCT_EDITOR, "DELETE /products/6", 200),
            // An unknown product.
            (ADMIN, "DELETE /products/999", 400),
        ],
    )
    .await;

    assert!(stored(&state, SODIUM_CHLORIDE).is_none());
    assert!(stored(&state, PIPETTE_TIPS).is_none());
    assert!(stored(&state, WATER).is_some());
    assert!(stored(&state, ACETONE).is_some());
}

#[tokio::test]
async fn test_export_products() {
    let (app, _) = test_app("test_export_products");

    // A header, and a line per product the person reads: only to be logged
    // in.
    for (person_id, products) in [
        (ADMIN, 6),
        (CHEMISTRY_MANAGER, 6),
        (BIOLOGY_MANAGER, 6),
        (PHYSICS_MANAGER, 6),
        (BIOLOGY_USER, 6),
        (RPRODUCTS_READER, 6),
        (CHEMISTRY_USER, 5),
        (CHEMISTRY_BIOLOGY_READER, 5),
        (PRODUCT_EDITOR, 5),
        (MEMBER, 5),
        (NEW_USER, 0),
    ] {
        let csv = check(&app, person_id, "GET /exportproducts", None, 200).await;
        let lines = csv.as_str().unwrap().lines().count();
        assert_eq!(lines, products + 1, "{person_id}");
    }
}
