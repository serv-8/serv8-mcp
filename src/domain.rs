// SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
// SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
// SPDX-FileCopyrightText: Copyright Contributors to the Serv8:MCP
// SPDX-License-Identifier: Apache-2.0

//! Pure domain logic for the MCP adapter.
//!
//! The adapter holds no state and makes no authorization decision, so the logic
//! here is the protocol contract: the error mapping and the exposure and
//! credential-class rules, expressed so a test can prove them without a network.
//!
//! See `DESIGN.md` section 5 and section 8.

use serv8::mcp::contracts::{CredentialClass, Exposure, ProtocolError, ToolKind};

/// Whether a request may be considered at all.
pub fn exposure_admits(exposure: Exposure) -> bool {
    exposure.admits_requests()
}

/// Whether a credential class is accepted.
///
/// Only a machine workload token and a user personal access token are. A
/// password, an authorization-code token, and a delegated token acting for
/// another user are all refused before dispatch.
pub fn credential_accepted(class: CredentialClass) -> bool {
    class.is_accepted()
}

/// Map the owning service's status onto a protocol error.
pub fn map_status(status: u16) -> ProtocolError {
    ProtocolError::from_http_status(status)
}

/// Whether a tool is a write. A write tool is not a privilege escalation: the
/// owning service still applies the caller's autonomy gate.
pub fn is_write(kind: ToolKind) -> bool {
    matches!(kind, ToolKind::Write)
}

/// Whether a `Host` header is admissible.
///
/// The declared hostnames plus loopback. Anything else is refused, which closes
/// DNS rebinding: an attacker-controlled name that resolves to this host is still
/// a foreign `Host`.
pub fn host_admitted(host: &str, allowed: &[String]) -> bool {
    let bare = host.split(':').next().unwrap_or(host);
    if matches!(bare, "localhost" | "127.0.0.1" | "::1" | "[::1]") {
        return true;
    }
    allowed.iter().any(|a| a == bare)
}

/// Whether a browser request's `Origin` is admissible.
///
/// A foreign origin is refused, for the same reason as the host check: without
/// it a page the user visits can drive the server through their browser.
pub fn origin_admitted(origin: Option<&str>, allowed_hosts: &[String]) -> bool {
    let Some(origin) = origin else {
        // A non-browser client sends no Origin; that is normal for a machine
        // caller and is not a refusal.
        return true;
    };
    let Ok(url) = url_host(origin) else {
        return false;
    };
    host_admitted(&url, allowed_hosts)
}

/// Extract the host from an `Origin` value without a URL parser dependency.
fn url_host(origin: &str) -> Result<String, ()> {
    let rest = origin.split_once("://").map(|(_, r)| r).ok_or(())?;
    let authority = rest.split('/').next().ok_or(())?;
    let host = authority
        .rsplit_once('@')
        .map(|(_, h)| h)
        .unwrap_or(authority);
    Ok(host.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_disabled_listener_admits_nothing() {
        assert!(!exposure_admits(Exposure::Disabled));
        assert!(exposure_admits(Exposure::Enabled));
    }

    #[test]
    fn only_two_credential_classes_are_accepted() {
        assert!(credential_accepted(CredentialClass::WorkloadM2m));
        assert!(credential_accepted(CredentialClass::UserPersonalAccess));
        assert!(!credential_accepted(CredentialClass::AuthorizationCode));
        assert!(!credential_accepted(CredentialClass::Delegated));
    }

    #[test]
    fn status_maps_to_the_protocol_errors() {
        assert_eq!(map_status(400), ProtocolError::InvalidParams);
        assert_eq!(map_status(422), ProtocolError::InvalidParams);
        assert_eq!(map_status(403), ProtocolError::Forbidden);
        assert_eq!(map_status(404), ProtocolError::MethodNotFound);
        assert_eq!(map_status(500), ProtocolError::InternalError);
    }

    #[test]
    fn writes_are_identified() {
        assert!(is_write(ToolKind::Write));
        assert!(!is_write(ToolKind::Read));
    }

    #[test]
    fn only_declared_hosts_and_loopback_are_admitted() {
        let allowed = vec!["mcp.ops.sys.example".to_string()];
        assert!(host_admitted("mcp.ops.sys.example", &allowed));
        assert!(host_admitted("mcp.ops.sys.example:443", &allowed));
        assert!(host_admitted("localhost", &allowed));
        assert!(host_admitted("127.0.0.1:8443", &allowed));
        assert!(!host_admitted("evil.example", &allowed));
    }

    #[test]
    fn a_foreign_origin_is_refused() {
        let allowed = vec!["mcp.ops.sys.example".to_string()];
        assert!(origin_admitted(None, &allowed));
        assert!(origin_admitted(
            Some("https://mcp.ops.sys.example"),
            &allowed
        ));
        assert!(!origin_admitted(Some("https://evil.example"), &allowed));
        assert!(!origin_admitted(Some("not a url"), &allowed));
    }

    #[test]
    fn an_origin_with_a_port_is_read_by_host() {
        let allowed = vec!["mcp.ops.sys.example".to_string()];
        assert!(origin_admitted(
            Some("https://mcp.ops.sys.example:8443"),
            &allowed
        ));
    }
}
