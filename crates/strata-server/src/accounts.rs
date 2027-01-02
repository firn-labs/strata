//! Users and groups (ACCESS-09, ACCESS-11), managed by administrators.
//!
//! Names are how everything else refers to people — document owners, access
//! lists, the audit trail — so they never change and are never given to
//! somebody else. An account that is no longer needed is disabled. A group
//! can be deleted once no rule mentions it any more.

use std::collections::BTreeSet;
use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use jiff::Timestamp;
use jiff_sqlx::ToSqlx;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{PgConnection, PgPool};

use crate::error::ApiError;
use crate::identity::{self, Administrator, Principal};
use crate::{AppState, audit, mail, password};

/// An account, as administrators see it.
#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct User {
    pub name: String,
    pub display_name: String,
    /// Where notifications go as well.
    pub email: Option<String>,
    pub administrator: bool,
    pub disabled: bool,
    /// A Strata service rather than a person.
    pub service: bool,
    pub has_password: bool,
    /// The user's ID at the identity provider, if linked to one.
    pub sso_subject: Option<String>,
    pub groups: Vec<String>,
    #[sqlx(try_from = "jiff_sqlx::Timestamp")]
    pub created_at: Timestamp,
}

macro_rules! select_users {
    ($tail:literal) => {
        concat!(
            "SELECT name, display_name, email, administrator, disabled, service,
                    password_hash IS NOT NULL AS has_password, sso_subject, created_at,
                    ARRAY(SELECT DISTINCT group_name FROM group_members
                          WHERE user_name = name ORDER BY group_name) AS groups
             FROM users ",
            $tail
        )
    };
}

async fn find(conn: &mut PgConnection, name: &str) -> Result<User, ApiError> {
    sqlx::query_as(select_users!("WHERE name = $1"))
        .bind(name)
        .fetch_optional(conn)
        .await?
        .ok_or_else(|| no_user(name))
}

fn no_user(name: &str) -> ApiError {
    ApiError::NotFound(format!("there is no user '{name}'"))
}

fn no_group(name: &str) -> ApiError {
    ApiError::NotFound(format!("there is no group '{name}'"))
}

/// User names are lower case, so that "Alice" and "alice" cannot be two
/// people. `@` allows names that are e-mail addresses.
pub(crate) fn check_user_name(name: &str) -> Result<(), ApiError> {
    let valid = (1..=64).contains(&name.len())
        && name
            .bytes()
            .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'.' | b'_' | b'-' | b'@'));
    if valid {
        return Ok(());
    }
    Err(ApiError::Invalid(
        "a user name has 1 to 64 characters: a-z, 0-9, '.', '_', '-', '@'".into(),
    ))
}

fn check_display_name(name: &str) -> Result<(), ApiError> {
    if name.trim().is_empty() || name.chars().count() > 200 {
        return Err(ApiError::Invalid(
            "a display name has 1 to 200 characters".into(),
        ));
    }
    Ok(())
}

pub(crate) struct NewUser<'a> {
    pub name: &'a str,
    pub display_name: &'a str,
    pub email: Option<&'a str>,
    pub password_hash: Option<String>,
    pub administrator: bool,
    /// Issuer and subject at the identity provider.
    pub sso: Option<(&'a str, &'a str)>,
}

pub(crate) async fn insert(conn: &mut PgConnection, new: NewUser<'_>) -> Result<(), ApiError> {
    check_user_name(new.name)?;
    check_display_name(new.display_name)?;
    if let Some(email) = new.email {
        mail::check_address(email)?;
    }
    sqlx::query(
        "INSERT INTO users (name, display_name, password_hash, administrator,
             sso_issuer, sso_subject, created_at, email)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(new.name)
    .bind(new.display_name)
    .bind(new.password_hash)
    .bind(new.administrator)
    .bind(new.sso.map(|(issuer, _)| issuer))
    .bind(new.sso.map(|(_, subject)| subject))
    .bind(strata_db::now().to_sqlx())
    .bind(new.email)
    .execute(conn)
    .await
    .map_err(|error| {
        taken(
            error,
            "this user name or identity-provider account is taken",
        )
    })?;
    Ok(())
}

/// Turn a violated uniqueness rule into a conflict with a useful message.
pub(crate) fn taken(error: sqlx::Error, message: &str) -> ApiError {
    match error.as_database_error() {
        Some(e) if e.is_unique_violation() => ApiError::Conflict(message.to_owned()),
        _ => error.into(),
    }
}

