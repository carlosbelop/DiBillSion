//! Who can use a group (ADR 0011): accounts, on every device signed in to them, and devices
//! that haven't signed in yet. Also "who am I" in each group.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use deadpool_postgres::GenericClient;
use dibill_proto::{Claim, ClaimMember, Claims, GroupEntry, GroupList};
use uuid::Uuid;

use crate::auth::Device;
use crate::extract::{Body, Path};
use crate::{AppError, AppState};

/// `Ok` for members; `NotFound` for unknown groups, `Forbidden` for others.
pub async fn require_member(
    db: &impl GenericClient,
    group: Uuid,
    device: Uuid,
) -> Result<(), AppError> {
    let row = db
        .query_opt(
            "SELECT EXISTS (SELECT 1 FROM group_members WHERE group_id = $1 AND device_id = $2)
                 OR EXISTS (SELECT 1 FROM group_users u JOIN devices d ON d.user_id = u.user_id
                            WHERE u.group_id = $1 AND d.id = $2)
             FROM groups WHERE id = $1",
            &[&group, &device],
        )
        .await?;
    match row.map(|r| r.get::<_, bool>(0)) {
        None => Err(AppError::NotFound("no such group")),
        Some(false) => Err(AppError::Forbidden("not a member of this group")),
        Some(true) => Ok(()),
    }
}

/// The device's account, if it has signed in. Holds off a sign-in of the same device until the
/// transaction ends, so what's written for the device now isn't missed by [`adopt`].
pub async fn account_of(tx: &impl GenericClient, device: Uuid) -> Result<Option<Uuid>, AppError> {
    Ok(tx
        .query_one(
            "SELECT user_id FROM devices WHERE id = $1 FOR SHARE",
            &[&device],
        )
        .await?
        .get(0))
}

/// Makes the caller a member: its account if it has one, otherwise the device. Twice is fine.
pub async fn add_member(
    tx: &impl GenericClient,
    group: Uuid,
    device: Uuid,
    account: Option<Uuid>,
) -> Result<(), AppError> {
    let (sql, who) = match account {
        Some(user) => (
            "INSERT INTO group_users (group_id, user_id) VALUES ($1, $2) ON CONFLICT DO NOTHING",
            user,
        ),
        None => (
            "INSERT INTO group_members (group_id, device_id) VALUES ($1, $2) ON CONFLICT DO NOTHING",
            device,
        ),
    };
    tx.execute(sql, &[&group, &who]).await?;
    Ok(())
}

/// Hands the groups of a device that is signing in over to its account. The caller has the
/// device's row locked.
pub async fn adopt(tx: &impl GenericClient, device: Uuid, user: Uuid) -> Result<(), AppError> {
    tx.execute(
        "INSERT INTO group_users (group_id, user_id, joined_at)
         SELECT group_id, $2, joined_at FROM group_members WHERE device_id = $1
         ON CONFLICT (group_id, user_id) DO UPDATE
         SET joined_at = least(group_users.joined_at, EXCLUDED.joined_at)",
        &[&device, &user],
    )
    .await?;
    tx.execute("DELETE FROM group_members WHERE device_id = $1", &[&device])
        .await?;
    tx.execute(
        "UPDATE groups SET owner_user = $2, owner = NULL WHERE owner = $1",
        &[&device, &user],
    )
    .await?;
    Ok(())
}

/// `GET /v1/groups`: the caller's groups, oldest first, without the deleted ones.
pub async fn list(
    State(s): State<AppState>,
    Device(me): Device,
) -> Result<Json<GroupList>, AppError> {
    let rows =
        s.db.get()
            .await?
            .query(
                "WITH me AS (SELECT id, user_id FROM devices WHERE id = $1),
                      mine AS (SELECT group_id, joined_at FROM group_members, me
                               WHERE device_id = me.id
                               UNION ALL
                               SELECT group_id, joined_at FROM group_users u, me
                               WHERE u.user_id = me.user_id)
                 SELECT g.id, coalesce(g.owner = me.id, g.owner_user = me.user_id, false)
                 FROM mine JOIN groups g ON g.id = mine.group_id, me
                 WHERE NOT EXISTS (SELECT 1 FROM ops o WHERE o.group_id = g.id
                                   AND o.entity = 'group' AND o.field IS NULL)
                 ORDER BY mine.joined_at, g.id",
                &[&me],
            )
            .await?;
    let groups = rows
        .iter()
        .map(|r| GroupEntry {
            id: r.get(0),
            owner: r.get(1),
        })
        .collect();
    Ok(Json(GroupList { groups }))
}

/// `GET /v1/groups/{id}/claims`: which people somebody has chosen to be. Never says who.
pub async fn claims(
    State(s): State<AppState>,
    Device(me): Device,
    Path(group): Path<Uuid>,
) -> Result<Json<Claims>, AppError> {
    let client = s.db.get().await?;
    require_member(&client, group, me).await?;
    let rows = client
        .query(
            "SELECT member_id, count(*),
                    coalesce(bool_or(user_id = (SELECT user_id FROM devices WHERE id = $2)), false)
             FROM group_claims WHERE group_id = $1 GROUP BY member_id ORDER BY member_id",
            &[&group, &me],
        )
        .await?;
    let claims = rows
        .iter()
        .map(|r| Claim {
            member_id: r.get(0),
            accounts: u32::try_from(r.get::<_, i64>(1)).unwrap_or(u32::MAX),
            mine: r.get(2),
        })
        .collect();
    Ok(Json(Claims { claims }))
}

/// `PUT /v1/groups/{id}/claim`: I'm this person. Replaces what the account chose before.
///
/// The server doesn't know the group's people (it doesn't read ops), so it can't check the id;
/// apps ignore claims on people they don't have.
pub async fn claim(
    State(s): State<AppState>,
    Device(me): Device,
    Path(group): Path<Uuid>,
    Body(req): Body<ClaimMember>,
) -> Result<StatusCode, AppError> {
    let mut client = s.db.get().await?;
    let tx = client.transaction().await?;
    require_member(&tx, group, me).await?;
    let user = account_of(&tx, me)
        .await?
        .ok_or(AppError::Forbidden("sign in to choose who you are"))?;
    tx.execute(
        "INSERT INTO group_claims (group_id, user_id, member_id) VALUES ($1, $2, $3)
         ON CONFLICT (group_id, user_id) DO UPDATE
         SET member_id = EXCLUDED.member_id, claimed_at = now()",
        &[&group, &user, &req.member_id],
    )
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `DELETE /v1/groups/{id}/claim`: I'm nobody in particular. Fine if I already was.
pub async fn unclaim(
    State(s): State<AppState>,
    Device(me): Device,
    Path(group): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let client = s.db.get().await?;
    require_member(&client, group, me).await?;
    client
        .execute(
            "DELETE FROM group_claims WHERE group_id = $1
             AND user_id = (SELECT user_id FROM devices WHERE id = $2)",
            &[&group, &me],
        )
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
