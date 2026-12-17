-- ============================================================================
-- Rhenium Legacy Media URL Rewrite Script (PostgreSQL 16+)
--
-- Rewrites legacy DOJ image URLs to Rhenium API media paths atomically:
--   /api/p/problem/upload/  ->  /api/uploads/problem/
--   /api/c/contest/upload/  ->  /api/uploads/contest/
--   /api/u/issue/upload/    ->  /api/uploads/issue/
--
-- Safe & idempotent: re-running after migration touches 0 rows.
-- If your legacy DB also contains absolute URLs (e.g. https://old-domain/api/...),
-- use `rewrite_media_urls.py --legacy-origin https://old-domain` instead.
-- ============================================================================

BEGIN;

UPDATE problem
SET
    description = replace(replace(replace(description, '/api/p/problem/upload/', '/api/uploads/problem/'), '/api/c/contest/upload/', '/api/uploads/contest/'), '/api/u/issue/upload/', '/api/uploads/issue/'),
    input_desc  = replace(replace(replace(input_desc,  '/api/p/problem/upload/', '/api/uploads/problem/'), '/api/c/contest/upload/', '/api/uploads/contest/'), '/api/u/issue/upload/', '/api/uploads/issue/'),
    output_desc = replace(replace(replace(output_desc, '/api/p/problem/upload/', '/api/uploads/problem/'), '/api/c/contest/upload/', '/api/uploads/contest/'), '/api/u/issue/upload/', '/api/uploads/issue/'),
    hint        = replace(replace(replace(hint,        '/api/p/problem/upload/', '/api/uploads/problem/'), '/api/c/contest/upload/', '/api/uploads/contest/'), '/api/u/issue/upload/', '/api/uploads/issue/')
WHERE
       description LIKE '%/api/p/problem/upload/%' OR description LIKE '%/api/c/contest/upload/%' OR description LIKE '%/api/u/issue/upload/%'
    OR input_desc  LIKE '%/api/p/problem/upload/%' OR input_desc  LIKE '%/api/c/contest/upload/%' OR input_desc  LIKE '%/api/u/issue/upload/%'
    OR output_desc LIKE '%/api/p/problem/upload/%' OR output_desc LIKE '%/api/c/contest/upload/%' OR output_desc LIKE '%/api/u/issue/upload/%'
    OR hint        LIKE '%/api/p/problem/upload/%' OR hint        LIKE '%/api/c/contest/upload/%' OR hint        LIKE '%/api/u/issue/upload/%';

UPDATE contest
SET description = replace(replace(replace(description, '/api/p/problem/upload/', '/api/uploads/problem/'), '/api/c/contest/upload/', '/api/uploads/contest/'), '/api/u/issue/upload/', '/api/uploads/issue/')
WHERE description LIKE '%/api/p/problem/upload/%'
   OR description LIKE '%/api/c/contest/upload/%'
   OR description LIKE '%/api/u/issue/upload/%';

UPDATE contest_notification
SET content = replace(replace(replace(content, '/api/p/problem/upload/', '/api/uploads/problem/'), '/api/c/contest/upload/', '/api/uploads/contest/'), '/api/u/issue/upload/', '/api/uploads/issue/')
WHERE content LIKE '%/api/p/problem/upload/%'
   OR content LIKE '%/api/c/contest/upload/%'
   OR content LIKE '%/api/u/issue/upload/%';

UPDATE contest_clarification_message
SET content = replace(replace(replace(content, '/api/p/problem/upload/', '/api/uploads/problem/'), '/api/c/contest/upload/', '/api/uploads/contest/'), '/api/u/issue/upload/', '/api/uploads/issue/')
WHERE content LIKE '%/api/p/problem/upload/%'
   OR content LIKE '%/api/c/contest/upload/%'
   OR content LIKE '%/api/u/issue/upload/%';

UPDATE notice
SET content = replace(replace(replace(content, '/api/p/problem/upload/', '/api/uploads/problem/'), '/api/c/contest/upload/', '/api/uploads/contest/'), '/api/u/issue/upload/', '/api/uploads/issue/')
WHERE content LIKE '%/api/p/problem/upload/%'
   OR content LIKE '%/api/c/contest/upload/%'
   OR content LIKE '%/api/u/issue/upload/%';

UPDATE issue
SET description = replace(replace(replace(description, '/api/p/problem/upload/', '/api/uploads/problem/'), '/api/c/contest/upload/', '/api/uploads/contest/'), '/api/u/issue/upload/', '/api/uploads/issue/')
WHERE description LIKE '%/api/p/problem/upload/%'
   OR description LIKE '%/api/c/contest/upload/%'
   OR description LIKE '%/api/u/issue/upload/%';

UPDATE issue_comment
SET content = replace(replace(replace(content, '/api/p/problem/upload/', '/api/uploads/problem/'), '/api/c/contest/upload/', '/api/uploads/contest/'), '/api/u/issue/upload/', '/api/uploads/issue/')
WHERE content LIKE '%/api/p/problem/upload/%'
   OR content LIKE '%/api/c/contest/upload/%'
   OR content LIKE '%/api/u/issue/upload/%';

UPDATE user_account
SET avatar_url = replace(replace(replace(avatar_url, '/api/p/problem/upload/', '/api/uploads/problem/'), '/api/c/contest/upload/', '/api/uploads/contest/'), '/api/u/issue/upload/', '/api/uploads/issue/')
WHERE avatar_url LIKE '%/api/p/problem/upload/%'
   OR avatar_url LIKE '%/api/c/contest/upload/%'
   OR avatar_url LIKE '%/api/u/issue/upload/%';

COMMIT;
