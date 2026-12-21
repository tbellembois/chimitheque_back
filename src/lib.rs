// Include the generated build info.
// Disable clippy for the generated built.rs file
#[allow(clippy::all, clippy::pedantic, clippy::nursery)]
mod built_info {
    include!(concat!(env!("OUT_DIR"), "/built.rs"));
}

pub mod appstate;
mod authorization;
pub mod axumrequestfilter;
pub mod errors;
pub mod handlers;
#[cfg(test)]
mod test_utils;
pub mod utils;

use crate::{
    appstate::AppState,
    authorization::{Action, Ctx, PathId, authorize},
    errors::AppError,
    handlers::{
        bookmark::toogle_bookmark,
        borrowing::toogle_borrowing,
        entity::{
            create_update_entity, delete_entity, get_entities, get_entities_old, get_entity_stock,
        },
        fake::fake,
        person::{
            create_update_person, delete_person, get_connected_user, get_people, get_people_old,
        },
        product::{
            create_update_product, delete_product, export_products, get_products, get_products_old,
        },
        pubchem::{pubchem_autocomplete, pubchem_create_update_product, pubchem_getproductbyname},
        searchable::{
            create_producer, create_supplier, get_cas_numbers, get_cas_numbers_old, get_categories,
            get_categories_old, get_ce_numbers, get_ce_numbers_old, get_classes_of_compounds,
            get_classes_of_compounds_old, get_empirical_formulas, get_empirical_formulas_old,
            get_hazard_statements, get_hazard_statements_old, get_linear_formulas,
            get_linear_formulas_old, get_names, get_names_old, get_physical_states,
            get_physical_states_old, get_precautionary_statements,
            get_precautionary_statements_old, get_producer_refs, get_producer_refs_old,
            get_producers, get_producers_old, get_signal_words, get_signal_words_old,
            get_supplier_refs, get_supplier_refs_old, get_suppliers, get_suppliers_old,
            get_symbols, get_symbols_old, get_tags, get_tags_old, get_units, get_units_old,
        },
        storage::{
            archive_storage, create_update_storage, delete_storage, export_storages, get_storages,
            get_storages_old, unarchive_storage,
        },
        store_location::{
            create_update_store_location, delete_store_location, get_store_locations,
            get_store_locations_old,
        },
        validate::{
            linear_to_empirical_formula, validate_cas_number_old, validate_ce_number_old,
            validate_empirical_formula_old,
        },
        version_info::get_version_info,
    },
    utils::get_chimitheque_person_id_from_headers,
};
use chimitheque_defines::{
    CHIMITHEQUE_PERSON_EMAIL_HEADER, CHIMITHEQUE_PERSON_ID_HEADER, REQUEST_ID_HEADER,
};

use axum::{
    Extension, Router,
    extract::{Request, State},
    http::HeaderMap,
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{delete, get, post, put},
};
use chimitheque_db::{
    init::{create_tables, populate_db_with_base_data, sanitize},
    person::{get_admins, set_person_admin, unset_person_admin},
};
use chimitheque_types::{permission::ProtectedItem, person::Person, requestfilter::RequestFilter};
use dashmap::DashMap;
use governor::{Quota, RateLimiter};
use http::HeaderValue;
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode, decode_header};
use once_cell::sync::OnceCell;
use opentelemetry::KeyValue;
use opentelemetry_sdk::{Resource, trace as sdktrace};
use r2d2::{self};
use r2d2_sqlite::SqliteConnectionManager;
use regex::Regex;
use rusqlite::{Connection, OpenFlags, config::DbConfig};
use serde::Deserialize;
use std::{env, future::IntoFuture, num::NonZeroU32, sync::Arc};
use tokio::net::TcpListener;
use tokio::signal::unix::{SignalKind, signal};
use tokio::sync::{Mutex, oneshot};
use tower_http::{
    cors::{Any, CorsLayer},
    trace::TraceLayer,
};
use tower_sessions::{
    Expiry, MemoryStore, SessionManagerLayer,
    cookie::{SameSite, time::Duration},
};
use tracing::{Span, error, info_span};
use tracing::{debug, info, warn};
use tracing_opentelemetry::OpenTelemetryLayer;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use ureq::config::Config;
use url::Url;
use uuid::Uuid;

/// Time given to the running requests to finish when the server stops. With
/// `CHECKPOINT_BUSY_TIMEOUT`, it must stay below the 10 seconds `docker stop`
/// waits before killing the container.
const SHUTDOWN_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

/// Time given to the last WAL checkpoint to get its locks.
const CHECKPOINT_BUSY_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(2);

#[derive(Debug, Clone)]
pub struct AuthContext {
    pub sub: String,   // claims sub
    pub email: String, // claims email
}

