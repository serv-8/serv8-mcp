-- SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
-- SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
-- SPDX-FileCopyrightText: Copyright Contributors to the Serv8:MCP
-- SPDX-License-Identifier: Apache-2.0

-- Serv8:MCP holds no DOMAIN tables. This is a stated architectural constraint,
-- not an omission: a stateful MCP process would become a second system of
-- record with its own authorization and audit gaps (`serv8-mcp/DESIGN.md` §3).
--
-- It still owns the two substrate tables every service has - `outbox` (it
-- publishes adapter telemetry) and `audit_journal` (the relay the shell
-- spawns) - because those are shared plumbing, not domain state. The assertion
-- below enforces "no domain tables": it counts tables in the schema and fails
-- if any beyond the two substrate tables exists.

CREATE SCHEMA IF NOT EXISTS mcp;

CREATE TABLE IF NOT EXISTS mcp.outbox (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    env_id          UUID NOT NULL,
    service         TEXT NOT NULL DEFAULT 'serv8-mcp',
    event_type      TEXT NOT NULL,
    payload         JSONB NOT NULL DEFAULT '{}'::jsonb,
    idempotency_key TEXT,
    published       BOOLEAN NOT NULL DEFAULT false,
    published_at    TIMESTAMPTZ,
    stale           BOOLEAN NOT NULL DEFAULT false,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS idx_mcp_outbox_unpublished
    ON mcp.outbox (created_at) WHERE published = false;
ALTER TABLE mcp.outbox ENABLE ROW LEVEL SECURITY;
ALTER TABLE mcp.outbox FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS outbox_dml ON mcp.outbox;
CREATE POLICY outbox_dml ON mcp.outbox
    USING (sentin8_context_initialized() AND env_id = sentin8_current_env_id())
    WITH CHECK (sentin8_context_initialized() AND env_id = sentin8_current_env_id());

CREATE TABLE IF NOT EXISTS mcp.audit_journal (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    env_id          UUID NOT NULL,
    action          TEXT NOT NULL,
    target_resource_type TEXT,
    target_resource_id    TEXT,
    actor_user_id   TEXT,
    actor_subject_type TEXT,
    severity        TEXT NOT NULL DEFAULT 'info',
    correlation_id  TEXT,
    before_state    JSONB,
    after_state     JSONB,
    details         JSONB,
    pushed          BOOLEAN NOT NULL DEFAULT false,
    pushed_at       TIMESTAMPTZ,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS idx_mcp_audit_journal_unpushed
    ON mcp.audit_journal (created_at) WHERE pushed = false;
ALTER TABLE mcp.audit_journal ENABLE ROW LEVEL SECURITY;
ALTER TABLE mcp.audit_journal FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS audit_journal_dml ON mcp.audit_journal;
CREATE POLICY audit_journal_dml ON mcp.audit_journal
    USING (sentin8_context_initialized() AND env_id = sentin8_current_env_id())
    WITH CHECK (sentin8_context_initialized() AND env_id = sentin8_current_env_id());

-- The no-domain-tables assertion: only `outbox` and `audit_journal` may exist.
DO $$
DECLARE n INT;
BEGIN
    SELECT count(*) INTO n
    FROM pg_class c JOIN pg_namespace ns ON ns.oid = c.relnamespace
    WHERE ns.nspname = 'mcp'
      AND c.relkind = 'r'
      AND c.relname NOT IN ('outbox', 'audit_journal');

    IF n > 0 THEN
        RAISE EXCEPTION 'serv8:mcp must hold no domain tables; found %', n;
    END IF;
END $$;

GRANT USAGE ON SCHEMA mcp TO serv8_mcp_service;
GRANT SELECT, INSERT, UPDATE, DELETE ON mcp.outbox TO serv8_mcp_service;

-- The audit journal is append-only to the service and updatable only for
-- the relay watermark. No DELETE: an audit trail that can be deleted is
-- not an audit trail, and the pusher is what marks a row delivered.
GRANT SELECT, INSERT, UPDATE (pushed, pushed_at) ON mcp.audit_journal
    TO serv8_mcp_service;
