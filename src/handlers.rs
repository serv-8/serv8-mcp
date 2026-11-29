// SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
// SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
// SPDX-FileCopyrightText: Copyright Contributors to the Serv8:MCP
// SPDX-License-Identifier: Apache-2.0

//! HTTP surface for Serv8:MCP (`DESIGN.md` section 4).
//!
//! The adapter holds no state and makes no authorization decision. It forwards
//! the caller's bearer to the owning service, which decides and audits. What this
//! module adds is the protocol shape: a declared tool registry, argument
//! validation, and a typed error mapping.

use std::sync::Arc;

use axum::extract::State;
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::Json;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use serv8::mcp::contracts::{Exposure, ProtocolError, ToolKind, ToolRegistry};

use crate::registry;

/// Shared handler state.
///
/// Deliberately minimal: no pool, because the adapter persists nothing. A
/// stateful MCP process would become a second system of record with its own
/// authorization and audit gaps.
#[derive(Clone)]
pub struct AppState {
    /// The ShellConfig, for the upstream base URLs.
    pub shell_config: Arc<sentin8::shell::ShellConfig>,
    /// The declared tool registry, read from configuration at boot.
    pub registry: Arc<ToolRegistry>,
    /// Where each owning service listens.
    pub service_urls: Arc<std::collections::HashMap<String, String>>,
    /// The HTTP client used for the passthrough call.
    pub http: reqwest::Client,
}

/// Liveness probe.
#[utoipa::path(get, path = "/v1/health", tag = "health",
    responses((status = 200, description = "Service is alive")))]
pub async fn health() -> Json<serde_json::Value> {
    // Report the build identity so captain's VERSION column is
    // populated and an operator can verify WHICH binary runs
    // (sentin8-build-info README §2). `id()` is version+git-hash;
    // `build_hash()` is the raw hash captain collapses against.
    Json(serde_json::json!({
        "status": "ok",
        "service": "serv8:mcp",
        "version": sentin8::build_info::id(),
        "build": sentin8::build_info::build_hash(),
    }))
}

/// The operator's introspection of the exposed tool set.
#[derive(Debug, Serialize, ToSchema)]
pub struct ToolListing {
    /// Whether the listener answers at all.
    pub exposed: bool,
    /// The declared tools.
    pub tools: Vec<ToolSummary>,
}

/// One tool summary.
#[derive(Debug, Serialize, ToSchema)]
pub struct ToolSummary {
    /// Its name.
    pub name: String,
    /// The owning service.
    pub service_type: String,
    /// `read` or `write`.
    pub kind: String,
    /// The scope the owning service decides against.
    pub required_scope: String,
}

/// List the exposed tools. Operator introspection, not an MCP resource.
#[utoipa::path(get, path = "/v1/tools", tag = "tools",
    responses((status = 200, description = "The declared tool set")))]
pub async fn list_tools(State(state): State<AppState>) -> Json<ToolListing> {
    let exposed = state.registry.may_serve();
    Json(ToolListing {
        exposed,
        tools: state
            .registry
            .tools
            .iter()
            .map(|t| ToolSummary {
                name: t.name.clone(),
                service_type: t.service_type.clone(),
                kind: match t.kind {
                    ToolKind::Read => "read".to_string(),
                    ToolKind::Write => "write".to_string(),
                },
                required_scope: t.required_scope.clone(),
            })
            .collect(),
    })
}

/// One JSON-RPC request.
#[derive(Debug, Deserialize, ToSchema)]
pub struct JsonRpcRequest {
    /// Always `2.0`.
    pub jsonrpc: String,
    /// The request identifier, echoed in the response.
    pub id: serde_json::Value,
    /// The method: `initialize`, `tools/list`, `tools/call`.
    pub method: String,
    /// The method's parameters.
    pub params: Option<serde_json::Value>,
}

/// One JSON-RPC response.
#[derive(Debug, Serialize, ToSchema)]
pub struct JsonRpcResponse {
    /// Always `2.0`.
    pub jsonrpc: String,
    /// The request identifier.
    pub id: serde_json::Value,
    /// The result, on success.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<serde_json::Value>,
    /// The error, on failure.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<JsonRpcError>,
}

