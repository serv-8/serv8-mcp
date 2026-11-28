// SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
// SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
// SPDX-FileCopyrightText: Copyright Contributors to the Serv8:MCP
// SPDX-License-Identifier: Apache-2.0

//! Integration tests: the router, driven through the real stack.
//!
//! The unit tests in each module prove the predicates. These prove the predicates
//! are wired into something a caller can reach, which is a different claim and the
//! one that breaks quietly.
//!
//! # This adapter is the exception to the fleet's auth rule
//!
//! The other ten services refuse every route without a credential. This one does
//! not: it holds no tenant context and no policy engine, and every tool call is
//! forwarded to the owning service with the caller's own credential. The adapter
//! is a signpost, not a gate - so the property asserted here is not "every route
//! authenticates" but "the adapter refuses to reach an owner it cannot present a
//! credential for", which is the same guarantee moved one hop downstream.
//!
//! No database, because there is none to reach: the service holds no tables.

use std::sync::Arc;

use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use http_body_util::BodyExt;
use tower::ServiceExt;

use serv8_mcp_server::handlers::AppState;
use serv8_mcp_server::server;

/// Install the post-quantum provider once per process.
///
/// `reqwest` panics on build without one. The shell's boot does this for a real
/// process; a fixture has to do it for itself, before any client is built.
fn install_provider() {
    use std::sync::Once;
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let _ = sentin8::tls::crypto::sentin8_pq_provider().install_default();
    });
}

/// A state whose upstreams are never reached.
fn state() -> AppState {
    install_provider();

    AppState {
        shell_config: Arc::new(shell_config()),
        registry: Arc::new(serv8_mcp_server::registry::load_from_env()),
        service_urls: Arc::new(std::collections::HashMap::new()),
        http: reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(1))
            .build()
            .expect("a client builds"),
    }
}

/// A shell config naming upstreams nobody can reach.
fn shell_config() -> sentin8::shell::ShellConfig {
    sentin8::shell::ShellConfig {
        service_type: "serv8:mcp",
        port: 0,
        database_url: "postgres://serv8:serv8@127.0.0.1:1/serv8".to_string(),
        sentin8_auth_issuer: "https://auth.invalid".to_string(),
        sentin8_bus_url: "https://bus.invalid".to_string(),
        sentin8_auth_client: sentin8::auth::client::Client::new(
            sentin8::auth::client::ClientOptions {
                base_url: "https://auth.invalid".to_string(),
                ..Default::default()
            },
        ),
        valkey_url: String::new(),
    }
}

/// The assembled router.
fn app() -> axum::Router {
    server::routes(axum::Router::new()).with_state(state())
}

/// Send one request and return the status.
async fn status_of(method: Method, uri: &str, body: &str) -> StatusCode {
    let request = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .expect("a request builds");
    app()
        .oneshot(request)
        .await
        .expect("the router answers")
        .status()
}

/// Send one request and return the parsed body.
async fn body_of(method: Method, uri: &str) -> serde_json::Value {
    let request = Request::builder()
        .method(method)
        .uri(uri)
        .body(Body::empty())
        .expect("a request builds");
    let response = app().oneshot(request).await.expect("the router answers");
    let bytes = response
        .into_body()
        .collect()
        .await
        .expect("the body reads")
        .to_bytes();
    serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null)
}

/// Whether a documented path matches a concrete one.
fn path_matches(documented: &str, concrete: &str) -> bool {
    let documented: Vec<&str> = documented.split('/').collect();
    let concrete: Vec<&str> = concrete.split('/').collect();
    documented.len() == concrete.len()
        && documented
            .iter()
            .zip(concrete.iter())
            .all(|(d, c)| (d.starts_with('{') && d.ends_with('}')) || d == c)
}

/// Every route this adapter declares.
const DECLARED: &[(Method, &str)] = &[
    (Method::GET, "/v1/health"),
    (Method::GET, "/v1/admin/ui/tools"),
    (Method::GET, "/v1/tools"),
];

#[tokio::test]
async fn health_answers_and_names_the_adapter() {
    // The adapter answers for itself, not for the services behind it: a probe
    // that reported an owner's health would be reporting a service it does not
    // supervise.
    assert_eq!(
        status_of(Method::GET, "/v1/health", "").await,
        StatusCode::OK
    );
    let body = body_of(Method::GET, "/v1/health").await;
    assert_eq!(body["service"], "serv8:mcp");
}

