//! Signing in and out (ADR 0011).

use std::sync::{Arc, Mutex};

use super::*;
use crate::{Email, Mailer};

pub(super) type Outbox = Arc<Mutex<Option<Vec<Email>>>>;

const SECRET: &str = "0123456789abcdef0123456789abcdef";

pub(super) async fn setup(daily_limit: u32) -> Option<(TestDb, Outbox)> {
    let mut db = TestDb::new().await?;
    let outbox: Outbox = Arc::new(Mutex::new(Some(Vec::new())));
    let accounts = Accounts::new(
        SECRET,
        Mailer::Outbox(outbox.clone()),
        daily_limit,
        Some(("review@example.com", "424242")),
    )
    .unwrap();
    db.app = app(
        db.pool.clone(),
        Receipts::disabled(),
        Site::default(),
        accounts,
        0,
    );
    Some((db, outbox))
}

/// The code in the last email sent.
pub(super) fn last_code(outbox: &Outbox) -> String {
    let outbox = outbox.lock().unwrap();
    let email = outbox.as_ref().unwrap().last().unwrap();
    email.body.split(' ').next().unwrap().to_owned()
}

fn other_than(code: &str) -> &'static str {
    if code == "000000" { "000001" } else { "000000" }
}

impl TestDb {
    pub(super) async fn ask(&self, email: &str, ip: &str) -> StatusCode {
        let req = Request::post("/v1/auth/code")
            .header("content-type", "application/json")
            .header("x-forwarded-for", ip)
            .body(Body::from(json!({ "email": email }).to_string()))
            .unwrap();
        self.app.clone().oneshot(req).await.unwrap().status()
    }

    pub(super) async fn verify(
        &self,
        email: &str,
        code: &str,
        device: Uuid,
        token: Option<&str>,
    ) -> (StatusCode, Value) {
        let body = json!({ "email": email, "code": code, "device_id": device });
        self.call(Method::POST, "/v1/auth/verify", token, Some(body))
            .await
    }

    /// Whether the token still opens a session.
    async fn works(&self, token: &str) -> bool {
        let path = format!("/v1/groups/{}", Uuid::now_v7());
        let (status, _) = self.call(Method::PUT, &path, Some(token), None).await;
        status == StatusCode::CREATED
    }

    /// Runs SQL on the test's database.
    pub(super) async fn sql(&self, sql: &str) {
        self.pool
            .get()
            .await
            .unwrap()
            .batch_execute(sql)
            .await
            .unwrap();
    }

    async fn count(&self, table: &str) -> i64 {
        let sql = format!("SELECT count(*) FROM {table}");
        let client = self.pool.get().await.unwrap();
        client.query_one(&sql, &[]).await.unwrap().get(0)
    }
}

#[tokio::test]
async fn signs_in_a_new_device_then_an_existing_one() {
    let Some((db, outbox)) = setup(100).await else {
        return;
    };
    // A fresh install.
    assert_eq!(
        db.ask(" Ana@Example.com", "1.1.1.1").await,
        StatusCode::NO_CONTENT
    );
    let code = last_code(&outbox);
    let phone = Uuid::now_v7();
    let (status, body) = db.verify("ana@example.com", &code, phone, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["email"], "ana@example.com");
    assert!(db.works(body["token"].as_str().unwrap()).await);
    // The code worked once.
    let (status, body) = db.verify("ana@example.com", &code, phone, None).await;
    assert_eq!(
        (status, &body["error"]),
        (StatusCode::UNPROCESSABLE_ENTITY, &json!("wrong_code"))
    );

    // An install from before accounts: same token afterwards, same account.
    let (old, token) = db.device().await;
    db.ask("ana@example.com", "1.1.1.1").await;
    let code = last_code(&outbox);
    let (status, body) = db
        .verify("ANA@example.com", &format!(" {code} "), old, Some(&token))
        .await;
    assert_eq!(
        (status, body["token"].as_str()),
        (StatusCode::OK, Some(token.as_str()))
    );
    assert!(db.works(&token).await);
    assert_eq!(db.count("users").await, 1);
    db.finish().await;
}

#[tokio::test]
async fn a_device_cannot_be_taken_over() {
    let Some((db, outbox)) = setup(100).await else {
        return;
    };
    let (anonymous, anonymous_token) = db.device().await;
    let (_, other_token) = db.device().await;
    db.ask("eve@example.com", "1.1.1.1").await;
    let code = last_code(&outbox);
    // Knowing the id (it's in every op) isn't enough, nor is some other device's token.
    for token in [None, Some("junk"), Some(other_token.as_str())] {
        let (status, _) = db.verify("eve@example.com", &code, anonymous, token).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
    }
    assert!(db.works(&anonymous_token).await);
    // Refusals didn't use the code up.
    let (status, _) = db
        .verify("eve@example.com", &code, anonymous, Some(&anonymous_token))
        .await;
    assert_eq!(status, StatusCode::OK);
    // Signed in as Eve, it can't become Ana's without signing out.
    db.ask("ana@example.com", "1.1.1.1").await;
    let code = last_code(&outbox);
    for token in [None, Some(anonymous_token.as_str())] {
        let (status, _) = db.verify("ana@example.com", &code, anonymous, token).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
    }
    db.finish().await;
}

