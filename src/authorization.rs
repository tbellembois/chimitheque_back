//! The permission checks.
//!
//! - [`authorize`] checks the request path, before the handler, in the
//!   authorize middleware: the item, the action and the item id.
//! - The other functions check the request body, in the handlers.

use chimitheque_types::{
    permission::{Permission, PermissionItem, PermissionName, ProtectedItem},
    person::Person,
    product::Product,
};
use http::Method;
use rusqlite::Connection;

use crate::errors::AppError;

/// The action of a request, from its HTTP method.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    /// `GET`.
    Read,
    /// `POST`.
    Create,
    /// `PUT`.
    Update,
    /// `DELETE`.
    Delete,
}

impl Action {
    /// Returns the action of the method, or `None` for another method.
    pub(crate) fn from_method(method: &Method) -> Option<Self> {
        match *method {
            Method::GET => Some(Self::Read),
            Method::POST => Some(Self::Create),
            Method::PUT => Some(Self::Update),
            Method::DELETE => Some(Self::Delete),
            _ => None,
        }
    }
}

/// The item id of the request path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PathId {
    /// No id, e.g. `/storages`.
    NoId,
    /// A numeric id, e.g. `/storages/12`.
    Number(u64),
    /// Another id, e.g. `/products/pubchemautocomplete/ethanol`.
    Text,
}

impl PathId {
    /// Returns the id of the path parameter, if any.
    pub(crate) fn parse(id: Option<&str>) -> Self {
        match id {
            None | Some("") => Self::NoId,
            Some(id) => id.parse().map_or(Self::Text, Self::Number),
        }
    }
}

/// The database, and the person who sends the request.
pub(crate) struct Ctx<'a> {
    /// The database connection.
    pub db: &'a Connection,
    /// The id of the person who sends the request.
    pub person_id: u64,
}

/// Returns whether the person may perform the `action` on the protected `item`
/// (the first segment of the request path, e.g. `storages`), with the path
/// `id`.
///
/// One line per rule: anything not listed is refused. A rule matching any id
/// (`_`) does not use it. The rights come from the roles (admin, manager,
/// member) and the permissions, see `chimitheque_db::permission`.
///
/// # Errors
///
/// Returns `AppError::Database` if a query fails.
// Kept as a table, one line per rule, even when two rules are the same.
#[rustfmt::skip]
#[allow(clippy::match_same_arms)]
pub(crate) fn authorize(ctx: &Ctx, item: ProtectedItem, action: Action, id: PathId) -> Result<bool, AppError> {
    use Action::{Create, Delete, Read, Update};
    use PathId::{NoId, Number};
    use ProtectedItem::{Bookmarks, Borrows, Entities, People, Products, Stocks, StoreLocations, Storages};

    match (item, action, id) {
        // item                action           id
        (Products,             Create,          Number(id)) => can_update_product(ctx, id),
        (Products,             Create,          _)          => can_writes_products(ctx),
        (Products,             Read,            _)          => can_reads_products(ctx),
        (Products,             Update,          Number(id)) => can_update_product(ctx, id),
        (Products,             Delete,          Number(id)) => can_delete_product(ctx, id),

        (Storages,             Create,          _)          => can_access_storages_of_entity(ctx, Create, None),
        (Storages,             Read,            NoId)       => can_access_storages_of_entity(ctx, Read, None),
        (Storages,             Read,            Number(id)) => can_access_storage(ctx, Read, id),
        (Borrows,              Update,          Number(id)) => can_access_storage(ctx, Read, id),
        (Storages,             Update | Delete, Number(id)) => can_access_storage(ctx, action, id),

        (StoreLocations,       Create,          _)          => manages(ctx, None),
        (StoreLocations,       Read,            NoId)       => can_access_storages_of_entity(ctx, Read, None),
        (StoreLocations,       Read,            Number(id)) => can_read_store_location(ctx, id),
        (StoreLocations,       Update,          Number(id)) => can_update_store_location(ctx, id),
        (StoreLocations,       Delete,          Number(id)) => can_delete_store_location(ctx, id),

        (People,               Create,          _)          => manages(ctx, None),
        (People,               Read,            NoId)       => belongs(ctx, None),
        (People,               Read,            Number(id)) => can_read_person(ctx, id),
        (People,               Update,          Number(id)) => can_update_person(ctx, id),
        (People,               Delete,          Number(id)) => can_delete_person(ctx, id),

        (Entities,             Create,          _)          => is_admin(ctx, ctx.person_id),
        (Entities,             Read,            NoId)       => belongs(ctx, None),
        (Entities,             Read,            Number(id)) => belongs(ctx, Some(id)),
        (Entities,             Update,          _)          => is_admin(ctx, ctx.person_id),
        (Entities,             Delete,          Number(id)) => can_delete_entity(ctx, id),

        (Bookmarks,            Update,          Number(id)) => can_bookmark_product(ctx, id),
        (Bookmarks,            Update,          NoId)       => can_reads_products(ctx),

        (Stocks,               _,               _)          => can_access_storages_of_entity(ctx, Read, None),

        _ => Ok(false),
    }
}

