-- SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
-- SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
-- SPDX-FileCopyrightText: Copyright Contributors to the Serv8:MCP
-- SPDX-License-Identifier: Apache-2.0

-- Serv8:MCP holds no tables. This is a stated architectural constraint, not an
-- omission: a stateful MCP process would become a second system of record with
-- its own authorization and audit gaps (design `serv8-mcp/DESIGN.md` section 3).
--
-- The migration exists so the enrollment path has a well-formed empty set, and it
-- asserts the constraint: if anyone adds a table to this schema, the assertion
-- fails and the change is reviewed rather than shipped.

DO $$
DECLARE n INT;
BEGIN
    SELECT count(*) INTO n
    FROM pg_class c JOIN pg_namespace ns ON ns.oid = c.relnamespace
    WHERE ns.nspname = 'mcp' AND c.relkind = 'r';

    IF n > 0 THEN
        RAISE EXCEPTION 'serv8:mcp must hold no tables; found %', n;
    END IF;
END $$;

-- The audit journal is append-only to the service and updatable only for
-- the relay watermark. No DELETE: an audit trail that can be deleted is
-- not an audit trail, and the pusher is what marks a row delivered.
GRANT SELECT, INSERT, UPDATE (pushed, pushed_at) ON mcp.audit_journal
    TO serv8_mcp_service;
