// SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
// SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
// SPDX-FileCopyrightText: Copyright Contributors to the Serv8:MCP
// SPDX-License-Identifier: Apache-2.0

//! Service self-registration data for Serv8:MCP.
//!
//! The adapter has no role and no tables: it holds no credential of its own and
//! persists nothing. What it declares is the two scopes an operator surface needs
//! and the tool actions it exposes.
//!
//! See `registry.md` and `DESIGN.md` section 4.

use sentin8::registration::{
    AdminScope, M2mGrant, PgRole, PolicySetDecl, Registration, SqlMigration,
};

/// The pages Sentin8:Dash renders for this service.
///
/// Declared rather than discovered: Dash builds its sidebar from this list,
/// so a page that is not here is unreachable no matter what the renderer knows
/// about. The icons are Material Icons code points.
const ADMIN_PAGES: &[sentin8::registration::AdminUiPage] = &[sentin8::registration::AdminUiPage {
    route: "tools",
    label: "Tools",
    ui_endpoint: "/v1/admin/ui/tools",
    data_endpoint: "/v1/health",
    icon: "0xe8d4",
}];

const SQL_1_INIT: &str = include_str!("../sql/init.sql");

const ADMIN_SCOPES: &[AdminScope] = &[
    AdminScope::Tuple("serv8:mcp:admin", "serv8:mcp:tool:read"),
    AdminScope::Tuple("serv8:mcp:admin", "serv8:mcp:tool:call"),
];

const POLICIES: &[PolicySetDecl] = &[PolicySetDecl {
    policy_set_name: "serv8-mcp-authorization",
    description: "The tool plane. Listing is tenant-gated; calling a tool is an execution and needs the call scope.",
    policies: r#"
permit(
    principal,
    action == Action::"serv8:mcp:tool:read",
    resource
) when {
    principal.env_id != ""
    && (principal.scopes.contains("serv8:mcp:tool:read")
        || principal.scopes.contains("serv8:mcp:admin"))
};

permit(
    principal,
    action == Action::"serv8:mcp:tool:call",
    resource
) when {
    principal.scopes.contains("serv8:mcp:tool:call")
    || principal.scopes.contains("serv8:mcp:admin")
};
"#,
    schema: Some(
        r#"entity User { scopes: Set<String>, env_id: String };
entity Resource;
action "serv8:mcp:tool:call" appliesTo { principal: [User], resource: [Resource] };
action "serv8:mcp:tool:read" appliesTo { principal: [User], resource: [Resource] };"#,
    ),
    mode: "enforced",
    default_enabled: true,
}];

const M2M_GRANTS: &[M2mGrant] = &[
    // The adapter calls the owning services with the CALLER's bearer, so it
    // needs no produce grant of its own: it publishes no event. What it does
    // need is the identity its outbound calls present when a machine caller's
    // certificate is the credential.
    M2mGrant {
        workload: "serv8:mcp",
        scopes: &["sentin8:bus:consume"],
    },
    M2mGrant {
        workload: "mcp",
        scopes: &["sentin8:bus:consume"],
    },
    // The Shield hot-reload consumer the shell spawns on every boot does not
    // use the service's own client: it presents the `{service_type}-policy`
    // certificate at the Bus TLS handshake and consumes the `policy` stream
    // family with it (`sentin8_shield::runtime::policy_bus_client`). The
    // short form is the stat emitter's identity, declared alongside it for
    // the same reason every other service declares the pair. Without these
    // rows every consume is a 401 and the retry runs every two seconds for
    // the life of the process: the adapter then serves from its boot-loaded
    // policy sets and never hot-reloads (`DESIGN.md` section 5).
    M2mGrant {
        workload: "serv8:mcp-policy",
        scopes: &["sentin8:bus:consume", "sentin8:stat:measure"],
    },
    M2mGrant {
        workload: "mcp-policy",
        scopes: &["sentin8:bus:consume", "sentin8:stat:measure"],
    },
    M2mGrant {
        workload: "mcp-audit",
        scopes: &["sentin8:sys:audit:write"],
    },
    // The database-free HostContextResolver's resolve workload: on a
    // cache miss it calls Sys `GET /v1/resolve/hostname` with this
    // certificate identity (sentin8-tls context.rs `resolve_transport`).
    // Without it the resolve 401s and every tenant hostname answers 421
    // (Misdirected Request) - the app shows "Could not load".
    M2mGrant {
        workload: "serv8-mcp-tls",
        scopes: &["sentin8:sys:instances:read"],
    },
];