#[derive(Debug, Deserialize)]
struct Claims {
    email: Option<String>,
    sub: String, // Keycloak user ID (UUID)
                 // iss: String, // The iss (issuer) claim identifies the principal that issued the JWT.

                 // Keycloak: string OR array
                 // #[serde(default)]
                 // aud: Option<serde_json::Value>, // A string or array of strings that identifies the recipients that the JWT is intended for.
}

static JWKS_CACHE: OnceCell<Mutex<JwksCache>> = OnceCell::new();

#[derive(Clone)]
pub struct AccessToken(pub String);

#[derive(Debug, Deserialize)]
struct RsaJwk {
    n: String,
    e: String,
    kid: String,
    // kty: String,
    // r#use: String,
    // alg: String,
}

// Cached JWKS with timestamp.
#[derive(Debug, Deserialize)]
struct JwksCache {
    keys: Vec<RsaJwk>,

    #[serde(skip_deserializing)]
    #[serde(default = "std::time::Instant::now")]
    last_updated: std::time::Instant,
}

// Refresh JWKS from Keycloak
fn refresh_jwks(
    http_client: &Arc<ureq::Agent>,
    keycloak_base_url: &str,
) -> Result<JwksCache, AppError> {
    let url = format!("{keycloak_base_url}/realms/chimitheque/protocol/openid-connect/certs");

    debug!("url: {}", url);

    match http_client.get(url).call() {
        Ok(mut response) => match response.body_mut().read_json::<JwksCache>() {
            Ok(jwks) => Ok(jwks),
            Err(err) => Err(AppError::DecodeJWKS(err.to_string())),
        },
        Err(err) => Err(AppError::CertificatesRetrieval(err.to_string())),
    }
}

pub async fn jwt_middleware(
    State(state): State<AppState>,
    Extension(http_client): Extension<Arc<ureq::Agent>>,
    mut req: Request,
    next: Next,
) -> Response {
    debug!("jwt_middleware");

    // Development mode: bypass auth.
    if std::env::var("BYPASS_AUTH").is_ok() {
        let user_email = "admin@chimitheque.fr".to_string();
        let auth_context = AuthContext {
            sub: String::default(),
            email: user_email,
        };

        req.extensions_mut().insert(auth_context);

        return next.run(req).await;
    }

    // Extract Bearer token.
    let Some(token) = req
        .headers()
        .get("Authorization")
        .and_then(|h| h.to_str().ok())
        .and_then(|h| h.strip_prefix("Bearer "))
    else {
        return AppError::BearerTokenMissing.into_response();
    };

    // Decode header to get kid.
    let header = match decode_header(token) {
        Ok(header) => header,
        Err(err) => return AppError::DecodeJWTHeader(err.to_string()).into_response(),
    };

    // Extract kid from header.
    // The kid (key ID) Header Parameter is a hint indicating which key was used to secure the JWS.
    let Some(kid) = header.kid else {
        return AppError::HeaderKIDMissing.into_response();
    };

    // Get JWKS cache
    // The JSON Web Key Set (JWKS) is a set of keys containing the public keys used to verify any issued by the and signed using the RS256 signing algorithm.
    let cache = JWKS_CACHE.get_or_init(|| {
        Mutex::new(JwksCache {
            keys: vec![],
            last_updated: std::time::Instant::now(),
        })
    });

    let mut jwks_lock = cache.lock().await;

    // Refresh JWKS if older than 10 minutes or kid not found.
    let kid_found = jwks_lock.keys.iter().any(|k| k.kid == kid);
    if !kid_found || jwks_lock.last_updated.elapsed() > std::time::Duration::from_mins(10) {
        let keys = match refresh_jwks(&http_client, &state.keycloak_base_url.clone()) {
            Ok(jwks_cache) => jwks_cache.keys,
            Err(err) => return AppError::RefreshJWKS(err.to_string()).into_response(),
        };

        jwks_lock.keys = keys;
        jwks_lock.last_updated = std::time::Instant::now();
    }

    // Find key by kid.
    let Some(rsa_jwk) = jwks_lock.keys.iter().find(|k| k.kid == kid) else {
        return AppError::RSAJWKNotFoundInCache(kid).into_response();
    };

    // Decode and validate claims, check expected audience.
    let mut validation = Validation::new(Algorithm::RS256);
    validation.set_issuer(&[format!("{}/realms/chimitheque", state.keycloak_base_url)]);
    validation.set_audience(&["chimitheque"]);

    let claims: Claims = match decode::<Claims>(
        token,
        &DecodingKey::from_rsa_components(&rsa_jwk.n, &rsa_jwk.e).unwrap(),
        &validation,
    ) {
        Ok(token_data) => token_data.claims,
        Err(err) => {
            return AppError::ClaimsDecoding(err.to_string()).into_response();
        }
    };

    // Inject username (sub) into request extensions.
    let user_email = claims.email.unwrap();
    let auth_context = AuthContext {
        sub: claims.sub,
        email: user_email,
    };
    req.extensions_mut().insert(auth_context);

    // Continue to next middleware/handler.
    next.run(req).await
}

