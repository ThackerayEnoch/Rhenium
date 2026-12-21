ALTER TABLE user_account
    ADD COLUMN must_change_initial_password BOOLEAN NOT NULL DEFAULT FALSE,
    ADD CONSTRAINT user_account_initial_password_state
        CHECK (NOT must_change_initial_password OR NOT password_initialized);

COMMENT ON COLUMN user_account.must_change_initial_password IS
    '固定初始凭据待更换时，将会话限制为首次改密与退出';
