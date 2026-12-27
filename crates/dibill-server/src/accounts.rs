//! Signing in with an emailed one-time code, and signing out (ADR 0011). The session is the
//! device's bearer token; signing in links the device to an account, which takes over its groups.

use std::fmt;
use std::net::IpAddr;

use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use dibill_proto::{SignedIn, StartSignIn, VerifySignIn};
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use uuid::Uuid;

use crate::auth::{Caller, Device, hash, new_token};
use crate::extract::Body;
use crate::mail::{Email, Mailer, Scaleway};
use crate::membership::adopt;
use crate::{AppError, AppState};

const CODE_MINUTES: i32 = 10;
/// Wrong guesses after which a code is dead.
const MAX_ATTEMPTS: i32 = 5;
const PER_EMAIL_HOUR: i64 = 5;
const PER_EMAIL_DAY: i64 = 10;
/// Several people behind one home or mobile address have to fit.
const PER_IP_HOUR: i64 = 20;
const MIN_SECRET_BYTES: usize = 32;
/// Serializes counting and recording requests, so parallel ones can't slip past the limits.
const LIMITS_LOCK: i64 = 0x0D1B_1116;

/// Sign-in settings: off without a mailer.
#[derive(Clone, Default)]
pub struct Accounts(Option<Config>);

#[derive(Clone)]
struct Config {
    secret: Vec<u8>,
    mailer: Mailer,
    /// Emails per 24 hours for the whole server, so nobody can use up the provider's quota.
    daily_limit: u32,
    /// The store reviewers' address and its fixed code; no email is sent to it.
    review: Option<(String, String)>,
}

/// Without the secret or the review code.
impl fmt::Debug for Accounts {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Accounts")
            .field(&self.0.as_ref().map(|c| &c.mailer))
            .finish()
    }
}

impl Accounts {
    #[must_use]
    pub fn disabled() -> Self {
        Self(None)
    }

    /// `review` is an email and the 6-digit code that always works for it.
    ///
    /// # Errors
    /// A secret that is too short, or an invalid review account.
    pub fn new(
        secret: &str,
        mailer: Mailer,
        daily_limit: u32,
        review: Option<(&str, &str)>,
    ) -> Result<Self, AppError> {
        if secret.len() < MIN_SECRET_BYTES {
            return Err(AppError::Internal(format!(
                "AUTH_SECRET needs at least {MIN_SECRET_BYTES} characters"
            )));
        }
        let review = review
            .map(|(email, code)| {
                if code.len() != 6 || !code.bytes().all(|b| b.is_ascii_digit()) {
                    return Err(AppError::Internal("AUTH_REVIEW_CODE is 6 digits".into()));
                }
                Ok((normalize(email)?, code.to_owned()))
            })
            .transpose()?;
        Ok(Self(Some(Config {
            secret: secret.as_bytes().to_vec(),
            mailer,
            daily_limit,
            review,
        })))
    }