// Extract OIDC claims from the request.
// Insert the authenticated user id and email into the request headers.
async fn authenticate_middleware(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    mut request: Request,
    next: Next,
) -> Response {
    debug!("authenticate_middleware");

    // Development mode: bypass auth.
    if std::env::var("BYPASS_AUTH").is_ok() {
        request.headers_mut().insert(
            CHIMITHEQUE_PERSON_ID_HEADER,
            HeaderValue::from_str("1").unwrap(),
        );

        return next.run(request).await;
    }

    let mut db_connection = state.db_connection_pool.get().unwrap();

    // Check that the clails contains the user email.
    if auth.email.is_empty() {
        return AppError::MissingEmailInClaims.into_response();
    }

    // Get the person from the database.
    let (people, _) = match chimitheque_db::person::get_people(
        &db_connection,
        &RequestFilter {
            person_email: Some(auth.email.clone()),
            ..Default::default()
        },
        1,
    ) {
        Ok(people) => people,
        Err(err) => return AppError::Database(err.to_string()).into_response(),
    };

    // Creating new person if needed.
    let person = if let Some(person) = people.first() {
        person
    } else {
        let mut new_person = Person {
            person_email: auth.email,
            ..Default::default()
        };
        match chimitheque_db::person::create_update_person(&mut db_connection, new_person.clone()) {
            Ok(person_id) => {
                new_person.person_id = Some(person_id);
                &new_person.clone()
            }
            Err(err) => return AppError::Database(err.to_string()).into_response(),
        }
    };

    // Get request UUID for OpenTelemetry - reuse incoming request ID if present
    let request_id = request
        .headers()
        .get(REQUEST_ID_HEADER)
        .and_then(|v| v.to_str().ok())
        .map_or_else(
            || Uuid::new_v4().to_string(),
            std::string::ToString::to_string,
        );

    // Record into current tracing span
    Span::current().record(REQUEST_ID_HEADER, request_id.as_str());
    Span::current().record("user_id", format!("{}", person.person_id.unwrap()));
    Span::current().record("user_email", person.person_email.clone());

    // Set request headers.
    request.headers_mut().insert(
        REQUEST_ID_HEADER,
        HeaderValue::from_str(&request_id).unwrap(),
    );
    request.headers_mut().insert(
        CHIMITHEQUE_PERSON_ID_HEADER,
        HeaderValue::from_str(&person.person_id.unwrap().to_string()).unwrap(),
    );
    request.headers_mut().insert(
        CHIMITHEQUE_PERSON_EMAIL_HEADER,
        HeaderValue::from_str(&person.person_email).unwrap(),
    );

    let mut response = next.run(request).await;

    // Echo back headers to the client.
    response.headers_mut().insert(
        REQUEST_ID_HEADER,
        HeaderValue::from_str(&request_id).unwrap(),
    );
    response.headers_mut().insert(
        CHIMITHEQUE_PERSON_ID_HEADER,
        HeaderValue::from_str(&person.person_id.unwrap().to_string()).unwrap(),
    );
    response.headers_mut().insert(
        CHIMITHEQUE_PERSON_EMAIL_HEADER,
        HeaderValue::from_str(&person.person_email).unwrap(),
    );

    response
}

/// Returns the protected item of the first path segment, checked by
/// `authorization::authorize`, or `None` for an endpoint that only requires to
/// be logged in (exports, connected user, validations…). An `_old` endpoint
/// returns the same data as its counterpart in another format, and is checked
/// as it, e.g. `people_old` as `people`.
fn protected_item(first_segment: &str) -> Option<ProtectedItem> {
    first_segment
        .strip_suffix("_old")
        .unwrap_or(first_segment)
        .parse()
        .ok()
}