/// A restricted product is bookmarked by the people who can read it.
fn can_bookmark_product(ctx: &Ctx, id: u64) -> Result<bool, AppError> {
    Ok(can_reads_products(ctx)?
        && (!db(chimitheque_db::product::product_is_restricted(ctx.db, id))?
            || can_reads_restricted_products(ctx)?))
}

/// A restricted product is written by the people who can read it.
fn can_update_product(ctx: &Ctx, id: u64) -> Result<bool, AppError> {
    Ok(can_writes_products(ctx)?
        && (!db(chimitheque_db::product::product_is_restricted(ctx.db, id))?
            || can_reads_restricted_products(ctx)?))
}

/// A product with storages, archived and history ones included, can not be
/// deleted.
fn can_delete_product(ctx: &Ctx, id: u64) -> Result<bool, AppError> {
    Ok(can_update_product(ctx, id)? && product_is_deletable(ctx.db, id)?)
}

/// Whether the product can be deleted: it has no storage, archived and history
/// ones included. Checked again by the handler, in its write transaction.
pub(crate) fn product_is_deletable(db_connection: &Connection, id: u64) -> Result<bool, AppError> {
    Ok(!db(chimitheque_db::product::product_has_storages(
        db_connection,
        id,
    ))?)
}

/// The storage, in the entity of its store location. An unknown storage is in
/// no entity: the admin only. A storage of a restricted product, for any
/// action (borrowing included), needs to read the restricted products too.
fn can_access_storage(ctx: &Ctx, action: Action, id: u64) -> Result<bool, AppError> {
    match db(chimitheque_db::storage::storage_entity_id(ctx.db, id))? {
        Some(entity_id) => Ok(can_access_storages_of_entity(ctx, action, Some(entity_id))?
            && (!db(chimitheque_db::storage::storage_product_is_restricted(
                ctx.db, id,
            ))? || can_reads_restricted_products(ctx)?)),
        None => is_admin(ctx, ctx.person_id),
    }
}

/// The entity of the store location; `None` for an unknown store location.
fn store_location_entity(ctx: &Ctx, id: u64) -> Result<Option<u64>, AppError> {
    db(chimitheque_db::storelocation::store_location_entity_id(
        ctx.db, id,
    ))
}

/// Read with the storages of its entity. An unknown store location: the admin
/// only.
fn can_read_store_location(ctx: &Ctx, id: u64) -> Result<bool, AppError> {
    match store_location_entity(ctx, id)? {
        Some(entity_id) => can_access_storages_of_entity(ctx, Action::Read, Some(entity_id)),
        None => is_admin(ctx, ctx.person_id),
    }
}

/// Written by the managers of its entity. An unknown store location: the admin
/// only.
fn can_update_store_location(ctx: &Ctx, id: u64) -> Result<bool, AppError> {
    match store_location_entity(ctx, id)? {
        Some(entity_id) => manages(ctx, Some(entity_id)),
        None => is_admin(ctx, ctx.person_id),
    }
}

/// A store location with children or storages can not be deleted.
fn can_delete_store_location(ctx: &Ctx, id: u64) -> Result<bool, AppError> {
    Ok(can_update_store_location(ctx, id)? && store_location_is_deletable(ctx.db, id)?)
}

