use axum::{
    Json,
    extract::{Path, State},
    http::HeaderMap,
};
use chimitheque_db::reference::Reference;
use chimitheque_types::{person::Person, requestfilter::RequestFilter};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use tracing::info;

use crate::{
    AppState,
    authorization::{
        Requester, StoredPerson, check_permissions_in_entities, check_person_save,
        person_is_deletable,
    },
    axumrequestfilter::AxumRequestFilter,
    errors::AppError,
    utils::{
        begin_write, commit, get_chimitheque_person_id_from_headers, refuse_if,
        refuse_missing_references, saved_item_id,
    },
};

pub async fn get_connected_user(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Person>, AppError> {
    info!("get_connected_user");

    // 1. Check the request parameters: none, the person is the one of the
    // request headers.

    // Get the chimitheque_person_id.
    let chimitheque_person_id = get_chimitheque_person_id_from_headers(&headers)?;

    info!("chimitheque_person_id: {}", chimitheque_person_id);

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let db_connection = db_connection_pool.get().unwrap();

    // 2. Check the permissions: the person always reads themselves.

    // 3. Sanitize and validate: nothing to save, the request only reads.

    // 4. Get the person: none for an unknown id.
    let maybe_people = chimitheque_db::person::get_people(
        &db_connection,
        &RequestFilter {
            id: Some(chimitheque_person_id),
            ..Default::default()
        },
        chimitheque_person_id,
    );

    match maybe_people {
        Ok((people, _)) => people
            .into_iter()
            .next()
            .map(Json)
            .ok_or(AppError::PermissionDenied),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}

pub async fn get_people(
    State(state): State<AppState>,
    headers: HeaderMap,
    axum_request_filter: AxumRequestFilter,
) -> Result<Json<(Vec<Person>, usize)>, AppError> {
    info!("get_people");

    // 1. Check the request parameters: the filter is parsed by the
    // `AxumRequestFilter` extractor, which refuses an invalid one.
    let request_filter = axum_request_filter.0;

    // Get the chimitheque_person_id.
    let chimitheque_person_id = get_chimitheque_person_id_from_headers(&headers)?;

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let db_connection = db_connection_pool.get().unwrap();

    // 2. Check the permissions: the authorize middleware checked the path,
    // and only what the person can read is returned.

    // 3. Sanitize and validate: nothing to save, the request only reads.

    // 4. Get the people.
    let mayerr_people =
        chimitheque_db::person::get_people(&db_connection, &request_filter, chimitheque_person_id);

    match mayerr_people {
        Ok(people) => Ok(Json(people)),
        Err(err) => Err(AppError::Database(err.to_string())),
    }
}

#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct GetPeopleOldResponse {
    rows: Vec<Person>,
    total: usize,
}

pub async fn get_people_old(
    State(state): State<AppState>,
    headers: HeaderMap,
    axum_request_filter: AxumRequestFilter,
) -> Result<Json<Box<dyn erased_serde::Serialize>>, AppError> {
    info!("get_people_old");

    // 1. Check the request parameters: the filter is parsed by the
    // `AxumRequestFilter` extractor, which refuses an invalid one.
    let request_filter = axum_request_filter.0;

    // Get the chimitheque_person_id.
    let chimitheque_person_id = get_chimitheque_person_id_from_headers(&headers)?;

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let db_connection = db_connection_pool.get().unwrap();

    // 2. Check the permissions: the authorize middleware checked the path,
    // and only what the person can read is returned.

    // 3. Sanitize and validate: nothing to save, the request only reads.

    // 4. Get the people.
    let mayerr_people = chimitheque_db::person::get_people(
        &db_connection,
        &request_filter.clone(),
        chimitheque_person_id,
    );

    if request_filter.id.is_none() {
        match mayerr_people {
            Ok(people) => Ok(Json(Box::new(GetPeopleOldResponse {
                rows: people.0,
                total: people.1,
            }))),
            Err(err) => Err(AppError::Database(err.to_string())),
        }
    } else {
        match mayerr_people {
            Ok(people) => Ok(Json(Box::new(people.0.first().unwrap().to_owned()))),
            Err(err) => Err(AppError::Database(err.to_string())),
        }
    }
}

#[derive(Deserialize)]
pub struct CreateUpdatePersonPathParameters {
    #[serde(default)]
    id: u64,
}

pub async fn create_update_person(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(path_params): Path<CreateUpdatePersonPathParameters>,
    Json(person): Json<Person>,
) -> Result<Json<u64>, AppError> {
    info!("create_update_person: {}", person);

    // 1. Check the request parameters.
    //
    // update? The id of the path, `None` for a create.
    let mut person = person.clone();
    person.person_id = saved_item_id(path_params.id, person.person_id)?;

    // Get the chimitheque_person_id.
    let chimitheque_person_id = get_chimitheque_person_id_from_headers(&headers)?;

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let mut db_connection = db_connection_pool.get().unwrap();

    // The checks and the write run in one transaction.
    let db_transaction = begin_write(&mut db_connection)?;

    // 2. Check the permissions: the authorize middleware checked the path
    // (`can_update_person` for an update), the body is checked here: the
    // managers, permissions and memberships the requester may not change.
    let requester = get_requester(&db_transaction, chimitheque_person_id)?;
    let stored = match person.person_id {
        Some(person_id) => StoredPerson {
            permissions: chimitheque_db::person::person_permissions(&db_transaction, person_id)
                .map_err(|err| AppError::Database(err.to_string()))?,
            managed_entity_ids: chimitheque_db::person::managed_entity_ids(
                &db_transaction,
                person_id,
            )
            .map_err(|err| AppError::Database(err.to_string()))?,
            member_entity_ids: chimitheque_db::person::member_entity_ids(
                &db_transaction,
                person_id,
            )
            .map_err(|err| AppError::Database(err.to_string()))?,
            is_admin: chimitheque_db::person::is_person_admin(&db_transaction, person_id)
                .map_err(|err| AppError::Database(err.to_string()))?,
        },
        None => StoredPerson::default(),
    };

    // No permission outside the entities of the person: a person removed from
    // an entity loses its permissions there.
    check_permissions_in_entities(&person).map_err(AppError::InputValidation)?;
    check_person_save(&requester, &stored, &person).map_err(AppError::InputValidation)?;

    // 3. Sanitize and validate the person.
    if let Err(err) = person.sanitize_and_validate() {
        return Err(AppError::InputValidation(err.to_string()));
    }

    // The memberships and the permissions are saved as given: an empty list
    // removes them.
    if person.entities.is_none() || person.permissions.is_none() {
        return Err(AppError::InputValidation(
            "entities and permissions are required".to_string(),
        ));
    }

    // The email is unique, and the entities exist.
    refuse_if(
        chimitheque_db::person::person_email_exists(
            &db_transaction,
            &person.person_email,
            person.person_id,
        ),
        "a person with this email already exists",
    )?;
    refuse_missing_references(
        &db_transaction,
        &chimitheque_db::person::person_references(&person),
    )?;

    // 4. Save the person.
    let mayerr_person_id = chimitheque_db::person::create_update_person(&db_transaction, person);

    commit(db_transaction, mayerr_person_id).map(Json)
}

pub async fn delete_person(
    State(state): State<AppState>,
    Path(id): Path<u64>,
) -> Result<(), AppError> {
    info!("delete_person: {}", id);

    // 1. Check the request parameters: the person id of the path, checked to
    // exist in 3.

    // Get the connection from the database.
    let db_connection_pool = state.db_connection_pool.clone();
    let mut db_connection = db_connection_pool.get().unwrap();

    // The checks and the write run in one transaction.
    let db_transaction = begin_write(&mut db_connection)?;

    // 2. Check the permissions: the authorize middleware checked the path
    // (`can_delete_person`, which also refuses to delete an admin).

    // 3. Validate: the person exists.
    refuse_missing_references(
        &db_transaction,
        &[Reference::new("person", "person", Some(id))],
    )?;

    // Checked again in the transaction: the authorize middleware checked it
    // before, outside.
    if !person_is_deletable(&db_transaction, id)? {
        return Err(AppError::InputValidation(
            "a manager or an admin can not be deleted".to_string(),
        ));
    }

    // 4. Delete the person: their products and storages are given to the
    // admin (person 1), who can not be deleted.
    let written = chimitheque_db::person::delete_person(&db_transaction, id);
    commit(db_transaction, written)
}

/// Returns whether the person is an admin, and the entities they manage.
fn get_requester(db_connection: &Connection, person_id: u64) -> Result<Requester, AppError> {
    Ok(Requester {
        is_admin: chimitheque_db::person::is_person_admin(db_connection, person_id)
            .map_err(|err| AppError::Database(err.to_string()))?,
        managed_entity_ids: chimitheque_db::person::managed_entity_ids(db_connection, person_id)
            .map_err(|err| AppError::Database(err.to_string()))?,
    })
}
