# Serv8:MCP - Detailed Design Document

> Audience: maintainers and reviewers modifying the MCP surface. For the vertical
> context read `../DESIGN.md`; for business functionality read `BUSINESS.md`.

## 1. Scope & Context

Serv8:MCP exposes the vertical's system of record to external agent runtimes over
the Model Context Protocol. It is a **stateless adapter**: it holds no tables, no
cache of domain facts, and no authorization state.

Every MCP tool maps to an existing public endpoint on an owning service. The MCP
process calls that endpoint with the caller's own identity, so the Shield decision
and the audit entry are identical to a direct API call.

**Owns:** no domain state. The schema holds only the two substrate tables every
service carries - `outbox` and `audit_journal` - which are shared plumbing, not
domain state: the relay drains the first and the shell's audit pusher drains the
second. `init.sql` asserts that no third table exists in the `mcp` schema, which
is what keeps the adapter from quietly growing a store of its own.

**Does not own:** the domain (the other ten services), identity
(`sentin8-auth`), the authorization decision (Shield), or the tool catalogue
semantics (`sys.service_actions` on the platform).

### System context

```mermaid
graph TD
    subgraph ext["External"]
        MCPC["MCP client<br/>(external agent runtime)"]
    end
    subgraph s8["serv8"]
        MCP["Serv8:MCP"]
        CAT["Serv8:Catalog"]
        TKT["Serv8:Ticket"]
        PRB["Serv8:Problem"]
        CMDB["Serv8:CMDB"]
        CHG["Serv8:Change"]
        OPS["Serv8:Ops"]
    end
    subgraph plat["platform"]
        AUTH["Sentin8:Auth"]
        SYS["Sentin8:Sys"]
        AI["Sentin8:AI"]
    end
    MCPC -->|"MCP over HTTPS + bearer"| MCP
    MCP -->|"public API, caller identity"| CAT
    MCP --> TKT
    MCP --> PRB
    MCP --> CMDB
    MCP --> CHG
    MCP --> OPS
    MCP -.->|"verify token"| AUTH
    MCP -->|"POST /v1/audit"| SYS
```

### Container view

```mermaid
graph TD
    subgraph api["Protocol surface"]
        P1["POST /mcp (JSON-RPC)"]
        P2["GET /mcp/sse (server events)"]
        P3["GET /v1/tools"]
    end
    subgraph dom["Adapter layer"]
        D1["tool registry<br/>(declared, not discovered)"]
        D2["argument validation<br/>(JSON Schema)"]
        D3["scope pre-check<br/>(fail fast, not the decision)"]
        D4["result mapping"]
    end
    subgraph out["Outbound"]
        O1["owning service API<br/>with caller bearer"]
    end
    P1 & P2 & P3 --> D1
    D1 --> D2 --> D3 --> D4
    D4 --> O1
```

## 2. Runtime Architecture

### Tool call

```mermaid
sequenceDiagram
    autonumber
    participant C as MCP client
    participant MCP as Serv8:MCP
    participant OW as owning service
    participant SH as Shield
    participant SYS as Sentin8:Sys

    C->>MCP: tools/call {name, arguments}
    MCP->>MCP: resolve tool -> endpoint + method + required scope
    MCP->>MCP: validate arguments against the tool's JSON Schema
    alt invalid arguments
        MCP-->>C: JSON-RPC error -32602
    else valid
        MCP->>OW: HTTP call, Authorization = caller's bearer
        OW->>SH: authorize (roles resolved live)
        alt allowed
            OW-->>MCP: result
            MCP-->>C: MCP result content
            OW->>SYS: POST /v1/audit (the real decision point)
        else denied
            OW-->>MCP: 403
            MCP-->>C: JSON-RPC error -32001 (forbidden)
        end
    end
```

The MCP adapter deliberately does not make the authorization decision. It
performs a cheap scope pre-check to fail fast, but the owning service's Shield
evaluation is the decision, and the owning service's audit is the record. This is
what makes "an external MCP client is authorized by the same policy as a human"
true by construction rather than by convention.

### Tool registry

The registry is declared in configuration, not discovered at runtime, so the
exposed surface cannot drift silently. Each entry names the MCP tool, the owning
service, the method and path, the required scope, and whether the tool is a read
or a write.

```mermaid
flowchart LR
    A["tool declaration"] --> B["tools/list"]
    A --> C["tools/call"]
    C --> D{"read or write?"}
    D -->|read| E["GET on owning service"]
    D -->|write| F["POST on owning service<br/>(domain gate applies -<br/>autonomy is NOT bypassed)"]
```

