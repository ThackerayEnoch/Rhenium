mod queries;

pub use queries::{
    load_auth_entry_state, load_authoritative_user_rbac, load_authz_projection, load_contest_authz,
};
pub use sqlx::PgConnection;

use rhenium_core::{ContestId, IssueId, ProblemId, SubmissionId, UserId, UtcDateTime};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct AuthEntryState {
    pub session_epoch: i64,
    pub user_authz_epoch: i64,
    pub rbac_epoch: i64,
    pub expire_at: Option<UtcDateTime>,
    pub must_change_initial_password: bool,
}

impl AuthEntryState {
    pub fn scopes(user: UserId) -> [(&'static str, i64); 3] {
        [
            ("user_session", user.get()),
            ("user_authz", user.get()),
            ("rbac_global", 0),
        ]
    }

    pub fn epochs(&self) -> Vec<i64> {
        vec![self.session_epoch, self.user_authz_epoch, self.rbac_epoch]
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct AuthoritativeUserRbac {
    pub session_epoch: i64,
    pub is_disabled: bool,
    pub expire_at: Option<UtcDateTime>,
    pub roles: Vec<String>,
    pub perms: Vec<String>,
}

impl AuthoritativeUserRbac {
    pub fn active_at(&self, now: UtcDateTime) -> bool {
        !self.is_disabled && self.expire_at.is_none_or(|expiry| expiry > now)
    }
}

#[derive(Clone, Copy)]
pub enum AuthzResource {
    Issue(IssueId),
    Problem(ProblemId),
    Contest(ContestId),
    Submission(SubmissionId),
}

impl AuthzResource {
    pub fn id(self) -> i64 {
        match self {
            Self::Issue(id) => id.get(),
            Self::Problem(id) => id.get(),
            Self::Contest(id) => id.get(),
            Self::Submission(id) => id.get(),
        }
    }
}

#[derive(Debug, sqlx::FromRow)]
pub struct AuthzProjection {
    pub epochs: Vec<i64>,
    pub expire_at: Option<UtcDateTime>,
    pub start_time: Option<UtcDateTime>,
    pub end_time: Option<UtcDateTime>,
    pub problem_id: Option<ProblemId>,
    pub author_id: Option<UserId>,
    pub contest_id: Option<ContestId>,
}

impl AuthzProjection {
    pub fn epoch_tuple(&self, evaluated_at_ms: i64) -> Vec<i64> {
        let mut tuple = self.epochs.clone();
        tuple.push(i64::from(self.author_id.is_some()));
        tuple.push(match self.boundaries_ms() {
            [_, Some(start), _] if evaluated_at_ms < start => 0,
            [_, _, Some(end)] if evaluated_at_ms < end => 1,
            [_, Some(_), Some(_)] => 2,
            _ => -1,
        });
        tuple
    }

    pub fn boundaries_ms(&self) -> [Option<i64>; 3] {
        [self.expire_at, self.start_time, self.end_time].map(|time| {
            time.map(|value| {
                value
                    .into_inner()
                    .unix_timestamp_nanos()
                    .div_euclid(1_000_000) as i64
            })
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct ContestAuthzFacts {
    pub creator_id: UserId,
    pub access_mode: String,
    pub is_visible: bool,
    pub start_time: UtcDateTime,
    pub end_time: UtcDateTime,
    pub hide_admin_in_rank: bool,
    pub open_case_result: bool,
    pub code_share: bool,
    pub enrolled: bool,
    pub collaborator: bool,
}
