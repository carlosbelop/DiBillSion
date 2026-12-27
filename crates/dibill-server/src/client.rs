//! The minimum client version (ADR 0012).

use axum::extract::{Request, State};
use axum::middleware::Next;
use axum::response::Response;
use dibill_proto::CLIENT_HEADER;

use crate::{AppError, AppState};

/// The lowest client version to serve, from `DIBILL_MIN_CLIENT`; 0 (everyone) when unset.
///
/// # Errors
/// When it is set to something that isn't a whole number.
pub fn min_client_from_env() -> Result<u32, String> {
    match std::env::var("DIBILL_MIN_CLIENT") {
        Ok(v) if !v.trim().is_empty() => v
            .trim()
            .parse()
            .map_err(|_| format!("DIBILL_MIN_CLIENT is not a whole number: {v}")),
        _ => Ok(0),
    }
}

/// Turns away clients below the minimum before anything else looks at the request.
pub async fn check(
    State(state): State<AppState>,
    req: Request,
    next: Next,
) -> Result<Response, AppError> {
    let client = req
        .headers()
        .get(CLIENT_HEADER)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(0);
    if client < state.min_client {
        return Err(AppError::UpdateRequired);
    }
    Ok(next.run(req).await)
}