// Authorize the connected user to perform the request action, with
// `authorization::authorize`.
async fn authorize_middleware(
    State(state): State<AppState>,
    id: Option<axum::extract::path::Path<String>>,
    headers: HeaderMap,
    request: Request,
    next: Next,
) -> Response {
    debug!("authorize_middleware");

    // We are not logged in.
    if request.uri().path() == "/login" {
        return next.run(request).await;
    }

    // No BYPASS_AUTH here: in development, it makes everyone the admin, whose
    // requests are checked as any other.

    // Get the item ID.
    let item_id = PathId::parse(id.as_ref().map(|id| id.as_str()));

    // Get the chimitheque_person_id.
    let chimitheque_person_id = match get_chimitheque_person_id_from_headers(&headers) {
        Ok(chimitheque_person_id) => chimitheque_person_id,
        Err(err) => return err.into_response(),
    };

    // Method <-> CRUD action match.
    let request_action = Action::from_method(request.method());

    // Get the request URI.
    let request_uri = request.uri();
    // Adding a fake host required by the parse function below.
    let request_full = format!(
        "http://localhost{}",
        request_uri.path().trim_start_matches("/f")
    );

    debug!("request_full: {}", request_full);

    // Parse the request URI.
    let mayerr_parsed_uri = Url::parse(&request_full);
    if let Err(err) = mayerr_parsed_uri {
        return AppError::ParseURI(err.to_string()).into_response();
    }

    // Get the first path segment.
    let maybe_first_segment = mayerr_parsed_uri
        .unwrap()
        .path_segments()
        .and_then(|mut segments| segments.next().map(std::string::ToString::to_string));

    // Then the item.
    let Some(item) = maybe_first_segment else {
        return AppError::InvalidFirstPathSegment(maybe_first_segment).into_response();
    };

    debug!("chimitheque_person_id: {}", chimitheque_person_id);
    debug!("request_action: {:?}", request_action);
    debug!("item: {}", item);
    debug!("item_id: {:?}", item_id);

    // Check the protected endpoints.
    if let Some(item) = protected_item(&item) {
        let request_id = headers
            .get(REQUEST_ID_HEADER)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("unknown");

        let decision_span = tracing::debug_span!(
            "authorize",
            request_id = %request_id,
            subject = %chimitheque_person_id,
            action = ?request_action,
            object = %item,
            object_id = ?item_id,
            decision = tracing::field::Empty,
        );
        let _enter = decision_span.enter();

        let db_connection = match state.db_connection_pool.get() {
            Ok(db_connection) => db_connection,
            Err(err) => return AppError::DatabasePool(err.to_string()).into_response(),
        };
        let ctx = Ctx {
            db: &db_connection,
            person_id: chimitheque_person_id,
        };

        // An unknown method is refused.
        let decision = match request_action {
            Some(action) => authorize(&ctx, item, action, item_id),
            None => Ok(false),
        };

        match decision {
            Ok(true) => {
                decision_span.record("decision", "allow");
                debug!("allow");
            }
            Ok(false) => {
                decision_span.record("decision", "deny");
                debug!("deny");

                return AppError::PermissionDenied.into_response();
            }
            Err(err) => {
                decision_span.record("decision", "error");
                debug!(error = %err, "authorization error");

                return err.into_response();
            }
        }
    }

    next.run(request).await
}

// A debug middleware.
async fn _debug_middleware(
    State(_state): State<AppState>,
    request: Request,
    next: Next,
) -> Response {
    // do something with `request`...
    dbg!("REQUEST");

    let request_headers = request.headers();
    request_headers.iter().for_each(|header| {
        println!("request header: {:?} = {:?}", header.0, header.1);
    });

    let response = next.run(request).await;

    // do something with `response`...
    dbg!("RESPONSE");

    let response_headers = response.headers();
    response_headers.iter().for_each(|header| {
        println!("response header: {:?} = {:?}", header.0, header.1);
    });

    response
}

fn init_tracing_with_opentelemetry() {
    let exporter = opentelemetry_otlp::new_exporter().tonic();

    let tracer = opentelemetry_otlp::new_pipeline()
        .tracing()
        .with_exporter(exporter)
        .with_trace_config(sdktrace::config().with_resource(Resource::new(vec![
            KeyValue::new("service.name", "chimitheque-back"),
            KeyValue::new("service.version", env!("CARGO_PKG_VERSION")),
        ])))
        .install_batch(opentelemetry_sdk::runtime::Tokio)
        .expect("failed to init OpenTelemetry tracer");

    let otel_layer = OpenTelemetryLayer::new(tracer);

    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| "chimitheque_back=info,tower_http=warn".into());

    // Plain-text layer for console output
    let console_layer = tracing_subscriber::fmt::layer()
        .with_writer(std::io::stdout)
        .with_ansi(true)
        .without_time();

    // JSON layer for OpenTelemetry
    let json_layer = tracing_subscriber::fmt::layer()
        .json()
        .with_writer(std::io::stderr);

    tracing_subscriber::registry()
        .with(filter)
        .with(console_layer)
        .with(json_layer)
        .with(otel_layer)
        .init();
}

