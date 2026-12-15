CREATE INDEX idx_submission_intermediate_updated
    ON submission (updated_at ASC)
    WHERE status IN (5, 6, 7);
