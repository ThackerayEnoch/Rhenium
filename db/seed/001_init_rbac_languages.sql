-- Rhenium Idempotent Seed Script (PostgreSQL 16+)
-- Safe to re-run repeatedly via `ON CONFLICT DO NOTHING`.

INSERT INTO role (id, name, code, description, is_enabled)
VALUES
    (1, 'SysAdmin',      'sysadmin',       '系统超级管理员', TRUE),
    (2, 'Admin',         'admin',          '平台管理员',     TRUE),
    (3, 'ProblemEditor', 'problem_editor', '题目编辑',       TRUE),
    (4, 'Teacher',       'teacher',        '教师',           TRUE),
    (5, 'Collaborator',  'collaborator',   '协作者',         TRUE),
    (6, 'User',          'user',           '普通用户',       TRUE)
ON CONFLICT (id) DO NOTHING;

SELECT setval(
    pg_get_serial_sequence('role', 'id'),
    COALESCE((SELECT MAX(id) FROM role), 1),
    TRUE
);

INSERT INTO system_config (key, value, description, is_public)
VALUES
    (
        'site.basic',
        '{"site_name": "Rhenium OJ", "subtitle": "Online Judge", "footer": "Powered by Rhenium"}'::jsonb,
        '站点导航栏标题、副标题与页脚基础配置',
        TRUE
    ),
    (
        'auth.policy',
        '{"allow_register": true, "require_student_no": false}'::jsonb,
        '开放注册与学号填写策略开关',
        TRUE
    ),
    (
        'home.banners',
        '{"items": []}'::jsonb,
        '首页展示图列表（存图片 URL 与跳转链接，图片文件位于 /upload/site/）',
        TRUE
    )
ON CONFLICT (key) DO NOTHING;
