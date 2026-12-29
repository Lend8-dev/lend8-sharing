// SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
// SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
// SPDX-FileCopyrightText: Copyright Contributors to the Lend8:Sharing
// SPDX-License-Identifier: Apache-2.0

//! Lend8:Sharing HTTP handlers - one-shot share links and notification
//! requests (`DESIGN.md` §4).

use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use serde::{Deserialize, Serialize};
use sqlx::Row;
use uuid::Uuid;

use crate::config::SharingConfig;
use crate::policy::Engine;

/// Shared application state bound into the shell.
#[derive(Clone)]
pub struct AppState {
    /// Sharing configuration.
    pub config: Arc<SharingConfig>,
    /// Capped PostgreSQL pool.
    pub pool: sqlx::PgPool,
    /// Shield policy engine - step 5 is the only gate.
    pub policy: Arc<Engine>,
    /// Certificate workload map for bearer-first fallback authentication.
    pub workload_registry: sentin8::auth::workload_registry::WorkloadMap,
}

/// Liveness payload returned by `GET /v1/health`.
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct HealthBuild {
    /// `ok` while the process is live.
    pub status: String,
    /// Service short name.
    pub service: String,
    /// Build identity.
    pub version: String,
    /// Build hash.
    pub build: String,
}

/// A share link as returned by the reads.
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ShareView {
    /// Share identifier.
    pub id: Uuid,
    /// The sender.
    pub sender_id: Uuid,
    /// The receiver email.
    pub receiver_email: String,
    /// The deal being shared.
    pub mortgage_id: Uuid,
    /// Optional note from the sender.
    pub note: Option<String>,
    /// Creation timestamp.
    pub created_at: chrono::DateTime<chrono::Utc>,
}

/// A share create body.
#[derive(Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ShareBody {
    /// The sender.
    pub sender_id: Uuid,
    /// The receiver email.
    pub receiver_email: String,
    /// The deal being shared.
    pub mortgage_id: Uuid,
    /// Optional note from the sender.
    pub note: Option<String>,
}

/// Share list query.
#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct ShareQuery {
    /// Filter by sender.
    pub sender_id: Option<Uuid>,
    /// Filter by deal.
    pub mortgage_id: Option<Uuid>,
    /// Maximum rows returned (default 50).
    pub limit: Option<i64>,
}

/// Validate a share create body.
///
/// The receiver email check is conservative: one `@`, a non-empty local part
/// and a domain with a dot.
pub fn validate_share(body: &ShareBody) -> Result<(), String> {
    let email = body.receiver_email.trim();
    let email_ok = is_valid_email(email);
    if !email_ok {
        return Err("receiver_email must be a valid address".into());
    }
    Ok(())
}

/// Trim and lowercase an email address.
pub fn normalize_email(input: &str) -> String {
    input.trim().to_ascii_lowercase()
}

/// Validate an email conservatively.
pub fn is_valid_email(input: &str) -> bool {
    let email = input.trim();
    if email.is_empty() || email.contains(char::is_whitespace) {
        return false;
    }
    let mut parts = email.split('@');
    let local = parts.next().unwrap_or("");
    let domain = match parts.next() {
        Some(domain) => domain,
        None => return false,
    };
    if parts.next().is_some() {
        return false;
    }
    !local.is_empty() && domain.contains('.') && !domain.starts_with('.') && !domain.ends_with('.')
}

