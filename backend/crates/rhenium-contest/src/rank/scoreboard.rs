use std::collections::{HashMap, HashSet};

use rhenium_core::{JudgeStatus, ProblemId, SubmissionId, UserId, UtcDateTime};

use super::dto::{RankCellDto, RankProblemDto, RankRowDto};

#[derive(Debug, Clone, Copy, sqlx::FromRow)]
pub struct RankSubmission {
    pub id: SubmissionId,
    pub user_id: UserId,
    pub problem_id: ProblemId,
    pub status: i16,
    pub created_at: UtcDateTime,
}

pub fn compute_acm_scoreboard(
    start_time: UtcDateTime,
    end_time: UtcDateTime,
    problems: &[RankProblemDto],
    participants: &[UserId],
    submissions: &[RankSubmission],
    excluded: &HashSet<UserId>,
) -> Vec<RankRowDto> {
    let positions: HashMap<_, _> = problems
        .iter()
        .enumerate()
        .map(|(index, problem)| (problem.problem_id, index))
        .collect();
    let empty_row = |user_id| RankRowDto {
        user_id,
        username: String::new(),
        nickname: String::new(),
        solved_count: 0,
        total_penalty_mins: 0,
        last_ac_at: None,
        problems: vec![RankCellDto::default(); problems.len()],
    };
    let mut rows: HashMap<_, _> = participants
        .iter()
        .copied()
        .filter(|user| !excluded.contains(user))
        .map(|user| (user, empty_row(user)))
        .collect();
    let mut ordered: Vec<_> = submissions
        .iter()
        .filter(|sub| {
            sub.created_at >= start_time
                && sub.created_at <= end_time
                && !excluded.contains(&sub.user_id)
                && positions.contains_key(&sub.problem_id)
        })
        .collect();
    ordered.sort_unstable_by_key(|sub| (sub.created_at, sub.id));
    let mut first_bloods = HashSet::new();
    for sub in ordered {
        let Some(&position) = positions.get(&sub.problem_id) else {
            continue;
        };
        let row = rows
            .entry(sub.user_id)
            .or_insert_with(|| empty_row(sub.user_id));
        let cell = &mut row.problems[position];
        if cell.is_solved {
            continue;
        }
        match JudgeStatus::from_i16(sub.status) {
            Some(JudgeStatus::Accepted) => {
                let elapsed = (sub.created_at.into_inner() - start_time.into_inner())
                    .whole_minutes()
                    .max(0);
                cell.is_solved = true;
                cell.solved_submission_id = Some(sub.id);
                cell.solved_time_mins = Some(elapsed);
                cell.is_first_blood = first_bloods.insert(sub.problem_id);
                row.solved_count = row.solved_count.saturating_add(1);
                let penalty = elapsed.saturating_add(cell.wrong_tries.saturating_mul(20));
                row.total_penalty_mins = row.total_penalty_mins.saturating_add(penalty);
                row.last_ac_at = Some(sub.created_at);
            }
            Some(
                JudgeStatus::WrongAnswer
                | JudgeStatus::TimeLimitExceeded
                | JudgeStatus::MemoryLimitExceeded
                | JudgeStatus::RuntimeError
                | JudgeStatus::PresentationError,
            ) => cell.wrong_tries = cell.wrong_tries.saturating_add(1),
            _ => {}
        }
    }
    let mut rows: Vec<_> = rows.into_values().collect();
    rows.sort_unstable_by_key(|row| {
        (
            std::cmp::Reverse(row.solved_count),
            row.total_penalty_mins,
            row.last_ac_at,
            row.user_id,
        )
    });
    rows
}