A write tool is not a privilege escalation path: the owning service still
evaluates the caller's gate through `serv8:agent`. An MCP caller with an
`execute_auto` binding can write; a `shadow` binding is refused by the domain,
exactly as it would be for the platform agent plane.

## 3. Data Model

No domain tables. The `mcp` schema holds exactly the two substrate tables every
shell-booted service carries - `outbox` and `audit_journal` - and the migration's
assertion refuses any third. This is a stated architectural constraint, not an
omission: a stateful MCP process would become a second system of record with its
own authorization and audit gaps.

The only other persisted artefacts are structured logs (request id, tool name,
target service, status, duration) emitted to the platform log plane.

## 4. API Surface

### MCP protocol endpoints

| Method | Path | Purpose |
|---|---|---|
| POST | `/mcp` | JSON-RPC 2.0: `initialize`, `tools/list`, `tools/call`, `resources/list`, `resources/read` |
| GET | `/mcp/sse` | Server-sent events stream for long-running tool results |
| GET | `/v1/tools` | Plain REST listing of the exposed tool set (operator introspection) |

### Tool families (each maps to an owning service read)

| Tool | Owning service | Kind | Required scope |
|---|---|---|---|
| `serv8_list_services` | catalog | read | `serv8:catalog:item:read` |
| `serv8_get_service` | catalog | read | `serv8:catalog:item:read` |
| `serv8_get_sla` | catalog | read | `serv8:catalog:sla:read` |
| `serv8_list_incidents` | ticket | read | `serv8:ticket:incident:read` |
| `serv8_get_incident` | ticket | read | `serv8:ticket:incident:read` |
| `serv8_list_problems` | problem | read | `serv8:problem:problem:read` |
| `serv8_lookup_known_error` | problem | read | `serv8:problem:kedb:lookup` |
| `serv8_get_ci` | cmdb | read | `serv8:cmdb:ci:read` |
| `serv8_traverse_dependencies` | cmdb | read | `serv8:cmdb:ci:read` |
| `serv8_list_changes` | change | read | `serv8:change:change:read` |
| `serv8_get_change_risk` | change | read | `serv8:change:change:read` |
| `serv8_get_sla_risk` | ops | read | `serv8:ops:sla:read` |
| `serv8_create_incident` | ticket | write (gated) | `serv8:ticket:incident:create` |
| `serv8_add_incident_note` | ticket | write (gated) | `serv8:ticket:message:create` |

A write tool's description states that the owning service's autonomy gate applies,
so an MCP client cannot be surprised by a `202 awaiting_approval` response.

## 5. Cross-Cutting Concerns

The exposure rules below are the minimum for a machine interface this broad.
Each closes a real attack or misuse path, not a hypothetical one.

- **Disabled by default.** The MCP listener refuses every request until an
  environment administrator enables it, whatever token the request carries. A
  capability this broad is opt-in.
- **Host allowlist.** Requests are answered only at the environment's own
  hostname, its declared alternative, or loopback (`localhost`, `127.0.0.1`,
  `::1`). Any other `Host` is refused, which closes DNS-rebinding.
- **Same-origin enforcement.** A browser request carrying a foreign `Origin` is
  refused, for the same reason: without it a page the user visits can drive the
  server through their browser.
- **POST-only Streamable HTTP.** The transport is `POST /mcp`; there is no SSE
  stream kept open for a caller to hijack.
- **Declared credential classes.** Only M2M workload tokens and user personal
  access tokens are accepted. A password, an OAuth authorization-code token, or a
  delegated token acting on behalf of another user is refused. This is stated in
  the design, not left to the authorization layer to discover.
- **Every boot-time identity is declared.** The shell spawns the Shield hot-reload
  consumer, the outbox relay, and the audit pusher; each authenticates with its own
  certificate at the TLS handshake, so each has a workload row. The hot-reload
  consumer is `serv8:mcp-policy` (`{service_type}-policy`), the stat emitter's
  short form is `mcp-policy`, the relay is `serv8:mcp`, and the pusher is
  `mcp-audit`. An undeclared identity is a 401 on every call and a retry every two
  seconds for the life of the process, and the adapter then serves from its
  boot-loaded policy sets without ever hot-reloading.
- **Identity passthrough.** The caller's bearer is forwarded, never exchanged for
  a broader one. The caller keeps their own limits, so an MCP client can do
  exactly what its principal may do and nothing more. MCP never mints a token and
  never holds a long-lived credential for a downstream service.
- **No decision, no state.** Authorization is the owning service's; the adapter
  holds no allow/deny cache, which removes an entire class of stale-permission
  defect.
