# Serv8:MCP - Business Requirements & Functionality

> Audience: product owners and business analysts. For architecture read
> `README.md`; for wire-level detail read `DESIGN.md`.

## 1. Business Purpose

Serv8:MCP lets external AI systems work with the service management system without
creating a privileged back door.

- Any agent runtime can read services, incidents, problems, known errors,
  configuration items, changes and SLA risk through a standard protocol.
- Access is governed by the same policy that governs a human.
- Every access appears in the same audit trail.
- A write performed through MCP is subject to the same autonomy gate.

## 2. Business Scope (What the Service Provides)

| Capability | What the business gets |
|---|---|
| Tool catalogue | A declared set of read and write tools over the vertical's data |
| Resource access | Structured reads of services, incidents, problems, CIs, changes, SLA risk |
| Identity passthrough | The caller's own identity, never a shared integration credential |
| Declared workload identities | Every background credential the process presents is declared at enrollment, so hot-reload and telemetry fail loudly at enrollment rather than silently in the log |
| Gate propagation | A write that needs approval returns a structured pending result |
| Introspection | A REST listing of the exposed tool set for operators |

### What the service does NOT own (business boundary)

| Concern | Owner |
|---|---|
| The data and its rules | The owning serv8 services |
| The authorization decision | Shield (platform policy engine) |
| The audit of record | Sentin8:Sys |
| The autonomy gate | Serv8:Agent |

## 3. Business Capabilities

| Capability | Business rule |
|---|---|
| List tools | Only declared tools are exposed; there is no dynamic discovery |
| Call a read tool | Runs under the caller's identity through the owning service |
| Call a write tool | Subject to the caller's autonomy gate; a park returns a pending result |
| Validate arguments | Malformed input fails at the boundary, not downstream |
| Deny | A refusal from the owning service is surfaced as a protocol error |
| Introspect | An operator can list the exposed surface |

## 4. Business Events (Outbound)

None. The adapter emits no domain events; the owning service emits them as it
would for any caller.

## 5. Business Rules & Invariants

1. The adapter holds no domain state.
2. Authorization is the owning service's decision.
3. The audit of record is the owning service's.
4. A write tool cannot bypass the caller's autonomy gate.
5. The caller's identity is forwarded, never broadened.
6. Only declared tools exist.
7. Every tool validates its arguments before dispatch.

## 6. Target-User Roles & Use Cases

| Role | Use case |
|---|---|
| External agent runtime | Read service and incident data to answer a user question |
| External agent runtime | Raise an incident, which parks for approval if the binding requires it |
| Platform operator | Inspect the exposed tool surface |

## 7. KPIs / Success Criteria

| KPI | Target |
|---|---|
| MCP-originated access with an audit entry | 100 percent |
| MCP write bypassing the autonomy gate | Zero |
| Tools exposed without a documented owner endpoint | Zero |
| Malformed calls reaching a downstream service | Zero |

## 8. Dependencies & Reliance on Other Services

| Dependency | Reliance | Degradation |
|---|---|---|
| Owning services | Every tool's data and decision | The tool returns a protocol error; no fabricated result |
| Sentin8:Auth | Token verification | No MCP traffic can be authorized |
| Shield | Authorization decision | Fail closed |
| Sentin8:Sys | Audit ingest | Buffered by the owning service, not lost |

## 9. Acceptance Criteria

1. An external MCP client can list the exposed tools.
2. A read tool returns data identical to the equivalent API call.
3. A write tool that requires approval returns a pending result with an approval
   reference.
4. A denied call returns a clear protocol error.
5. The adapter can restart mid-session without losing data.
6. Every call appears in the audit trail of the owning service.

## 10. Open Business Questions

- Whether write tools should be configurable per environment.
- Which records deserve resources in addition to tools.
- How to address several environments from one client.
