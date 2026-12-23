DO $$
BEGIN
    LOCK TABLE public.language IN SHARE ROW EXCLUSIVE MODE;

    WITH updated AS (
        UPDATE public.language AS l
        SET sort_order = v.sort_order
        FROM (VALUES
            ('C 11', 10),
            ('C++ 11', 20),
            ('Python 3', 30),
            ('Java 17', 40),
            ('Rust', 50),
            ('Go', 60),
            ('C 11 With O2', 70),
            ('C++ 11 With O2', 80),
            ('C++ 17', 90),
            ('C++ 17 With O2', 100),
            ('C++ 20', 110),
            ('C++ 20 With O2', 120)
        ) AS v(name, sort_order)
        WHERE l.name = v.name AND l.sort_order IS DISTINCT FROM v.sort_order
        RETURNING 1
    )
    INSERT INTO public.cache_epoch (scope, entity_id)
    SELECT 'languages_global', 0
    WHERE EXISTS (SELECT 1 FROM updated)
    ON CONFLICT (scope, entity_id) DO UPDATE
    SET version = cache_epoch.version + 1, updated_at = NOW();
END;
$$;
