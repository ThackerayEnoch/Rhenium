-- Keep the checked whitelist stable until the catalog and its epochs commit.
DO $$
DECLARE
    alias_map CONSTANT jsonb := '{
        "c++":"C++ 11", "cpp":"C++ 11", "g++":"C++ 11", "c++11":"C++ 11", "c++ 11":"C++ 11",
        "c++ with o2":"C++ 11 With O2", "c++11 with o2":"C++ 11 With O2",
        "c++ 11 with o2":"C++ 11 With O2", "c++witho2":"C++ 11 With O2", "c++11witho2":"C++ 11 With O2",
        "c++14":"C++ 17", "c++ 14":"C++ 17", "c++17":"C++ 17", "c++ 17":"C++ 17",
        "c++17 with o2":"C++ 17 With O2", "c++ 17 with o2":"C++ 17 With O2", "c++17witho2":"C++ 17 With O2",
        "c++20":"C++ 20", "c++ 20":"C++ 20",
        "c++20 with o2":"C++ 20 With O2", "c++ 20 with o2":"C++ 20 With O2", "c++20witho2":"C++ 20 With O2",
        "c":"C 11", "c11":"C 11", "c 11":"C 11", "gcc":"C 11",
        "c with o2":"C 11 With O2", "c11 with o2":"C 11 With O2",
        "c 11 with o2":"C 11 With O2", "cwitho2":"C 11 With O2", "c11witho2":"C 11 With O2",
        "python":"Python 3", "python3":"Python 3", "python 3":"Python 3",
        "java":"Java 17", "java17":"Java 17", "java 17":"Java 17",
        "rust":"Rust", "go":"Go", "golang":"Go"
    }';
    authorized_o2 CONSTANT text[] := ARRAY['C++ 17 With O2', 'C++ 20 With O2'];
    violations jsonb;
    restored_ids bigint[];
    changed_languages bigint;
