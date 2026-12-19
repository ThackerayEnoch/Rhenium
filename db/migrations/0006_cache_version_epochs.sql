CREATE TABLE IF NOT EXISTS cache_epoch (
    scope TEXT NOT NULL,
    entity_id BIGINT NOT NULL DEFAULT 0,
    version BIGINT NOT NULL DEFAULT 1,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (scope, entity_id)
);

INSERT INTO cache_epoch (scope, entity_id, version)
VALUES
    ('rbac_global', 0, 1),
    ('sysadmin_members', 0, 1),
    ('config_public', 0, 1),
    ('notices_global', 0, 1),
    ('tags_global', 0, 1),
    ('languages_global', 0, 1),
    ('problem_create', 0, 1),
    ('contest_create', 0, 1),
    ('user_create', 0, 1),
    ('issue_create', 0, 1)
ON CONFLICT (scope, entity_id) DO NOTHING;

CREATE TABLE IF NOT EXISTS session_revocation_outbox (
    id BIGSERIAL PRIMARY KEY,
    user_id BIGINT NOT NULL,
    min_session_epoch BIGINT NOT NULL,
    attempts INT NOT NULL DEFAULT 0,
    next_retry_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_session_revocation_outbox_due
    ON session_revocation_outbox (next_retry_at ASC, id ASC);

CREATE INDEX IF NOT EXISTS idx_session_revocation_outbox_user_epoch
    ON session_revocation_outbox (user_id, min_session_epoch);