    /// From `AUTH_MAIL` (`scaleway`, with `AUTH_MAIL_KEY`, `AUTH_MAIL_PROJECT` and
    /// `AUTH_MAIL_FROM`; `log` writes the emails to the log, for development; unset: sign-in is
    /// off), `AUTH_SECRET`, `AUTH_MAIL_DAILY_LIMIT` (default 200) and, for store reviewers,
    /// `AUTH_REVIEW_EMAIL` with `AUTH_REVIEW_CODE`.
    ///
    /// # Errors
    /// A setting that is missing or invalid.
    pub fn from_env() -> Result<Self, AppError> {
        let var = |name: &str| {
            std::env::var(name)
                .ok()
                .map(|v| v.trim().to_owned())
                .filter(|v| !v.is_empty())
        };
        let mailer = match var("AUTH_MAIL").as_deref() {
            None => return Ok(Self::disabled()),
            Some("log") => Mailer::Log,
            Some("scaleway") => {
                let need = |name: &str| {
                    var(name).ok_or_else(|| {
                        AppError::Internal(format!("AUTH_MAIL=scaleway needs {name}"))
                    })
                };
                let project = need("AUTH_MAIL_PROJECT")?.parse().map_err(|_| {
                    AppError::Internal("AUTH_MAIL_PROJECT is the project's id, a UUID".into())
                })?;
                let from = normalize(&need("AUTH_MAIL_FROM")?)
                    .map_err(|_| AppError::Internal("AUTH_MAIL_FROM is an email address".into()))?;
                Mailer::Scaleway(Scaleway::new(need("AUTH_MAIL_KEY")?, project, from)?)
            }
            Some(_) => {
                return Err(AppError::Internal(
                    "AUTH_MAIL is scaleway, log or unset".into(),
                ));
            }
        };
        let daily_limit = var("AUTH_MAIL_DAILY_LIMIT").map_or(Ok(200), |v| {
            v.parse().map_err(|_| {
                AppError::Internal("AUTH_MAIL_DAILY_LIMIT must be a whole number".into())
            })
        })?;
        let (email, code) = (var("AUTH_REVIEW_EMAIL"), var("AUTH_REVIEW_CODE"));
        let review = match (&email, &code) {
            (Some(e), Some(c)) => Some((e.as_str(), c.as_str())),
            (None, None) => None,
            _ => {
                return Err(AppError::Internal(
                    "AUTH_REVIEW_EMAIL and AUTH_REVIEW_CODE go together".into(),
                ));
            }
        };
        let secret = var("AUTH_SECRET").unwrap_or_default();
        Self::new(&secret, mailer, daily_limit, review)
    }

    /// For the startup log.
    #[must_use]
    pub fn enabled(&self) -> bool {
        self.0.is_some()
    }

    fn config(&self) -> Result<&Config, AppError> {
        self.0.as_ref().ok_or(AppError::SignInDisabled)
    }
}

impl Config {
    /// `purpose` keeps values of different kinds from ever sharing a hash.
    fn mac(&self, purpose: &str, value: &str) -> Result<Hmac<Sha256>, AppError> {
        let mut mac = Hmac::<Sha256>::new_from_slice(&self.secret)
            .map_err(|e| AppError::Internal(format!("hmac key: {e}")))?;
        mac.update(purpose.as_bytes());
        mac.update(&[0]);
        mac.update(value.as_bytes());
        Ok(mac)
    }

    fn keyed(&self, purpose: &str, value: &str) -> Result<Vec<u8>, AppError> {
        Ok(self.mac(purpose, value)?.finalize().into_bytes().to_vec())
    }
}

/// The form an email is stored and compared in. Only plain ASCII addresses: enough for real
/// mailboxes, and nothing that a mail header could read as a second address.
fn normalize(email: &str) -> Result<String, AppError> {
    let email = email.trim().to_ascii_lowercase();
    let ok = email.len() <= 254
        && email
            .bytes()
            .all(|b| b.is_ascii_graphic() && !b"\"(),:;<>[\\]".contains(&b))
        && email.split_once('@').is_some_and(|(local, domain)| {
            (1..=64).contains(&local.len())
                && !domain.contains('@')
                && domain.contains('.')
                && domain.split('.').all(|label| !label.is_empty())
        });
    if ok {
        Ok(email)
    } else {
        Err(AppError::Invalid("that is not an email address".into()))
    }
}

/// Six uniformly random digits.
fn new_code() -> Result<String, AppError> {
    const LIMIT: u32 = u32::MAX - u32::MAX % 1_000_000;
    loop {
        let mut buf = [0u8; 4];
        getrandom::fill(&mut buf).map_err(|e| AppError::Internal(format!("no randomness: {e}")))?;
        let n = u32::from_le_bytes(buf);
        // Values past the last full million would make some codes likelier.
        if n < LIMIT {
            return Ok(format!("{:06}", n % 1_000_000));
        }
    }
}

