DO $$
BEGIN
    LOCK TABLE public.role_permission IN SHARE ROW EXCLUSIVE MODE;

    WITH grants (role_code, permission_code) AS (
        VALUES
            ('admin', 'system_config:update'),
            ('problem_editor', 'user:view:all'),
            ('problem_editor', 'user:create'),
            ('problem_editor', 'user:update'),
            ('problem_editor', 'user:update:nickname'),
            ('problem_editor', 'role:view'),
            ('problem_editor', 'role:view:all'),
            ('problem_editor', 'online:view'),
            ('problem_editor', 'online:delete'),
            ('problem_editor', 'login_log:view'),
            ('problem_editor', 'whitelist:view'),
            ('problem_editor', 'whitelist:manage'),
            ('problem_editor', 'notice:manage'),
            ('problem_editor', 'issue:manage'),
            ('problem_editor', 'system_config:view'),
            ('problem_editor', 'contest:view'),
            ('problem_editor', 'contest:view:all'),
            ('problem_editor', 'contest:create'),
            ('problem_editor', 'contest:update'),
            ('problem_editor', 'contest:update:all'),
            ('problem_editor', 'submission:view:all'),
            ('problem_editor', 'judge:rejudge'),
            ('problem_editor', 'monitor:view'),
            ('problem_editor', 'monitor:manage'),
            ('teacher', 'role:view'),
            ('teacher', 'role:assign'),
            ('teacher', 'system_config:view'),
            ('collaborator', 'system_config:view')
    ), inserted AS (
        INSERT INTO public.role_permission (role_id, permission_id)
        SELECT r.id, p.id
        FROM grants
        JOIN public.role r ON r.code = grants.role_code
        JOIN public.permission p ON p.code = grants.permission_code
        ON CONFLICT (role_id, permission_id) DO NOTHING
        RETURNING role_id
    ), affected_users AS (
        SELECT DISTINCT ur.user_id
        FROM public.user_role ur
        JOIN inserted ON inserted.role_id = ur.role_id
    ), bumped AS (
        INSERT INTO public.cache_epoch (scope, entity_id)
        SELECT 'rbac_global', 0 WHERE EXISTS (SELECT 1 FROM inserted)
        UNION ALL
        SELECT scopes.scope, affected_users.user_id
        FROM affected_users
        CROSS JOIN (VALUES ('user_authz'), ('user_profile'), ('user_session')) AS scopes(scope)
        ON CONFLICT (scope, entity_id) DO UPDATE
        SET version = cache_epoch.version + 1, updated_at = NOW()
        RETURNING scope, entity_id, version
    )
    INSERT INTO public.session_revocation_outbox (user_id, min_session_epoch)
    SELECT entity_id, version FROM bumped WHERE scope = 'user_session';
END;
$$;
