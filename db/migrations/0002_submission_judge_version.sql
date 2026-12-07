ALTER TABLE submission
    ADD COLUMN judge_version BIGINT NOT NULL DEFAULT 1;

COMMENT ON COLUMN submission.judge_version IS '判题尝试版本，用于拒绝过期判题结果';
