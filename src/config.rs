// SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
// SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
// SPDX-FileCopyrightText: Copyright Contributors to the Lend8:Sharing
// SPDX-License-Identifier: Apache-2.0

//! Sharing configuration loaded from environment variables (`DESIGN.md` §2).

use sentin8::auth::client::{Client as AuthClient, ClientOptions};
use std::env;

/// Sharing service configuration.
#[derive(Clone)]
pub struct SharingConfig {
    /// Listen port assigned by Sentin8:Captain.
    pub port: u16,
    /// PostgreSQL DSN for the sharing schema.
    pub database_url: String,
    /// Auth issuer URL.
    pub sentin8_auth_issuer: String,
    /// Bus URL.
    pub sentin8_bus_url: String,
    /// Platform root domain.
    pub sentin8_domain: String,
    /// Shared Auth client.
    pub sentin8_auth_client: AuthClient,
    /// Sentin8:Post base URL (notifications).
    pub sentin8_post_url: String,
    /// Certificate-presenting HTTP client for Sentin8:Post notices.
    pub notify_http: Option<reqwest::Client>,
}

impl std::fmt::Debug for SharingConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SharingConfig")
            .field("port", &self.port)
            .field("database_url", &"<redacted>")
            .field("sentin8_auth_issuer", &self.sentin8_auth_issuer)
            .finish_non_exhaustive()
    }
}

impl SharingConfig {
    /// Load configuration from the environment.
    ///
    /// # Panics
    /// Panics when `LEND8_SHARING_PORT` is unset or invalid.
    pub fn from_env() -> Self {
        let cfg = sentin8::config::Sentin8Config::from_env();
        let issuer = env::var("SENTIN8_AUTH_ISSUER").unwrap_or_else(|_| cfg.sentin8_auth_issuer());
        Self {
            port: env::var("LEND8_SHARING_PORT")
                .expect("LEND8_SHARING_PORT must be set by captain")
                .parse()
                .expect("LEND8_SHARING_PORT must be a valid u16"),
            database_url: env::var("LEND8_SHARING_DATABASE_URL")
                .or_else(|_| env::var("DATABASE_URL"))
                .unwrap_or_else(|_| {
                    sentin8::config::Sentin8Config::default_database_url().to_string()
                }),
            sentin8_auth_issuer: issuer.clone(),
            sentin8_bus_url: env::var("SENTIN8_BUS_URL").unwrap_or_else(|_| cfg.sentin8_bus_url()),
            sentin8_domain: cfg.domain().to_string(),
            sentin8_post_url: env::var("SENTIN8_POST_URL").unwrap_or_else(|_| cfg.sentin8_post_url()),
            notify_http: None,
            sentin8_auth_client: AuthClient::new(ClientOptions {
                base_url: issuer,
                ..Default::default()
            }),
        }
    }
}
