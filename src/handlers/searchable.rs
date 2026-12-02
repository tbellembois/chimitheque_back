use axum::{Json, extract::State};
use chimitheque_db::searchable::get_many;
use chimitheque_traits::searchable::Searchable;
use chimitheque_types::{
    casnumber::CasNumber, category::Category, cenumber::CeNumber, classofcompound::ClassOfCompound,
    empiricalformula::EmpiricalFormula, linearformula::LinearFormula, name::Name,
    physicalstate::PhysicalState, producer::Producer, producerref::ProducerRef,
    signalword::SignalWord, supplier::Supplier, supplierref::SupplierRef, symbol::Symbol, tag::Tag,
    unit::Unit,
};
use serde::{Deserialize, Serialize};

use crate::{appstate::AppState, axumrequestfilter::AxumRequestFilter, errors::AppError};

pub async fn get_cas_numbers(
    State(state): State<AppState>,
    axum_request_filter: AxumRequestFilter,
) -> Result<Json<(Vec<impl Searchable + Serialize>, usize)>, AppError> {
    // 1. Check the request parameters: the filter is parsed by the
    // `AxumRequestFilter` extractor, which refuses an invalid one.
    let request_filter = axum_request_filter.0;

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let db_connection = db_connection_pool.get().unwrap();

    // 2. Check the permissions: the authorize middleware checked the path.

    // 3. Sanitize and validate: nothing to save, the request only reads.

    // 4. Get the CAS numbers.
    match get_many(
        &CasNumber {
            ..Default::default()
        },
        &db_connection,
        &request_filter,
    ) {
        Ok((cas_numbers, count)) => Ok(Json((cas_numbers, count))),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}

#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct GetSearchableOldResponse<T>
where
    T: Serialize,
{
    rows: Vec<T>,
    total: usize,
}

pub async fn get_cas_numbers_old(
    State(state): State<AppState>,
    axum_request_filter: AxumRequestFilter,
) -> Result<Json<Box<dyn erased_serde::Serialize>>, AppError> {
    // 1. Check the request parameters: the filter is parsed by the
    // `AxumRequestFilter` extractor, which refuses an invalid one.
    let request_filter = axum_request_filter.0;

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let db_connection = db_connection_pool.get().unwrap();

    // 2. Check the permissions: the authorize middleware checked the path.

    // 3. Sanitize and validate: nothing to save, the request only reads.

    // 4. Get the CAS numbers.
    match get_many(&CasNumber::default(), &db_connection, &request_filter) {
        Ok((cas_numbers, count)) => Ok(Json(Box::new(GetSearchableOldResponse {
            rows: cas_numbers,
            total: count,
        }))),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}

pub async fn get_ce_numbers(
    State(state): State<AppState>,
    axum_request_filter: AxumRequestFilter,
) -> Result<Json<(Vec<impl Searchable + Serialize>, usize)>, AppError> {
    // 1. Check the request parameters: the filter is parsed by the
    // `AxumRequestFilter` extractor, which refuses an invalid one.
    let request_filter = axum_request_filter.0;

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let db_connection = db_connection_pool.get().unwrap();

    // 2. Check the permissions: the authorize middleware checked the path.

    // 3. Sanitize and validate: nothing to save, the request only reads.

    // 4. Get the CE numbers.
    match get_many(
        &CeNumber {
            ..Default::default()
        },
        &db_connection,
        &request_filter,
    ) {
        Ok((ce_numbers, count)) => Ok(Json((ce_numbers, count))),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}

pub async fn get_ce_numbers_old(
    State(state): State<AppState>,
    axum_request_filter: AxumRequestFilter,
) -> Result<Json<Box<dyn erased_serde::Serialize>>, AppError> {
    // 1. Check the request parameters: the filter is parsed by the
    // `AxumRequestFilter` extractor, which refuses an invalid one.
    let request_filter = axum_request_filter.0;

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let db_connection = db_connection_pool.get().unwrap();

    // 2. Check the permissions: the authorize middleware checked the path.

    // 3. Sanitize and validate: nothing to save, the request only reads.

    // 4. Get the CE numbers.
    match get_many(
        &CeNumber {
            ..Default::default()
        },
        &db_connection,
        &request_filter,
    ) {
        Ok((ce_numbers, count)) => Ok(Json(Box::new(GetSearchableOldResponse {
            rows: ce_numbers,
            total: count,
        }))),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}

pub async fn get_categories(
    State(state): State<AppState>,
    axum_request_filter: AxumRequestFilter,
) -> Result<Json<(Vec<impl Searchable + Serialize>, usize)>, AppError> {
    // 1. Check the request parameters: the filter is parsed by the
    // `AxumRequestFilter` extractor, which refuses an invalid one.
    let request_filter = axum_request_filter.0;

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let db_connection = db_connection_pool.get().unwrap();

    // 2. Check the permissions: the authorize middleware checked the path.

    // 3. Sanitize and validate: nothing to save, the request only reads.

    // 4. Get the categories.
    match get_many(
        &Category {
            ..Default::default()
        },
        &db_connection,
        &request_filter,
    ) {
        Ok((categories, count)) => Ok(Json((categories, count))),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}

pub async fn get_categories_old(
    State(state): State<AppState>,
    axum_request_filter: AxumRequestFilter,
) -> Result<Json<Box<dyn erased_serde::Serialize>>, AppError> {
    // 1. Check the request parameters: the filter is parsed by the
    // `AxumRequestFilter` extractor, which refuses an invalid one.
    let request_filter = axum_request_filter.0;

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let db_connection = db_connection_pool.get().unwrap();

    // 2. Check the permissions: the authorize middleware checked the path.

    // 3. Sanitize and validate: nothing to save, the request only reads.

    // 4. Get the categories.
    match get_many(
        &Category {
            ..Default::default()
        },
        &db_connection,
        &request_filter,
    ) {
        Ok((categories, count)) => Ok(Json(Box::new(GetSearchableOldResponse {
            rows: categories,
            total: count,
        }))),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}

pub async fn get_classes_of_compounds(
    State(state): State<AppState>,
    axum_request_filter: AxumRequestFilter,
) -> Result<Json<(Vec<impl Searchable + Serialize>, usize)>, AppError> {
    // 1. Check the request parameters: the filter is parsed by the
    // `AxumRequestFilter` extractor, which refuses an invalid one.
    let request_filter = axum_request_filter.0;

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let db_connection = db_connection_pool.get().unwrap();

    // 2. Check the permissions: the authorize middleware checked the path.

    // 3. Sanitize and validate: nothing to save, the request only reads.

    // 4. Get the classes of compounds.
    match get_many(
        &ClassOfCompound {
            ..Default::default()
        },
        &db_connection,
        &request_filter,
    ) {
        Ok((classes_of_compounds, count)) => Ok(Json((classes_of_compounds, count))),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}

pub async fn get_classes_of_compounds_old(
    State(state): State<AppState>,
    axum_request_filter: AxumRequestFilter,
) -> Result<Json<Box<dyn erased_serde::Serialize>>, AppError> {
    // 1. Check the request parameters: the filter is parsed by the
    // `AxumRequestFilter` extractor, which refuses an invalid one.
    let request_filter = axum_request_filter.0;

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let db_connection = db_connection_pool.get().unwrap();

    // 2. Check the permissions: the authorize middleware checked the path.

    // 3. Sanitize and validate: nothing to save, the request only reads.

    // 4. Get the classes of compounds.
    match get_many(
        &ClassOfCompound {
            ..Default::default()
        },
        &db_connection,
        &request_filter,
    ) {
        Ok((classes_of_compounds, count)) => Ok(Json(Box::new(GetSearchableOldResponse {
            rows: classes_of_compounds,
            total: count,
        }))),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}

pub async fn get_empirical_formulas(
    State(state): State<AppState>,
    axum_request_filter: AxumRequestFilter,
) -> Result<Json<(Vec<impl Searchable + Serialize>, usize)>, AppError> {
    // 1. Check the request parameters: the filter is parsed by the
    // `AxumRequestFilter` extractor, which refuses an invalid one.
    let request_filter = axum_request_filter.0;

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let db_connection = db_connection_pool.get().unwrap();

    // 2. Check the permissions: the authorize middleware checked the path.

    // 3. Sanitize and validate: nothing to save, the request only reads.

    // 4. Get the empirical formulas.
    match get_many(
        &EmpiricalFormula {
            ..Default::default()
        },
        &db_connection,
        &request_filter,
    ) {
        Ok((empirical_formulas, count)) => Ok(Json((empirical_formulas, count))),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}

pub async fn get_empirical_formulas_old(
    State(state): State<AppState>,
    axum_request_filter: AxumRequestFilter,
) -> Result<Json<Box<dyn erased_serde::Serialize>>, AppError> {
    // 1. Check the request parameters: the filter is parsed by the
    // `AxumRequestFilter` extractor, which refuses an invalid one.
    let request_filter = axum_request_filter.0;

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let db_connection = db_connection_pool.get().unwrap();

    // 2. Check the permissions: the authorize middleware checked the path.

    // 3. Sanitize and validate: nothing to save, the request only reads.

    // 4. Get the empirical formulas.
    match get_many(
        &EmpiricalFormula {
            ..Default::default()
        },
        &db_connection,
        &request_filter,
    ) {
        Ok((empirical_formulas, count)) => Ok(Json(Box::new(GetSearchableOldResponse {
            rows: empirical_formulas,
            total: count,
        }))),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}

pub async fn get_linear_formulas(
    State(state): State<AppState>,
    axum_request_filter: AxumRequestFilter,
) -> Result<Json<(Vec<impl Searchable + Serialize>, usize)>, AppError> {
    // 1. Check the request parameters: the filter is parsed by the
    // `AxumRequestFilter` extractor, which refuses an invalid one.
    let request_filter = axum_request_filter.0;

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let db_connection = db_connection_pool.get().unwrap();

    // 2. Check the permissions: the authorize middleware checked the path.

    // 3. Sanitize and validate: nothing to save, the request only reads.

    // 4. Get the linear formulas.
    match get_many(
        &LinearFormula {
            ..Default::default()
        },
        &db_connection,
        &request_filter,
    ) {
        Ok((linear_formulas, count)) => Ok(Json((linear_formulas, count))),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}

pub async fn get_linear_formulas_old(
    State(state): State<AppState>,
    axum_request_filter: AxumRequestFilter,
) -> Result<Json<Box<dyn erased_serde::Serialize>>, AppError> {
    // 1. Check the request parameters: the filter is parsed by the
    // `AxumRequestFilter` extractor, which refuses an invalid one.
    let request_filter = axum_request_filter.0;

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let db_connection = db_connection_pool.get().unwrap();

    // 2. Check the permissions: the authorize middleware checked the path.

    // 3. Sanitize and validate: nothing to save, the request only reads.

    // 4. Get the linear formulas.
    match get_many(
        &LinearFormula {
            ..Default::default()
        },
        &db_connection,
        &request_filter,
    ) {
        Ok((linear_formulas, count)) => Ok(Json(Box::new(GetSearchableOldResponse {
            rows: linear_formulas,
            total: count,
        }))),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}

pub async fn get_names(
    State(state): State<AppState>,
    axum_request_filter: AxumRequestFilter,
) -> Result<Json<(Vec<impl Searchable + Serialize>, usize)>, AppError> {
    // 1. Check the request parameters: the filter is parsed by the
    // `AxumRequestFilter` extractor, which refuses an invalid one.
    let request_filter = axum_request_filter.0;

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let db_connection = db_connection_pool.get().unwrap();

    // 2. Check the permissions: the authorize middleware checked the path.

    // 3. Sanitize and validate: nothing to save, the request only reads.

    // 4. Get the names.
    match get_many(
        &Name {
            ..Default::default()
        },
        &db_connection,
        &request_filter,
    ) {
        Ok((names, count)) => Ok(Json((names, count))),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}

pub async fn get_names_old(
    State(state): State<AppState>,
    axum_request_filter: AxumRequestFilter,
) -> Result<Json<Box<dyn erased_serde::Serialize>>, AppError> {
    // 1. Check the request parameters: the filter is parsed by the
    // `AxumRequestFilter` extractor, which refuses an invalid one.
    let request_filter = axum_request_filter.0;

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let db_connection = db_connection_pool.get().unwrap();

    // 2. Check the permissions: the authorize middleware checked the path.

    // 3. Sanitize and validate: nothing to save, the request only reads.

    // 4. Get the names.
    match get_many(
        &Name {
            ..Default::default()
        },
        &db_connection,
        &request_filter,
    ) {
        Ok((names, count)) => Ok(Json(Box::new(GetSearchableOldResponse {
            rows: names,
            total: count,
        }))),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}

pub async fn get_physical_states(
    State(state): State<AppState>,
    axum_request_filter: AxumRequestFilter,
) -> Result<Json<(Vec<impl Searchable + Serialize>, usize)>, AppError> {
    // 1. Check the request parameters: the filter is parsed by the
    // `AxumRequestFilter` extractor, which refuses an invalid one.
    let request_filter = axum_request_filter.0;

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let db_connection = db_connection_pool.get().unwrap();

    // 2. Check the permissions: the authorize middleware checked the path.

    // 3. Sanitize and validate: nothing to save, the request only reads.

    // 4. Get the physical states.
    match get_many(
        &PhysicalState {
            ..Default::default()
        },
        &db_connection,
        &request_filter,
    ) {
        Ok((physical_states, count)) => Ok(Json((physical_states, count))),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}

pub async fn get_physical_states_old(
    State(state): State<AppState>,
    axum_request_filter: AxumRequestFilter,
) -> Result<Json<Box<dyn erased_serde::Serialize>>, AppError> {
    // 1. Check the request parameters: the filter is parsed by the
    // `AxumRequestFilter` extractor, which refuses an invalid one.
    let request_filter = axum_request_filter.0;

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let db_connection = db_connection_pool.get().unwrap();

    // 2. Check the permissions: the authorize middleware checked the path.

    // 3. Sanitize and validate: nothing to save, the request only reads.

    // 4. Get the physical states.
    match get_many(
        &PhysicalState {
            ..Default::default()
        },
        &db_connection,
        &request_filter,
    ) {
        Ok((physical_states, count)) => Ok(Json(Box::new(GetSearchableOldResponse {
            rows: physical_states,
            total: count,
        }))),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}

pub async fn get_symbols(
    State(state): State<AppState>,
    axum_request_filter: AxumRequestFilter,
) -> Result<Json<(Vec<impl Searchable + Serialize>, usize)>, AppError> {
    // 1. Check the request parameters: the filter is parsed by the
    // `AxumRequestFilter` extractor, which refuses an invalid one.
    let request_filter = axum_request_filter.0;

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let db_connection = db_connection_pool.get().unwrap();

    // 2. Check the permissions: the authorize middleware checked the path.

    // 3. Sanitize and validate: nothing to save, the request only reads.

    // 4. Get the symbols.
    match get_many(
        &Symbol {
            ..Default::default()
        },
        &db_connection,
        &request_filter,
    ) {
        Ok((symbols, count)) => Ok(Json((symbols, count))),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}

pub async fn get_symbols_old(
    State(state): State<AppState>,
    axum_request_filter: AxumRequestFilter,
) -> Result<Json<Box<dyn erased_serde::Serialize>>, AppError> {
    // 1. Check the request parameters: the filter is parsed by the
    // `AxumRequestFilter` extractor, which refuses an invalid one.
    let request_filter = axum_request_filter.0;

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let db_connection = db_connection_pool.get().unwrap();

    // 2. Check the permissions: the authorize middleware checked the path.

    // 3. Sanitize and validate: nothing to save, the request only reads.

    // 4. Get the symbols.
    match get_many(
        &Symbol {
            ..Default::default()
        },
        &db_connection,
        &request_filter,
    ) {
        Ok((symbols, count)) => Ok(Json(Box::new(GetSearchableOldResponse {
            rows: symbols,
            total: count,
        }))),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}

pub async fn get_tags(
    State(state): State<AppState>,
    axum_request_filter: AxumRequestFilter,
) -> Result<Json<(Vec<impl Searchable + Serialize>, usize)>, AppError> {
    // 1. Check the request parameters: the filter is parsed by the
    // `AxumRequestFilter` extractor, which refuses an invalid one.
    let request_filter = axum_request_filter.0;

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let db_connection = db_connection_pool.get().unwrap();

    // 2. Check the permissions: the authorize middleware checked the path.

    // 3. Sanitize and validate: nothing to save, the request only reads.

    // 4. Get the tags.
    match get_many(
        &Tag {
            ..Default::default()
        },
        &db_connection,
        &request_filter,
    ) {
        Ok((tags, count)) => Ok(Json((tags, count))),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}

pub async fn get_tags_old(
    State(state): State<AppState>,
    axum_request_filter: AxumRequestFilter,
) -> Result<Json<Box<dyn erased_serde::Serialize>>, AppError> {
    // 1. Check the request parameters: the filter is parsed by the
    // `AxumRequestFilter` extractor, which refuses an invalid one.
    let request_filter = axum_request_filter.0;

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let db_connection = db_connection_pool.get().unwrap();

    // 2. Check the permissions: the authorize middleware checked the path.

    // 3. Sanitize and validate: nothing to save, the request only reads.

    // 4. Get the tags.
    match get_many(
        &Tag {
            ..Default::default()
        },
        &db_connection,
        &request_filter,
    ) {
        Ok((tags, count)) => Ok(Json(Box::new(GetSearchableOldResponse {
            rows: tags,
            total: count,
        }))),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}

pub async fn get_signal_words(
    State(state): State<AppState>,
    axum_request_filter: AxumRequestFilter,
) -> Result<Json<(Vec<impl Searchable + Serialize>, usize)>, AppError> {
    // 1. Check the request parameters: the filter is parsed by the
    // `AxumRequestFilter` extractor, which refuses an invalid one.
    let request_filter = axum_request_filter.0;

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let db_connection = db_connection_pool.get().unwrap();

    // 2. Check the permissions: the authorize middleware checked the path.

    // 3. Sanitize and validate: nothing to save, the request only reads.

    // 4. Get the signal words.
    match get_many(
        &SignalWord {
            ..Default::default()
        },
        &db_connection,
        &request_filter,
    ) {
        Ok((signal_words, count)) => Ok(Json((signal_words, count))),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}

pub async fn get_signal_words_old(
    State(state): State<AppState>,
    axum_request_filter: AxumRequestFilter,
) -> Result<Json<Box<dyn erased_serde::Serialize>>, AppError> {
    // 1. Check the request parameters: the filter is parsed by the
    // `AxumRequestFilter` extractor, which refuses an invalid one.
    let request_filter = axum_request_filter.0;

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let db_connection = db_connection_pool.get().unwrap();

    // 2. Check the permissions: the authorize middleware checked the path.

    // 3. Sanitize and validate: nothing to save, the request only reads.

    // 4. Get the signal words.
    match get_many(
        &SignalWord {
            ..Default::default()
        },
        &db_connection,
        &request_filter,
    ) {
        Ok((signal_words, count)) => Ok(Json(Box::new(GetSearchableOldResponse {
            rows: signal_words,
            total: count,
        }))),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}

pub async fn get_hazard_statements(
    State(state): State<AppState>,
    axum_request_filter: AxumRequestFilter,
) -> Result<Json<(Vec<impl Searchable + Serialize>, usize)>, AppError> {
    // 1. Check the request parameters: the filter is parsed by the
    // `AxumRequestFilter` extractor, which refuses an invalid one.
    let request_filter = axum_request_filter.0;

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let db_connection = db_connection_pool.get().unwrap();

    // 2. Check the permissions: the authorize middleware checked the path.

    // 3. Sanitize and validate: nothing to save, the request only reads.

    // 4. Get the hazard statements.
    match chimitheque_db::hazardstatement::get_hazard_statements(&db_connection, &request_filter) {
        Ok((hazard_statements, count)) => Ok(Json((hazard_statements, count))),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}

pub async fn get_hazard_statements_old(
    State(state): State<AppState>,
    axum_request_filter: AxumRequestFilter,
) -> Result<Json<Box<dyn erased_serde::Serialize>>, AppError> {
    // 1. Check the request parameters: the filter is parsed by the
    // `AxumRequestFilter` extractor, which refuses an invalid one.
    let request_filter = axum_request_filter.0;

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let db_connection = db_connection_pool.get().unwrap();

    // 2. Check the permissions: the authorize middleware checked the path.

    // 3. Sanitize and validate: nothing to save, the request only reads.

    // 4. Get the hazard statements.
    match chimitheque_db::hazardstatement::get_hazard_statements(&db_connection, &request_filter) {
        Ok((hazard_statements, count)) => Ok(Json(Box::new(GetSearchableOldResponse {
            rows: hazard_statements,
            total: count,
        }))),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}

pub async fn get_precautionary_statements(
    State(state): State<AppState>,
    axum_request_filter: AxumRequestFilter,
) -> Result<Json<(Vec<impl Searchable + Serialize>, usize)>, AppError> {
    // 1. Check the request parameters: the filter is parsed by the
    // `AxumRequestFilter` extractor, which refuses an invalid one.
    let request_filter = axum_request_filter.0;

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let db_connection = db_connection_pool.get().unwrap();

    // 2. Check the permissions: the authorize middleware checked the path.

    // 3. Sanitize and validate: nothing to save, the request only reads.

    // 4. Get the precautionary statements.
    match chimitheque_db::precautionarystatement::get_precautionary_statements(
        &db_connection,
        &request_filter,
    ) {
        Ok((precautionary_statements, count)) => Ok(Json((precautionary_statements, count))),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}

pub async fn get_precautionary_statements_old(
    State(state): State<AppState>,
    axum_request_filter: AxumRequestFilter,
) -> Result<Json<Box<dyn erased_serde::Serialize>>, AppError> {
    // 1. Check the request parameters: the filter is parsed by the
    // `AxumRequestFilter` extractor, which refuses an invalid one.
    let request_filter = axum_request_filter.0;

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let db_connection = db_connection_pool.get().unwrap();

    // 2. Check the permissions: the authorize middleware checked the path.

    // 3. Sanitize and validate: nothing to save, the request only reads.

    // 4. Get the precautionary statements.
    match chimitheque_db::precautionarystatement::get_precautionary_statements(
        &db_connection,
        &request_filter,
    ) {
        Ok((precautionary_statements, count)) => Ok(Json(Box::new(GetSearchableOldResponse {
            rows: precautionary_statements,
            total: count,
        }))),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}

pub async fn get_producers(
    State(state): State<AppState>,
    axum_request_filter: AxumRequestFilter,
) -> Result<Json<(Vec<impl Searchable + Serialize>, usize)>, AppError> {
    // 1. Check the request parameters: the filter is parsed by the
    // `AxumRequestFilter` extractor, which refuses an invalid one.
    let request_filter = axum_request_filter.0;

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let db_connection = db_connection_pool.get().unwrap();

    // 2. Check the permissions: the authorize middleware checked the path.

    // 3. Sanitize and validate: nothing to save, the request only reads.

    // 4. Get the producers.
    match get_many(
        &Producer {
            ..Default::default()
        },
        &db_connection,
        &request_filter,
    ) {
        Ok((producers, count)) => Ok(Json((producers, count))),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}

pub async fn get_producers_old(
    State(state): State<AppState>,
    axum_request_filter: AxumRequestFilter,
) -> Result<Json<Box<dyn erased_serde::Serialize>>, AppError> {
    // 1. Check the request parameters: the filter is parsed by the
    // `AxumRequestFilter` extractor, which refuses an invalid one.
    let request_filter = axum_request_filter.0;

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let db_connection = db_connection_pool.get().unwrap();

    // 2. Check the permissions: the authorize middleware checked the path.

    // 3. Sanitize and validate: nothing to save, the request only reads.

    // 4. Get the producers.
    match get_many(
        &Producer {
            ..Default::default()
        },
        &db_connection,
        &request_filter,
    ) {
        Ok((producers, count)) => Ok(Json(Box::new(GetSearchableOldResponse {
            rows: producers,
            total: count,
        }))),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}

pub async fn get_suppliers(
    State(state): State<AppState>,
    axum_request_filter: AxumRequestFilter,
) -> Result<Json<(Vec<impl Searchable + Serialize>, usize)>, AppError> {
    // 1. Check the request parameters: the filter is parsed by the
    // `AxumRequestFilter` extractor, which refuses an invalid one.
    let request_filter = axum_request_filter.0;

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let db_connection = db_connection_pool.get().unwrap();

    // 2. Check the permissions: the authorize middleware checked the path.

    // 3. Sanitize and validate: nothing to save, the request only reads.

    // 4. Get the suppliers.
    match get_many(
        &Supplier {
            ..Default::default()
        },
        &db_connection,
        &request_filter,
    ) {
        Ok((suppliers, count)) => Ok(Json((suppliers, count))),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}

pub async fn get_suppliers_old(
    State(state): State<AppState>,
    axum_request_filter: AxumRequestFilter,
) -> Result<Json<Box<dyn erased_serde::Serialize>>, AppError> {
    // 1. Check the request parameters: the filter is parsed by the
    // `AxumRequestFilter` extractor, which refuses an invalid one.
    let request_filter = axum_request_filter.0;

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let db_connection = db_connection_pool.get().unwrap();

    // 2. Check the permissions: the authorize middleware checked the path.

    // 3. Sanitize and validate: nothing to save, the request only reads.

    // 4. Get the suppliers.
    match get_many(
        &Supplier {
            ..Default::default()
        },
        &db_connection,
        &request_filter,
    ) {
        Ok((suppliers, count)) => Ok(Json(Box::new(GetSearchableOldResponse {
            rows: suppliers,
            total: count,
        }))),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}

pub async fn get_producer_refs(
    State(state): State<AppState>,
    axum_request_filter: AxumRequestFilter,
) -> Result<Json<(Vec<ProducerRef>, usize)>, AppError> {
    // 1. Check the request parameters: the filter is parsed by the
    // `AxumRequestFilter` extractor, which refuses an invalid one.
    let request_filter = axum_request_filter.0;

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let db_connection = db_connection_pool.get().unwrap();

    // 2. Check the permissions: the authorize middleware checked the path.

    // 3. Sanitize and validate: nothing to save, the request only reads.

    // 4. Get the producer refs.
    match chimitheque_db::producerref::get_producer_refs(&db_connection, &request_filter) {
        Ok((producer_refs, count)) => Ok(Json((producer_refs, count))),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}

pub async fn get_producer_refs_old(
    State(state): State<AppState>,
    axum_request_filter: AxumRequestFilter,
) -> Result<Json<Box<dyn erased_serde::Serialize>>, AppError> {
    // 1. Check the request parameters: the filter is parsed by the
    // `AxumRequestFilter` extractor, which refuses an invalid one.
    let request_filter = axum_request_filter.0;

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let db_connection = db_connection_pool.get().unwrap();

    // 2. Check the permissions: the authorize middleware checked the path.

    // 3. Sanitize and validate: nothing to save, the request only reads.

    // 4. Get the producer refs.
    match chimitheque_db::producerref::get_producer_refs(&db_connection, &request_filter) {
        Ok((producer_refs, count)) => Ok(Json(Box::new(GetSearchableOldResponse {
            rows: producer_refs,
            total: count,
        }))),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}

pub async fn get_supplier_refs(
    State(state): State<AppState>,
    axum_request_filter: AxumRequestFilter,
) -> Result<Json<(Vec<SupplierRef>, usize)>, AppError> {
    // 1. Check the request parameters: the filter is parsed by the
    // `AxumRequestFilter` extractor, which refuses an invalid one.
    let request_filter = axum_request_filter.0;

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let db_connection = db_connection_pool.get().unwrap();

    // 2. Check the permissions: the authorize middleware checked the path.

    // 3. Sanitize and validate: nothing to save, the request only reads.

    // 4. Get the supplier refs.
    match chimitheque_db::supplierref::get_supplier_refs(&db_connection, &request_filter) {
        Ok((supplier_refs, count)) => Ok(Json((supplier_refs, count))),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}

pub async fn get_supplier_refs_old(
    State(state): State<AppState>,
    axum_request_filter: AxumRequestFilter,
) -> Result<Json<Box<dyn erased_serde::Serialize>>, AppError> {
    // 1. Check the request parameters: the filter is parsed by the
    // `AxumRequestFilter` extractor, which refuses an invalid one.
    let request_filter = axum_request_filter.0;

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let db_connection = db_connection_pool.get().unwrap();

    // 2. Check the permissions: the authorize middleware checked the path.

    // 3. Sanitize and validate: nothing to save, the request only reads.

    // 4. Get the supplier refs.
    match chimitheque_db::supplierref::get_supplier_refs(&db_connection, &request_filter) {
        Ok((supplier_refs, count)) => Ok(Json(Box::new(GetSearchableOldResponse {
            rows: supplier_refs,
            total: count,
        }))),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}

pub async fn get_units(
    State(state): State<AppState>,
    axum_request_filter: AxumRequestFilter,
) -> Result<Json<(Vec<Unit>, usize)>, AppError> {
    // 1. Check the request parameters: the filter is parsed by the
    // `AxumRequestFilter` extractor, which refuses an invalid one.
    let request_filter = axum_request_filter.0;

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let db_connection = db_connection_pool.get().unwrap();

    // 2. Check the permissions: the authorize middleware checked the path.

    // 3. Sanitize and validate: nothing to save, the request only reads.

    // 4. Get the units.
    match chimitheque_db::unit::get_units(&db_connection, request_filter) {
        Ok((units, count)) => Ok(Json((units, count))),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}

pub async fn get_units_old(
    State(state): State<AppState>,
    axum_request_filter: AxumRequestFilter,
) -> Result<Json<Box<dyn erased_serde::Serialize>>, AppError> {
    // 1. Check the request parameters: the filter is parsed by the
    // `AxumRequestFilter` extractor, which refuses an invalid one.
    let request_filter = axum_request_filter.0;

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let db_connection = db_connection_pool.get().unwrap();

    // 2. Check the permissions: the authorize middleware checked the path.

    // 3. Sanitize and validate: nothing to save, the request only reads.

    // 4. Get the units.
    match chimitheque_db::unit::get_units(&db_connection, request_filter) {
        Ok((units, count)) => Ok(Json(Box::new(GetSearchableOldResponse {
            rows: units,
            total: count,
        }))),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}

pub async fn create_producer(
    State(state): State<AppState>,
    Json(producer): Json<Producer>,
) -> Result<Json<u64>, AppError> {
    // 1. Check the request parameters: none, the producer is the body.

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let db_connection = db_connection_pool.get().unwrap();

    // 2. Check the permissions: the authorize middleware checked the path: the
    // person writes the products.

    // 3. Sanitize and validate the producer.
    let mut producer = producer.clone();
    if let Err(err) = producer.sanitize_and_validate() {
        return Err(AppError::InputValidation(err.to_string()));
    }

    // 4. Save the producer: an existing one with the same label is reused.
    match chimitheque_db::searchable::create_update(
        &Producer {
            ..Default::default()
        },
        None,
        &db_connection,
        &producer.producer_label,
    ) {
        Ok(producer_id) => Ok(Json(producer_id)),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}

pub async fn create_supplier(
    State(state): State<AppState>,
    Json(supplier): Json<Supplier>,
) -> Result<Json<u64>, AppError> {
    // 1. Check the request parameters: none, the supplier is the body.

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let db_connection = db_connection_pool.get().unwrap();

    // 2. Check the permissions: the authorize middleware checked the path: the
    // person writes the products.

    // 3. Sanitize and validate the supplier.
    let mut supplier = supplier.clone();
    if let Err(err) = supplier.sanitize_and_validate() {
        return Err(AppError::InputValidation(err.to_string()));
    }

    // 4. Save the supplier: an existing one with the same label is reused.
    match chimitheque_db::searchable::create_update(
        &Supplier {
            ..Default::default()
        },
        None,
        &db_connection,
        &supplier.supplier_label,
    ) {
        Ok(supplier_id) => Ok(Json(supplier_id)),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}
