// SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
// SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
// SPDX-FileCopyrightText: Copyright Contributors to the Lend8:Sharing
// SPDX-License-Identifier: Apache-2.0

//! Lend8:Sharing operator surface - SDUI page and data definitions
//! (`DESIGN.md` §4).

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use sentin8::sdui::page::{AdminPage, AdminUiPage};
use sentin8::sdui::response::AdminUiResponse;
use sentin8::sdui::widget::{
    FormFieldType, FormMethod, SduiWidget, TextAlign, WidgetCard, WidgetDataTable,
    WidgetDataTableColumn, WidgetForm, WidgetFormField, WidgetText, WidgetTextType,
};
use sqlx::Row;
use uuid::Uuid;

use crate::handlers::AppState;

/// Scopes that may open the sharing operator surface.
const READ_SCOPES: &[&str] = &["lend8:sharing:shares:read", "lend8:sharing:shares:write"];

/// Authorize any one of the given Shield actions after identity verification.
async fn authorize_any(
    state: &AppState,
    headers: &HeaderMap,
    actions: &[&str],
) -> Result<crate::auth::AuthContext, (StatusCode, String)> {
    let a = crate::auth::verify(&state.workload_registry, &state.config, headers).await?;
    let mut last = None;
    for action in actions {
        match crate::policy::require(
            &state.policy,
            &a,
            headers,
            sentin8::shield::EvalTarget::new(*action),
        )
        .await
        {
            Ok(_) => return Ok(a),
            Err(error) => last = Some(error),
        }
    }
    Err(last.unwrap_or((
        StatusCode::FORBIDDEN,
        "missing a lend8:sharing read scope".into(),
    )))
}

fn db_err() -> (StatusCode, String) {
    (StatusCode::INTERNAL_SERVER_ERROR, "database error".into())
}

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

fn text_value(value: &serde_json::Value) -> Option<String> {
    value
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn col(key: &str, label: &str, sortable: bool) -> WidgetDataTableColumn {
    WidgetDataTableColumn {
        key: key.into(),
        label: label.into(),
        sortable,
        width: None,
        format: None,
    }
}

fn table(columns: Vec<WidgetDataTableColumn>, endpoint: &str, empty: &str) -> SduiWidget {
    SduiWidget::DataTable(WidgetDataTable {
        columns,
        data_endpoint: endpoint.into(),
        sortable: true,
        filterable: true,
        page_size: 50,
        empty_message: Some(empty.into()),
        row_link: None,
        row_actions: vec![],
    })
}

fn card(title: &str, body: &str) -> SduiWidget {
    SduiWidget::Card(WidgetCard {
        title: Some(title.into()),
        subtitle: None,
        children: vec![SduiWidget::Text(WidgetText {
            text: body.into(),
            text_type: WidgetTextType::Body,
            align: TextAlign::Left,
            max_lines: None,
        })],
        actions: vec![],
    })
}

fn form_field(
    key: &str,
    label: &str,
    field_type: FormFieldType,
    required: bool,
    placeholder: Option<&str>,
    help_text: Option<&str>,
) -> WidgetFormField {
    WidgetFormField {
        key: key.into(),
        label: label.into(),
        field_type,
        required,
        placeholder: placeholder.map(Into::into),
        default_value: None,
        options: None,
        validation: None,
        width: None,
        help_text: help_text.map(Into::into),
        visible_if: None,
    }
}

/// Resolve one admin page definition, or `None` for an unknown route.
pub fn page_definition(page: &str) -> Option<AdminUiPage> {
    match page {
        "overview" => Some(
            AdminPage::new("Sharing Overview")
                .widget(card(
                    "Share links",
                    "Lend8:Sharing records a share link as a one-shot row: the row is created, \
                 the notification request is written to the outbox and the row is deleted in \
                 the same transaction, so a share link is never replayed.",
                ))
                .widget(table(
                    vec![col("metric", "Metric", true), col("value", "Value", true)],
                    "/overview",
                    "No sharing activity yet.",
                ))
                .build(),
        ),
        "shares" => Some(
            AdminPage::new("Shares")
                .widget(card(
                    "Recorded shares",
                    "The share audit records every share that was created. The one-shot row is \
                 deleted in the create transaction, so a pending row exists only briefly.",
                ))
                .widget(table(
                    vec![
                        col("receiver_email", "Receiver", true),
                        col("mortgage_id", "Deal", false),
                        col("note", "Note", false),
                        col("recorded_at", "Recorded", true),
                    ],
                    "/shares",
                    "No shares recorded yet.",
                ))
                .build(),
        ),
        "shares/new" => Some(
            AdminPage::new("New Share")
                .widget(card(
                    "Share entry",
                    "Create a share link for a deal. The receiver email is normalized to \
                 lowercase; the notification is requested once and the share row is deleted.",
                ))
                .widget(SduiWidget::Form(WidgetForm {
                    fields: vec![
                        form_field(
                            "sender_id",
                            "Sender identifier",
                            FormFieldType::Text,
                            true,
                            Some("00000000-0000-0000-0000-000000000001"),
                            None,
                        ),
                        form_field(
                            "receiver_email",
                            "Receiver email",
                            FormFieldType::Email,
                            true,
                            Some("receiver@example.com"),
                            None,
                        ),
                        form_field(
                            "mortgage_id",
                            "Deal identifier",
                            FormFieldType::Text,
                            true,
                            Some("00000000-0000-0000-0000-000000000010"),
                            None,
                        ),
                        form_field(
                            "note",
                            "Note",
                            FormFieldType::Text,
                            false,
                            Some("Please review"),
                            None,
                        ),
                    ],
                    submit_endpoint: "/v1/admin/shares".into(),
                    submit_label: "Create share".into(),
                    cancel_label: "Cancel".into(),
                    method: FormMethod::Post,
                }))
                .build(),
        ),
        "settings" => Some(
            AdminPage::new("Sharing Settings")
                .widget(card(
                    "Sharing posture",
                    "The share row is one-shot and the message body is composed by Sentin8:Post; \
                 no credential or message content is stored on the share row.",
                ))
                .widget(table(
                    vec![col("key", "Setting", true), col("value", "Value", false)],
                    "/settings",
                    "No settings.",
                ))
                .build(),
        ),
        _ => None,
    }
}

/// `GET /v1/admin/ui/{page}` - SDUI page definitions for the sharing surface.
///
/// # Errors
/// Returns `403` when the caller holds no sharing read scope and `404` for an
/// unknown page route.
#[utoipa::path(
    get,
    path = "/v1/admin/ui/{page}",
    params(("page" = String, Path, description = "Admin UI page route")),
    responses(
        (status = 200, description = "SDUI page definition", body = sentin8::sdui::AdminUiResponse),
        (status = 403, description = "Caller lacks a lend8:sharing read scope"),
        (status = 404, description = "Unknown page")
    ),
    security(("lend8:sharing:shares:read" = [])),
    tag = "admin-ui"
)]
pub async fn get_admin_ui(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(page): Path<String>,
) -> Result<Json<AdminUiResponse>, (StatusCode, String)> {
    let _ = authorize_any(&state, &headers, READ_SCOPES).await?;
    let Some(def) = page_definition(&page) else {
        return Err((
            StatusCode::NOT_FOUND,
            format!("Unknown admin UI page: {page}"),
        ));
    };
    Ok(Json(AdminUiResponse::page(def)))
}

