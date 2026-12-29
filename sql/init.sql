-- SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
-- SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
-- SPDX-FileCopyrightText: Copyright Contributors to the Lend8:Sharing
-- SPDX-License-Identifier: Apache-2.0

-- Lend8:Sharing - schema `sharing`: one-shot share links and notification
-- requests. A share row is created and deleted in the same transaction that
-- writes the notification outbox row; a share link is never replayed.

CREATE SCHEMA IF NOT EXISTS sharing;

CREATE TABLE IF NOT EXISTS sharing.shares (
    id              UUID NOT NULL,
    env_id          UUID NOT NULL,
    sender_id       UUID NOT NULL,
    sender          TEXT,
    sender_email    TEXT,
    receiver        TEXT,
    receiver_email  TEXT NOT NULL,
    mortgage_id     UUID NOT NULL,
    model_ref       TEXT NOT NULL DEFAULT 'mortgage',
    url             TEXT,
    note            TEXT,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (env_id, id)
);
CREATE INDEX IF NOT EXISTS idx_shares_sender
    ON sharing.shares (env_id, sender_id);

CREATE TABLE IF NOT EXISTS sharing.share_audit (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    env_id          UUID NOT NULL,
    share_id        UUID NOT NULL,
    sender_id       UUID NOT NULL,
    sender          TEXT,
    sender_email    TEXT,
    receiver        TEXT,
    receiver_email  TEXT NOT NULL,
    mortgage_id     UUID NOT NULL,
    model_ref       TEXT NOT NULL DEFAULT 'mortgage',
    url             TEXT,
    note            TEXT,
    recorded_at     TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS idx_share_audit_mortgage
    ON sharing.share_audit (env_id, mortgage_id);

ALTER TABLE sharing.shares ENABLE ROW LEVEL SECURITY;
ALTER TABLE sharing.shares FORCE ROW LEVEL SECURITY;
CREATE POLICY sharing_shares_tenant ON sharing.shares
    USING (sentin8_context_initialized() AND env_id = sentin8_current_env_id())
    WITH CHECK (sentin8_context_initialized() AND env_id = sentin8_current_env_id());

ALTER TABLE sharing.share_audit ENABLE ROW LEVEL SECURITY;
ALTER TABLE sharing.share_audit FORCE ROW LEVEL SECURITY;
CREATE POLICY sharing_share_audit_tenant ON sharing.share_audit
    USING (sentin8_context_initialized() AND env_id = sentin8_current_env_id())
    WITH CHECK (sentin8_context_initialized() AND env_id = sentin8_current_env_id());

-- Local outbox (DBX producer path: written in the same transaction as the
-- domain change; the shell's relay drains it to Sentin8:Bus).
CREATE TABLE IF NOT EXISTS sharing.outbox (
    id                  UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    env_id              UUID NOT NULL,
    event_type          TEXT NOT NULL,
    stream_family       TEXT NOT NULL,
    payload             JSONB NOT NULL,
    publisher_id_token  TEXT,
    publisher_subject   TEXT,
    relayed             BOOLEAN NOT NULL DEFAULT false,
    relayed_at          TIMESTAMPTZ,
    relay_attempts      INTEGER NOT NULL DEFAULT 0,
    next_retry_at       TIMESTAMPTZ,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS idx_sharing_outbox_unrelayed
    ON sharing.outbox (created_at) WHERE relayed = false;
ALTER TABLE sharing.outbox ENABLE ROW LEVEL SECURITY;
ALTER TABLE sharing.outbox FORCE ROW LEVEL SECURITY;
CREATE POLICY sharing_outbox_select ON sharing.outbox FOR SELECT
    USING (sentin8_context_initialized() AND env_id = sentin8_current_env_id());
CREATE POLICY sharing_outbox_insert ON sharing.outbox FOR INSERT
    WITH CHECK (sentin8_context_initialized() AND env_id = sentin8_current_env_id());
CREATE POLICY sharing_outbox_update ON sharing.outbox FOR UPDATE
    USING (sentin8_context_initialized() AND env_id = sentin8_current_env_id());

CREATE OR REPLACE FUNCTION sharing.sharing_notify_outbox() RETURNS TRIGGER
LANGUAGE plpgsql AS $fn$
BEGIN
    PERFORM pg_notify('sharing_outbox_changed', '');
    RETURN NEW;
END;
$fn$;
DROP TRIGGER IF EXISTS sharing_outbox_notify ON sharing.outbox;
CREATE TRIGGER sharing_outbox_notify AFTER INSERT ON sharing.outbox
    FOR EACH ROW EXECUTE FUNCTION sharing.sharing_notify_outbox();

-- Local audit spill journal (pushed to Sentin8:Sys by the shell).
CREATE TABLE IF NOT EXISTS sharing.audit_journal (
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
CREATE INDEX IF NOT EXISTS idx_sharing_audit_journal_unpushed
    ON sharing.audit_journal (created_at) WHERE pushed = false;
ALTER TABLE sharing.audit_journal ENABLE ROW LEVEL SECURITY;
ALTER TABLE sharing.audit_journal FORCE ROW LEVEL SECURITY;
CREATE POLICY sharing_audit_journal_dml ON sharing.audit_journal
    USING (sentin8_context_initialized() AND env_id = sentin8_current_env_id())
    WITH CHECK (sentin8_context_initialized() AND env_id = sentin8_current_env_id());

DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'lend8_sharing_service') THEN
        ALTER ROLE lend8_sharing_service SET search_path = sharing, public;
        GRANT USAGE ON SCHEMA sharing TO lend8_sharing_service;
        GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA sharing TO lend8_sharing_service;
        GRANT USAGE, SELECT ON ALL SEQUENCES IN SCHEMA sharing TO lend8_sharing_service;
    END IF;
END $$;
