DO $$
BEGIN
    LOCK TABLE public.system_config IN SHARE ROW EXCLUSIVE MODE;
    IF EXISTS (
        SELECT 1 FROM public.system_config
        WHERE key = 'auth.policy' AND jsonb_typeof(value) <> 'object'
    ) THEN
        RAISE EXCEPTION 'auth.policy must be a JSON object';
    END IF;

    IF EXISTS (
        SELECT 1 FROM public.system_config
        WHERE key = 'auth.policy' AND jsonb_typeof(value) = 'object'
          AND NOT (value ? 'allow_legacy_login')
    ) THEN
        -- Preserve updated_at from the installed timestamp trigger.
        ALTER TABLE public.system_config DISABLE TRIGGER trg_system_config_updated_at;
        UPDATE public.system_config
        SET value = value || '{"allow_legacy_login": false}'::jsonb
        WHERE key = 'auth.policy' AND jsonb_typeof(value) = 'object'
          AND NOT (value ? 'allow_legacy_login');
        ALTER TABLE public.system_config ENABLE TRIGGER trg_system_config_updated_at;

        INSERT INTO public.cache_epoch (scope, entity_id)
        VALUES ('config_public', 0)
        ON CONFLICT (scope, entity_id) DO UPDATE
        SET version = cache_epoch.version + 1, updated_at = NOW();
    END IF;

    CREATE TABLE IF NOT EXISTS public.legacy_hustoj_user_binding (
        legacy_user_id VARCHAR(64) PRIMARY KEY,
        user_id        BIGINT      NOT NULL UNIQUE,
        bound_source   VARCHAR(32) NOT NULL,
        created_at     TIMESTAMPTZ NOT NULL DEFAULT NOW()
    );
END;
$$;