/// `GET /v1/admin/overview` - the sharing counters.
#[utoipa::path(
    get,
    path = "/v1/admin/overview",
    responses(
        (status = 200, description = "Overview metrics"),
        (status = 403, description = "Caller lacks a lend8:sharing read scope")
    ),
    security(("lend8:sharing:shares:read" = [])),
    tag = "admin-ui"
)]
pub async fn admin_overview(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let a = authorize_any(&state, &headers, READ_SCOPES).await?;
    let env_id = a.env_id();
    let mut conn = state.pool.begin().await.map_err(|_| db_err())?;
    set_tenant_context(&mut conn, env_id)
        .await
        .map_err(|_| db_err())?;
    let metrics: Vec<(&str, &str)> = vec![
        (
            "Shares recorded",
            "SELECT count(*)::BIGINT FROM sharing.share_audit WHERE env_id = $1",
        ),
        (
            "Pending rows",
            "SELECT count(*)::BIGINT FROM sharing.shares WHERE env_id = $1",
        ),
        (
            "Deals shared",
            "SELECT count(DISTINCT mortgage_id)::BIGINT FROM sharing.share_audit WHERE env_id = $1",
        ),
    ];
    let mut rows = Vec::with_capacity(metrics.len());
    for (metric, sql) in metrics {
        let value: i64 = sqlx::query_scalar(sql)
            .bind(env_id)
            .fetch_one(&mut *conn)
            .await
            .map_err(|_| db_err())?;
        rows.push(serde_json::json!({ "id": metric, "metric": metric, "value": value }));
    }
    conn.commit().await.map_err(|_| db_err())?;
    Ok(Json(serde_json::Value::Array(rows)))
}

