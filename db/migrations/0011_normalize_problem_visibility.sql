DO $$
BEGIN
    LOCK TABLE public.problem IN SHARE ROW EXCLUSIVE MODE;

    WITH normalized AS (
        UPDATE public.problem
        SET visibility = 2
        WHERE visibility NOT IN (1, 2)
        RETURNING id
    ), affected_epochs(scope, entity_id) AS (
        SELECT 'problem_display', id FROM normalized
        UNION ALL
        SELECT 'problem_create', 0::bigint WHERE EXISTS (SELECT 1 FROM normalized)
    )
    INSERT INTO public.cache_epoch (scope, entity_id)
    SELECT scope, entity_id FROM affected_epochs ORDER BY scope, entity_id
    ON CONFLICT (scope, entity_id) DO UPDATE
    SET version = cache_epoch.version + 1, updated_at = NOW();

    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint
        WHERE conrelid = 'public.problem'::regclass AND conname = 'chk_problem_visibility'
    ) THEN
        ALTER TABLE public.problem
            ADD CONSTRAINT chk_problem_visibility CHECK (visibility IN (1, 2));
    END IF;
END;
$$;