/// Whether the store location can be deleted: it has no children and no
/// storages. Checked again by the handler, in its write transaction.
pub(crate) fn store_location_is_deletable(
    db_connection: &Connection,
    id: u64,
) -> Result<bool, AppError> {
    Ok(
        !db(chimitheque_db::storelocation::store_location_has_children(
            db_connection,
            id,
        ))? && !db(chimitheque_db::storelocation::store_location_has_storages(
            db_connection,
            id,
        ))?,
    )
}

/// Reading a person: by the people of their entities; a person with no entity
/// by the admins and the managers.
fn can_read_person(ctx: &Ctx, id: u64) -> Result<bool, AppError> {
    let Some(entity_ids) = person_entity_ids(ctx, id)? else {
        return Ok(false);
    };
    if entity_ids.is_empty() {
        return manages(ctx, None);
    }
    for entity_id in entity_ids {
        if belongs(ctx, Some(entity_id))? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Updating a person: not yourself, nor an admin; by an admin, or by a manager
/// of one of their entities (any manager for a person with no entity), except
/// another manager.
fn can_update_person(ctx: &Ctx, id: u64) -> Result<bool, AppError> {
    let Some(entity_ids) = person_entity_ids(ctx, id)? else {
        return Ok(false);
    };
    if id == ctx.person_id || is_admin(ctx, id)? {
        return Ok(false);
    }
    if is_admin(ctx, ctx.person_id)? {
        return Ok(true);
    }
    if is_manager(ctx, id)? {
        return Ok(false);
    }
    if entity_ids.is_empty() {
        return manages(ctx, None);
    }
    for entity_id in entity_ids {
        if manages(ctx, Some(entity_id))? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Deleting a person: by an admin, not yourself, a manager or an admin.
fn can_delete_person(ctx: &Ctx, id: u64) -> Result<bool, AppError> {
    Ok(id != ctx.person_id && is_admin(ctx, ctx.person_id)? && person_is_deletable(ctx.db, id)?)
}

/// Whether the person can be deleted: they are not a manager, nor an admin.
/// Checked again by the handler, in its write transaction.
pub(crate) fn person_is_deletable(db_connection: &Connection, id: u64) -> Result<bool, AppError> {
    Ok(db(chimitheque_db::person::managed_entity_ids(
        db_connection,
        id,
    ))?
    .is_empty()
        && !db(chimitheque_db::person::is_person_admin(db_connection, id))?)
}

/// Deleting an entity: by an admin, without members or store locations.
fn can_delete_entity(ctx: &Ctx, id: u64) -> Result<bool, AppError> {
    Ok(is_admin(ctx, ctx.person_id)? && entity_is_deletable(ctx.db, id)?)
}

/// Whether the entity can be deleted: it has no members and no store
/// locations. Checked again by the handler, in its write transaction.
pub(crate) fn entity_is_deletable(db_connection: &Connection, id: u64) -> Result<bool, AppError> {
    Ok(!db(chimitheque_db::entity::entity_has_members(
        db_connection,
        id,
    ))? && !db(chimitheque_db::entity::entity_has_store_locations(
        db_connection,
        id,
    ))?)
}

/// The entities the person is a member of, or manages, or `None` for an
/// unknown person.
fn person_entity_ids(ctx: &Ctx, id: u64) -> Result<Option<Vec<u64>>, AppError> {
    if !db(chimitheque_db::person::person_exists(ctx.db, id))? {
        return Ok(None);
    }
    let mut entity_ids = db(chimitheque_db::person::member_entity_ids(ctx.db, id))?;
    entity_ids.extend(db(chimitheque_db::person::managed_entity_ids(ctx.db, id))?);
    entity_ids.sort_unstable();
    entity_ids.dedup();
    Ok(Some(entity_ids))
}

/// Whether the requester can read, or write for another action, the storages
/// of the entity, or of any entity for `None`.
fn can_access_storages_of_entity(
    ctx: &Ctx,
    action: Action,
    entity_id: Option<u64>,
) -> Result<bool, AppError> {
    db(chimitheque_db::permission::person_can_access_storages(
        ctx.db,
        ctx.person_id,
        action != Action::Read,
        entity_id,
    ))
}

/// Whether the requester is an admin, or manages the entity, or any entity for
/// `None`.
fn manages(ctx: &Ctx, entity_id: Option<u64>) -> Result<bool, AppError> {
    db(chimitheque_db::permission::person_manages_entity(
        ctx.db,
        ctx.person_id,
        entity_id,
    ))
}

/// Whether the requester is an admin, or belongs to the entity, or to any
/// entity for `None`.
fn belongs(ctx: &Ctx, entity_id: Option<u64>) -> Result<bool, AppError> {
    db(chimitheque_db::permission::person_belongs_to_entity(
        ctx.db,
        ctx.person_id,
        entity_id,
    ))
}

/// Whether the requester can read the products.
fn can_reads_products(ctx: &Ctx) -> Result<bool, AppError> {
    db(chimitheque_db::permission::person_can_read_products(
        ctx.db,
        ctx.person_id,
    ))
}

/// Whether the requester can write the products.
fn can_writes_products(ctx: &Ctx) -> Result<bool, AppError> {
    db(chimitheque_db::permission::person_can_write_products(
        ctx.db,
        ctx.person_id,
    ))
}

/// Whether the requester can read the restricted products.
fn can_reads_restricted_products(ctx: &Ctx) -> Result<bool, AppError> {
    db(chimitheque_db::permission::person_can_read_restricted_products(ctx.db, ctx.person_id))
}

/// Whether the person is an admin.
fn is_admin(ctx: &Ctx, person_id: u64) -> Result<bool, AppError> {
    db(chimitheque_db::person::is_person_admin(ctx.db, person_id))
}

/// Whether the person manages an entity.
fn is_manager(ctx: &Ctx, person_id: u64) -> Result<bool, AppError> {
    Ok(!db(chimitheque_db::person::managed_entity_ids(
        ctx.db, person_id,
    ))?
    .is_empty())
}

/// Turns a database error into `AppError::Database`.
fn db<T>(result: Result<T, Box<dyn std::error::Error + Send + Sync>>) -> Result<T, AppError> {
    result.map_err(|err| AppError::Database(err.to_string()))
}

/// What a saved person had before the save; empty for a new person.
#[derive(Debug, Default)]
pub(crate) struct StoredPerson {
    /// The stored permissions.
    pub permissions: Vec<Permission>,
    /// The ids of the entities the person manages.
    pub managed_entity_ids: Vec<u64>,
    /// The ids of the entities the person is a member of.
    pub member_entity_ids: Vec<u64>,
    /// Whether the person is an admin.
    pub is_admin: bool,
}

/// The person who sends the request.
#[derive(Debug, Default)]
pub(crate) struct Requester {
    /// Whether the requester is an admin.
    pub is_admin: bool,
    /// The ids of the entities the requester manages.
    pub managed_entity_ids: Vec<u64>,
}

/// A permission, without its person.
type Grant = (PermissionName, PermissionItem, Option<u64>);

/// Checks that the saved person has no permission outside their entities: on
/// the storages of an entity they are not a member of, or any without an
/// entity. A person removed from an entity must lose its permissions there.
///
/// # Errors
///
/// Returns the reason of a refusal.
pub(crate) fn check_permissions_in_entities(person: &Person) -> Result<(), String> {
    let member_entity_ids = member_entity_ids(person);
    for permission in person.permissions.iter().flatten() {
        if member_entity_ids.is_empty() {
            return Err("a person with no entity can not have a permission".to_string());
        }
        if let Some(entity_id) = permission.permission_entity
            && !member_entity_ids.contains(&entity_id)
        {
            return Err(format!(
                "a permission on the storages of entity {entity_id}, which the person is not a member of"
            ));
        }
    }
    Ok(())
}

/// Checks that the requester may save the person, after
/// [`check_permissions_in_entities`].
///
/// - Managers are set on the entities, by an admin: the saved person can not
///   change them.
/// - Admins have no entity and no permission: their rights come from their
///   role. Managers only have storages permissions, on the entities they do
///   not manage.
/// - A non-admin can only change the storages permissions of the entities they
///   manage, and the products permissions of the people of those entities.
/// - A non-admin can only add people to, or remove them from, the entities they
///   manage.
///
/// # Errors
///
/// Returns the reason of a refusal.
pub(crate) fn check_person_save(
    requester: &Requester,
    stored: &StoredPerson,
    person: &Person,
) -> Result<(), String> {
    if let Some(managed_entities) = &person.managed_entities {
        let mut managed_entity_ids: Vec<u64> = managed_entities
            .iter()
            .filter_map(|entity| entity.entity_id)
            .collect();
        managed_entity_ids.sort_unstable();
        managed_entity_ids.dedup();

        if managed_entity_ids != stored.managed_entity_ids {
            return Err("the managers of an entity are set on the entity, by an admin".to_string());
        }
    }

    let stored_grants = grants(&stored.permissions);
    let grants = grants(person.permissions.as_deref().unwrap_or_default());

    if stored.is_admin && !grants.is_empty() {
        return Err("an admin has no permission: their rights come from their role".to_string());
    }

    if stored.is_admin && !member_entity_ids(person).is_empty() {
        return Err("an admin has no entity: their rights come from their role".to_string());
    }

    // A manager has only storages permissions, on the entities they do not
    // manage: their role gives them the products and their managed entities.
    if grants.iter().any(|grant| match grant.2 {
        Some(entity_id) => stored.managed_entity_ids.contains(&entity_id),
        None => !stored.managed_entity_ids.is_empty(),
    }) {
        return Err(
            "a manager has no permission on the products, nor on the storages of the entities they manage: their role gives them"
                .to_string(),
        );
    }

    if !requester.is_admin {
        let manages = |entity_id: &u64| requester.managed_entity_ids.contains(entity_id);
        let member_entity_ids = member_entity_ids(person);

        // The products permissions, of a person of a managed entity, before or
        // after the save.
        let in_a_managed_entity = member_entity_ids
            .iter()
            .chain(&stored.member_entity_ids)
            .any(manages);

        // The grants the requester can not change.
        let is_fixed = |grant: &&Grant| match grant.2 {
            Some(entity_id) => !manages(&entity_id),
            None => !in_a_managed_entity,
        };
        let fixed_grants: Vec<Grant> = grants.iter().filter(is_fixed).cloned().collect();
        let stored_fixed_grants: Vec<Grant> =
            stored_grants.iter().filter(is_fixed).cloned().collect();

        // The same grants, in any order.
        if !(fixed_grants
            .iter()
            .all(|grant| stored_fixed_grants.contains(grant))
            && stored_fixed_grants
                .iter()
                .all(|grant| fixed_grants.contains(grant)))
        {
            return Err(
                "only an admin can change the permissions on the entities you do not manage, or of their people"
                    .to_string(),
            );
        }

        // Memberships of the entities the requester does not manage.
        let unmanaged = |entity_ids: &[u64]| -> Vec<u64> {
            let mut entity_ids: Vec<u64> = entity_ids
                .iter()
                .filter(|entity_id| !manages(entity_id))
                .copied()
                .collect();
            entity_ids.sort_unstable();
            entity_ids.dedup();
            entity_ids
        };

        if unmanaged(&member_entity_ids) != unmanaged(&stored.member_entity_ids) {
            return Err(
                "only an admin can add people to, or remove them from, entities you do not manage"
                    .to_string(),
            );
        }
    }

    Ok(())
}

/// Refuses unless the person can write the storages of the entity of the store
/// location.
///
/// # Errors
///
/// Returns `AppError::InputValidation` on a refusal or an unknown store
/// location, or `AppError::Database`.
pub(crate) fn refuse_unless_can_write_storages_in(
    db_connection: &Connection,
    person_id: u64,
    store_location_id: u64,
) -> Result<(), AppError> {
    // The storages belong to the entity of their store location: an unknown
    // store location has none.
    let entity_id = db(chimitheque_db::storelocation::store_location_entity_id(
        db_connection,
        store_location_id,
    ))?
    .ok_or_else(|| {
        AppError::InputValidation(format!("unknown store_location id {store_location_id}"))
    })?;
    // `true`: writing, not only reading, the storages of this entity. An admin
    // always can.
    if db(chimitheque_db::permission::person_can_access_storages(
        db_connection,
        person_id,
        true,
        Some(entity_id),
    ))? {
        Ok(())
    } else {
        Err(AppError::InputValidation(format!(
            "you can not write the storages of entity {entity_id}"
        )))
    }
}

/// Refuses unless the person is an admin or manages the entity.
///
/// # Errors
///
/// Returns `AppError::InputValidation` on a refusal, or `AppError::Database`.
pub(crate) fn refuse_unless_manages_entity(
    db_connection: &Connection,
    person_id: u64,
    entity_id: u64,
) -> Result<(), AppError> {
    // An admin manages every entity.
    if db(chimitheque_db::permission::person_manages_entity(
        db_connection,
        person_id,
        Some(entity_id),
    ))? {
        Ok(())
    } else {
        Err(AppError::InputValidation(format!(
            "you do not manage entity {entity_id}"
        )))
    }
}

/// Refuses to store a restricted product unless the person can read the
/// restricted products: an admin, a manager, or a person with `r` on the
/// `rproducts` (writing the storages is checked by
/// [`refuse_unless_can_write_storages_in`]).
///
/// # Errors
///
/// Returns `AppError::InputValidation` on a refusal, or `AppError::Database`.
pub(crate) fn refuse_unless_can_store_product(
    db_connection: &Connection,
    person_id: u64,
    product_id: u64,
) -> Result<(), AppError> {
    // Any product that is not restricted can be stored; a restricted one only
    // by a person who can read the restricted products.
    if db(chimitheque_db::product::product_is_restricted(
        db_connection,
        product_id,
    ))? && !db(
        chimitheque_db::permission::person_can_read_restricted_products(db_connection, person_id),
    )? {
        return Err(AppError::InputValidation(
            "you can not store the restricted products".to_string(),
        ));
    }
    Ok(())
}

/// Refuses a store location that can not store storages.
///
/// # Errors
///
/// Returns `AppError::InputValidation` on a refusal, or `AppError::Database`.
pub(crate) fn refuse_unless_store_location_can_store(
    db_connection: &Connection,
    store_location_id: u64,
) -> Result<(), AppError> {
    // An unknown store location can not store either.
    if db(chimitheque_db::storelocation::store_location_can_store(
        db_connection,
        store_location_id,
    ))? {
        Ok(())
    } else {
        Err(AppError::InputValidation(format!(
            "store location {store_location_id} can not store"
        )))
    }
}

/// Refuses to write a restricted product, or to restrict a product, unless the
/// person can read the restricted products.
///
/// # Errors
///
/// Returns `AppError::InputValidation` on a refusal, or `AppError::Database`.
pub(crate) fn refuse_unless_can_write_product(
    db_connection: &Connection,
    person_id: u64,
    product: &Product,
) -> Result<(), AppError> {
    // The product is restricted by this request, or is already restricted in
    // the database: a request can not lift the restriction to get around the
    // check. A new product has nothing stored yet.
    let restricted = product.product_restricted
        || match product.product_id {
            Some(product_id) => db(chimitheque_db::product::product_is_restricted(
                db_connection,
                product_id,
            ))?,
            None => false,
        };
    // Writing a product that is not restricted needs no extra permission here.
    if restricted
        && !db(
            chimitheque_db::permission::person_can_read_restricted_products(
                db_connection,
                person_id,
            ),
        )?
    {
        return Err(AppError::InputValidation(
            "you can not write the restricted products".to_string(),
        ));
    }
    Ok(())
}

/// The ids of the entities the saved person is a member of.
fn member_entity_ids(person: &Person) -> Vec<u64> {
    person
        .entities
        .iter()
        .flatten()
        .filter_map(|entity| entity.entity_id)
        .collect()
}

/// Returns the grants of the permissions.
fn grants(permissions: &[Permission]) -> Vec<Grant> {
    permissions
        .iter()
        .map(|permission| {
            (
                permission.permission_name,
                permission.permission_item.clone(),
                permission.permission_entity,
            )
        })
        .collect()
}

#[cfg(test)]
#[path = "authorization_tests.rs"]
mod tests;