BEGIN
    LOCK TABLE language, problem, contest_problem, problem_language, contest_language, submission
        IN SHARE ROW EXCLUSIVE MODE;

    WITH mapped AS (
        SELECT l.*, alias_map ->> lower(btrim(regexp_replace(l.name, '\s+', ' ', 'g'))) AS canonical
        FROM language l
    ), scoped_links AS (
        SELECT 'problem' AS scope, problem_id AS entity_id, NULL::bigint AS problem_id, language_id
        FROM problem_language
        UNION ALL
        SELECT 'contest', contest_id, NULL::bigint, language_id FROM contest_language
        UNION ALL
        SELECT 'contest_problem', cp.contest_id, cp.problem_id, pl.language_id
        FROM contest_problem cp
        JOIN problem_language pl ON pl.problem_id = cp.problem_id
        JOIN contest_language cl ON cl.contest_id = cp.contest_id AND cl.language_id = pl.language_id
    ), effective_before AS (
        SELECT sl.* FROM scoped_links sl JOIN mapped l ON l.id = sl.language_id WHERE l.is_enabled
    ), effective_after AS (
        SELECT sl.*
        FROM scoped_links sl JOIN mapped l ON l.id = sl.language_id
        WHERE l.name = l.canonical OR (l.canonical IS NULL AND l.is_enabled)
    ), additions AS (
        SELECT * FROM effective_after
        EXCEPT
        SELECT * FROM effective_before
    ), differences AS (
        SELECT 'gained_enabled_language' AS reason, a.scope, a.entity_id, a.problem_id,
               l.id AS language_id, l.name AS language_name, l.canonical AS target_canonical_name
        FROM additions a JOIN mapped l ON l.id = a.language_id
        WHERE NOT (l.name = ANY(authorized_o2) AND NOT l.is_enabled)
        UNION ALL
        SELECT 'missing_canonical_link', a.scope, a.entity_id, a.problem_id, l.id, l.name, l.canonical
        FROM scoped_links a
        JOIN mapped l ON l.id = a.language_id
        WHERE a.scope IN ('problem', 'contest') AND l.name <> l.canonical
          AND NOT EXISTS (
              SELECT 1 FROM scoped_links existing
              JOIN language canonical ON canonical.id = existing.language_id
              WHERE existing.scope = a.scope AND existing.entity_id = a.entity_id
                AND canonical.name = l.canonical
          )
    )
    SELECT jsonb_agg(to_jsonb(diff) ORDER BY scope, entity_id, problem_id, language_id, reason)
    INTO violations
    FROM differences diff;

    IF violations IS NOT NULL THEN
        RAISE EXCEPTION '0010 language whitelist guard: %', violations;
    END IF;

    SELECT array_agg(id) INTO restored_ids
    FROM language WHERE name = ANY(authorized_o2) AND NOT is_enabled;

    -- Filter exact matches before INSERT so a retry also leaves the identity sequence untouched.
    WITH catalog (name, description, compile_command, starter_code, is_spj, is_enabled, sort_order) AS (
        VALUES
        (
            'C++ 17',
            'GCC g++ 17',
            '/usr/bin/g++ -DONLINE_JUDGE -std=c++17 {src} -o {exe}',
            E'#include <iostream>\nusing namespace std;\n\nint main() {\n    ios::sync_with_stdio(false);\n    cin.tie(nullptr);\n    return 0;\n}\n',
            TRUE,
            TRUE,
            10
        ),
        (
            'C++ 20',
            'GCC g++ 20',
            '/usr/bin/g++ -DONLINE_JUDGE -std=c++20 {src} -o {exe}',
            E'#include <iostream>\nusing namespace std;\n\nint main() {\n    ios::sync_with_stdio(false);\n    cin.tie(nullptr);\n    return 0;\n}\n',
            TRUE,
            TRUE,
            15
        ),
        (
            'C 11',
            'GCC gcc 11',
            '/usr/bin/gcc -DONLINE_JUDGE -std=c11 {src} -o {exe} -lm',
            E'#include <stdio.h>\n\nint main(void) {\n    return 0;\n}\n',
            FALSE,
            TRUE,
            20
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
            5
        ),
        (
            'C++ 11 With O2',
            'GCC g++ 11 (-O2)',
            '/usr/bin/g++ -DONLINE_JUDGE -O2 -std=c++11 {src} -o {exe}',
            E'#include <iostream>\nusing namespace std;\n\nint main() {\n    ios::sync_with_stdio(false);\n    cin.tie(nullptr);\n    return 0;\n}\n',
            TRUE,
            TRUE,
            8
        ),
        (
            'C++ 17 With O2',
            'GCC g++ 17 (-O2)',
            '/usr/bin/g++ -DONLINE_JUDGE -O2 -std=c++17 {src} -o {exe}',
            E'#include <iostream>\nusing namespace std;\n\nint main() {\n    ios::sync_with_stdio(false);\n    cin.tie(nullptr);\n    return 0;\n}\n',
            TRUE,
            TRUE,
            12
        ),
        (
            'C++ 20 With O2',
            'GCC g++ 20 (-O2)',
            '/usr/bin/g++ -DONLINE_JUDGE -O2 -std=c++20 {src} -o {exe}',
            E'#include <iostream>\nusing namespace std;\n\nint main() {\n    ios::sync_with_stdio(false);\n    cin.tie(nullptr);\n    return 0;\n}\n',
            TRUE,
            TRUE,
            17
        ),
        (
            'C 11 With O2',
            'GCC gcc 11 (-O2)',
            '/usr/bin/gcc -DONLINE_JUDGE -O2 -std=c11 {src} -o {exe} -lm',
            E'#include <stdio.h>\n\nint main(void) {\n    return 0;\n}\n',
            FALSE,
            TRUE,
            22
        )
    )
    INSERT INTO language (name, description, compile_command, starter_code, is_spj, is_enabled, sort_order)
    SELECT c.* FROM catalog c
    LEFT JOIN language l ON l.name = c.name
    WHERE (l.description, l.compile_command, l.starter_code, l.is_spj, l.is_enabled, l.sort_order)
       IS DISTINCT FROM (c.description, c.compile_command, c.starter_code, c.is_spj, c.is_enabled, c.sort_order)
    -- Preserve the original seven seed IDs when initializing an empty catalog.
    ORDER BY c.name IN ('C++ 11', 'C++ 11 With O2', 'C++ 17 With O2', 'C++ 20 With O2', 'C 11 With O2'),
             c.sort_order
    ON CONFLICT (name) DO UPDATE
    SET description = EXCLUDED.description, compile_command = EXCLUDED.compile_command,
        starter_code = EXCLUDED.starter_code, is_spj = EXCLUDED.is_spj,
        is_enabled = EXCLUDED.is_enabled, sort_order = EXCLUDED.sort_order
    WHERE (language.description, language.compile_command, language.starter_code,
           language.is_spj, language.is_enabled, language.sort_order)
       IS DISTINCT FROM (EXCLUDED.description, EXCLUDED.compile_command, EXCLUDED.starter_code,
                         EXCLUDED.is_spj, EXCLUDED.is_enabled, EXCLUDED.sort_order);
    GET DIAGNOSTICS changed_languages = ROW_COUNT;

    WITH aliases AS (
        SELECT old.id AS old_id, canonical.id AS canonical_id
        FROM language old
        JOIN language canonical ON canonical.name =
            alias_map ->> lower(btrim(regexp_replace(old.name, '\s+', ' ', 'g')))
        WHERE old.id <> canonical.id
    ), moved_submissions AS (
        UPDATE submission s SET language_id = a.canonical_id
        FROM aliases a WHERE s.language_id = a.old_id
    ), pruned_problems AS (
        DELETE FROM problem_language pl USING aliases a WHERE pl.language_id = a.old_id
        RETURNING pl.problem_id
    ), pruned_contests AS (
        DELETE FROM contest_language cl USING aliases a WHERE cl.language_id = a.old_id
        RETURNING cl.contest_id
    ), disabled_aliases AS (
        UPDATE language l SET is_enabled = FALSE
        FROM aliases a WHERE l.id = a.old_id AND l.is_enabled = TRUE
        RETURNING l.id
    ), checkers AS (
        SELECT id, alias_map ->> lower(btrim(regexp_replace(spj_language, '\s+', ' ', 'g'))) AS canonical
        FROM problem WHERE spj_language IS NOT NULL
    ), normalized_checkers AS (
        UPDATE problem p SET spj_language = c.canonical, judge_version = p.judge_version + 1
        FROM checkers c
        WHERE p.id = c.id AND c.canonical LIKE 'C++ %' AND p.spj_language IS DISTINCT FROM c.canonical
        RETURNING p.id
    ), affected_epochs(scope, entity_id) AS (
        SELECT 'languages_global', 0::bigint
        WHERE changed_languages > 0 OR EXISTS (SELECT 1 FROM disabled_aliases)
        UNION
        SELECT 'problem_detail', problem_id FROM pruned_problems
        UNION
        SELECT 'problem_detail', id FROM normalized_checkers
        UNION
        SELECT 'problem_detail', problem_id FROM problem_language WHERE language_id = ANY(restored_ids)
        UNION
        SELECT 'contest_detail', contest_id FROM pruned_contests
        UNION
        SELECT 'contest_detail', contest_id FROM contest_language WHERE language_id = ANY(restored_ids)
    )
    INSERT INTO cache_epoch (scope, entity_id)
    SELECT scope, entity_id FROM affected_epochs ORDER BY scope, entity_id
    ON CONFLICT (scope, entity_id) DO UPDATE
    SET version = cache_epoch.version + 1, updated_at = NOW();
END;
$$;