/// Create a one-shot share link and request its notification.
///
/// The share row is written, the notification request is written to the
/// outbox, the one-shot row is deleted and the share is recorded in the share
/// audit table - all in the same transaction, so a share link is never
/// replayed.
///
/// # Errors
/// Returns `400` for an invalid receiver email, `403` when the caller lacks
/// the write scope.
#[utoipa::path(
    post,
    path = "/v1/shares",
    request_body = ShareBody,
    responses(
        (status = 200, description = "Share created", body = ShareView),
        (status = 400, description = "Invalid share"),
        (status = 403, description = "Missing lend8:sharing:shares:write")
    ),
    security(("lend8:sharing:shares:write" = [])),
    tag = "sharing"
)]
pub async fn create_share(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<ShareBody>,
) -> Result<Json<ShareView>, (StatusCode, String)> {
    let a = authorize(&state, &headers, "lend8:sharing:shares:write").await?;
    validate_share(&body).map_err(|error| (StatusCode::BAD_REQUEST, error))?;
    let id = Uuid::new_v4();
    let email = normalize_email(&body.receiver_email);

    let mut conn = state.pool.begin().await.map_err(err_db)?;
    set_tenant_context(&mut conn, a.env_id())
        .await
        .map_err(err_db)?;

    let row = sqlx::query(
        "INSERT INTO sharing.shares (id, env_id, sender_id, receiver_email, mortgage_id, note) \
         VALUES ($1, $2, $3, $4, $5, $6) \
         RETURNING id, sender_id, receiver_email, mortgage_id, note, created_at",
    )
    .bind(id)
    .bind(a.env_id())
    .bind(body.sender_id)
    .bind(&email)
    .bind(body.mortgage_id)
    .bind(&body.note)
    .fetch_one(&mut *conn)
    .await
    .map_err(err_db)?;

    // The notification request names the receiver and the deal reference;
    // the message body is composed by Sentin8:Post, never stored here.
    let payload = serde_json::json!({
        "share_id": id,
        "sender_id": body.sender_id,
        "receiver_email": email,
        "mortgage_id": body.mortgage_id,
        "note": body.note,
    });
    sentin8::bus::outbox::insert_outbox_row(
        &mut *conn,
        a.env_id(),
        "sharing",
        "lend8:sharing:share:created",
        &payload,
    )
    .await
    .map_err(|_| err_db(()))?;

    // Record the share in the audit table, then delete the one-shot row: a
    // share link is never replayed.
    sqlx::query(
        "INSERT INTO sharing.share_audit (env_id, share_id, sender_id, receiver_email, mortgage_id) \
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(a.env_id())
    .bind(id)
    .bind(body.sender_id)
    .bind(&email)
    .bind(body.mortgage_id)
    .execute(&mut *conn)
    .await
    .map_err(err_db)?;
    sqlx::query("DELETE FROM sharing.shares WHERE env_id = $1 AND id = $2")
        .bind(a.env_id())
        .bind(id)
        .execute(&mut *conn)
        .await
        .map_err(err_db)?;

    let audit = sentin8::audit::AuditEvent::builder()
        .service("lend8:sharing")
        .action(sentin8::audit::AuditAction::Create)
        .resource("share", id.to_string())
        .actor(a.subject(), "user")
        .tenant(sentin8::config::SYSTEM_ORG_ID, a.env_id())
        .correlation_id(String::new())
        .message("share created")
        .details(payload)
        .build();
    sentin8::audit::journal_insert(&mut *conn, &audit)
        .await
        .map_err(err_db)?;

    conn.commit().await.map_err(err_db)?;
    Ok(Json(ShareView {
        id,
        sender_id: row.get("sender_id"),
        receiver_email: row.get("receiver_email"),
        mortgage_id: row.get("mortgage_id"),
        note: row.get("note"),
        created_at: row.get("created_at"),
    }))
}

/// List share links that are still pending, newest first.
///
/// Because the one-shot row is deleted in the create transaction, this
/// normally returns no rows; it exists for the admin table and the contract
/// tests.
///
/// # Errors
/// Returns `403` when the caller lacks the read scope.
#[utoipa::path(
    get,
    path = "/v1/shares",
    params(ShareQuery),
    responses(
        (status = 200, description = "Shares", body = Vec<ShareView>),
        (status = 403, description = "Missing lend8:sharing:shares:read")
    ),
    security(("lend8:sharing:shares:read" = [])),
    tag = "sharing"
)]
pub async fn list_shares(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ShareQuery>,
) -> Result<Json<Vec<ShareView>>, (StatusCode, String)> {
    let a = authorize(&state, &headers, "lend8:sharing:shares:read").await?;
    let mut conn = state.pool.begin().await.map_err(err_db)?;
    set_tenant_context(&mut conn, a.env_id())
        .await
        .map_err(err_db)?;
    let limit = query.limit.unwrap_or(50).clamp(1, 200);
    let rows = sqlx::query(
        "SELECT id, sender_id, receiver_email, mortgage_id, note, created_at \
         FROM sharing.shares WHERE env_id = $1 \
           AND ($2::UUID IS NULL OR sender_id = $2) \
           AND ($3::UUID IS NULL OR mortgage_id = $3) \
         ORDER BY created_at DESC LIMIT $4",
    )
    .bind(a.env_id())
    .bind(query.sender_id)
    .bind(query.mortgage_id)
    .bind(limit)
    .fetch_all(&mut *conn)
    .await
    .map_err(err_db)?;
    conn.commit().await.map_err(err_db)?;
    let out = rows.into_iter().map(row_to_share).collect();
    Ok(Json(out))
}

