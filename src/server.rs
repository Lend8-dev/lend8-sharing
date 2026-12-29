// SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
// SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
// SPDX-FileCopyrightText: Copyright Contributors to the Lend8:Sharing
// SPDX-License-Identifier: Apache-2.0

//! Axum server setup for Lend8:Sharing - state binding and routes
//! (`DESIGN.md` §4).

use crate::handlers::{self, AppState};
use axum::routing::get;

/// Build the sharing service state from the shell core.
pub async fn build_state(core: sentin8::shell::ServiceCore) -> anyhow::Result<AppState> {
    #[allow(unused_mut)]
    let mut config = crate::config::SharingConfig::from_env();
    let workload_registry = match sentin8::auth::workload_registry::WorkloadMap::boot_load(
        "lend8:sharing",
    )
    .await
    {
        Ok(map) => map,
        Err(error) => {
            tracing::warn!(%error, "sharing: workload registry map unavailable at boot - certificate fallback fails closed");
            sentin8::auth::workload_registry::WorkloadMap::boot_load_empty("lend8:sharing")
        }
    };
    // Certificate-presenting HTTP client for Sentin8:Post notices. A
    // failed mint leaves the transport absent so notices are skipped (the
    // recorded change stands; the notice is not a money path).
    match sentin8::auth::m2m::ensure_workload_certificate(
        &config.sentin8_auth_issuer,
        "lend8:sharing",
        &sentin8::auth::m2m::platform_ca_path(),
    )
    .await
    {
        Ok(cert) => {
            let mtls = sentin8::middleware::mtls::MtlsConfig::new(
                &cert.ca_cert_path,
                &cert.cert_path,
                &cert.key_path,
            );
            match sentin8::middleware::mtls::build_mtls_client(&mtls) {
                Ok(client) => config.notify_http = Some(client),
                Err(error) => tracing::warn!(%error, "sharing: notify transport unavailable"),
            }
        }
        Err(error) => tracing::warn!(%error, "sharing: notify certificate unavailable"),
    }
    Ok(AppState {
        config: std::sync::Arc::new(config),
        pool: core.pool.clone(),
        policy: core.admin.policy.clone(),
        workload_registry,
    })
}

/// Add sharing routes onto the shell router.
pub fn routes(router: axum::Router<AppState>) -> axum::Router<AppState> {
    router
        .route("/v1/health", get(handlers::health))
        .route(
            "/v1/shares",
            get(handlers::list_shares).post(handlers::create_share),
        )
        .route("/v1/shares/{id}", get(handlers::get_share))
        // Operator surface (SDUI, DESIGN.md §4)
        .route("/v1/admin/ui/{*page}", get(crate::admin_ui::get_admin_ui))
        .route("/v1/admin/overview", get(crate::admin_ui::admin_overview))
        .route(
            "/v1/admin/shares",
            get(crate::admin_ui::admin_shares).post(crate::admin_ui::admin_create_share),
        )
        .route("/v1/admin/settings", get(crate::admin_ui::admin_settings))
}