/// Who to count a request against: the address our reverse proxy saw, which it appends last to
/// `X-Forwarded-For` (anything before it came from the client). An IPv6 user owns a whole /64,
/// so that counts as one. Requests that didn't come through a proxy share one count.
fn client_net(headers: &HeaderMap) -> String {
    let ip = headers
        .get_all("x-forwarded-for")
        .iter()
        .next_back()
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.rsplit(',').next())
        .and_then(|v| v.trim().parse::<IpAddr>().ok())
        .map(|ip| ip.to_canonical());
    match ip {
        Some(IpAddr::V4(ip)) => ip.to_string(),
        Some(IpAddr::V6(ip)) => format!("{:x?}", &ip.segments()[..4]),
        None => "direct".into(),
    }
}

/// The code opens the text, so it shows in the notification without being in the subject.
fn code_email(to: String, code: &str, spanish: bool) -> Email {
    let (subject, body) = if spanish {
        (
            "Tu código para entrar en DiBillSion",
            format!(
                "{code} es tu código para entrar en DiBillSion.\n\nCaduca en {CODE_MINUTES} minutos y solo sirve una vez. No se lo des a nadie.\n\nSi no lo has pedido tú, puedes ignorar este correo.\n"
            ),
        )
    } else {
        (
            "Your code to sign in to DiBillSion",
            format!(
                "{code} is your code to sign in to DiBillSion.\n\nIt expires in {CODE_MINUTES} minutes and works once. Don't share it with anyone.\n\nIf you didn't ask for it, you can ignore this email.\n"
            ),
        )
    };
    Email {
        to,
        subject: subject.into(),
        body,
    }
}

