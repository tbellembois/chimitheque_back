use axum::Json;

pub async fn fake() -> Json<bool> {
    // 1. Check the request parameters: none.

    // 2. Check the permissions: the authorize middleware checked the path,
    // without its `/f` prefix: reaching here means the request is allowed.

    // 3. Sanitize and validate: nothing, the request does nothing.

    // 4. Return that the request is allowed.
    Json(true)
}