/// Print the registration JSON for the CLI.
///
/// # Errors
///
/// Propagates a serialization failure rather than emitting a partial document.
pub fn print(section: Option<String>) -> anyhow::Result<()> {
    let reg = Registration {
        service_type: "serv8:mcp",
        subdomain: "mcp",
        health_path: "/v1/health",
        exposure: "internal",
        admin_scopes: ADMIN_SCOPES,
        error_codes: &[],
        consent_providers: &[],
        consent_flows: &[],
        admin_ui: Some(sentin8::registration::AdminUi {
            label: "Serv8 MCP",
            icon: "0xe8d4",
            service_flag: "serv8_mcp",
            pages: ADMIN_PAGES,
        }),
        sql_migrations: vec![SqlMigration {
            version: 1,
            name: "init",
            sql: SQL_1_INIT,
        }],
        // The shell always builds a capped pool from the service identity
        // (`SERV8_MCP_DATABASE_URL` → `service_database_url("serv8:mcp")`), so
        // the adapter needs a role even though it owns no DOMAIN tables. It
        // holds only the substrate `outbox` and `audit_journal` (the shared
        // plumbing), which the migration grants.
        pg_roles: &[PgRole {
            scope: "serv8:mcp:read",
            role: "serv8_mcp_service",
            bypass_rls: false,
            database: "serv8",
            cross_schema_grants: &[],
        }],
        policies: POLICIES,
        relations: &[],
        event_triggers: &[],
        schedules: &[],
        audit_findings: None,
        service_actions: None,
        m2m_grants: Some(M2M_GRANTS),
        openapi_url: "/openapi.json",
        openapi: crate::openapi::dump,
    };
    sentin8::registration::print_registration(section, &reg, crate::openapi::dump)
}

#[cfg(test)]
mod tests {
    //! The grant set is a boot contract, not a convenience list: the shell
    //! spawns the hot-reload consumer, the outbox relay, and the audit pusher
    //! on every start, and each authenticates with its own certificate. An
    //! undeclared identity is a 401 on every call plus a retry every two
    //! seconds for the life of the process (`DESIGN.md` section 5), so the
    //! assertion here is what keeps that defect from returning quietly.

    use super::M2M_GRANTS;

    /// The identities the shell presents at a Bus or Sys TLS handshake.
    ///
    /// `serv8:mcp` and `mcp` are the service's own client in the colon and
    /// leaf forms (the outbox relay uses the colon form); the `-policy` pair
    /// is the Shield hot-reload consumer and the stat emitter; `mcp-audit` is
    /// the journal pusher; `serv8-mcp-tls` is the host resolver.
    const BOOT_IDENTITIES: &[&str] = &[
        "serv8:mcp",
        "mcp",
        "serv8:mcp-policy",
        "mcp-policy",
        "mcp-audit",
        "serv8-mcp-tls",
    ];

    #[test]
    fn every_boot_identity_is_declared() {
        let declared: Vec<&str> = M2M_GRANTS.iter().map(|g| g.workload).collect();
        for identity in BOOT_IDENTITIES {
            assert!(
                declared.contains(identity),
                "the shell presents '{identity}' on boot but no grant declares it; \
                 an undeclared workload 401s every consume forever"
            );
        }
    }

    #[test]
    fn the_policy_consumer_may_consume_and_measure() {
        // The hot-reload consumer reads the `policy` family (consume) and
        // reports decisions (measure). A grant missing either scope is a
        // silent degradation: the consumer connects and then 403s, or the
        // stat emitter drops frames.
        for workload in ["serv8:mcp-policy", "mcp-policy"] {
            let grant = M2M_GRANTS
                .iter()
                .find(|g| g.workload == workload)
                .unwrap_or_else(|| panic!("'{workload}' is not declared"));
            for scope in ["sentin8:bus:consume", "sentin8:stat:measure"] {
                assert!(
                    grant.scopes.contains(&scope),
                    "'{workload}' is declared without '{scope}'"
                );
            }
        }
    }

    #[test]
    fn no_workload_is_declared_twice() {
        // Two rows for one identity means the second silently replaces the
        // first at enrollment, so the effective scope set is whichever the
        // upsert wrote last.
        let mut seen = std::collections::HashSet::new();
        for grant in M2M_GRANTS {
            assert!(
                seen.insert(grant.workload),
                "workload '{}' is declared more than once",
                grant.workload
            );
        }
    }
}
