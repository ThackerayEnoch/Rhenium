use std::collections::{BTreeMap, BTreeSet, HashMap};

use rhenium_auth::{perm, AuthSession, PolicyGuard};
use rhenium_core::{AppError, AppResult};
use rhenium_infra::db::PgPool;
use serde_json::Value;

use super::dto::OperationLogDto;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Entity {
    Problem,
    Contest,
    ContestNotification,
    ContestClarification,
    User,
    Role,
    Tag,
    Notice,
    Issue,
}

impl Entity {
    fn kind(self) -> &'static str {
        match self {
            Self::Problem => "题目",
            Self::Contest => "比赛",
            Self::ContestNotification => "比赛公告",
            Self::ContestClarification => "比赛答疑",
            Self::User => "用户",
            Self::Role => "角色",
            Self::Tag => "标签",
            Self::Notice => "站点公告",
            Self::Issue => "工单",
        }
    }

    async fn lookup(
        self,
        pool: &PgPool,
        actor: &AuthSession,
        ids: Vec<i64>,
    ) -> AppResult<Vec<Named>> {
        let sql = match self {
            Self::Problem => "SELECT id, title AS name, display_id FROM problem WHERE id = ANY($1)",
            Self::Contest => "SELECT id, title AS name FROM contest WHERE id = ANY($1)",
            Self::ContestNotification => {
                "SELECT id, title AS name FROM contest_notification WHERE id = ANY($1)"
            }
            Self::ContestClarification => {
                // Enforce contest authorization within the query that selects private titles.
                return sqlx::query_as(
                    "SELECT t.id, t.title AS name FROM contest_clarification_thread t
                     JOIN contest c ON c.id = t.contest_id
                     WHERE t.id = ANY($1) AND ($2 OR c.creator_id = $3 OR EXISTS (
                       SELECT 1 FROM contest_collaborator cc
                       WHERE cc.contest_id = c.id AND cc.user_id = $3
                     ))",
                )
                .bind(ids)
                .bind(
                    PolicyGuard::has_permission(actor, perm::CONTEST_VIEW_ALL)
                        || PolicyGuard::has_permission(actor, perm::CONTEST_UPDATE_ALL),
                )
                .bind(actor.user_id)
                .fetch_all(pool)
                .await
                .map_err(AppError::internal);
            }
            Self::User => {
                "SELECT id, COALESCE(NULLIF(BTRIM(nickname), ''), username) AS name
                           FROM user_account WHERE id = ANY($1)"
            }
            Self::Role => "SELECT id, name FROM role WHERE id = ANY($1)",
            Self::Tag => "SELECT id, name FROM tag WHERE id = ANY($1)",
            Self::Notice => "SELECT id, title AS name FROM notice WHERE id = ANY($1)",
            Self::Issue => "SELECT id, title AS name FROM issue WHERE id = ANY($1)",
        };
        sqlx::query_as(sql)
            .bind(ids)
            .fetch_all(pool)
            .await
            .map_err(AppError::internal)
    }
}

#[derive(sqlx::FromRow)]
struct Named {
    id: i64,
    name: String,
    #[sqlx(default)]
    display_id: Option<String>,
}

#[derive(sqlx::FromRow)]
struct Testcase {
    id: i64,
    sort_order: i32,
    problem_id: i64,
    problem_display_id: Option<String>,
    problem_title: Option<String>,
}

#[derive(Default)]
struct Labels {
    entities: BTreeMap<Entity, HashMap<i64, Named>>,
    testcases: HashMap<i64, Testcase>,
}

impl Labels {
    fn named(&self, entity: Entity, id: Option<i64>) -> Option<&Named> {
        self.entities.get(&entity)?.get(&id?)
    }

    fn entity(&self, entity: Entity, id: Option<i64>) -> String {
        let kind = entity.kind();
        let Some(row) = self.named(entity, id) else {
            return by_id(kind, id);
        };
        match entity {
            Entity::Problem => problem_label(row.id, row.display_id.as_deref(), Some(&row.name)),
            Entity::User => format!("{kind} {} (#{})", row.name, row.id),
            Entity::Role | Entity::Tag => format!("{kind} {}", row.name),
            _ => format!("{kind} #{} {}", row.id, row.name),
        }
    }

    fn testcase(&self, id: Option<i64>) -> String {
        if let Some(row) = id.and_then(|id| self.testcases.get(&id)) {
            let seq = i64::from(row.sort_order) + 1;
            let problem = problem_label(
                row.problem_id,
                row.problem_display_id.as_deref(),
                row.problem_title.as_deref(),
            );
            return format!("测试点 #{seq}（{problem}）");
        }
        by_id("测试点", id)
    }
}

fn by_id(kind: &str, id: Option<i64>) -> String {
    id.map_or_else(|| kind.to_owned(), |id| format!("{kind} #{id}"))
}