#[tokio::test]
async fn codes_expire_and_die_after_wrong_guesses() {
    let Some((db, outbox)) = setup(100).await else {
        return;
    };
    let email = "ana@example.com";
    let device = Uuid::now_v7();
    let wrong = StatusCode::UNPROCESSABLE_ENTITY;
    // Nothing asked for yet.
    assert_eq!(db.verify(email, "123456", device, None).await.0, wrong);

    db.ask(email, "1.1.1.1").await;
    let code = last_code(&outbox);
    for _ in 0..5 {
        let guess = other_than(&code);
        assert_eq!(db.verify(email, guess, device, None).await.0, wrong);
    }
    assert_eq!(db.verify(email, &code, device, None).await.0, wrong);

    // A new code replaces it and starts counting again; it's useless for another email.
    db.ask(email, "1.1.1.1").await;
    let code = last_code(&outbox);
    db.ask("eve@example.com", "1.1.1.1").await;
    let eves = last_code(&outbox);
    if eves != code {
        assert_eq!(db.verify(email, &eves, device, None).await.0, wrong);
    }
    db.sql("UPDATE sign_in_codes SET expires_at = now() - interval '1 second'")
        .await;
    assert_eq!(db.verify(email, &code, device, None).await.0, wrong);
    assert_eq!(db.count("users").await, 0);
    db.finish().await;
}

#[tokio::test]
async fn parallel_requests_get_past_neither_the_attempts_nor_single_use() {
    let Some((db, outbox)) = setup(100).await else {
        return;
    };
    let email = "ana@example.com";
    db.ask(email, "1.1.1.1").await;
    let code = last_code(&outbox);
    let tries = (0..5).map(|_| db.verify(email, &code, Uuid::now_v7(), None));
    let results = futures_join(tries).await;
    let signed_in = results.iter().filter(|(s, _)| *s == StatusCode::OK).count();
    assert_eq!(signed_in, 1);

    let asks = (0..12).map(|_| db.ask("bea@example.com", "2.2.2.2"));
    let sent = futures_join(asks).await;
    let sent = sent.iter().filter(|s| s.is_success()).count();
    assert_eq!(sent, 5);
    db.finish().await;
}

/// Runs the futures concurrently on this task.
async fn futures_join<F: Future>(futures: impl Iterator<Item = F>) -> Vec<F::Output> {
    let mut pending: Vec<_> = futures.map(|f| (Box::pin(f), None)).collect();
    std::future::poll_fn(|cx| {
        let mut done = true;
        for (future, output) in &mut pending {
            if output.is_none() {
                match future.as_mut().poll(cx) {
                    std::task::Poll::Ready(v) => *output = Some(v),
                    std::task::Poll::Pending => done = false,
                }
            }
        }
        if done {
            std::task::Poll::Ready(())
        } else {
            std::task::Poll::Pending
        }
    })
    .await;
    pending.into_iter().filter_map(|(_, v)| v).collect()
}

#[tokio::test]
async fn asking_for_codes_is_limited() {
    let Some((db, outbox)) = setup(33).await else {
        return;
    };
    let (sent, limited) = (StatusCode::NO_CONTENT, StatusCode::TOO_MANY_REQUESTS);
    // Per email, from anywhere, and however it's written.
    for i in 0..5 {
        assert_eq!(db.ask("ana@example.com", &format!("1.1.1.{i}")).await, sent);
    }
    assert_eq!(db.ask("ANA@example.com", "1.1.2.1").await, limited);
    // An hour later there's room again, up to the day's limit.
    let hour_later = "UPDATE sign_in_requests SET created_at = created_at - interval '61 minutes'";
    db.sql(hour_later).await;
    for _ in 0..5 {
        assert_eq!(db.ask("ana@example.com", "1.1.2.1").await, sent);
    }
    db.sql(hour_later).await;
    assert_eq!(db.ask("ana@example.com", "1.1.2.1").await, limited);
    // Per address.
    for i in 0..20 {
        assert_eq!(db.ask(&format!("p{i}@example.com"), "3.3.3.3").await, sent);
    }
    assert_eq!(db.ask("p20@example.com", "3.3.3.3").await, limited);
    // The whole server: 30 so far, 33 allowed.
    for i in 0..3 {
        let from = format!("4.4.4.{i}");
        assert_eq!(db.ask(&format!("q{i}@example.com"), &from).await, sent);
    }
    assert_eq!(db.ask("q3@example.com", "4.4.4.9").await, limited);
    assert_eq!(outbox.lock().unwrap().as_ref().unwrap().len(), 33);
    // Forgotten after a day.
    db.sql("UPDATE sign_in_requests SET created_at = created_at - interval '25 hours'")
        .await;
    assert_eq!(db.ask("ana@example.com", "1.1.1.1").await, sent);
    assert_eq!(db.count("sign_in_requests").await, 1);
    db.finish().await;
}

