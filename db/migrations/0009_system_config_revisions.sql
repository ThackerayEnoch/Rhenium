ALTER TABLE system_config
    ADD COLUMN revision BIGINT NOT NULL DEFAULT 1,
    ADD CONSTRAINT system_config_positive_revision CHECK (revision > 0);

-- Before this migration no writer owned the reserved key. Require an operator
-- to preserve or relocate any colliding row before treating it as policy.
DO $migration$
BEGIN
    IF EXISTS (SELECT 1 FROM system_config WHERE key = 'site.features') THEN
        RAISE EXCEPTION 'site.features already exists; review and move the legacy row to an unreserved key before retrying';
    END IF;
END;
$migration$;

ALTER TABLE system_config
    ADD CONSTRAINT system_config_features_private CHECK (key <> 'site.features' OR NOT is_public);

COMMENT ON COLUMN system_config.revision IS 'Per-key positive revision for conditional administrative writes';

WITH inserted AS (
INSERT INTO system_config (key, value, description, is_public)
VALUES
    ('site.basic',
     '{"site_name": "Rhenium OJ", "subtitle": "Online Judge", "footer": "Powered by Rhenium"}',
     '站点导航栏标题、副标题与页脚基础配置', TRUE),
    ('auth.policy', '{"allow_register": true, "require_student_no": false}',
     '开放注册与学号填写策略开关', TRUE),
    ('home.banners', '{"items": []}',
     '首页展示图列表（存图片 URL 与跳转链接，图片文件位于 /upload/site/）', TRUE),
    ('site.features',
     '{"allow_avatar_upload": true, "allow_profile_update": true, "allow_submission": true, "allow_issue_feedback": true}',
     '个人账号、提交及反馈的全局功能开关', FALSE)
ON CONFLICT (key) DO NOTHING
RETURNING is_public
)
UPDATE cache_epoch
SET version = version + 1, updated_at = NOW()
WHERE scope = 'config_public' AND entity_id = 0
    AND EXISTS (SELECT 1 FROM inserted WHERE is_public);
