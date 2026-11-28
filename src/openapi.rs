// SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
// SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
// SPDX-FileCopyrightText: Copyright Contributors to the Serv8:MCP
// SPDX-License-Identifier: Apache-2.0

//! OpenAPI document for Serv8:MCP.

use utoipa::OpenApi;

/// The assembled OpenAPI document.
#[derive(OpenApi)]
#[openapi(
    info(
        title = "Serv8:MCP",
        description = "The stateless Model Context Protocol surface: a declared \
                       tool registry, JSON-Schema argument validation, \
                       caller-bearer passthrough, and the owning service as the \
                       authorization and audit authority.",
        license(name = "Apache-2.0")
    ),
    paths(
        crate::handlers::health,
        crate::admin::render_page,
        crate::handlers::list_tools,
        crate::handlers::mcp
    ),
    components(schemas(
        crate::handlers::ToolListing,
        crate::handlers::ToolSummary,
        crate::handlers::JsonRpcRequest,
        crate::handlers::JsonRpcResponse,
        crate::handlers::JsonRpcError,
    )),
    tags(
        (name = "health", description = "Liveness"),
        (name = "tools", description = "The MCP surface"),
    )
)]
pub struct MCPOpenApi;

/// Serialize the OpenAPI document for the registration dump.
pub fn dump() -> serde_json::Value {
    use utoipa::OpenApi as _;
    serde_json::to_value(MCPOpenApi::openapi()).unwrap_or(serde_json::Value::Null)
}
