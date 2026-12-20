CREATE INDEX IF NOT EXISTS idx_submission_user_problem_id
    ON submission (user_id, problem_id, id DESC);