/// `POST /v1/auth/code`: emails a sign-in code. The answer never depends on whether the email
/// has an account.
pub async fn start(
    State(s): State<AppState>,
    headers: HeaderMap,
    Body(req): Body<StartSignIn>,
) -> Result<StatusCode, AppError> {
    let config = s.accounts.config()?;
    let email = normalize(&req.email)?;
    let email_hash = config.keyed("email", &email)?;
    let ip_hash = config.keyed("ip", &client_net(&headers))?;

    let mut client = s.db.get().await?;
    let tx = client.transaction().await?;
    tx.execute("SELECT pg_advisory_xact_lock($1)", &[&LIMITS_LOCK])
        .await?;
    tx.batch_execute(
        "DELETE FROM sign_in_requests WHERE created_at < now() - interval '24 hours';
         DELETE FROM sign_in_codes WHERE expires_at < now()",
    )
    .await?;
    let used = tx
        .query_one(
            "SELECT count(*) FILTER (WHERE email_hash = $1 AND created_at > now() - interval '1 hour'),
                    count(*) FILTER (WHERE email_hash = $1),
                    count(*) FILTER (WHERE ip_hash = $2 AND created_at > now() - interval '1 hour'),
                    count(*)
             FROM sign_in_requests",
            &[&email_hash, &ip_hash],
        )
        .await?;
    if used.get::<_, i64>(0) >= PER_EMAIL_HOUR
        || used.get::<_, i64>(1) >= PER_EMAIL_DAY
        || used.get::<_, i64>(2) >= PER_IP_HOUR
    {
        return Err(AppError::LimitReached(
            "too many codes asked for; try again later".into(),
        ));
    }
    if used.get::<_, i64>(3) >= i64::from(config.daily_limit) {
        tracing::error!("AUTH_MAIL_DAILY_LIMIT reached: nobody new can sign in for now");
        return Err(AppError::LimitReached(
            "too many codes asked for; try again later".into(),
        ));
    }
    let review = config.review.as_ref().filter(|(e, _)| *e == email);
    let code = match review {
        Some((_, code)) => code.clone(),
        None => new_code()?,
    };
    tx.execute(
        "INSERT INTO sign_in_requests (email_hash, ip_hash) VALUES ($1, $2)",
        &[&email_hash, &ip_hash],
    )
    .await?;
    tx.execute(
        "INSERT INTO sign_in_codes (email, code_hash, expires_at)
         VALUES ($1, $2, now() + make_interval(mins => $3))
         ON CONFLICT (email) DO UPDATE
         SET code_hash = EXCLUDED.code_hash, expires_at = EXCLUDED.expires_at, attempts = 0",
        &[
            &email,
            &config.keyed("code", &format!("{email}\0{code}"))?,
            &CODE_MINUTES,
        ],
    )
    .await?;
    tx.commit().await?;
    drop(client);

    if review.is_none() {
        let spanish = req.lang.as_deref().is_some_and(|l| l.starts_with("es"));
        config
            .mailer
            .send(&code_email(email, &code, spanish))
            .await?;
    }
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /v1/auth/verify`: signs a device in, creating the account the first time.
///
/// A device that is already registered must prove it's the same one with its token, unless it
/// belongs to this very account: that's how a phone whose session was ended comes back.
pub async fn verify(
    State(s): State<AppState>,
    caller: Caller,
    Body(req): Body<VerifySignIn>,
) -> Result<Json<SignedIn>, AppError> {
    let config = s.accounts.config()?;
    let email = normalize(&req.email)?;
    let token = caller.0.filter(|(id, _)| *id == req.device_id);
    let mut client = s.db.get().await?;

    // Counted on its own, before looking at the code: a failure below must not undo it, and
    // parallel guesses must not share an attempt.
    let stored: Vec<u8> = client
        .query_opt(
            "UPDATE sign_in_codes SET attempts = attempts + 1
             WHERE email = $1 AND expires_at > now() AND attempts < $2 RETURNING code_hash",
            &[&email, &MAX_ATTEMPTS],
        )
        .await?
        .ok_or(AppError::WrongCode)?
        .get(0);
    config
        .mac("code", &format!("{email}\0{}", req.code.trim()))?
        .verify_slice(&stored)
        .map_err(|_| AppError::WrongCode)?;

    let tx = client.transaction().await?;
    // Whoever deletes it uses it: a second sign-in with the same code finds nothing.
    let mine = tx
        .execute(
            "DELETE FROM sign_in_codes WHERE email = $1 AND code_hash = $2",
            &[&email, &stored],
        )
        .await?;
    if mine == 0 {
        return Err(AppError::WrongCode);
    }
    let user: Uuid = tx
        .query_one(
            "INSERT INTO users (id, email) VALUES ($1, $2)
             ON CONFLICT (email) DO UPDATE SET email = EXCLUDED.email RETURNING id",
            &[&Uuid::now_v7(), &email],
        )
        .await?
        .get(0);
    let device = tx
        .query_opt(
            "SELECT user_id FROM devices WHERE id = $1 FOR UPDATE",
            &[&req.device_id],
        )
        .await?
        .map(|r| r.get::<_, Option<Uuid>>(0));
    let token = match (device, token) {
        // Its token stays, so a lost answer doesn't cut the phone off.
        (Some(None), Some((_, token))) => {
            tx.execute(
                "UPDATE devices SET user_id = $2 WHERE id = $1",
                &[&req.device_id, &user],
            )
            .await?;
            token
        }
        (Some(Some(owner)), Some((_, token))) if owner == user => token,
        (Some(Some(owner)), None) if owner == user => {
            let token = new_token(32)?;
            tx.execute(
                "UPDATE devices SET token_hash = $2 WHERE id = $1",
                &[&req.device_id, &hash(&token)],
            )
            .await?;
            token
        }
        (Some(_), _) => {
            return Err(AppError::Forbidden(
                "this device is registered to somebody else",
            ));
        }
        (None, _) => {
            let token = new_token(32)?;
            let inserted = tx
                .execute(
                    "INSERT INTO devices (id, token_hash, user_id) VALUES ($1, $2, $3)
                     ON CONFLICT (id) DO NOTHING",
                    &[&req.device_id, &hash(&token), &user],
                )
                .await?;
            if inserted == 0 {
                return Err(AppError::Forbidden("this device is already registered"));
            }
            token
        }
    };
    adopt(&tx, req.device_id, user).await?;
    tx.commit().await?;
    Ok(Json(SignedIn { token, email }))
}

/// `POST /v1/auth/sign-out`: ends this device's session.
pub async fn sign_out(
    State(s): State<AppState>,
    Device(me): Device,
) -> Result<StatusCode, AppError> {
    end_sessions(&s, "id = $1 AND user_id IS NOT NULL", me).await
}

/// `POST /v1/auth/sign-out-everywhere`: ends every session of the account, this one included.
pub async fn sign_out_everywhere(
    State(s): State<AppState>,
    Device(me): Device,
) -> Result<StatusCode, AppError> {
    end_sessions(
        &s,
        "user_id = (SELECT user_id FROM devices WHERE id = $1)",
        me,
    )
    .await
}

/// A device that never signed in is refused: without its token it could never come back.
async fn end_sessions(s: &AppState, which: &str, me: Uuid) -> Result<StatusCode, AppError> {
    let ended =
        s.db.get()
            .await?
            .execute(
                &format!("UPDATE devices SET token_hash = NULL WHERE {which}"),
                &[&me],
            )
            .await?;
    if ended == 0 {
        return Err(AppError::Forbidden("this device is not signed in"));
    }
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emails_are_normalized_or_refused() {
        assert_eq!(
            normalize(" Ana.B+flat@Example.COM ").unwrap(),
            "ana.b+flat@example.com"
        );
        let long = format!("{}@example.com", "a".repeat(65));
        for bad in [
            "",
            "ana",
            "@example.com",
            "ana@",
            "ana@example",
            "ana@.com",
            "ana@example..com",
            "a@b@example.com",
            "a na@example.com",
            "ana@example.com\nbcc:x@y.zz",
            "a@x.com,b@y.com",
            "<ana@example.com>",
            "añа@example.com",
            &long,
        ] {
            assert!(normalize(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn codes_are_six_digits() {
        for _ in 0..200 {
            let code = new_code().unwrap();
            assert!(code.len() == 6 && code.bytes().all(|b| b.is_ascii_digit()));
        }
    }

    #[test]
    fn the_address_comes_from_the_proxy_not_the_client() {
        let net = |values: &[&str]| {
            let mut h = HeaderMap::new();
            for v in values {
                h.append("x-forwarded-for", v.parse().unwrap());
            }
            client_net(&h)
        };
        assert_eq!(net(&["203.0.113.7"]), "203.0.113.7");
        assert_eq!(net(&["1.1.1.1, 203.0.113.7"]), "203.0.113.7");
        assert_eq!(net(&["1.1.1.1", "203.0.113.7"]), "203.0.113.7");
        assert_eq!(net(&["::ffff:203.0.113.7"]), "203.0.113.7");
        assert_eq!(net(&["2001:db8:1:2:3::4"]), net(&["2001:db8:1:2:ffff::9"]));
        assert_ne!(net(&["2001:db8:1:2::4"]), net(&["2001:db8:1:3::4"]));
        assert_eq!(net(&[]), "direct");
    }

    #[test]
    fn settings_are_checked_and_secrets_stay_out_of_debug() {
        let secret = "s".repeat(32);
        assert!(Accounts::new("short", Mailer::Log, 1, None).is_err());
        assert!(Accounts::new(&secret, Mailer::Log, 1, Some(("r@example.com", "12345"))).is_err());
        let ok = Accounts::new(&secret, Mailer::Log, 1, Some(("r@example.com", "123456"))).unwrap();
        let debug = format!("{ok:?}");
        // 115: the secret's bytes.
        assert!(
            !debug.contains("123456") && !debug.contains("115"),
            "{debug}"
        );
    }
}