/// Makes the people of the `admins` list, and `admin@chimitheque.fr`, the
/// admins, and removes the other admins. The list holds emails separated by
/// anything else, e.g. `a@example.com,b@example.com`.
///
/// An email of the list with no person yet, who never logged in, is skipped
/// with a warning: they become an admin at the next start after their first
/// login.
///
/// # Errors
///
/// Returns an error if a query fails.
pub(crate) fn sync_admins(
    db_connection: &mut Connection,
    admins: &str,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let re = Regex::new(r"(?i)\b[A-Z0-9._%+-]+@[A-Z0-9.-]+\.[A-Z]{2,}\b")?;
    let mut command_line_admins: Vec<&str> = re.find_iter(admins).map(|m| m.as_str()).collect();
    command_line_admins.push("admin@chimitheque.fr");

    info!("command line admins: {:#?}", command_line_admins);

    let current_admins = get_admins(db_connection)?;

    info!(
        "current admins: {:#?}",
        current_admins
            .iter()
            .map(|admin| admin.person_email.as_str())
            .collect::<Vec<_>>()
    );

    // Adding new admins.
    for command_line_admin in &command_line_admins {
        if current_admins
            .iter()
            .any(|admin| admin.person_email == *command_line_admin)
        {
            info!("{} is already an admin", command_line_admin);
            continue;
        }

        // Person 1 is an admin of the base data: they see all the people.
        let (people, _) = chimitheque_db::person::get_people(
            db_connection,
            &RequestFilter {
                person_email: Some((*command_line_admin).to_string()),
                ..Default::default()
            },
            1,
        )?;

        if let Some(person_id) = people.first().and_then(|person| person.person_id) {
            info!("adding new admin: {}", command_line_admin);
            set_person_admin(db_connection, person_id)?;
        } else {
            warn!(
                "{} is not a person yet: they become an admin at the next start after their first login",
                command_line_admin
            );
        }
    }

    // Removing former admins.
    for current_admin in &current_admins {
        if let Some(person_id) = current_admin.person_id
            && !command_line_admins.contains(&current_admin.person_email.as_str())
        {
            info!("removing admin: {}", current_admin.person_email);
            unset_person_admin(db_connection, person_id)?;
        }
    }

    Ok(())
}

/// Sets up a new database connection: the regex extension, then the pragmas.
/// `wal` sets the WAL journal mode, which an in-memory database does not
/// support.
///
/// # Errors
///
/// Returns an error if the extension can not be loaded or a pragma can not be
/// set.
///
/// # Panics
///
/// Panics if the `SQLITE_EXTENSION_DIR` environment variable is missing.
pub fn connection_init(conn: &mut Connection, wal: bool) -> Result<(), rusqlite::Error> {
    // Set busy_timeout FIRST so concurrent connection inits wait cleanly.
    conn.busy_timeout(std::time::Duration::from_secs(10))?;

    // Reject the double-quoted strings: SQLite would read an unknown
    // double-quoted column, e.g. of a table missing from a query, as a string,
    // and silently return no row instead of an error.
    conn.set_db_config(DbConfig::SQLITE_DBCONFIG_DQS_DML, false)?;
    conn.set_db_config(DbConfig::SQLITE_DBCONFIG_DQS_DDL, false)?;

    // Load SQLite extensions directory.
    let sql_extension_dir = env::var("SQLITE_EXTENSION_DIR")
        .expect("Missing SQLITE_EXTENSION_DIR environment variable.");

    // Enable extension loading.
    unsafe { conn.load_extension_enable() }?;

    // Load the regex extension.
    unsafe {
        conn.load_extension(
            format!("{}/{}", sql_extension_dir, "regex0.so"),
            None::<&str>,
        )
    }?;

    // Disable again for safety.
    conn.load_extension_disable()?;

    // Set journal mode to WAL and verify the change.
    if wal {
        conn.pragma_update_and_check(None, "journal_mode", "WAL", |mode| {
            if mode.get::<_, String>(0) == Ok("wal".to_string()) {
                Ok(())
            } else {
                Err(rusqlite::Error::SqliteFailure(
                    rusqlite::ffi::Error {
                        code: rusqlite::ffi::ErrorCode::Unknown,
                        extended_code: 0,
                    },
                    Some(format!("Failed to set WAL mode, got: {mode:?}")),
                ))
            }
        })?;

        // Explicitly retain the standard automatic checkpoint threshold.
        conn.pragma_update(None, "wal_autocheckpoint", 1000)?;
    }

    // Enable foreign keys.
    conn.execute("PRAGMA foreign_keys = ON", [])?;

    // Set synchronous mode to NORMAL.
    conn.execute("PRAGMA synchronous = NORMAL", [])?;

    // Set cache size to -65536 (64MB).
    conn.execute("PRAGMA cache_size = -65536", [])?;

    // Set temp store to MEMORY to avoid disk I/O.
    conn.execute("PRAGMA temp_store = MEMORY", [])?;

    Ok(())
}

