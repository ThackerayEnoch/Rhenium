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
        '{"allow_register": true, "require_student_no": false, "allow_legacy_login": false}'::jsonb,
        '开放注册与学号填写策略开关',
        TRUE
    ),
    (
        'home.banners',
        '{"items": []}'::jsonb,
        '首页展示图列表（存图片 URL 与跳转链接，图片文件位于 /upload/site/）',
        TRUE
    ),
    (
        'site.features',
        '{"allow_avatar_upload": true, "allow_profile_update": true, "allow_submission": true, "allow_issue_feedback": true}'::jsonb,
        '个人账号、提交及反馈的全局功能开关',
        FALSE
    )
ON CONFLICT (key) DO NOTHING;

INSERT INTO language (name, description, compile_command, starter_code, is_spj, is_enabled, sort_order)
VALUES
    (
        'C++ 17',
        'GCC g++ 17',
        '/usr/bin/g++ -DONLINE_JUDGE -std=c++17 {src} -o {exe}',
        E'#include <iostream>\nusing namespace std;\n\nint main() {\n    ios::sync_with_stdio(false);\n    cin.tie(nullptr);\n    return 0;\n}\n',
        TRUE,
        TRUE,
        90
    ),
    (
        'C++ 20',
        'GCC g++ 20',
        '/usr/bin/g++ -DONLINE_JUDGE -std=c++20 {src} -o {exe}',
        E'#include <iostream>\nusing namespace std;\n\nint main() {\n    ios::sync_with_stdio(false);\n    cin.tie(nullptr);\n    return 0;\n}\n',
        TRUE,
        TRUE,
        110
    ),
    (
        'C 11',
        'GCC gcc 11',
        '/usr/bin/gcc -DONLINE_JUDGE -std=c11 {src} -o {exe} -lm',
        E'#include <stdio.h>\n\nint main(void) {\n    return 0;\n}\n',
        FALSE,
        TRUE,
        10
    ),
    (
        'Python 3',
        'CPython 3',
        NULL,
        E'import sys\n\ndef main() -> None:\n    pass\n\nif __name__ == "__main__":\n    main()\n',
        FALSE,
        TRUE,
        30
    ),
    (
        'Java 17',
        'OpenJDK 17',
        '/usr/bin/javac -encoding UTF-8 {src}',
        E'import java.util.*;\n\npublic class Main {\n    public static void main(String[] args) {\n    }\n}\n',
        FALSE,
        TRUE,
        40
    ),
    (
        'Rust',
        'rustc Edition 2021 (-O)',
        '/usr/bin/rustc -O --edition 2021 {src} -o {exe}',
        E'use std::io::{self, Read};\n\nfn main() {\n    let mut input = String::new();\n    let _ = io::stdin().read_to_string(&mut input);\n}\n',
        FALSE,
        TRUE,
        50
    ),
    (
        'Go',
        'Go toolchain',
        '/usr/bin/go build -o {exe} {src}',
        E'package main\n\nfunc main() {\n}\n',
        FALSE,
        TRUE,
        60
    ),
    (
        'C++ 11',
        'GCC g++ 11',
        '/usr/bin/g++ -DONLINE_JUDGE -std=c++11 {src} -o {exe}',
        E'#include <iostream>\nusing namespace std;\n\nint main() {\n    ios::sync_with_stdio(false);\n    cin.tie(nullptr);\n    return 0;\n}\n',
        TRUE,
        TRUE,
        20
    ),
    (
        'C++ 11 With O2',
        'GCC g++ 11 (-O2)',
        '/usr/bin/g++ -DONLINE_JUDGE -O2 -std=c++11 {src} -o {exe}',
        E'#include <iostream>\nusing namespace std;\n\nint main() {\n    ios::sync_with_stdio(false);\n    cin.tie(nullptr);\n    return 0;\n}\n',
        TRUE,
        TRUE,
        80
    ),
    (
        'C++ 17 With O2',
        'GCC g++ 17 (-O2)',
        '/usr/bin/g++ -DONLINE_JUDGE -O2 -std=c++17 {src} -o {exe}',
        E'#include <iostream>\nusing namespace std;\n\nint main() {\n    ios::sync_with_stdio(false);\n    cin.tie(nullptr);\n    return 0;\n}\n',
        TRUE,
        TRUE,
        100
    ),
    (
        'C++ 20 With O2',
        'GCC g++ 20 (-O2)',
        '/usr/bin/g++ -DONLINE_JUDGE -O2 -std=c++20 {src} -o {exe}',
        E'#include <iostream>\nusing namespace std;\n\nint main() {\n    ios::sync_with_stdio(false);\n    cin.tie(nullptr);\n    return 0;\n}\n',
        TRUE,
        TRUE,
        120
    ),
    (
        'C 11 With O2',
        'GCC gcc 11 (-O2)',
        '/usr/bin/gcc -DONLINE_JUDGE -O2 -std=c11 {src} -o {exe} -lm',
        E'#include <stdio.h>\n\nint main(void) {\n    return 0;\n}\n',
        FALSE,
        TRUE,
        70
    )
ON CONFLICT (name) DO NOTHING;

