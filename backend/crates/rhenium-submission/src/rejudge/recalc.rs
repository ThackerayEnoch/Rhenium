use rhenium_core::{AppError, AppResult, ProblemId, UserId};
use sqlx::{Postgres, Transaction};

pub(super) async fn recompute(
    tx: &mut Transaction<'_, Postgres>,
    problems: &[ProblemId],
    users: &[UserId],
    pair_users: &[UserId],
    pair_problems: &[ProblemId],
) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO problem_statistics (problem_id, submission_count, ac_count, wa_count, tle_count,
                                          mle_count, re_count, ce_count, other_count)
         SELECT p.id, COUNT(*) FILTER (WHERE s.status NOT IN (5,6,7,10)),
                COUNT(*) FILTER (WHERE s.status = 0), COUNT(*) FILTER (WHERE s.status = -1),
                COUNT(*) FILTER (WHERE s.status = 1), COUNT(*) FILTER (WHERE s.status = 2),
                COUNT(*) FILTER (WHERE s.status = 3), COUNT(*) FILTER (WHERE s.status = -2),
                COUNT(*) FILTER (WHERE s.status NOT IN (-2,-1,0,1,2,3,5,6,7,10))
           FROM UNNEST($1::bigint[]) AS p(id) LEFT JOIN submission s ON s.problem_id = p.id
          GROUP BY p.id
         ON CONFLICT (problem_id) DO UPDATE SET submission_count = EXCLUDED.submission_count,
            ac_count = EXCLUDED.ac_count, wa_count = EXCLUDED.wa_count, tle_count = EXCLUDED.tle_count,
            mle_count = EXCLUDED.mle_count, re_count = EXCLUDED.re_count, ce_count = EXCLUDED.ce_count,
            other_count = EXCLUDED.other_count, updated_at = NOW()",
    ).bind(problems).execute(&mut **tx).await.map_err(AppError::internal)?;
    sqlx::query(
        "INSERT INTO user_solved_problem (user_id, problem_id, submission_id, is_solved, solved_at)
         SELECT pair.user_id, pair.problem_id, first_ac.id, COALESCE(facts.is_solved, FALSE), first_ac.created_at
           FROM UNNEST($1::bigint[], $2::bigint[]) AS pair(user_id, problem_id)
           CROSS JOIN LATERAL (
                 SELECT BOOL_OR(status = 0) AS is_solved FROM submission
                  WHERE user_id = pair.user_id AND problem_id = pair.problem_id
           ) AS facts
           LEFT JOIN LATERAL (
                 SELECT id, created_at FROM submission
                  WHERE user_id = pair.user_id AND problem_id = pair.problem_id AND status = 0
                  ORDER BY created_at, id LIMIT 1
           ) AS first_ac ON TRUE
         ON CONFLICT (user_id, problem_id) DO UPDATE SET submission_id = EXCLUDED.submission_id,
             is_solved = EXCLUDED.is_solved, solved_at = EXCLUDED.solved_at",
    ).bind(pair_users).bind(pair_problems).execute(&mut **tx).await.map_err(AppError::internal)?;
    sqlx::query(
        "INSERT INTO user_statistics (user_id, submission_count, ac_count, solved_count, last_solved_at)
         WITH submission_counts AS (
             SELECT user_id, COUNT(*) FILTER (WHERE status NOT IN (5,6,7,10)) AS submitted,
                    COUNT(*) FILTER (WHERE status = 0) AS accepted
               FROM submission WHERE user_id = ANY($1) GROUP BY user_id
         ), solved_counts AS (
             SELECT user_id, COUNT(*) FILTER (WHERE is_solved) AS solved,
                    MAX(solved_at) FILTER (WHERE is_solved) AS last_solved
               FROM user_solved_problem WHERE user_id = ANY($1) GROUP BY user_id
         )
         SELECT users.id, COALESCE(s.submitted, 0), COALESCE(s.accepted, 0), COALESCE(p.solved, 0), p.last_solved
           FROM UNNEST($1::bigint[]) AS users(id)
           LEFT JOIN submission_counts s ON s.user_id = users.id
           LEFT JOIN solved_counts p ON p.user_id = users.id
         ON CONFLICT (user_id) DO UPDATE SET submission_count = EXCLUDED.submission_count,
             ac_count = EXCLUDED.ac_count, solved_count = EXCLUDED.solved_count,
             last_solved_at = EXCLUDED.last_solved_at, updated_at = NOW()",
    ).bind(users).execute(&mut **tx).await.map_err(AppError::internal)?;
    Ok(())
}
