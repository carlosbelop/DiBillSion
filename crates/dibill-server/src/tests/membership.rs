//! Groups that belong to accounts, and "who am I" (ADR 0011).

use super::accounts::{Outbox, last_code, setup};
use super::*;

impl TestDb {
    /// Signs a device in: `device` with its token, or a new one.
    async fn sign_in(
        &self,
        outbox: &Outbox,
        email: &str,
        device: Option<&(Uuid, String)>,
    ) -> (Uuid, String) {
        assert_eq!(self.ask(email, "1.1.1.1").await, StatusCode::NO_CONTENT);
        let id = device.map_or_else(Uuid::now_v7, |d| d.0);
        let token = device.map(|d| d.1.as_str());
        let (status, body) = self.verify(email, &last_code(outbox), id, token).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        (id, body["token"].as_str().unwrap().to_owned())
    }

    async fn share(&self, token: &str) -> Uuid {
        let group = Uuid::now_v7();
        let path = format!("/v1/groups/{group}");
        let (status, _) = self.call(Method::PUT, &path, Some(token), None).await;
        assert_eq!(status, StatusCode::CREATED);
        group
    }

    /// Asks for the invite link; only owners get it.
    async fn invite(&self, group: Uuid, token: &str) -> (StatusCode, String) {
        let path = format!("/v1/groups/{group}/invites");
        let (status, body) = self.call(Method::POST, &path, Some(token), None).await;
        (status, body["code"].as_str().unwrap_or_default().to_owned())
    }

    async fn join(&self, code: &str, token: &str) {
        let path = format!("/v1/invites/{code}/join");
        let (status, _) = self.call(Method::POST, &path, Some(token), None).await;
        assert_eq!(status, StatusCode::OK);
    }

    async fn pull_status(&self, group: Uuid, token: &str) -> StatusCode {
        let path = format!("/v1/groups/{group}/ops");
        self.call(Method::GET, &path, Some(token), None).await.0
    }

    /// The caller's groups and whether it owns each.
    async fn groups(&self, token: &str) -> Vec<(Uuid, bool)> {
        let (status, body) = self
            .call(Method::GET, "/v1/groups", Some(token), None)
            .await;
        assert_eq!(status, StatusCode::OK);
        body["groups"]
            .as_array()
            .unwrap()
            .iter()
            .map(|g| {
                let id = g["id"].as_str().unwrap().parse().unwrap();
                (id, g["owner"].as_bool().unwrap())
            })
            .collect()
    }

    async fn claim(&self, group: Uuid, token: &str, member: Uuid) -> StatusCode {
        let path = format!("/v1/groups/{group}/claim");
        let body = json!({ "member_id": member });
        self.call(Method::PUT, &path, Some(token), Some(body))
            .await
            .0
    }

    async fn claims(&self, group: Uuid, token: &str) -> Value {
        let path = format!("/v1/groups/{group}/claims");
        let (status, body) = self.call(Method::GET, &path, Some(token), None).await;
        assert_eq!(status, StatusCode::OK);
        body["claims"].clone()
    }
}