/// One change to the set of administrators at a time: two of them must not
/// remove each other, and only one setup may succeed.
pub(crate) async fn lock_administrators(conn: &mut PgConnection) -> Result<(), ApiError> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext('strata_server.administrators'))")
        .execute(conn)
        .await?;
    Ok(())
}

/// Whether anybody can administer this installation.
pub(crate) async fn administrator_exists(conn: &mut PgConnection) -> Result<bool, ApiError> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM users WHERE administrator AND NOT disabled)",
    )
    .fetch_one(conn)
    .await?)
}

/// `GET /users` — every account.
pub async fn users(
    State(state): State<Arc<AppState>>,
    Administrator(_): Administrator,
) -> Result<Json<Vec<User>>, ApiError> {
    let users = sqlx::query_as(select_users!("ORDER BY name"))
        .fetch_all(&state.pool)
        .await?;
    Ok(Json(users))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateUser {
    pub name: String,
    pub display_name: Option<String>,
    pub email: Option<String>,
    /// Without one, the user signs in through the identity provider only.
    pub password: Option<String>,
    #[serde(default)]
    pub administrator: bool,
    pub sso_subject: Option<String>,
}

/// `POST /users` — create an account.
pub async fn create_user(
    State(state): State<Arc<AppState>>,
    Administrator(actor): Administrator,
    Json(body): Json<CreateUser>,
) -> Result<(StatusCode, Json<User>), ApiError> {
    check_user_name(&body.name)?;
    let issuer = state.issuer_for(body.sso_subject.as_deref())?;
    let password_hash = match body.password {
        Some(password) => Some(password::hash(password).await?),
        None => None,
    };
    let mut tx = state.pool.begin().await?;
    let new = NewUser {
        name: &body.name,
        display_name: body.display_name.as_deref().unwrap_or(&body.name),
        email: body.email.as_deref(),
        password_hash,
        administrator: body.administrator,
        sso: issuer.zip(body.sso_subject.as_deref()),
    };
    insert(&mut tx, new).await?;
    let details = json!({ "user": body.name, "administrator": body.administrator });
    audit::record(&mut tx, &actor, "user.created", None, details).await?;
    let user = find(&mut tx, &body.name).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(user)))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateUser {
    pub display_name: Option<String>,
    /// Empty removes it.
    pub email: Option<String>,
    pub administrator: Option<bool>,
    /// Disabling ends all sessions and removes all API tokens.
    pub disabled: Option<bool>,
    /// Setting a password does the same.
    pub password: Option<String>,
    /// Links the account to one at the identity provider.
    pub sso_subject: Option<String>,
}

/// `PATCH /users/{name}` — change an account.
pub async fn update_user(
    State(state): State<Arc<AppState>>,
    Administrator(actor): Administrator,
    Path(name): Path<String>,
    Json(body): Json<UpdateUser>,
) -> Result<Json<User>, ApiError> {
    if let Some(display_name) = &body.display_name {
        check_display_name(display_name)?;
    }
    if let Some(email) = body.email.as_ref().filter(|email| !email.is_empty()) {
        mail::check_address(email)?;
    }
    let issuer = state.issuer_for(body.sso_subject.as_deref())?;
    let password_hash = match body.password {
        Some(password) => Some(password::hash(password).await?),
        None => None,
    };

    let mut tx = state.pool.begin().await?;
    lock_administrators(&mut tx).await?;
    if find(&mut tx, &name).await?.service {
        return Err(ApiError::Conflict(
            "service accounts are configured where the services run".into(),
        ));
    }
    sqlx::query(
        "UPDATE users SET display_name = COALESCE($2, display_name),
             administrator = COALESCE($3, administrator), disabled = COALESCE($4, disabled),
             password_hash = COALESCE($5, password_hash),
             sso_issuer = COALESCE($6, sso_issuer), sso_subject = COALESCE($7, sso_subject),
             email = NULLIF(COALESCE($8, email), '')
         WHERE name = $1",
    )
    .bind(&name)
    .bind(&body.display_name)
    .bind(body.administrator)
    .bind(body.disabled)
    .bind(&password_hash)
    .bind(issuer)
    .bind(&body.sso_subject)
    .bind(&body.email)
    .execute(&mut *tx)
    .await
    .map_err(|error| taken(error, "another account is linked to this identity"))?;
    if !administrator_exists(&mut tx).await? {
        return Err(ApiError::Conflict(
            "at least one active administrator must remain".into(),
        ));
    }
    if body.disabled == Some(true) || password_hash.is_some() {
        identity::revoke_all(&mut tx, &name, None).await?;
    }
    let details = json!({
        "user": name,
        "display_name": body.display_name,
        "email_set": body.email.is_some(),
        "administrator": body.administrator,
        "disabled": body.disabled,
        "password_set": password_hash.is_some(),
        "sso_subject": body.sso_subject,
    });
    audit::record(&mut tx, &actor, "user.updated", None, details).await?;
    let user = find(&mut tx, &name).await?;
    tx.commit().await?;
    Ok(Json(user))
}