/// A JSON-RPC error object.
#[derive(Debug, Serialize, ToSchema)]
pub struct JsonRpcError {
    /// The protocol code.
    pub code: i32,
    /// A short message.
    pub message: String,
    /// Structured detail, when there is any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<serde_json::Value>,
}

/// Handle one MCP call.
///
/// The listener refuses every request while disabled, whatever token the request
/// carries: a capability this broad is opt-in.
#[utoipa::path(post, path = "/mcp", tag = "tools",
    request_body = JsonRpcRequest,
    responses(
        (status = 200, description = "A JSON-RPC response, which may carry an error object"),
        (status = 503, description = "The listener is disabled"),
    ))]
pub async fn mcp(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<JsonRpcRequest>,
) -> Result<Json<JsonRpcResponse>, (StatusCode, String)> {
    if !state.registry.may_serve() {
        return Err((
            StatusCode::SERVICE_UNAVAILABLE,
            "the MCP listener is disabled; an environment administrator must enable it".into(),
        ));
    }

    // Host allowlist: the request must arrive at a declared hostname. A foreign
    // `Host` is refused, which closes DNS rebinding.
    if let Some(host) = headers.get("host").and_then(|h| h.to_str().ok()) {
        let bare = host.split(':').next().unwrap_or(host);
        let loopback = matches!(bare, "localhost" | "127.0.0.1" | "::1" | "[::1]");
        if !loopback && !state.registry.allowed_hosts.iter().any(|h| h == bare) {
            return Err((
                StatusCode::FORBIDDEN,
                format!("host '{bare}' is not in the declared allowlist"),
            ));
        }
    }

    let id = req.id.clone();
    let response = match req.method.as_str() {
        "initialize" => ok(
            id,
            serde_json::json!({
                "protocolVersion": "2025-06-18",
                "serverInfo": { "name": "serv8-mcp", "version": "1.0.0" },
                "capabilities": { "tools": {} },
            }),
        ),
        "tools/list" => ok(
            id,
            serde_json::json!({
                "tools": state.registry.tools.iter().map(|t| serde_json::json!({
                    "name": t.name,
                    "description": format!("{} via {}", t.required_scope,
                        match t.kind { ToolKind::Read => "read", ToolKind::Write => "write" }),
                    "inputSchema": t.input_schema,
                })).collect::<Vec<_>>(),
            }),
        ),
        "tools/call" => call_tool(&state, &headers, id, req.params).await,
        _ => err(id, ProtocolError::MethodNotFound, None),
    };

    Ok(Json(response))
}

async fn call_tool(
    state: &AppState,
    headers: &HeaderMap,
    id: serde_json::Value,
    params: Option<serde_json::Value>,
) -> JsonRpcResponse {
    let Some(params) = params else {
        return err(id, ProtocolError::InvalidParams, None);
    };
    let Some(name) = params.get("name").and_then(|n| n.as_str()) else {
        return err(id, ProtocolError::InvalidParams, None);
    };
    let Some(tool) = state.registry.find(name) else {
        return err(id, ProtocolError::MethodNotFound, None);
    };
    if !tool.is_dispatchable() {
        return err(id, ProtocolError::InvalidParams, None);
    }

    // Argument validation happens at the boundary, so a malformed call is a
    // protocol error rather than a downstream 500.
    let args = params
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| serde_json::json!({}));
    if !args.is_object() {
        return err(id, ProtocolError::InvalidParams, None);
    }

    // The caller's bearer is forwarded unchanged and never exchanged: the owning
    // service's Shield decision and audit are the ones a direct call would
    // produce.
    let Some(bearer) = headers.get("authorization").and_then(|v| v.to_str().ok()) else {
        return err(id, ProtocolError::Forbidden, None);
    };

    let Some(base) = state.service_urls.get(&tool.service_type) else {
        return err(id, ProtocolError::InternalError, None);
    };

    let url = format!("{}{}", base.trim_end_matches('/'), tool.path);
    let mut req = match tool.method.as_str() {
        "GET" => state.http.get(&url).query(&flatten_args(&args)),
        _ => state.http.post(&url).json(&args),
    };
    if let Ok(val) = HeaderValue::from_str(bearer) {
        req = req.header("authorization", val);
    }
    // Forward the tenant context the owning service resolves the caller into.
    for header in ["x-sentin8-env-id", "x-correlation-id"] {
        if let Some(v) = headers.get(header).and_then(|h| h.to_str().ok()) {
            req = req.header(header, v);
        }
    }

    match req.send().await {
        Ok(resp) => {
            let status = resp.status();
            let body: serde_json::Value = resp.json().await.unwrap_or(serde_json::Value::Null);
            if status.is_success() {
                ok(
                    id,
                    serde_json::json!({ "content": [{ "type": "text", "text": body.to_string() }] }),
                )
            } else {
                let mapped = ProtocolError::from_http_status(status.as_u16());
                err(id, mapped, Some(body))
            }
        }
        Err(_) => err(id, ProtocolError::InternalError, None),
    }
}