#[tokio::test]
async fn signing_in_brings_the_phones_groups_and_a_new_phone_gets_them() {
    let Some((db, outbox)) = setup(100).await else {
        return;
    };
    // From before accounts: Ana's phone owns a group and is in Bea's.
    let ana = db.device().await;
    let bea = db.device().await;
    let flat = db.share(&ana.1).await;
    let trip = db.share(&bea.1).await;
    let (_, trip_code) = db.invite(trip, &bea.1).await;
    db.join(&trip_code, &ana.1).await;
    let expected = vec![(flat, true), (trip, false)];
    assert_eq!(db.groups(&ana.1).await, expected);

    db.sign_in(&outbox, "ana@example.com", Some(&ana)).await;
    assert_eq!(db.groups(&ana.1).await, expected);
    let (_, flat_code) = db.invite(flat, &ana.1).await;

    // A new phone on the same account sees them, writes, and manages the link.
    let new = db.sign_in(&outbox, "ana@example.com", None).await;
    assert_eq!(db.groups(&new.1).await, expected);
    let (status, _) = db
        .call(
            Method::POST,
            &format!("/v1/groups/{flat}/ops"),
            Some(&new.1),
            Some(push_body(&[op(flat, new.0, 1, "Flat")])),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(db.invite(flat, &new.1).await, (StatusCode::OK, flat_code));
    assert_eq!(db.invite(trip, &new.1).await.0, StatusCode::FORBIDDEN);

    // What one phone shares or joins afterwards is on the other too.
    let dinner = db.share(&new.1).await;
    assert_eq!(db.pull_status(dinner, &ana.1).await, StatusCode::OK);
    let gift = db.share(&bea.1).await;
    let (_, gift_code) = db.invite(gift, &bea.1).await;
    db.join(&gift_code, &ana.1).await;
    db.join(&gift_code, &new.1).await;
    assert_eq!(db.pull_status(gift, &new.1).await, StatusCode::OK);
    assert_eq!(db.groups(&new.1).await.len(), 4);

    // Bea, still without an account, keeps hers and sees nothing of Ana's.
    assert_eq!(db.groups(&bea.1).await, vec![(trip, true), (gift, true)]);
    assert_eq!(db.pull_status(flat, &bea.1).await, StatusCode::FORBIDDEN);
    let eve = db.sign_in(&outbox, "eve@example.com", None).await;
    assert_eq!(db.groups(&eve.1).await, vec![]);
    assert_eq!(db.pull_status(flat, &eve.1).await, StatusCode::FORBIDDEN);
    db.finish().await;
}

#[tokio::test]
async fn two_phones_with_the_same_group_become_one_member() {
    let Some((db, outbox)) = setup(100).await else {
        return;
    };
    // The same person used two phones, one of them through an invite.
    let phone = db.device().await;
    let tablet = db.device().await;
    let group = db.share(&phone.1).await;
    let (_, code) = db.invite(group, &phone.1).await;
    db.join(&code, &tablet.1).await;
    // The one that doesn't own the group signs in first.
    db.sign_in(&outbox, "ana@example.com", Some(&tablet)).await;
    assert_eq!(db.groups(&tablet.1).await, vec![(group, false)]);
    db.sign_in(&outbox, "ana@example.com", Some(&phone)).await;
    for token in [&phone.1, &tablet.1] {
        assert_eq!(db.groups(token).await, vec![(group, true)]);
        assert_eq!(db.invite(group, token).await.0, StatusCode::OK);
    }
    db.finish().await;
}

#[tokio::test]
async fn deleted_groups_are_not_listed() {
    let Some((db, outbox)) = setup(100).await else {
        return;
    };
    let ana = db.sign_in(&outbox, "ana@example.com", None).await;
    let group = db.share(&ana.1).await;
    let delete = WireOp {
        field: None,
        value: None,
        ..op(group, ana.0, 2, "")
    };
    let path = format!("/v1/groups/{group}/ops");
    let ops = [op(group, ana.0, 1, "Flat"), delete];
    db.call(Method::POST, &path, Some(&ana.1), Some(push_body(&ops)))
        .await;
    assert_eq!(db.groups(&ana.1).await, vec![]);
    // A phone that still has it can fetch the deletion.
    assert_eq!(db.pull_status(group, &ana.1).await, StatusCode::OK);
    db.finish().await;
}

#[tokio::test]
async fn who_am_i_is_shared_without_saying_who() {
    let Some((db, outbox)) = setup(100).await else {
        return;
    };
    let ana = db.sign_in(&outbox, "ana@example.com", None).await;
    let ana2 = db.sign_in(&outbox, "ana@example.com", None).await;
    let bea = db.sign_in(&outbox, "bea@example.com", None).await;
    let anonymous = db.device().await;
    let group = db.share(&ana.1).await;
    let (p1, p2) = (Uuid::from_u128(1), Uuid::from_u128(2));

    // Outsiders neither see nor choose.
    let path = format!("/v1/groups/{group}/claims");
    let (status, _) = db.call(Method::GET, &path, Some(&bea.1), None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(db.claim(group, &bea.1, p1).await, StatusCode::FORBIDDEN);

    let (_, code) = db.invite(group, &ana.1).await;
    db.join(&code, &bea.1).await;
    db.join(&code, &anonymous.1).await;
    assert_eq!(db.claims(group, &bea.1).await, json!([]));
    assert_eq!(db.claim(group, &ana.1, p1).await, StatusCode::NO_CONTENT);
    let taken = |member: Uuid, accounts: u32, mine: bool| json!({ "member_id": member, "accounts": accounts, "mine": mine });
    // Ana's other phone picks her choice up; Bea sees the name is taken.
    assert_eq!(db.claims(group, &ana2.1).await, json!([taken(p1, 1, true)]));
    assert_eq!(db.claims(group, &bea.1).await, json!([taken(p1, 1, false)]));

    // She can choose the same person anyway.
    assert_eq!(db.claim(group, &bea.1, p1).await, StatusCode::NO_CONTENT);
    assert_eq!(db.claims(group, &bea.1).await, json!([taken(p1, 2, true)]));
    // Changing one's mind replaces the choice, from either phone.
    assert_eq!(db.claim(group, &ana2.1, p2).await, StatusCode::NO_CONTENT);
    assert_eq!(
        db.claims(group, &ana.1).await,
        json!([taken(p1, 1, false), taken(p2, 1, true)])
    );

    // Without an account: sees what's taken, but its choice stays on the phone.
    assert_eq!(
        db.claim(group, &anonymous.1, p1).await,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        db.claims(group, &anonymous.1).await,
        json!([taken(p1, 1, false), taken(p2, 1, false)])
    );

    let path = format!("/v1/groups/{group}/claim");
    for _ in 0..2 {
        let (status, _) = db.call(Method::DELETE, &path, Some(&ana.1), None).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
    }
    assert_eq!(db.claims(group, &bea.1).await, json!([taken(p1, 1, true)]));
    db.finish().await;
}

#[tokio::test]
async fn joining_while_signing_in_loses_no_group() {
    let Some((db, outbox)) = setup(100).await else {
        return;
    };
    let bea = db.device().await;
    let group = db.share(&bea.1).await;
    let (_, invite) = db.invite(group, &bea.1).await;
    // Sooner or later the join lands in the middle of the sign-in.
    for i in 0..8 {
        let email = format!("p{i}@example.com");
        let phone = db.device().await;
        db.ask(&email, &format!("2.2.2.{i}")).await;
        let code = last_code(&outbox);
        let ((), (status, _)) = tokio::join!(
            db.join(&invite, &phone.1),
            db.verify(&email, &code, phone.0, Some(&phone.1)),
        );
        assert_eq!(status, StatusCode::OK);
        // The account has it, not just the phone that joined.
        let other = db.sign_in(&outbox, &email, None).await;
        assert_eq!(db.groups(&other.1).await, vec![(group, false)]);
        db.sql("DELETE FROM sign_in_requests").await;
    }
    db.finish().await;
}
