// SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
// SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
// SPDX-FileCopyrightText: Copyright Contributors to the Serv8:MCP
// SPDX-License-Identifier: Apache-2.0

//! The declared tool registry.
//!
//! The registry is a compile-time table, never discovered at runtime, so the
//! exposed surface cannot drift silently. Adding a tool is a code change with a
//! review, which is the point: this surface is reachable from outside the
//! organisation.
//!
//! See `DESIGN.md` section 2 ("Tool registry").

use serv8::mcp::contracts::{Exposure, ToolDeclaration, ToolKind, ToolRegistry};

/// Every exposed tool. Each maps to one existing public endpoint on an owning
/// service, so the Shield decision and the audit entry are the ones a direct call
/// would produce.
pub fn declared_tools() -> Vec<ToolDeclaration> {
    vec![
        read(
            "serv8_list_services",
            "serv8:catalog",
            "/v1/items",
            "serv8:catalog:item:read",
            serde_json::json!({
                "type": "object",
                "properties": { "state": { "type": "string" } },
            }),
        ),
        read(
            "serv8_get_sla",
            "serv8:catalog",
            "/v1/service-levels/{id}/targets",
            "serv8:catalog:sla:read",
            serde_json::json!({
                "type": "object",
                "properties": { "id": { "type": "string" } },
                "required": ["id"],
            }),
        ),
        read(
            "serv8_list_incidents",
            "serv8:ticket",
            "/v1/incidents",
            "serv8:ticket:incident:read",
            serde_json::json!({
                "type": "object",
                "properties": { "state": { "type": "string" }, "limit": { "type": "integer" } },
            }),
        ),
        read(
            "serv8_get_incident",
            "serv8:ticket",
            "/v1/incidents/{id}",
            "serv8:ticket:incident:read",
            serde_json::json!({
                "type": "object",
                "properties": { "id": { "type": "string" } },
                "required": ["id"],
            }),
        ),
        read(
            "serv8_list_problems",
            "serv8:problem",
            "/v1/problems",
            "serv8:problem:problem:read",
            serde_json::json!({
                "type": "object",
                "properties": {},
            }),
        ),
        read(
            "serv8_lookup_known_error",
            "serv8:problem",
            "/v1/known-errors/lookup",
            "serv8:problem:kedb:lookup",
            serde_json::json!({
                "type": "object",
                "properties": {
                    "min_similarity": { "type": "number" },
                    "item_id": { "type": "string" },
                },
            }),
        ),
        read(
            "serv8_list_cis",
            "serv8:cmdb",
            "/v1/cis",
            "serv8:cmdb:ci:read",
            serde_json::json!({
                "type": "object",
                "properties": { "class": { "type": "string" } },
            }),
        ),
        read(
            "serv8_traverse_dependencies",
            "serv8:cmdb",
            "/v1/traverse",
            "serv8:cmdb:internal:traverse",
            serde_json::json!({
                "type": "object",
                "properties": {
                    "ci_ids": { "type": "array" },
                    "direction": { "type": "string" },
                    "depth": { "type": "integer" },
                },
            }),
        ),
        read(
            "serv8_list_changes",
            "serv8:change",
            "/v1/changes",
            "serv8:change:change:read",
            serde_json::json!({
                "type": "object",
                "properties": {},
            }),
        ),
        read(
            "serv8_get_sla_risk",
            "serv8:ops",
            "/v1/breach-risk",
            "serv8:ops:sla:read",
            serde_json::json!({
                "type": "object",
                "properties": {},
            }),
        ),
        write(
            "serv8_create_incident",
            "serv8:ticket",
            "/v1/incidents",
            "serv8:ticket:incident:create",
            serde_json::json!({
                "type": "object",
                "properties": {
                    "title": { "type": "string" },
                    "body": { "type": "string" },
                    "requester_sub": { "type": "string" },
                },
                "required": ["title", "body"],
            }),
        ),
        write(
            "serv8_add_incident_note",
            "serv8:ticket",
            "/v1/incidents/{id}/messages",
            "serv8:ticket:message:create",
            serde_json::json!({
                "type": "object",
                "properties": {
                    "id": { "type": "string" },
                    "body": { "type": "string" },
                    "internal": { "type": "boolean" },
                },
                "required": ["id", "body"],
            }),
        ),
    ]
}

fn read(
    name: &str,
    service: &str,
    path: &str,
    scope: &str,
    schema: serde_json::Value,
) -> ToolDeclaration {
    ToolDeclaration {
        name: name.to_string(),
        service_type: service.to_string(),
        method: "GET".to_string(),
        path: path.to_string(),
        required_scope: scope.to_string(),
        kind: ToolKind::Read,
        input_schema: schema,
    }
}

fn write(
    name: &str,
    service: &str,
    path: &str,
    scope: &str,
    schema: serde_json::Value,
) -> ToolDeclaration {
    ToolDeclaration {
        name: name.to_string(),
        service_type: service.to_string(),
        method: "POST".to_string(),
        path: path.to_string(),
        required_scope: scope.to_string(),
        kind: ToolKind::Write,
        input_schema: schema,
    }
}

/// Load the registry from configuration.
///
/// The exposure comes from `SERV8_MCP_ENABLED`: off unless an environment
/// administrator turns it on. The host allowlist comes from
/// `SERV8_MCP_ALLOWED_HOSTS` as a comma-separated list.
pub fn load_from_env() -> ToolRegistry {
    let enabled = std::env::var("SERV8_MCP_ENABLED")
        .map(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes"))
        .unwrap_or(false);

    let allowed_hosts = std::env::var("SERV8_MCP_ALLOWED_HOSTS")
        .map(|v| {
            v.split(',')
                .map(|h| h.trim().to_string())
                .filter(|h| !h.is_empty())
                .collect()
        })
        .unwrap_or_default();

    ToolRegistry {
        exposure: if enabled {
            Exposure::Enabled
        } else {
            Exposure::Disabled
        },
        allowed_hosts,
        tools: declared_tools(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_declared_tool_is_dispatchable() {
        for tool in declared_tools() {
            assert!(tool.is_dispatchable(), "{} is not dispatchable", tool.name);
        }
    }

    #[test]
    fn every_tool_names_an_owning_service_and_a_scope() {
        for tool in declared_tools() {
            assert!(!tool.service_type.is_empty());
            assert!(tool.required_scope.starts_with("serv8:"), "{}", tool.name);
            assert!(tool.path.starts_with('/'));
        }
    }

    #[test]
    fn tool_names_are_unique() {
        let tools = declared_tools();
        let mut names: Vec<&str> = tools.iter().map(|t| t.name.as_str()).collect();
        names.sort_unstable();
        let before = names.len();
        names.dedup();
        assert_eq!(names.len(), before, "a tool name is declared twice");
    }

    #[test]
    fn write_tools_are_a_minority_of_the_surface() {
        let tools = declared_tools();
        let reads = tools.iter().filter(|t| !t.is_write()).count();
        let writes = tools.iter().filter(|t| t.is_write()).count();
        // The read surface is what an external runtime needs to reason; writes
        // stay few and each is gated by the owning service.
        assert!(reads > writes, "reads {reads} writes {writes}");
    }

    #[test]
    fn the_registry_is_disabled_without_the_enable_flag() {
        // No assertion on the environment, which the test process shares: the
        // invariant is that absence of an explicit enable is a refusal.
        let enabled = std::env::var("SERV8_MCP_ENABLED")
            .map(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes"))
            .unwrap_or(false);
        if !enabled {
            assert!(!load_from_env().may_serve());
        }
    }
}
