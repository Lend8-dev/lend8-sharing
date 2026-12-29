// SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
// SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
// SPDX-FileCopyrightText: Copyright Contributors to the Lend8:Sharing
// SPDX-License-Identifier: Apache-2.0

//! one-shot share links and notification requests - service runtime. See DESIGN.md.
pub mod admin_ui;
pub mod auth;
pub mod config;
pub mod handlers;
pub mod notify;
pub mod openapi;
pub mod policy;
pub mod registration;
pub mod server;

#[allow(dead_code)]
static OPENAPI_DUMP: fn() -> serde_json::Value = || {
    use utoipa::OpenApi as _;
    serde_json::to_value(openapi::SharingOpenApi::openapi()).unwrap_or(serde_json::Value::Null)
};
