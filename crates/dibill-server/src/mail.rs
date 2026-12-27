//! Outgoing email. One small interface, so changing the provider only touches this file.

use std::fmt;
use std::sync::Once;
use std::time::Duration;

use serde_json::json;
use uuid::Uuid;

use crate::AppError;

/// Transactional Email exists only in the Paris region.
const SCALEWAY_API: &str = "https://api.scaleway.com/transactional-email/v1alpha1/regions/fr-par";
/// Below the 15 seconds the apps wait for an answer.
const TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Email {
    pub to: String,
    /// Providers may keep it long after the body is gone: nothing secret here. Scaleway wants at
    /// least 10 characters.
    pub subject: String,
    /// Plain text.
    pub body: String,
}

#[derive(Debug, Clone)]
pub enum Mailer {
    /// Writes emails, sign-in codes included, to the server's log. Development only.
    Log,
    /// Scaleway Transactional Email (ADR 0013).
    Scaleway(Scaleway),
    /// Keeps them for the test to read; fails while `None`.
    #[cfg(test)]
    Outbox(std::sync::Arc<std::sync::Mutex<Option<Vec<Email>>>>),
}

impl Mailer {
    /// # Errors
    /// [`AppError::EmailFailed`] when the email couldn't be handed over.
    pub async fn send(&self, email: &Email) -> Result<(), AppError> {
        match self {
            Self::Log => {
                tracing::warn!(to = %email.to, subject = %email.subject, body = %email.body, "email (development: not sent)");
                Ok(())
            }
            Self::Scaleway(scaleway) => scaleway.send(email).await,
            #[cfg(test)]
            Self::Outbox(outbox) => outbox
                .lock()
                .map_err(|_| AppError::EmailFailed)?
                .as_mut()
                .ok_or(AppError::EmailFailed)
                .map(|sent| sent.push(email.clone())),
        }
    }
}

#[derive(Clone)]
pub struct Scaleway {
    http: reqwest::Client,
    base_url: String,
    secret_key: String,
    project: Uuid,
    from: String,
}

/// Without the key.
impl fmt::Debug for Scaleway {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Scaleway")
            .field("project", &self.project)
            .field("from", &self.from)
            .finish_non_exhaustive()
    }
}

impl Scaleway {
    /// Sends as `from`, whose domain must be verified in the project.
    ///
    /// # Errors
    /// The HTTP client can't be built.
    pub fn new(secret_key: String, project: Uuid, from: String) -> Result<Self, AppError> {
        Self::at(SCALEWAY_API, secret_key, project, from)
    }

    fn at(
        base_url: &str,
        secret_key: String,
        project: Uuid,
        from: String,
    ) -> Result<Self, AppError> {
        static PROVIDER: Once = Once::new();
        PROVIDER.call_once(|| {
            // Fails only if the receipt scanner installed one first, which is fine.
            let _ = rustls::crypto::ring::default_provider().install_default();
        });
        let http = reqwest::Client::builder()
            .timeout(TIMEOUT)
            .build()
            .map_err(|e| AppError::Internal(format!("mail client: {e}")))?;
        Ok(Self {
            http,
            base_url: base_url.to_owned(),
            secret_key,
            project,
            from,
        })
    }

    async fn send(&self, email: &Email) -> Result<(), AppError> {
        let body = json!({
            "from": { "email": self.from, "name": "DiBillSion" },
            "to": [{ "email": email.to }],
            "subject": email.subject,
            "text": email.body,
            "html": "",
            "project_id": self.project,
        });
        let response = self
            .http
            .post(format!("{}/emails", self.base_url))
            .header("x-auth-token", &self.secret_key)
            .header("content-type", "application/json")
            .body(body.to_string())
            .send()
            .await
            .map_err(|e| {
                tracing::error!(error = %e, "email provider unreachable");
                AppError::EmailFailed
            })?;
        let status = response.status();
        if status.is_success() {
            return Ok(());
        }
        // Says what to fix (key, domain, quota). Addresses don't go into the log.
        let detail: String = response
            .text()
            .await
            .unwrap_or_default()
            .replace(&email.to, "<recipient>")
            .chars()
            .take(500)
            .collect();
        tracing::error!(%status, %detail, "email provider refused an email");
        Err(AppError::EmailFailed)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use axum::Router;
    use axum::http::{HeaderMap, StatusCode};
    use axum::routing::post;
    use serde_json::Value;

    use super::*;

    type Seen = Arc<Mutex<Vec<(String, Value)>>>;

    /// A stand-in for the provider that answers `status`.
    async fn provider(status: StatusCode) -> (Scaleway, Seen) {
        let seen: Seen = Arc::default();
        let log = seen.clone();
        let app = Router::new().route(
            "/emails",
            post(move |headers: HeaderMap, body: String| async move {
                let key = headers["x-auth-token"].to_str().unwrap().to_owned();
                let body = serde_json::from_str(&body).unwrap();
                log.lock().unwrap().push((key, body));
                (status, "{}")
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await });
        let from = "hola@mail.example.com".to_owned();
        let sender = Scaleway::at(&url, "the-key".into(), Uuid::from_u128(7), from).unwrap();
        (sender, seen)
    }

    fn email() -> Email {
        Email {
            to: "ana@example.com".into(),
            subject: "Tu código para entrar".into(),
            body: "123456".into(),
        }
    }

    #[tokio::test]
    async fn sends_what_the_provider_expects() {
        let (sender, seen) = provider(StatusCode::OK).await;
        assert!(!format!("{sender:?}").contains("the-key"));
        Mailer::Scaleway(sender).send(&email()).await.unwrap();
        let expected = json!({
            "from": { "email": "hola@mail.example.com", "name": "DiBillSion" },
            "to": [{ "email": "ana@example.com" }],
            "subject": "Tu código para entrar",
            "text": "123456",
            "html": "",
            "project_id": "00000000-0000-0000-0000-000000000007",
        });
        assert_eq!(*seen.lock().unwrap(), [("the-key".to_owned(), expected)]);
    }

    #[tokio::test]
    async fn refusals_and_no_answer_are_failures() {
        let (sender, seen) = provider(StatusCode::FORBIDDEN).await;
        let sent = Mailer::Scaleway(sender).send(&email()).await;
        assert!(matches!(sent, Err(AppError::EmailFailed)));
        // Not retried: a slow success would arrive twice.
        assert_eq!(seen.lock().unwrap().len(), 1);

        // Hangs up without answering.
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { while listener.accept().await.is_ok() {} });
        let gone = Scaleway::at(&url, String::new(), Uuid::nil(), String::new());
        let sent = gone.unwrap().send(&email()).await;
        assert!(matches!(sent, Err(AppError::EmailFailed)));
    }
}