/// Give `name` a new random password and return it; for operators who
/// locked themselves out. Also enables the account and ends its sessions.
pub async fn reset_password(pool: &PgPool, name: &str) -> Result<String, ApiError> {
    let password = identity::random_secret()[..20].to_owned();
    let hash = password::hash(password.clone()).await?;
    let mut tx = pool.begin().await?;
    let changed = sqlx::query(
        "UPDATE users SET password_hash = $2, disabled = FALSE WHERE name = $1 AND NOT service",
    )
    .bind(name)
    .bind(hash)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if changed == 0 {
        return Err(no_user(name));
    }
    identity::revoke_all(&mut tx, name, None).await?;
    let details = json!({ "user": name });
    audit::record(
        &mut tx,
        audit::Author::only("operator"),
        "user.password_reset",
        None,
        details,
    )
    .await?;
    tx.commit().await?;
    Ok(password)
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct Group {
    pub name: String,
    pub members: Vec<Member>,
}

#[derive(Debug, Serialize)]
pub struct Member {
    pub user: String,
    /// Comes from the identity provider and is updated at each sign-in.
    pub from_sso: bool,
}

/// `GET /groups` — every group with its members.
pub async fn groups(
    State(state): State<Arc<AppState>>,
    Administrator(_): Administrator,
) -> Result<Json<Vec<Group>>, ApiError> {
    let rows: Vec<(String, Option<String>, Option<bool>)> = sqlx::query_as(
        "SELECT g.name, m.user_name, m.from_sso
         FROM groups g LEFT JOIN group_members m ON m.group_name = g.name
         ORDER BY g.name, m.user_name, m.from_sso",
    )
    .fetch_all(&state.pool)
    .await?;
    let mut groups: Vec<Group> = Vec::new();
    for (name, user, from_sso) in rows {
        if groups.last().is_none_or(|group| group.name != name) {
            groups.push(Group {
                name,
                members: Vec::new(),
            });
        }
        if let (Some(group), Some(user), Some(from_sso)) = (groups.last_mut(), user, from_sso) {
            group.members.push(Member { user, from_sso });
        }
    }
    Ok(Json(groups))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateGroup {
    pub name: String,
}

/// `POST /groups` — create an empty group. If the identity provider reports
/// a group of the same name, its members join at their next sign-in.
pub async fn create_group(
    State(state): State<Arc<AppState>>,
    Administrator(actor): Administrator,
    Json(body): Json<CreateGroup>,
) -> Result<(StatusCode, Json<Group>), ApiError> {
    let name = body.name;
    if name.trim() != name
        || !(1..=100).contains(&name.chars().count())
        || name.chars().any(char::is_control)
    {
        return Err(ApiError::Invalid(
            "a group name has 1 to 100 characters and no spaces around it".into(),
        ));
    }
    let mut tx = state.pool.begin().await?;
    sqlx::query("INSERT INTO groups (name, created_at) VALUES ($1, $2)")
        .bind(&name)
        .bind(strata_db::now().to_sqlx())
        .execute(&mut *tx)
        .await
        .map_err(|error| taken(error, "there is already a group of this name"))?;
    let details = json!({ "group": name });
    audit::record(&mut tx, &actor, "group.created", None, details).await?;
    tx.commit().await?;
    let members = Vec::new();
    Ok((StatusCode::CREATED, Json(Group { name, members })))
}

/// `DELETE /groups/{name}` — delete a group that no rule mentions. Otherwise
/// a later group of the same name would inherit forgotten rights.
pub async fn delete_group(
    State(state): State<Arc<AppState>>,
    Administrator(actor): Administrator,
    Path(name): Path<String>,
) -> Result<StatusCode, ApiError> {
    let mut tx = state.pool.begin().await?;
    // Waits for rules being stored right now, see `access::check_trustees`.
    sqlx::query("SELECT 1 FROM groups WHERE name = $1 FOR UPDATE")
        .bind(&name)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| no_group(&name))?;
    let in_use: bool = sqlx::query_scalar(
        "SELECT EXISTS (
             SELECT 1 FROM (
                 SELECT access AS rules FROM folders
                 UNION ALL SELECT access FROM documents
                 UNION ALL SELECT acl FROM dossiers
                 UNION ALL SELECT access FROM dossier_entries
                 UNION ALL SELECT access FROM connections
                 UNION ALL SELECT value FROM settings WHERE key = 'status_policy'
             ) all_rules
             WHERE jsonb_path_exists(rules, '$.** ? (@.group == $name)',
                                     jsonb_build_object('name', $1::text)))",
    )
    .bind(&name)
    .fetch_one(&mut *tx)
    .await?;
    if in_use {
        return Err(ApiError::Conflict(
            "this group still has rights on folders, documents, dossiers, or connections".into(),
        ));
    }
    sqlx::query("DELETE FROM groups WHERE name = $1")
        .bind(&name)
        .execute(&mut *tx)
        .await?;
    let details = json!({ "group": name });
    audit::record(&mut tx, &actor, "group.deleted", None, details).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `PUT /groups/{name}/members/{user}` — add a member.
pub async fn add_member(
    State(state): State<Arc<AppState>>,
    Administrator(actor): Administrator,
    Path((group, user)): Path<(String, String)>,
) -> Result<StatusCode, ApiError> {
    let mut tx = state.pool.begin().await?;
    find(&mut tx, &user).await?;
    sqlx::query("SELECT 1 FROM groups WHERE name = $1 FOR KEY SHARE")
        .bind(&group)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| no_group(&group))?;
    sqlx::query(
        "INSERT INTO group_members (group_name, user_name, from_sso) VALUES ($1, $2, FALSE)
         ON CONFLICT DO NOTHING",
    )
    .bind(&group)
    .bind(&user)
    .execute(&mut *tx)
    .await?;
    let details = json!({ "group": group, "user": user });
    audit::record(&mut tx, &actor, "group.member_added", None, details).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `DELETE /groups/{name}/members/{user}` — remove a member. A membership
/// from the identity provider has to end there.
pub async fn remove_member(
    State(state): State<Arc<AppState>>,
    Administrator(actor): Administrator,
    Path((group, user)): Path<(String, String)>,
) -> Result<StatusCode, ApiError> {
    let mut tx = state.pool.begin().await?;
    let removed = sqlx::query(
        "DELETE FROM group_members WHERE group_name = $1 AND user_name = $2 AND NOT from_sso",
    )
    .bind(&group)
    .bind(&user)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if removed == 0 {
        return Err(ApiError::NotFound(format!(
            "no administrator added '{user}' to '{group}'"
        )));
    }
    let details = json!({ "group": group, "user": user });
    audit::record(&mut tx, &actor, "group.member_removed", None, details).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Replace what the identity provider told us about `user`'s groups. Groups
/// that do not exist in Strata are ignored.
pub(crate) async fn sync_sso_groups(
    conn: &mut PgConnection,
    user: &str,
    groups: &BTreeSet<String>,
) -> Result<(), ApiError> {
    sqlx::query("DELETE FROM group_members WHERE user_name = $1 AND from_sso")
        .bind(user)
        .execute(&mut *conn)
        .await?;
    let groups: Vec<&String> = groups.iter().collect();
    sqlx::query(
        "INSERT INTO group_members (group_name, user_name, from_sso)
         SELECT name, $1, TRUE FROM groups WHERE name = ANY($2)
         ON CONFLICT DO NOTHING",
    )
    .bind(user)
    .bind(groups)
    .execute(conn)
    .await?;
    Ok(())
}

/// Names for choosing whom to give access.
#[derive(Debug, Serialize)]
pub struct Directory {
    pub users: Vec<DirectoryUser>,
    pub groups: Vec<String>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct DirectoryUser {
    pub name: String,
    pub display_name: String,
}

/// `GET /directory` — the names of active users and groups, for everybody:
/// whoever manages a folder needs them, administrator or not.
pub async fn directory(
    State(state): State<Arc<AppState>>,
    Principal(_): Principal,
) -> Result<Json<Directory>, ApiError> {
    let users =
        sqlx::query_as("SELECT name, display_name FROM users WHERE NOT disabled ORDER BY name")
            .fetch_all(&state.pool)
            .await?;
    let groups = sqlx::query_scalar("SELECT name FROM groups ORDER BY name")
        .fetch_all(&state.pool)
        .await?;
    Ok(Json(Directory { users, groups }))
}
