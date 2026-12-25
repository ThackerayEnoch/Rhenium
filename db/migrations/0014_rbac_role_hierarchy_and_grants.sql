DO $$
DECLARE
    affected_roles BIGINT[];
    affected_users BIGINT[];
BEGIN
    LOCK TABLE public.role_permission IN SHARE ROW EXCLUSIVE MODE;

    WITH inserted AS (
        INSERT INTO public.role_permission (role_id, permission_id)
        SELECT r.id, p.id
        FROM public.role AS r
        JOIN public.permission AS p ON
            (r.code = 'teacher' AND p.code = 'user:update')
            OR (r.code = 'admin' AND p.code = 'role:assign')
        ON CONFLICT (role_id, permission_id) DO NOTHING
        RETURNING role_id
    )
    SELECT ARRAY(SELECT DISTINCT role_id FROM inserted ORDER BY role_id) INTO affected_roles;

    IF COALESCE(array_length(affected_roles, 1), 0) > 0 THEN
        INSERT INTO public.cache_epoch (scope, entity_id)
        VALUES ('rbac_global', 0)
        ON CONFLICT (scope, entity_id) DO UPDATE
        SET version = cache_epoch.version + 1, updated_at = NOW();

        SELECT ARRAY(
            SELECT DISTINCT ur.user_id
            FROM public.user_role AS ur
            WHERE ur.role_id = ANY(affected_roles)
            ORDER BY ur.user_id
        ) INTO affected_users;

        IF COALESCE(array_length(affected_users, 1), 0) > 0 THEN
            INSERT INTO public.cache_epoch (scope, entity_id)
            SELECT scope, uid
            FROM unnest(affected_users) AS uid
            CROSS JOIN (VALUES ('user_authz'), ('user_profile')) AS s(scope)
            ON CONFLICT (scope, entity_id) DO UPDATE
            SET version = cache_epoch.version + 1, updated_at = NOW();

            WITH bumped_sessions AS (
                INSERT INTO public.cache_epoch (scope, entity_id)
                SELECT 'user_session', uid
                FROM unnest(affected_users) AS uid
                ON CONFLICT (scope, entity_id) DO UPDATE
                SET version = cache_epoch.version + 1, updated_at = NOW()
                RETURNING entity_id, version
            )
            INSERT INTO public.session_revocation_outbox (user_id, min_session_epoch)
            SELECT entity_id, version FROM bumped_sessions;
        END IF;
    END IF;
END;
$$;
