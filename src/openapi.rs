// SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
// SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
// SPDX-FileCopyrightText: Copyright Contributors to the Lend8:Sharing
// SPDX-License-Identifier: Apache-2.0

//! OpenAPI document for Lend8:Sharing.

use crate::admin_ui;
use crate::handlers;
use utoipa::OpenApi;

/// The sharing service's HTTP contract.
#[derive(OpenApi)]
#[openapi(
    paths(
        handlers::health,
        handlers::create_share,
        handlers::list_shares,
        handlers::get_share,
        admin_ui::get_admin_ui,
        admin_ui::admin_overview,
        admin_ui::admin_shares,
        admin_ui::admin_create_share,
        admin_ui::admin_settings,
    ),
    components(schemas(
        handlers::HealthBuild,
        handlers::ShareView,
        handlers::ShareBody,
    )),
    tags(
        (name = "sharing", description = "Lend8:Sharing - one-shot share links and notification requests"),
        (name = "meta", description = "Liveness"),
        (name = "admin-ui", description = "SDUI admin UI"),
    )
)]
pub struct SharingOpenApi;