/// `GET /v1/admin/shares` - the recorded share rows.
#[utoipa::path(
    get,
    path = "/v1/admin/shares",
    responses(
        (status = 200, description = "Shares"),
        (status = 403, description = "Caller lacks a lend8:sharing read scope")
    ),
    security(("lend8:sharing:shares:read" = [])),
    tag = "admin-ui"
)]
pub async fn admin_shares(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let a = authorize_any(&state, &headers, READ_SCOPES).await?;
    let env_id = a.env_id();
    let mut conn = state.pool.begin().await.map_err(|_| db_err())?;
    set_tenant_context(&mut conn, env_id)
        .await
        .map_err(|_| db_err())?;
    let rows = sqlx::query(
        "SELECT share_id, mortgage_id, sender, sender_email, receiver, receiver_email, \
                model_ref, url, note, recorded_at \
         FROM sharing.share_audit WHERE env_id = $1 ORDER BY recorded_at DESC LIMIT 200",
    )
    .bind(env_id)
    .fetch_all(&mut *conn)
    .await
    .map_err(|_| db_err())?;
    conn.commit().await.map_err(|_| db_err())?;
    let out: Vec<serde_json::Value> = rows
        .iter()
        .map(|row| {
            let share_id: Uuid = row.get("share_id");
            let mortgage_id: Uuid = row.get("mortgage_id");
            serde_json::json!({
                "id": share_id.to_string(),
                "share_id": share_id.to_string(),
                "mortgage_id": mortgage_id.to_string(),
                "sender": row.get::<Option<String>, _>("sender"),
                "sender_email": row.get::<Option<String>, _>("sender_email"),
                "receiver": row.get::<Option<String>, _>("receiver"),
                "receiver_email": row.get::<String, _>("receiver_email"),
                "model_ref": row.get::<String, _>("model_ref"),
                "url": row.get::<Option<String>, _>("url"),
                "note": row.get::<Option<String>, _>("note"),
                "recorded_at": row.get::<chrono::DateTime<chrono::Utc>, _>("recorded_at").to_rfc3339(),
            })
        })
        .collect();
    Ok(Json(serde_json::Value::Array(out)))
}

/// `POST /v1/admin/shares` - create a share from the SDUI form.
#[utoipa::path(
    post,
    path = "/v1/admin/shares",
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "Redirect to shares"),
        (status = 400, description = "Invalid form input"),
        (status = 403, description = "Caller lacks lend8:sharing:shares:write")
    ),
    security(("lend8:sharing:shares:write" = [])),
    tag = "admin-ui"
)]
pub async fn admin_create_share(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<serde_json::Value>,
) -> Result<Json<AdminUiResponse>, (StatusCode, String)> {
    let _ = authorize_any(&state, &headers, &["lend8:sharing:shares:write"]).await?;
    let sender_raw = text_value(&body["sender_id"])
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "sender_id is required".to_string()))?;
    let sender_id = Uuid::parse_str(&sender_raw)
        .map_err(|_| (StatusCode::BAD_REQUEST, "sender_id must be a UUID".to_string()))?;
    let mortgage_raw = text_value(&body["mortgage_id"])
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "mortgage_id is required".to_string()))?;
    let mortgage_id = Uuid::parse_str(&mortgage_raw)
        .map_err(|_| (StatusCode::BAD_REQUEST, "mortgage_id must be a UUID".to_string()))?;
    let request = crate::handlers::ShareBody {
        sender_id,
        sender: text_value(&body["sender"]),
        sender_email: text_value(&body["sender_email"]),
        receiver: text_value(&body["receiver"]),
        receiver_email: text_value(&body["receiver_email"])
            .ok_or_else(|| (StatusCode::BAD_REQUEST, "receiver_email is required".to_string()))?,
        mortgage_id,
        model_ref: text_value(&body["model_ref"]),
        url: text_value(&body["url"]),
        note: text_value(&body["note"]),
    };
    let _ = crate::handlers::create_share(State(state), headers, Json(request)).await?;
    Ok(Json(AdminUiResponse::redirect("shares")))
}

/// `GET /v1/admin/settings` - the sharing posture rows.
#[utoipa::path(
    get,
    path = "/v1/admin/settings",
    responses(
        (status = 200, description = "Settings"),
        (status = 403, description = "Caller lacks a lend8:sharing read scope")
    ),
    security(("lend8:sharing:shares:read" = [])),
    tag = "admin-ui"
)]
pub async fn admin_settings(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let a = authorize_any(&state, &headers, READ_SCOPES).await?;
    let rows = vec![
        serde_json::json!({
            "id": "environment",
            "key": "Environment",
            "value": a.env_id().to_string(),
        }),
        serde_json::json!({
            "id": "one_shot",
            "key": "One-shot share",
            "value": "the share row is deleted in the transaction that requests the notification",
        }),
        serde_json::json!({
            "id": "mail",
            "key": "Mail credential",
            "value": "secret reference only - the credential value is never stored",
        }),
    ];
    Ok(Json(serde_json::Value::Array(rows)))
}
