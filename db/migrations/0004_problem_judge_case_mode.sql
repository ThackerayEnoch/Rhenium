ALTER TABLE problem
    ADD COLUMN judge_case_mode VARCHAR(16) NOT NULL DEFAULT 'fail_fast'
    CHECK (judge_case_mode IN ('fail_fast', 'all_cases'));