fn problem_label(id: i64, display_id: Option<&str>, title: Option<&str>) -> String {
    let identifier = display_id
        .filter(|display| !display.trim().is_empty())
        .map_or_else(|| id.to_string(), str::to_owned);
    match title {
        Some(title) => format!("题目 #{identifier} {title}"),
        None => format!("题目 #{identifier}"),
    }
}

enum Target<'a> {
    Entity(Entity, Option<i64>),
    Testcase(Option<i64>),
    ProblemTestcases(Option<i64>),
    ContestProblem(Option<i64>, Option<i64>),
    UserRelated(&'static str, Option<i64>),
    RolePermissions(Option<i64>),
    Plain(&'static str, Option<i64>),
    Stuck(Option<u64>),
    Config(Option<&'a str>),
}

impl<'a> Target<'a> {
    fn parse(
        kind: Option<&str>,
        id: Option<i64>,
        operation: &str,
        summary: Option<&str>,
        detail: Option<&'a Value>,
    ) -> Option<Self> {
        let kind = kind?.to_ascii_lowercase();
        let target = match kind.as_str() {
            "problem"
                if matches!(
                    (operation, summary),
                    ("IMPORT", Some("批量导入测试点")) | ("UPDATE", Some("调整测试点顺序"))
                ) =>
            {
                Self::ProblemTestcases(id)
            }
            "problem" => Self::Entity(Entity::Problem, id),
            "testcase" | "problem_testcase" | "problem_case" => Self::Testcase(id),
            "contest" => Self::Entity(Entity::Contest, id),
            "contest_problem" => Self::ContestProblem(
                id,
                detail
                    .and_then(|v| v.pointer("/scope/problem_id"))
                    .and_then(Value::as_i64),
            ),
            "contest_notification" => Self::Entity(Entity::ContestNotification, id),
            "contest_clarification" => Self::Entity(Entity::ContestClarification, id),
            "user" | "user_account" => Self::Entity(Entity::User, id),
            "user_ip_strategy" => Self::UserRelated("用户 IP 策略", id),
            "user_role" => Self::UserRelated("用户角色", id),
            "online_session" => Self::UserRelated("在线会话", id),
            "role" => Self::Entity(Entity::Role, id),
            "role_permission" => Self::RolePermissions(id),
            "tag" => Self::Entity(Entity::Tag, id),
            "notice" => Self::Entity(Entity::Notice, id),
            "issue" => Self::Entity(Entity::Issue, id),
            "issue_comment" => Self::Plain("工单评论", id),
            "submission" => Self::Plain("提交", id),
            "stuck_submissions" => Self::Stuck(
                detail
                    .and_then(|v| v.get("total_count"))
                    .and_then(Value::as_u64),
            ),
            "system_config" | "config" => Self::Config(
                detail
                    .and_then(|v| v.get("key"))
                    .and_then(Value::as_str)
                    .filter(|key| !key.is_empty()),
            ),
            "system_error_log" => Self::Plain("系统异常", id),
            "problem_image" => Self::Plain("题目图片", id),
            "contest_image" => Self::Plain("比赛图片", id),
            "upload" => Self::Plain("上传文件", id),
            _ => return None,
        };
        Some(target)
    }

    fn entity_ids(&self) -> impl Iterator<Item = (Entity, i64)> {
        let (primary, secondary) = match *self {
            Self::Entity(entity, id) => (id.map(|id| (entity, id)), None),
            Self::ProblemTestcases(id) => (id.map(|id| (Entity::Problem, id)), None),
            Self::ContestProblem(contest, problem) => (
                contest.map(|id| (Entity::Contest, id)),
                problem.map(|id| (Entity::Problem, id)),
            ),
            Self::UserRelated(_, id) => (id.map(|id| (Entity::User, id)), None),
            Self::RolePermissions(id) => (id.map(|id| (Entity::Role, id)), None),
            _ => (None, None),
        };
        primary.into_iter().chain(secondary)
    }

    fn label(&self, labels: &Labels) -> String {
        match *self {
            Self::Entity(entity, id) => labels.entity(entity, id),
            Self::Testcase(id) => labels.testcase(id),
            Self::ProblemTestcases(id) => {
                format!("{} 的测试点", labels.entity(Entity::Problem, id))
            }
            Self::ContestProblem(contest, problem) => {
                let contest = labels.entity(Entity::Contest, contest);
                if problem.is_some() {
                    format!("{contest} · {}", labels.entity(Entity::Problem, problem))
                } else {
                    contest
                }
            }
            Self::UserRelated(kind, id) => match labels.named(Entity::User, id) {
                Some(user) => format!("{kind}（{} #{}）", user.name, user.id),
                None => by_id(kind, id),
            },
            Self::RolePermissions(id) => match labels.named(Entity::Role, id) {
                Some(role) => format!("角色 {} 的权限", role.name),
                None => by_id("角色权限", id),
            },
            Self::Plain(kind, id) => by_id(kind, id),
            Self::Stuck(Some(count)) => format!("全部卡住提交（{count} 条）"),
            Self::Stuck(None) => "全部卡住提交".to_owned(),
            Self::Config(Some(key)) => format!("系统配置（{key}）"),
            Self::Config(None) => "系统配置".to_owned(),
        }
    }
}

pub(super) async fn enrich(
    pool: &PgPool,
    actor: &AuthSession,
    rows: &mut [OperationLogDto],
) -> AppResult<()> {
    let targets: Vec<_> = rows
        .iter()
        .map(|row| {
            Target::parse(
                row.target_type.as_deref(),
                row.target_id,
                &row.op_type,
                row.summary.as_deref(),
                row.detail.as_ref(),
            )
        })
        .collect();
    let mut ids = BTreeMap::<Entity, BTreeSet<i64>>::new();
    let mut testcase_ids = BTreeSet::new();
    for target in targets.iter().flatten() {
        for (entity, id) in target.entity_ids() {
            ids.entry(entity).or_default().insert(id);
        }
        if let Target::Testcase(Some(id)) = target {
            testcase_ids.insert(*id);
        }
    }
    let mut labels = Labels::default();
    for (entity, ids) in ids {
        let names = entity
            .lookup(pool, actor, ids.into_iter().collect())
            .await?;
        labels
            .entities
            .insert(entity, names.into_iter().map(|row| (row.id, row)).collect());
    }
    if !testcase_ids.is_empty() {
        let cases: Vec<Testcase> = sqlx::query_as(
            "SELECT pc.id, pc.sort_order, pc.problem_id,
                    p.display_id AS problem_display_id, p.title AS problem_title
             FROM problem_case pc LEFT JOIN problem p ON p.id = pc.problem_id WHERE pc.id = ANY($1)",
        )
        .bind(testcase_ids.into_iter().collect::<Vec<_>>())
        .fetch_all(pool)
        .await
        .map_err(AppError::internal)?;
        labels.testcases = cases.into_iter().map(|row| (row.id, row)).collect();
    }
    // Compute labels before taking mutable row references, as config keys borrow the details.
    let labels: Vec<_> = targets
        .into_iter()
        .map(|target| target.map(|target| target.label(&labels)))
        .collect();
    for (row, label) in rows.iter_mut().zip(labels) {
        row.target_label = label;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn audit_target_labels_use_actual_writer_shapes_and_missing_fallbacks() {
        let mut labels = Labels::default();
        labels.entities.insert(
            Entity::Problem,
            HashMap::from([(
                10,
                Named {
                    id: 10,
                    name: "Sorting".into(),
                    display_id: Some("A001".into()),
                },
            )]),
        );
        labels.entities.insert(
            Entity::User,
            HashMap::from([(
                11,
                Named {
                    id: 11,
                    name: "Student".into(),
                    display_id: None,
                },
            )]),
        );
        for (kind, id, op, summary, detail, expected) in [
            (
                "PROBLEM",
                Some(10),
                "REJUDGE",
                None,
                None,
                "题目 #A001 Sorting",
            ),
            (
                "problem",
                Some(10),
                "UPDATE",
                Some("调整测试点顺序"),
                Some(json!({"count":2})),
                "题目 #A001 Sorting 的测试点",
            ),
            (
                "problem",
                Some(10),
                "IMPORT",
                Some("批量导入测试点"),
                Some(json!({"mode":"append","count":2})),
                "题目 #A001 Sorting 的测试点",
            ),
            ("TESTCASE", Some(10), "DELETE", None, None, "测试点 #10"),
            (
                "CONTEST_NOTIFICATION",
                Some(4),
                "DELETE",
                None,
                None,
                "比赛公告 #4",
            ),
            ("USER", Some(11), "UPDATE", None, None, "用户 Student (#11)"),
            (
                "user_ip_strategy",
                Some(11),
                "UPDATE",
                None,
                None,
                "用户 IP 策略（Student #11）",
            ),
            (
                "role_permission",
                Some(5),
                "UPDATE",
                None,
                None,
                "角色权限 #5",
            ),
            ("ISSUE", Some(3), "DELETE", None, None, "工单 #3"),
            (
                "stuck_submissions",
                None,
                "REJUDGE",
                None,
                Some(json!({"total_count":0})),
                "全部卡住提交（0 条）",
            ),
            (
                "system_config",
                None,
                "system_config.update",
                None,
                Some(json!({"key":"site.basic"})),
                "系统配置（site.basic）",
            ),
        ] {
            let target = Target::parse(Some(kind), id, op, summary, detail.as_ref()).unwrap();
            assert_eq!(target.label(&labels), expected);
        }
    }
}