/// The API routes, checked by the authorize middleware.
///
/// The person is read from the `CHIMITHEQUE_PERSON_ID_HEADER` request header,
/// which `authenticate_middleware` sets from the checked token: the router must
/// never be served without the layers added by [`run`].
pub fn api_routes(state: &AppState) -> Router<AppState> {
    Router::new()
        .route("/versioninfo", get(get_version_info))
        //
        .route("/connecteduser", get(get_connected_user))
        //
        .route("/store_locations", get(get_store_locations))
        .route("/store_locations/{id}", get(get_store_locations))
        .route("/store_locations_old", get(get_store_locations_old))
        .route("/store_locations_old/{id}", get(get_store_locations_old))
        .route("/store_locations/{id}", put(create_update_store_location))
        .route("/store_locations", post(create_update_store_location))
        .route("/store_locations/{id}", delete(delete_store_location))
        //
        .route("/f/store_locations", get(fake))
        .route("/f/store_locations/{id}", get(fake))
        .route("/f/store_locations/{id}", put(fake))
        .route("/f/store_locations", post(fake))
        .route("/f/store_locations/{id}", delete(fake))
        //
        .route("/people", get(get_people))
        .route("/people/{id}", get(get_people))
        .route("/people_old", get(get_people_old))
        .route("/people_old/{id}", get(get_people_old))
        .route("/people/{id}", put(create_update_person))
        .route("/people", post(create_update_person))
        .route("/people/{id}", delete(delete_person))
        //
        .route("/f/people", get(fake))
        .route("/f/people/{id}", get(fake))
        .route("/f/people/{id}", put(fake))
        .route("/f/people", post(fake))
        .route("/f/people/{id}", delete(fake))
        //
        .route("/entities", get(get_entities))
        .route("/entities/{id}", get(get_entities))
        .route("/entities_old", get(get_entities_old))
        .route("/entities_old/{id}", get(get_entities_old))
        .route("/entities/{id}", put(create_update_entity))
        .route("/entities", post(create_update_entity))
        .route("/entities/{id}", delete(delete_entity))
        //
        .route("/f/entities", get(fake))
        .route("/f/entities/{id}", get(fake))
        .route("/f/entities/{id}", put(fake))
        .route("/f/entities", post(fake))
        .route("/f/entities/{id}", delete(fake))
        //
        .route("/stocks/{id}", get(get_entity_stock))
        //
        .route("/products", get(get_products))
        .route("/products/{id}", get(get_products))
        .route("/products_old", get(get_products_old))
        .route("/products_old/{id}", get(get_products_old))
        .route("/products/{id}", put(create_update_product))
        .route("/products", post(create_update_product))
        .route("/products/{id}", delete(delete_product))
        //
        .route("/f/products", get(fake))
        .route("/f/products/{id}", get(fake))
        .route("/f/products/{id}", put(fake))
        .route("/f/products", post(fake))
        .route("/f/products/{id}", delete(fake))
        //
        .route("/storages", get(get_storages))
        .route("/storages/{id}", get(get_storages))
        .route("/storages_old", get(get_storages_old))
        .route("/storages_old/{id}", get(get_storages_old))
        .route("/storages/{id}", put(create_update_storage))
        .route("/storages", post(create_update_storage))
        .route("/storages/{id}", delete(delete_storage))
        .route("/storages/{id}/archive", delete(archive_storage))
        .route("/storages/{id}/unarchive", put(unarchive_storage))
        //
        .route("/f/storages", get(fake))
        .route("/f/storages/{id}", get(fake))
        .route("/f/storages/{id}", put(fake))
        .route("/f/storages", post(fake))
        .route("/f/storages/{id}", delete(fake))
        //
        .route(
            "/products/pubchemautocomplete/{name}",
            get(pubchem_autocomplete),
        )
        // not used
        // .route(
        //     "/products/pubchemgetcompoundbyname/{name}",
        //     get(pubchem_getcompoundbyname),
        // )
        .route(
            "/products/pubchemgetproductbyname/{name}",
            get(pubchem_getproductbyname),
        )
        .route(
            "/products/pubchemproduct",
            post(pubchem_create_update_product),
        )
        .route(
            "/products/pubchemproduct/{id}",
            post(pubchem_create_update_product),
        )
        //
        .route("/storages/units", get(get_units))
        .route("/storages/units_old", get(get_units_old))
        .route("/products/casnumbers", get(get_cas_numbers))
        .route("/products/casnumbers_old", get(get_cas_numbers_old))
        .route("/products/cenumbers", get(get_ce_numbers))
        .route("/products/cenumbers_old", get(get_ce_numbers_old))
        .route("/products/names", get(get_names))
        .route("/products/names_old", get(get_names_old))
        .route("/products/linearformulas", get(get_linear_formulas))
        .route("/products/linearformulas_old", get(get_linear_formulas_old))
        .route("/products/empiricalformulas", get(get_empirical_formulas))
        .route(
            "/products/empiricalformulas_old",
            get(get_empirical_formulas_old),
        )
        .route("/products/physicalstates", get(get_physical_states))
        .route("/products/physicalstates_old", get(get_physical_states_old))
        .route("/products/signalwords", get(get_signal_words))
        .route("/products/signalwords_old", get(get_signal_words_old))
        .route("/products/symbols", get(get_symbols))
        .route("/products/symbols_old", get(get_symbols_old))
        .route(
            "/products/classesofcompounds",
            get(get_classes_of_compounds),
        )
        .route(
            "/products/classesofcompounds_old",
            get(get_classes_of_compounds_old),
        )
        .route("/products/hazardstatements", get(get_hazard_statements))
        .route(
            "/products/hazardstatements_old",
            get(get_hazard_statements_old),
        )
        .route(
            "/products/precautionarystatements",
            get(get_precautionary_statements),
        )
        .route(
            "/products/precautionarystatements_old",
            get(get_precautionary_statements_old),
        )
        .route("/products/categories", get(get_categories))
        .route("/products/categories_old", get(get_categories_old))
        .route("/products/tags", get(get_tags))
        .route("/products/tags_old", get(get_tags_old))
        .route("/products/producers", get(get_producers))
        .route("/products/producers_old", get(get_producers_old))
        .route("/products/producerrefs", get(get_producer_refs))
        .route("/products/producerrefs_old", get(get_producer_refs_old))
        .route("/products/suppliers", get(get_suppliers))
        .route("/products/suppliers_old", get(get_suppliers_old))
        .route("/products/supplierrefs", get(get_supplier_refs))
        .route("/products/supplierrefs_old", get(get_supplier_refs_old))
        .route("/products/producers", post(create_producer))
        .route("/products/suppliers", post(create_supplier))
        //
        .route("/bookmarks/{id}", put(toogle_bookmark))
        .route("/f/bookmarks", put(fake))
        //
        .route("/borrows/{id}", put(toogle_borrowing))
        //
        //TODO
        // .route("/validate/casnumber/{cas_number}", get(validate_cas_number))
        // .route("/validate/cenumber/{ce_number}", get(validate_ce_number))
        // .route(
        //     "/validate/empiricalformula/{empirical_formula}",
        //     get(validate_empirical_formula),
        // )
        .route("/exportstorages", get(export_storages))
        .route("/exportproducts", get(export_products))
        .route("/validate/casnumber_old", get(validate_cas_number_old))
        .route("/validate/cenumber_old", get(validate_ce_number_old))
        .route(
            "/validate/empiricalformula_old",
            get(validate_empirical_formula_old),
        )
        .route(
            "/validate/lineartoempiricalformula/{linear_formula}",
            get(linear_to_empirical_formula),
        )
        //
        .layer(middleware::from_fn_with_state(
            state.clone(),
            authorize_middleware,
        ))
}

