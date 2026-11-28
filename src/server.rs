// SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
// SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
// SPDX-FileCopyrightText: Copyright Contributors to the Serv8:MCP
// SPDX-License-Identifier: Apache-2.0

//! Axum state construction and the router for the stateless adapter.
//!
//! There is no pool here on purpose: the adapter persists nothing. What it needs
//! is the declared registry and the upstream base URLs, both resolved at boot.
//!
//! See `DESIGN.md` section 3 and section 7.

use axum::routing::{get, post};

use crate::handlers::{self, AppState};

/// Build the service state.
///
/// # Errors
///
/// A failure here is fatal on purpose: an adapter that started without its
/// declared registry would expose an empty surface while reporting itself
/// healthy.
pub async fn build_state(core: sentin8::shell::ServiceCore) -> anyhow::Result<AppState> {
    handlers::build_state(&core.config)
}

/// Add this service's routes onto the shell-provided router.
pub fn routes(router: axum::Router<AppState>) -> axum::Router<AppState> {
    router
        .route("/v1/health", get(handlers::health))
        .route("/v1/admin/ui/{page}", get(crate::admin::render_page))
        .route("/v1/tools", get(handlers::list_tools))
        .route("/mcp", post(handlers::mcp))
}