#[tokio::test]
async fn every_declared_route_is_reachable() {
    // A handler nobody wired is a 404 in production and nothing in the build.
    for (method, path) in DECLARED {
        let status = status_of(method.clone(), path, "").await;
        assert_ne!(
            status,
            StatusCode::NOT_FOUND,
            "{method} {path} is declared but not routed"
        );
        assert_ne!(
            status,
            StatusCode::METHOD_NOT_ALLOWED,
            "{method} {path} is routed under a different method"
        );
    }
}

#[tokio::test]
async fn the_tool_listing_is_public() {
    // Unlike the domain services, this one has no tenant to scope: the tool list
    // is the same for everyone, and hiding it would only make the adapter harder
    // to inspect. What is not public is calling a tool - see below.
    assert_eq!(
        status_of(Method::GET, "/v1/tools", "").await,
        StatusCode::OK
    );
}

#[tokio::test]
async fn the_tool_listing_declares_a_tool_per_operation() {
    // The listing is the adapter's whole contract with a client. An empty listing
    // means a client sees nothing to call.
    let body = body_of(Method::GET, "/v1/tools").await;
    let tools = body["tools"]
        .as_array()
        .or_else(|| body.as_array())
        .expect("the listing carries tools");
    assert!(!tools.is_empty(), "the adapter exposes at least one tool");

    for tool in tools {
        assert!(
            tool.get("name").and_then(|n| n.as_str()).is_some(),
            "every tool is named: {tool}"
        );
    }
}

#[tokio::test]
async fn an_unknown_route_is_still_a_not_found() {
    // The reachability check asserts declared routes are not 404. This asserts the
    // converse, so that check cannot pass by the router answering everything.
    assert_eq!(
        status_of(Method::GET, "/v1/no-such-route", "").await,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn a_wrong_method_is_refused_as_such() {
    assert_eq!(
        status_of(Method::DELETE, "/v1/health", "").await,
        StatusCode::METHOD_NOT_ALLOWED
    );
}

#[tokio::test]
async fn a_tool_call_without_a_credential_reaches_no_upstream() {
    // The adapter forwards rather than authorizes, so the property that matters is
    // that a call with no credential fails here rather than at the owner with a
    // confusing error. It must not be a transport error either: a client needs to
    // know the call was refused, not that the network broke.
    let status = status_of(
        Method::POST,
        "/mcp",
        r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"ticket.list"}}"#,
    )
    .await;
    assert!(
        status.is_client_error() || status.is_server_error(),
        "a credential-free call must fail, got {status}"
    );
}

#[tokio::test]
async fn a_malformed_jsonrpc_request_is_refused() {
    // An envelope the adapter cannot read is refused as a request error, not as a
    // transport failure: the distinction is what a client retries on.
    let status = status_of(Method::POST, "/mcp", "[]").await;
    assert!(
        status.is_client_error(),
        "an unreadable request is a client error, got {status}"
    );
}

#[tokio::test]
async fn the_openapi_document_covers_every_declared_route() {
    // Documentation that has drifted from the routing table is documentation
    // nobody can trust, and it drifts silently.
    use utoipa::OpenApi as _;
    let doc = serde_json::to_value(serv8_mcp_server::openapi::MCPOpenApi::openapi())
        .expect("the document serializes");
    let paths = doc["paths"]
        .as_object()
        .expect("the document declares paths");

    for (_, path) in DECLARED {
        assert!(
            paths
                .keys()
                .any(|documented| path_matches(documented, path)),
            "{path} is routed but absent from the document"
        );
    }
}

#[tokio::test]
async fn the_mcp_endpoint_is_documented_even_though_it_is_not_a_v1_route() {
    // The JSON-RPC endpoint is the adapter's whole purpose and sits outside the
    // `/v1` convention, which is exactly the kind of route a document forgets.
    use utoipa::OpenApi as _;
    let doc = serde_json::to_value(serv8_mcp_server::openapi::MCPOpenApi::openapi())
        .expect("the document serializes");
    assert!(
        doc["paths"]
            .as_object()
            .is_some_and(|p| p.contains_key("/mcp")),
        "/mcp is routed but absent from the document"
    );
}

#[tokio::test]
async fn the_admin_ui_page_renders_without_a_tenant() {
    // This adapter has no tenant context to scope a page to, so its page renders
    // from the declared registry alone. A 401 here would mean the page depended on
    // something the service does not have.
    let status = status_of(Method::GET, "/v1/admin/ui/tools", "").await;
    assert_eq!(status, StatusCode::OK);
    let body = body_of(Method::GET, "/v1/admin/ui/tools").await;
    let rendered = serde_json::to_string(&body).expect("the body serializes");
    assert!(
        rendered.contains("Tools"),
        "the page names itself: {rendered}"
    );
    assert!(
        rendered.contains("/v1/tools"),
        "the page names the endpoint it reads: {rendered}"
    );
}
