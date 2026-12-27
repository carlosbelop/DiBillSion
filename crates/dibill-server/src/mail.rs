//! Outgoing email. One small interface, so the provider (TODO A4) is a new variant here.

use crate::AppError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Email {
    pub to: String,
    pub subject: String,
    /// Plain text.
    pub body: String,
}

#[derive(Debug, Clone)]
pub enum Mailer {
    /// Writes emails, sign-in codes included, to the server's log. Development only.
    Log,
    /// Keeps them for the test to read; fails while `None`.
    #[cfg(test)]
    Outbox(std::sync::Arc<std::sync::Mutex<Option<Vec<Email>>>>),
}

impl Mailer {
    /// # Errors
    /// [`AppError::EmailFailed`] when the email couldn't be handed over.
    pub fn send(&self, email: &Email) -> Result<(), AppError> {
        match self {
            Self::Log => {
                tracing::warn!(to = %email.to, subject = %email.subject, body = %email.body, "email (development: not sent)");
                Ok(())
            }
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