- **Argument validation.** Every tool has a JSON Schema; the adapter validates
  before dispatch so a malformed call fails at the boundary with a protocol
  error, not as a 500 downstream.
- **Rate limiting.** Per-caller limits apply at the adapter, and the owning
  service's own limits still apply underneath.
- **Audit.** Audit is written by the owning service. The adapter logs the tool
  call for operational traceability but is not the audit of record, so an MCP
  outage cannot lose an audit entry for an action that happened.
- **Result size.** Responses are bounded and paginated through the owning
  service's normal pagination; the adapter never buffers an unbounded result set.
- **Attachment reads are typed and capped.** A read tool that returns file
  content accepts text-like types only, with a byte cap and an explicit refusal
  for anything else. A blob read is never a general file exfiltration channel.

### Draft and send are separate tools

An agent that can compose outbound communication must not be able to send it in
the same call. A draft tool writes an artefact with no external effect, and a
separate send tool performs the external action behind the normal gate. This is what makes "draft a customer reply" safe to
automate while "send a customer reply" stays gated.

## 6. Failure Modes & Recovery

```mermaid
flowchart TD
    A["tools/call"] --> B{"tool declared?"}
    B -->|no| C["JSON-RPC -32601 method not found"]
    B -->|yes| D{"arguments valid?"}
    D -->|no| E["JSON-RPC -32602 invalid params"]
    D -->|yes| F{"owning service reachable?"}
    F -->|no| G["JSON-RPC -32603 internal error<br/>+ retry-after hint"]
    F -->|yes| H{"response"}
    H -->|2xx| I["result"]
    H -->|"202 awaiting_approval"| J["result states approval required<br/>+ approval id"]
    H -->|403| K["JSON-RPC -32001 forbidden"]
    H -->|5xx| G
```

- **Owning service down.** The adapter returns a protocol error with a retry
  hint; it does not fabricate a result or serve a stale cache.
- **Gate park on a write.** The MCP client receives a structured
  `awaiting_approval` result with the approval id, so an external runtime can
  poll or surface the pending decision rather than treating it as a failure.
- **Adapter restart.** No state to recover; the registry is configuration.

## 7. Concurrency & Performance Model

- Stateless, horizontally scalable. Each request is independent.
- Outbound calls carry a per-request timeout and a bounded connection pool.
- SSE is used only for long-running tool results; ordinary calls are synchronous
  JSON-RPC responses.
- No shared mutable state, so no locking.

## 8. Invariants, Insecure-Defaults Rejected, Unsafe Rationale

1. The MCP process holds no domain state and no domain tables; the schema carries
   only the `outbox` and `audit_journal` substrate tables.
2. Authorization is decided by the owning service, never by the adapter.
3. The audit of record is written by the owning service.
4. A write tool cannot bypass the autonomy gate of the caller's binding.
5. The caller's bearer is forwarded, never broadened, and the caller's own limits
   apply unchanged.
6. Every exposed tool is declared in configuration; there is no dynamic
   discovery of the surface.
7. Every tool has a JSON Schema and arguments are validated before dispatch.
8. The listener is disabled until an environment administrator enables it, and it
   refuses every request while disabled regardless of the token presented.
9. A request whose `Host` is outside the declared allowlist is refused, and a
   request with a foreign `Origin` is refused.
10. Only M2M workload tokens and user personal access tokens are accepted; a
    password, an authorization-code token, and a delegated token acting as
    another user are all refused.
11. A draft tool has no external effect, and a send tool is a separate tool
    behind the gate. No single tool both composes and sends outbound
    communication.
12. An attachment content tool accepts declared text types under a byte cap and
    refuses everything else.
13. No insecure default: there is no anonymous tool, no default-allow, no
    wildcard scope, and no enabled-by-default listener.

No `unsafe`.

## 9. Testing Strategy

| Layer | Covers |
|---|---|
| Unit | Registry resolution, argument validation, scope pre-check, error mapping |
| Integration | Bearer passthrough, gate park propagation, owning-service 403 mapping, no-state guarantee (restart mid-call) |
| Drift | Declared tool set matches the documented table; every tool maps to a real endpoint |
| E2E | An external MCP client reads an incident and creates one that parks for approval |

## 10. Open Questions

- Whether write tools should be limited to `execute_gated` and above by
  configuration, rather than relying on the domain gate alone.
- Resource (as opposed to tool) modelling: which domain records deserve first-class
  MCP resources versus tool-only access.
- Multi-environment addressing in a single MCP session, given `env_id` is
  globally unique and the caller's token carries one environment.