INSERT INTO permission (name, code, description, is_enabled)
VALUES
    ('View all users', 'user:view:all', 'View all user accounts', TRUE),
    ('Create users', 'user:create', 'Create user accounts', TRUE),
    ('Update users', 'user:update', 'Update user accounts', TRUE),
    ('Update nickname', 'user:update:nickname', 'Update own nickname', TRUE),
    ('View roles', 'role:view', 'View assigned roles', TRUE),
    ('View all roles', 'role:view:all', 'View all role definitions', TRUE),
    ('Update roles', 'role:update', 'Update role definitions', TRUE),
    ('Assign roles', 'role:assign', 'Assign roles to users', TRUE),
    ('View permissions', 'perm:view', 'View permission definitions', TRUE),
    ('Manage permissions', 'perm:manage', 'Manage permission definitions', TRUE),
    ('View online users', 'online:view', 'View online user sessions', TRUE),
    ('Delete online sessions', 'online:delete', 'Revoke online user sessions', TRUE),
    ('View login logs', 'login_log:view', 'View login history records', TRUE),
    ('View whitelist', 'whitelist:view', 'View IP whitelist entries', TRUE),
    ('Manage whitelist', 'whitelist:manage', 'Manage IP whitelist entries', TRUE),
    ('View notices', 'notice:view', 'View published notices', TRUE),
    ('Manage notices', 'notice:manage', 'Create and update notices', TRUE),
    ('View all issues', 'issue:view:all', 'View all issue reports', TRUE),
    ('Manage issues', 'issue:manage', 'Manage issue reports', TRUE),
    ('View system config', 'system_config:view', 'View system configuration', TRUE),
    ('Update system config', 'system_config:update', 'Update system configuration', TRUE),
    ('View problems', 'problem:view', 'View available problems', TRUE),
    ('View all problems', 'problem:view:all', 'View all problems', TRUE),
    ('Create problems', 'problem:create', 'Create problem definitions', TRUE),
    ('Update problems', 'problem:update', 'Update problem definitions', TRUE),
    ('Update all problems', 'problem:update:all', 'Update problems across authors', TRUE),
    ('Manage problem testcases', 'problem:testcase:manage', 'Manage problem testcases', TRUE),
    ('Manage all problem testcases', 'problem:testcase:manage:all', 'Manage testcases across authors', TRUE),
    ('Manage tags', 'tag:manage', 'Create and update problem tags', TRUE),
    ('View contests', 'contest:view', 'View available contests', TRUE),
    ('View all contests', 'contest:view:all', 'View all contests', TRUE),
    ('Create contests', 'contest:create', 'Create contest definitions', TRUE),
    ('Update contests', 'contest:update', 'Update contest definitions', TRUE),
    ('Update all contests', 'contest:update:all', 'Update contests across authors', TRUE),
    ('View all submissions', 'submission:view:all', 'View all submissions', TRUE),
    ('Rejudge submissions', 'judge:rejudge', 'Rejudge submissions', TRUE),
    ('View monitor', 'monitor:view', 'View administrator monitor', TRUE),
    ('Manage monitor', 'monitor:manage', 'Resolve system error logs', TRUE)
ON CONFLICT (code) DO NOTHING;

SELECT setval(
    pg_get_serial_sequence('permission', 'id'),
    COALESCE((SELECT MAX(id) FROM permission), 1),
    TRUE
);

-- Revoke the prior collaborator grant when applying this seed to an existing database.
DELETE FROM role_permission AS rp
USING role AS r, permission AS p
WHERE rp.role_id = r.id AND rp.permission_id = p.id
  AND r.code = 'collaborator' AND p.code = 'problem:update';

INSERT INTO role_permission (role_id, permission_id)
SELECT r.id, p.id
FROM role AS r
JOIN permission AS p ON
    (r.code = 'sysadmin')
    OR (r.code = 'admin' AND p.code IN (
        'user:view:all', 'user:create', 'user:update', 'user:update:nickname',
        'role:view', 'role:view:all', 'role:assign',
        'online:view', 'online:delete',
        'login_log:view',
        'whitelist:view', 'whitelist:manage',
        'notice:view', 'notice:manage',
        'issue:view:all', 'issue:manage',
        'system_config:view', 'system_config:update',
        'problem:view', 'problem:view:all', 'problem:create', 'problem:update',
        'problem:update:all', 'problem:testcase:manage', 'problem:testcase:manage:all',
        'tag:manage',
        'contest:view', 'contest:view:all', 'contest:create', 'contest:update',
        'contest:update:all',
        'submission:view:all',
        'judge:rejudge',
        'monitor:view', 'monitor:manage'
    ))
    OR (r.code = 'problem_editor' AND p.code IN (
        'user:view:all', 'user:create', 'user:update', 'user:update:nickname',
        'role:view', 'role:view:all',
        'online:view', 'online:delete',
        'login_log:view',
        'whitelist:view', 'whitelist:manage',
        'notice:view', 'notice:manage',
        'issue:view:all', 'issue:manage',
        'system_config:view',
        'problem:view', 'problem:view:all', 'problem:create', 'problem:update',
        'problem:update:all', 'problem:testcase:manage', 'problem:testcase:manage:all',
        'tag:manage',
        'contest:view', 'contest:view:all', 'contest:create', 'contest:update',
        'contest:update:all',
        'submission:view:all',
        'judge:rejudge',
        'monitor:view', 'monitor:manage'
    ))
    OR (r.code = 'teacher' AND p.code IN (
        'user:view:all', 'user:create', 'user:update',
        'role:view', 'role:assign',
        'notice:view',
        'issue:view:all', 'issue:manage',
        'system_config:view',
        'problem:view', 'problem:view:all', 'problem:create', 'problem:update',
        'problem:testcase:manage',
        'tag:manage',
        'contest:view', 'contest:view:all', 'contest:create', 'contest:update',
        'submission:view:all',
        'judge:rejudge'
    ))
    OR (r.code = 'collaborator' AND p.code IN (
        'notice:view',
        'issue:view:all',
        'system_config:view',
        'problem:view', 'problem:view:all',
        'contest:view', 'contest:view:all', 'contest:update',
        'submission:view:all'
    ))
    OR (r.code = 'user' AND p.code IN (
        'user:update:nickname', 'problem:view', 'contest:view', 'notice:view'
    ))
ON CONFLICT (role_id, permission_id) DO NOTHING;