#[tokio::test]
async fn signing_out_here_and_everywhere() {
    let Some((db, outbox)) = setup(100).await else {
        return;
    };
    let mut phones = Vec::new();
    for email in ["ana@example.com", "ana@example.com", "bea@example.com"] {
        db.ask(email, "1.1.1.1").await;
        let id = Uuid::now_v7();
        let (_, body) = db.verify(email, &last_code(&outbox), id, None).await;
        phones.push((id, body["token"].as_str().unwrap().to_owned()));
    }
    let post = |path: &'static str, token: String| {
        let db = &db;
        async move { db.call(Method::POST, path, Some(&token), None).await.0 }
    };
    let (first, second, bea) = (&phones[0], &phones[1], &phones[2]);
    assert_eq!(
        post("/v1/auth/sign-out", first.1.clone()).await,
        StatusCode::NO_CONTENT
    );
    assert!(!db.works(&first.1).await);
    assert!(db.works(&second.1).await);

    // The same phone comes back to its account without its old token.
    db.ask("ana@example.com", "1.1.1.1").await;
    let code = last_code(&outbox);
    let (status, body) = db
        .verify("ana@example.com", &code, first.0, Some(&first.1))
        .await;
    assert_eq!(status, StatusCode::OK);
    let back = body["token"].as_str().unwrap().to_owned();
    assert_ne!(back, first.1);
    assert!(db.works(&back).await);

    assert_eq!(
        post("/v1/auth/sign-out-everywhere", second.1.clone()).await,
        StatusCode::NO_CONTENT
    );
    assert!(!db.works(&back).await && !db.works(&second.1).await);
    assert!(db.works(&bea.1).await);

    // A device with no account keeps its only way in.
    let (_, anonymous) = db.device().await;
    for path in ["/v1/auth/sign-out", "/v1/auth/sign-out-everywhere"] {
        assert_eq!(post(path, anonymous.clone()).await, StatusCode::FORBIDDEN);
    }
    assert!(db.works(&anonymous).await);
    db.finish().await;
}

#[tokio::test]
async fn review_account_language_and_failures() {
    let Some((db, outbox)) = setup(100).await else {
        return;
    };
    // Store reviewers: a fixed code and no email, only after asking like anyone else.
    let review = "review@example.com";
    let device = Uuid::now_v7();
    let (status, _) = db.verify(review, "424242", device, None).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(db.ask(review, "1.1.1.1").await, StatusCode::NO_CONTENT);
    assert_eq!(outbox.lock().unwrap().as_ref().unwrap().as_slice(), []);
    let (status, _) = db.verify(review, "424242", device, None).await;
    assert_eq!(status, StatusCode::OK);

    let ask = json!({ "email": "ana@example.com", "lang": "es-ES" });
    db.call(Method::POST, "/v1/auth/code", None, Some(ask))
        .await;
    let mail = outbox.lock().unwrap().as_ref().unwrap()[0].clone();
    assert_eq!(mail.to, "ana@example.com");
    assert_eq!(mail.subject, "Tu código para entrar en DiBillSion");
    assert!(mail.body.contains("es tu código"));
    assert_eq!(last_code(&outbox).len(), 6);

    *outbox.lock().unwrap() = None;
    let ask = json!({ "email": "bea@example.com" });
    let (status, body) = db
        .call(Method::POST, "/v1/auth/code", None, Some(ask))
        .await;
    assert_eq!(
        (status, &body["error"]),
        (StatusCode::BAD_GATEWAY, &json!("email_failed"))
    );
    assert_eq!(
        db.ask("not an email", "1.1.1.1").await,
        StatusCode::BAD_REQUEST
    );
    db.finish().await;

    // A server without the settings.
    let Some(db) = TestDb::new().await else {
        return;
    };
    let ask = json!({ "email": "ana@example.com" });
    let (status, body) = db
        .call(Method::POST, "/v1/auth/code", None, Some(ask))
        .await;
    assert_eq!(
        (status, &body["error"]),
        (StatusCode::SERVICE_UNAVAILABLE, &json!("sign_in_disabled"))
    );
    db.finish().await;
}