/// Installs the stop signals handlers, and returns a future that waits for one
/// of them: SIGINT (Ctrl-C), or SIGTERM (`docker stop`). A signal received
/// before the future is awaited is not lost.
fn shutdown_signal() -> impl Future<Output = ()> {
    let mut sigint = signal(SignalKind::interrupt()).expect("SIGINT handler");
    let mut sigterm = signal(SignalKind::terminate()).expect("SIGTERM handler");

    async move {
        tokio::select! {
            _ = sigint.recv() => info!("SIGINT received"),
            _ = sigterm.recv() => info!("SIGTERM received"),
        }
    }
}

/// Merges the WAL into the database file and empties it. Returns false if
/// another connection prevented it: the WAL is then merged at the next start.
///
/// # Errors
///
/// Returns an error if the checkpoint fails.
fn checkpoint_wal(conn: &Connection) -> Result<bool, rusqlite::Error> {
    conn.busy_timeout(CHECKPOINT_BUSY_TIMEOUT)?;
    let busy: i64 = conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| row.get(0))?;

    Ok(busy == 0)
}

pub async fn run(
    db_path: String,
    admins: String,
    keycloak_base_url: String,
    keycloak_realm: String,
    keycloak_client_id: String,
) {
    // Install the signal handlers first: a stop signal received during the
    // initialization is handled as soon as the server runs.
    let shutdown_signal = shutdown_signal();

    // Initialize tracing with OpenTelemetry.
    init_tracing_with_opentelemetry();

    // Create DB pool.
    info!("creating DB pool for {db_path}");

    let manager = SqliteConnectionManager::file(db_path.clone())
        .with_init(|conn: &mut Connection| connection_init(conn, true))
        .with_flags(
            OpenFlags::default()
                .union(rusqlite::OpenFlags::SQLITE_OPEN_FULL_MUTEX)
                .union(rusqlite::OpenFlags::SQLITE_OPEN_CREATE)
                .union(rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE),
        );

    let db_connection_pool = r2d2::Pool::builder().max_size(20).build(manager).unwrap();
    let mut db_connection = db_connection_pool.get().unwrap();

    // Run one-time startup maintenance on a single connection
    {
        db_connection
            .execute_batch("PRAGMA optimize;")
            .expect("Failed to analyze database");
        // Only run VACUUM manually or during scheduled downtime, not on every boot.
    }

    // Initialize database.
    create_tables(&mut db_connection).unwrap();
    populate_db_with_base_data(&mut db_connection).unwrap();
    if let Err(err) = sanitize(&mut db_connection, true) {
        error!("skipping sanitize error: {}", err);
    }

    // Set the admins from the command line.
    sync_admins(&mut db_connection, &admins).unwrap();

    let session_store = MemoryStore::default();
    let session_layer = SessionManagerLayer::new(session_store)
        .with_secure(false)
        .with_same_site(SameSite::Lax)
        .with_expiry(Expiry::OnInactivity(Duration::seconds(120)));

    // Initialize rate limiter for pubchem requests.
    info!("initialize the request rate limiter");

    let rate_limiter = RateLimiter::direct(Quota::per_second(NonZeroU32::new(5).unwrap()));

    let state = AppState {
        db_connection_pool: Arc::new(db_connection_pool),
        rate_limiter: Arc::new(rate_limiter),
        keycloak_client_id,
        keycloak_realm,
        keycloak_base_url,
        pkce_store: Arc::new(Mutex::new(DashMap::new())),
    };

    //     requests
    //        |
    //        v
    // +----- layer_three -----+
    // | +---- layer_two ----+ |
    // | | +-- layer_one --+ | |
    // | | |               | | |
    // | | |    handler    | | |
    // | | |               | | |
    // | | +-- layer_one --+ | |
    // | +---- layer_two ----+ |
    // +----- layer_three -----+
    //        |
    //        v
    //     responses

    // Build your custom TLS HTTP client (with self-signed cert).
    let tls_config = ureq::tls::TlsConfig::builder()
        .disable_verification(true) // ✨ allow self-signed
        .build();

    // Build request config.
    let config = Config::builder().tls_config(tls_config).build();

    // Create shared agent.
    let http_client = Arc::new(config.new_agent());

    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);

    info!("initialize routes");

    let app = api_routes(&state)
        .layer(middleware::from_fn_with_state(
            state.clone(),
            authenticate_middleware,
        ))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            jwt_middleware,
        ))
        .layer(Extension(http_client))
        // .layer(middleware::from_fn_with_state(state.clone(), my_middleware))
        .layer(session_layer)
        .layer(cors)
        .layer(
            TraceLayer::new_for_http().make_span_with(|req: &axum::http::Request<_>| {
                info_span!(
                    "http_request",
                    method = %req.method(),
                    uri = %req.uri(),
                    user_id = tracing::field::Empty,
                    user_email = tracing::field::Empty,
                    request_id = tracing::field::Empty,
                )
            }),
        )
        .with_state(state);
    // with_state(state) moves the state into the router, and Axum clones it per request.
    // If your state is a normal struct, each handler gets its own copy, so possible mutations are not global.

    info!("running server");

    let listener = TcpListener::bind("[::]:8083").await.unwrap();
    let (stop_sender, stop_receiver) = oneshot::channel::<()>();
    let server = axum::serve(listener, app.into_make_service())
        .with_graceful_shutdown(async {
            stop_receiver.await.ok();
        })
        .into_future();
    tokio::pin!(server);

    tokio::select! {
        result = &mut server => result.unwrap(),
        () = shutdown_signal => {
            info!("stopping server");
            stop_sender.send(()).ok();
            if tokio::time::timeout(SHUTDOWN_TIMEOUT, &mut server).await.is_err() {
                warn!("some requests did not finish before the shutdown timeout");
            }
        }
    }

    // SQLite removes the WAL file when the last connection closes, at the end
    // of this function.
    match checkpoint_wal(&db_connection) {
        Ok(true) => info!("WAL merged into the database"),
        Ok(false) => warn!("WAL not merged: database busy"),
        Err(err) => error!("WAL checkpoint error: {err}"),
    }

    opentelemetry::global::shutdown_tracer_provider();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_utils::{execute_batch, send, test_state};
    use axum::http::{Method, StatusCode};
    use serde_json::json;

    #[test]
    fn test_checkpoint_wal() {
        let dir = env::temp_dir().join(format!("chimitheque_{}", Uuid::new_v4()));
        std::fs::create_dir(&dir).unwrap();
        let db_path = dir.join("test.sqlite");
        let wal_size = || std::fs::metadata(dir.join("test.sqlite-wal")).unwrap().len();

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
        // alice writes the products, bob is an admin.
        db_connection
            .execute_batch(
                "INSERT INTO person (person_id, person_email) VALUES
                   (2, 'alice@example.com'), (3, 'bob@example.com');
                 INSERT INTO admin (admin_person_id) VALUES (3);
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

        // alice becomes an admin, and loses her permission; bob is not one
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
}