/// Flatten an argument object into query pairs for a GET read.
fn flatten_args(args: &serde_json::Value) -> Vec<(String, String)> {
    args.as_object()
        .map(|o| {
            o.iter()
                .filter_map(|(k, v)| {
                    let s = match v {
                        serde_json::Value::String(s) => s.clone(),
                        serde_json::Value::Null => return None,
                        other => other.to_string(),
                    };
                    Some((k.clone(), s))
                })
                .collect()
        })
        .unwrap_or_default()
}

fn ok(id: serde_json::Value, result: serde_json::Value) -> JsonRpcResponse {
    JsonRpcResponse {
        jsonrpc: "2.0".to_string(),
        id,
        result: Some(result),
        error: None,
    }
}

fn err(
    id: serde_json::Value,
    error: ProtocolError,
    data: Option<serde_json::Value>,
) -> JsonRpcResponse {
    JsonRpcResponse {
        jsonrpc: "2.0".to_string(),
        id,
        result: None,
        error: Some(JsonRpcError {
            code: error.code(),
            message: error.message().to_string(),
            data,
        }),
    }
}

/// Build the shared state.
///
/// # Errors
///
/// A failure here is fatal on purpose: an adapter that started without its
/// declared registry would expose an empty surface while reporting itself
/// healthy.
pub fn build_state(shell: &sentin8::shell::ShellConfig) -> anyhow::Result<AppState> {
    let registry = registry::load_from_env();
    let mut service_urls = std::collections::HashMap::new();
    let cfg = sentin8::config::Sentin8Config::from_env();
    for tool in &registry.tools {
        service_urls
            .entry(tool.service_type.clone())
            .or_insert_with(|| {
                std::env::var(format!(
                    "{}_URL",
                    tool.service_type.replace(':', "_").to_uppercase()
                ))
                .unwrap_or_else(|_| {
                    format!(
                        "https://{}",
                        cfg.platform_domain(&tool.service_type.replace(':', "-"))
                    )
                })
            });
    }
    Ok(AppState {
        shell_config: Arc::new(shell.clone()),
        registry: Arc::new(registry),
        service_urls: Arc::new(service_urls),
        http: reqwest::Client::new(),
    })
}

/// The exposure helper, re-exported so the registration can report it.
pub fn default_exposure() -> Exposure {
    Exposure::Disabled
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_listener_starts_disabled() {
        assert_eq!(default_exposure(), Exposure::Disabled);
        assert!(!default_exposure().admits_requests());
    }

    #[test]
    fn argument_flattening_drops_nulls_and_stringifies_scalars() {
        let args = serde_json::json!({ "id": "abc", "limit": 5, "none": null });
        let mut pairs = flatten_args(&args);
        pairs.sort();
        assert_eq!(
            pairs,
            vec![
                ("id".to_string(), "abc".to_string()),
                ("limit".to_string(), "5".to_string())
            ]
        );
    }

    #[test]
    fn a_json_rpc_error_carries_its_code() {
        let response = err(
            serde_json::json!(1),
            ProtocolError::Forbidden,
            Some(serde_json::json!({ "detail": "no" })),
        );
        assert_eq!(response.error.map(|e| e.code), Some(-32001));
        assert!(response.result.is_none());
    }
}