/// Read one share link by identifier.
///
/// # Errors
/// Returns `404` when the share does not exist (the one-shot row is normally
/// deleted on create), `403` when the caller lacks the read scope.
#[utoipa::path(
    get,
    path = "/v1/shares/{id}",
    params(("id" = Uuid, Path, description = "Share identifier")),
    responses(
        (status = 200, description = "Share", body = ShareView),
        (status = 404, description = "Share not found"),
        (status = 403, description = "Missing lend8:sharing:shares:read")
    ),
    security(("lend8:sharing:shares:read" = [])),
    tag = "sharing"
)]
pub async fn get_share(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<ShareView>, (StatusCode, String)> {
    let a = authorize(&state, &headers, "lend8:sharing:shares:read").await?;
    let mut conn = state.pool.begin().await.map_err(err_db)?;
    set_tenant_context(&mut conn, a.env_id())
        .await
        .map_err(err_db)?;
    let row = sqlx::query(
        "SELECT id, sender_id, receiver_email, mortgage_id, note, created_at \
         FROM sharing.shares WHERE env_id = $1 AND id = $2",
    )
    .bind(a.env_id())
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(err_db)?;
    conn.commit().await.map_err(err_db)?;
    let Some(row) = row else {
        return Err((StatusCode::NOT_FOUND, "share not found".into()));
    };
    Ok(Json(row_to_share(row)))
}

/// Map a share row into its wire view.
fn row_to_share(row: sqlx::postgres::PgRow) -> ShareView {
    ShareView {
        id: row.get("id"),
        sender_id: row.get("sender_id"),
        receiver_email: row.get("receiver_email"),
        mortgage_id: row.get("mortgage_id"),
        note: row.get("note"),
        created_at: row.get("created_at"),
    }
}

/// Set the transaction-local tenant context on a connection.
async fn set_tenant_context(
    conn: &mut sqlx::PgConnection,
    env_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query("SELECT sentin8_set_tenant_context($1)")
        .bind(env_id)
        .execute(conn)
        .await
        .map(|_| ())
}

/// Map a database failure to a sanitized HTTP 500.
fn err_db<E>(_: E) -> (StatusCode, String) {
    (StatusCode::INTERNAL_SERVER_ERROR, "database error".into())
}

/// Authorize one sharing action after identity verification.
async fn authorize(
    state: &AppState,
    headers: &HeaderMap,
    action: &str,
) -> Result<crate::auth::AuthContext, (StatusCode, String)> {
    let a = crate::auth::verify(&state.workload_registry, &state.config, headers).await?;
    crate::policy::require(
        &state.policy,
        &a,
        headers,
        sentin8::shield::EvalTarget::new(action),
    )
    .await?;
    Ok(a)
}

/// Liveness probe for Captain.
#[utoipa::path(
    get,
    path = "/v1/health",
    responses((status = 200, description = "Liveness", body = HealthBuild)),
    tag = "meta"
)]
pub async fn health() -> Json<HealthBuild> {
    Json(HealthBuild {
        status: "ok".into(),
        service: "sharing".into(),
        version: sentin8::build_info::id(),
        build: sentin8::build_info::build_hash().to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_valid_share_passes_validation() {
        let body = ShareBody {
            sender_id: Uuid::new_v4(),
            receiver_email: "receiver@example.com".into(),
            mortgage_id: Uuid::new_v4(),
            note: Some("Please review".into()),
        };
        assert!(validate_share(&body).is_ok());
    }

    #[test]
    fn an_invalid_receiver_email_is_refused() {
        for bad in ["receiver", "receiver@", "@example.com", "receiver@example"] {
            let body = ShareBody {
                sender_id: Uuid::new_v4(),
                receiver_email: bad.into(),
                mortgage_id: Uuid::new_v4(),
                note: None,
            };
            assert!(validate_share(&body).is_err(), "expected {bad} refused");
        }
    }

    #[test]
    fn the_receiver_email_is_normalized() {
        assert_eq!(normalize_email(" Receiver@Example.com "), "receiver@example.com");
    }
}
