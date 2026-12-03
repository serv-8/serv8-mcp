# Serv8:MCP - Model Context Protocol Service

**Website: [serv.sentin8.dev](https://serv.sentin8.dev/)** - the product pages, the design of record per service, and the security model.

## Summary

Serv8:MCP exposes the vertical's system of record to external agent runtimes over
the Model Context Protocol. It is a stateless adapter: every tool maps to an
existing public endpoint on an owning service, called with the caller's own
identity, so authorization and audit are identical to a direct API call.

## Motivation

External agent runtimes need structured access to service management data. The
tempting shortcut is a privileged integration credential, which immediately
becomes an unauditable god-mode path. An adapter that forwards the caller's
identity instead keeps one authorization model and one audit trail, and makes
"an external agent is governed exactly like a human" true by construction rather
than by review.

## Architecture & High-Level Design

```mermaid
graph TD
    C["MCP client"] -->|"JSON-RPC tools/call"| M["Serv8:MCP<br/>(stateless)"]
    M -->|"validate args"| V["JSON Schema"]
    M -->|"caller bearer"| OW["owning service"]
    OW -->|"Shield decision"| SH["authorization"]
    OW -->|"audit"| SYS["Sentin8:Sys"]
    OW -->|"result"| M
    M -->|"result"| C
```

## Key Traits and Data Structures

- Declared tool registry: tool name, owning service, method, path, required scope,
  read or write.
- Argument schema per tool.
- No domain tables, no cache, no authorization state; the schema carries only the
  `outbox` and `audit_journal` substrate tables the shell's relay and audit pusher
  drain.
- A declared workload row for every boot-time identity the shell spawns.

## Rationale, Trade-offs, and Alternatives

**Why stateless.** A stateful MCP server would become a second system of record
with its own authorization decisions and its own audit gaps. Keeping it stateless
removes that entire class of defect.

**Why the adapter does not decide authorization.** Any local allow/deny cache is a
stale-permission bug waiting to happen. The owning service's Shield evaluation is
the decision; the adapter only fails fast on a missing scope.

**Why write tools exist at all.** An external runtime that can only read is a
reporting integration. Reads and writes both go through the same domain gate, so a
write tool is not a privilege escalation - the caller's autonomy level still
applies.

## Internal Implementation & Invariants

- No domain state and no domain tables.
- Authorization is decided by the owning service.
- The audit of record is written by the owning service.
- A write tool cannot bypass the caller's autonomy gate.
- The caller's bearer is forwarded, never broadened.
- Every tool is declared in configuration.
- Every tool has a JSON Schema and validates before dispatch.
- Every boot-time identity is declared: an undeclared workload is a permanent 401
  on its background task, not a degraded one.

## Development

```bash
make build
make enroll
```

## Unresolved Questions / Future Designs

- Whether write tools should be restricted by configuration to `execute_gated` and
  above.
- Which records deserve first-class MCP resources.
- Multi-environment addressing in one session.
