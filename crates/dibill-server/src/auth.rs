//! Device tokens (ADR 0006), the sessions of accounts (ADR 0011): 256 random bits, base64url. Only the
//! SHA-256 of a token is stored, so a database leak doesn't leak tokens.

use axum::extract::FromRequestParts;
use axum::http::header::AUTHORIZATION;
use axum::http::request::Parts;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::{AppError, AppState};

/// The device making the request, from its bearer token.
#[derive(Debug, Clone, Copy)]
pub struct Device(pub Uuid);

/// The device making the request and its token, or `None` without a valid one.
#[derive(Clone)]
pub struct Caller(pub Option<(Uuid, String)>);

impl FromRequestParts<AppState> for Device {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, AppError> {
        let caller = Caller::from_request_parts(parts, state).await?;
        caller
            .0
            .map(|(id, _)| Device(id))
            .ok_or(AppError::Unauthorized)
    }
}

impl FromRequestParts<AppState> for Caller {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, AppError> {
        let Some(token) = parts
            .headers
            .get(AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
        else {
            return Ok(Self(None));
        };
        let client = state.db.get().await?;
        let row = client
            .query_opt(
                "SELECT id FROM devices WHERE token_hash = $1",
                &[&hash(token)],
            )
            .await?;
        Ok(Self(row.map(|r| (r.get(0), token.to_owned()))))
    }
}

/// A fresh random token (also used for invite codes).
pub fn new_token(bytes: usize) -> Result<String, AppError> {
    let mut buf = vec![0u8; bytes];
    getrandom::fill(&mut buf).map_err(|e| AppError::Internal(format!("no randomness: {e}")))?;
    Ok(URL_SAFE_NO_PAD.encode(buf))
}

pub fn hash(token: &str) -> Vec<u8> {
    Sha256::digest(token.as_bytes()).to_vec()
}
