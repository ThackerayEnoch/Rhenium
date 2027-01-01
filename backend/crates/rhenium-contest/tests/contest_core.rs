use std::{collections::HashSet, path::PathBuf, time::Duration};

use axum::{
    body::{to_bytes, Body},
    extract::FromRef,
    http::{header::CONTENT_TYPE, Method, Request, StatusCode},
    Router,
};
use rhenium_auth::{perm, AuthSession};
use rhenium_contest::{
    admin_routes,
    clarification::reply_as_admin,
    compute_acm_scoreboard,
    contest::{
        validate_contest, validate_language_intersection, validate_lineup, ContestLineupEntry,
        SaveContestRequest,
    },
    contest_authenticated_routes, contest_optional_routes,
    rank::{RankProblemDto, RankSubmission},
    shared::check_content_access,
    upload::{remove_contest_image, store_contest_image},
    upload_authenticated_routes, ContestAccessMode as Mode, ContestPhase as Phase,
    ContestStaffRole as Staff,
};
use rhenium_core::{
    AppError, ErrorCode, JudgeStatus, ProblemId, SubmissionId, UserId, UtcDateTime,
};
use rhenium_infra::{
    cache::CacheClient,
    db::PgPool,
    storage::{StoragePaths, UploadCategory},
};
use sqlx::postgres::PgPoolOptions;
use tower::ServiceExt;

fn user(id: i64) -> UserId {
    UserId::new(id).unwrap_or(UserId(std::num::NonZeroI64::MIN))
}

fn problem(id: i64) -> ProblemId {
    ProblemId::new(id).unwrap_or(ProblemId(std::num::NonZeroI64::MIN))
}

fn at(seconds: i64) -> UtcDateTime {
    UtcDateTime::from_unix_timestamp(seconds)
        .unwrap_or(UtcDateTime::from_offset(time::OffsetDateTime::UNIX_EPOCH))
}

fn session(id: i64, roles: &[&str], permissions: &[&str]) -> AuthSession {
    AuthSession {
        user_id: user(id),
        username: format!("contestant-{id}"),
        roles: roles.iter().map(|role| (*role).to_owned()).collect(),
        perms: permissions
            .iter()
            .map(|permission| (*permission).to_owned())
            .collect(),
        login_at: None,
        login_ip: None,
    }
}

fn business_code(error: AppError) -> ErrorCode {
    match error {
        AppError::Business { code, .. } => code,
        AppError::Internal(_) => ErrorCode::InternalError,
    }
}

#[test]
fn phase_boundaries_and_staff_roles() {
    for (now, phase) in [
        (9, Phase::Upcoming),
        (10, Phase::Running),
        (19, Phase::Running),
        (20, Phase::Ended),
    ] {
        assert_eq!(Phase::at(at(now), at(10), at(20)), phase);
    }
    let creator = user(1);
    let viewer = session(2, &[], &[perm::CONTEST_VIEW_ALL]);
    for (actor, collaborator, role) in [
        (
            session(1, &[], &[perm::CONTEST_UPDATE]),
            false,
            Staff::FullManage,
        ),
        (session(1, &[], &[]), false, Staff::None),
        (
            session(2, &[], &[perm::CONTEST_UPDATE_ALL]),
            false,
            Staff::FullManage,
        ),
        (
            session(2, &[rhenium_auth::role::SYSADMIN], &[]),
            false,
            Staff::FullManage,
        ),
        (session(2, &[], &[perm::CONTEST_UPDATE]), false, Staff::None),
        (viewer.clone(), false, Staff::Viewer),
        (viewer, true, Staff::Collaborator),
    ] {
        assert_eq!(Staff::resolve(Some(&actor), creator, collaborator), role);
    }
    assert!(Staff::FullManage.can_edit_core() && Staff::FullManage.can_manage());
    assert!(!Staff::Collaborator.can_edit_core() && Staff::Collaborator.can_manage());
    assert!(!Staff::Viewer.can_edit_core() && !Staff::Viewer.can_manage());
}

#[test]
fn content_access_covers_visibility_phase_mode_and_enrollment() {
    for mode in [Mode::Public, Mode::Protected, Mode::Private] {
        for phase in [Phase::Upcoming, Phase::Running, Phase::Ended] {
            assert_content_access(mode, phase, false);
            assert_content_access(mode, phase, true);
        }
    }
}

fn assert_content_access(mode: Mode, phase: Phase, visible: bool) {
    for staff in [Staff::FullManage, Staff::Collaborator, Staff::Viewer] {
        assert!(check_content_access(visible, mode, phase, staff, true, false).is_ok());
    }
    for (session, enrolled) in [(false, false), (true, false), (true, true)] {
        let expected = match (visible, mode, phase, session, enrolled) {
            (false, ..) => Some(ErrorCode::ContestNotFound),
            (true, Mode::Public, Phase::Ended, ..) => None,
            (_, _, _, false, _) => Some(ErrorCode::AuthUnauthorized),
            (_, _, _, _, false) => Some(ErrorCode::ContestAccessDenied),
            (_, _, Phase::Upcoming, ..) => Some(ErrorCode::ContestNotStarted),
            _ => None,
        };
        assert_eq!(
            check_content_access(visible, mode, phase, Staff::None, session, enrolled)
                .err()
                .map(business_code),
            expected
        );
    }
}

fn lineup_entry(id: i64, seq: i32) -> ContestLineupEntry {
    ContestLineupEntry {
        problem_id: problem(id),
        display_seq: seq,
        time_limit_ms: Some(100),
        memory_limit_mb: Some(2048),
        stack_limit_mb: Some(16),
    }
}

#[test]
fn rescheduling_keeps_open_clarification_replies_available_to_staff() {
    let now = at(100);
    let upcoming = Phase::at(now, at(110), at(160));
    let running = Phase::at(now, at(90), at(160));
    assert_eq!(upcoming, Phase::Upcoming);
    assert_eq!(running, Phase::Running);
    for role in [Staff::FullManage, Staff::Collaborator] {
        for phase in [upcoming, running, Phase::Ended] {
            assert!(matches!(
                reply_as_admin(role, false, false, phase, 0),
                Ok(true)
            ));
            assert_eq!(
                reply_as_admin(role, false, false, phase, 2)
                    .err()
                    .map(business_code),
                Some(ErrorCode::BadRequest)
            );
        }
    }
    assert_eq!(
        reply_as_admin(Staff::None, true, true, upcoming, 0)
            .err()
            .map(business_code),
        Some(ErrorCode::ContestNotStarted)
    );
    assert_eq!(
        reply_as_admin(Staff::None, true, true, Phase::Ended, 0)
            .err()
            .map(business_code),
        Some(ErrorCode::ContestEnded)
    );
    assert!(matches!(
        reply_as_admin(Staff::None, true, true, running, 0),
        Ok(false)
    ));
    assert_eq!(
        reply_as_admin(Staff::Viewer, false, true, running, 2)
            .err()
            .map(business_code),
        Some(ErrorCode::ClarificationNotFound)
    );
    assert_eq!(
        reply_as_admin(Staff::None, true, false, running, 0)
            .err()
            .map(business_code),
        Some(ErrorCode::ClarificationNotFound)
    );
    assert_eq!(
        check_content_access(false, Mode::Public, running, Staff::None, true, false)
            .err()
            .map(business_code),
        Some(ErrorCode::ContestNotFound)
    );
}

#[test]
fn contest_validation_enforces_password_time_and_text() {
    let mut request = SaveContestRequest {
        title: "题".repeat(128),
        description: None,
        access_mode: "protected".to_owned(),
        password: None,
        is_visible: true,
        hide_admin_in_rank: true,
        open_case_result: false,
        code_share: false,
        start_time: at(1),
        end_time: at(2),
        language_ids: vec![1, 1],
        problems: vec![lineup_entry(1, 0)],
    };
    assert!(validate_contest(&request, false).is_err());
    assert!(validate_contest(&request, true).is_ok());
    for invalid in ["", " \t ", "p\0ass", "p\nass"] {
        request.password = Some(invalid.to_owned());
        assert!(validate_contest(&request, true).is_err());
    }
    request.password = Some("字".repeat(64));
    assert!(validate_contest(&request, false).is_ok());
    request.password = Some("字".repeat(65));
    assert!(validate_contest(&request, false).is_err());
    request.password = Some("p".to_owned());
    request.title.push('题');
    assert!(validate_contest(&request, false).is_err());
    request.title = "contest".to_owned();
    request.start_time = request.end_time;
    assert!(validate_contest(&request, false).is_err());
    request.start_time = at(1);
    request.description = Some("invalid\0description".to_owned());
    assert!(validate_contest(&request, false).is_err());
    request.description = None;
    request.access_mode = "invalid\0mode".to_owned();
    assert!(validate_contest(&request, false).is_err());
    request.access_mode = "protected".to_owned();
    request.language_ids.clear();
    assert_eq!(
        validate_contest(&request, false).err().map(business_code),
        Some(ErrorCode::SubmissionLanguageUnsupported)
    );
}

#[test]
fn lineup_validation_checks_contiguity_distinct_ids_and_overrides() {
    assert!(validate_lineup(&[lineup_entry(2, 1), lineup_entry(1, 0)]).is_ok());
    for entries in [
        vec![],
        vec![lineup_entry(1, 1)],
        vec![lineup_entry(1, 0), lineup_entry(1, 1)],
        vec![lineup_entry(1, 0), lineup_entry(2, 0)],
        vec![ContestLineupEntry {
            time_limit_ms: Some(99),
            ..lineup_entry(1, 0)
        }],
        vec![ContestLineupEntry {
            time_limit_ms: Some(30_001),
            ..lineup_entry(1, 0)
        }],
        vec![ContestLineupEntry {
            memory_limit_mb: Some(2049),
            ..lineup_entry(1, 0)
        }],
        vec![ContestLineupEntry {
            stack_limit_mb: Some(15),
            ..lineup_entry(1, 0)
        }],
    ] {
        assert!(validate_lineup(&entries).is_err());
    }
    let problems = [problem(1), problem(2)];
    assert!(validate_language_intersection(&problems, &HashSet::from(problems)).is_ok());
    assert!(validate_language_intersection(&problems, &HashSet::from([problem(1)])).is_err());
}

fn rank_problem(id: i32) -> RankProblemDto {
    RankProblemDto {
        problem_id: problem(i64::from(id)),
        display_seq: id - 1,
        title: format!("Problem {id}"),
    }
}

fn rank_submission(
    id: i64,
    user_id: i64,
    problem_id: i64,
    status: JudgeStatus,
    seconds: i64,
) -> RankSubmission {
    RankSubmission {
        id: SubmissionId::new(id).unwrap_or(SubmissionId(std::num::NonZeroI64::MIN)),
        user_id: user(user_id),
        problem_id: problem(problem_id),
        status: status.as_i16(),
        created_at: at(seconds),
    }
}

#[test]
fn icpc_scoreboard_respects_verdicts_window_penalty_and_first_blood() {
    let problem_dtos = [1, 2].map(rank_problem);
    use rank_submission as sub;
    use JudgeStatus as J;
    let attempts = [
        sub(1, 1, 1, J::Accepted, 105),
        sub(2, 2, 1, J::Accepted, 106),
        sub(3, 3, 1, J::Accepted, 107),
        sub(4, 4, 1, J::CompileError, 108),
        sub(5, 4, 1, J::SystemError, 109),
        sub(6, 4, 1, J::Pending, 110),
        sub(7, 4, 1, J::Cancelled, 111),
        sub(8, 4, 1, J::SubmittedFailed, 112),
        sub(9, 4, 1, J::WrongAnswer, 113),
        sub(10, 4, 1, J::Accepted, 219),
        sub(11, 4, 1, J::RuntimeError, 220),
        sub(12, 4, 2, J::PresentationError, 222),
        sub(13, 5, 1, J::Accepted, 219),
        sub(14, 6, 1, J::Accepted, 99),
        sub(15, 6, 2, J::Accepted, 301),
        sub(16, 7, 7, J::Accepted, 221),
        sub(17, 8, 1, J::WrongAnswer, 114),
        sub(18, 8, 1, J::Accepted, 218),
        sub(19, 9, 1, J::WrongAnswer, 115),
        sub(20, 9, 1, J::Accepted, 219),
        sub(21, 10, 2, J::Accepted, 300),
    ];
    let participants = [1, 2, 3, 4, 6].map(user);
    let rows = compute_acm_scoreboard(
        at(100),
        at(300),
        &problem_dtos,
        &participants,
        &attempts,
        &HashSet::from([user(1), user(2), user(3)]),
    );
    assert_eq!(
        rows.iter().map(|row| row.user_id).collect::<Vec<_>>(),
        [5, 10, 8, 4, 9, 6].map(user)
    );
    assert!(rows[2].problems[0].is_first_blood);
    assert!(rows[1].problems[1].is_first_blood);
    assert_eq!(rows[3].total_penalty_mins, 21);
    assert_eq!(rows[3].problems[0].wrong_tries, 1);
    assert_eq!(rows[3].problems[0].solved_time_mins, Some(1));
    assert_eq!(rows[3].problems[1].wrong_tries, 1);
    assert_eq!(rows[5].solved_count, 0);

    let visible = compute_acm_scoreboard(
        at(100),
        at(300),
        &problem_dtos,
        &participants,
        &attempts,
        &HashSet::new(),
    );
    assert_eq!(visible[0].user_id, user(1));
    assert!(visible[0].problems[0].is_first_blood);
}

#[test]
fn icpc_scoreboard_breaks_multi_problem_ties_by_last_ac_and_ignores_post_ac_attempts() {
    use rank_submission as sub;
    use JudgeStatus as J;

    let start = 1_000;
    let first_ac = sub(3, 205, 1, J::Accepted, start + 10 * 60);
    // Supply the later ID first for the two ACs at minute 10. The WA's
    // timestamp precedes both ACs despite its higher ID.
    let attempts = [
        sub(6, 102, 2, J::Accepted, start + 40 * 60),
        sub(4, 102, 1, J::Accepted, start + 10 * 60),
        sub(7, 205, 1, J::Accepted, start + 45 * 60),
        sub(5, 205, 2, J::Accepted, start + 20 * 60),
        first_ac,
        sub(8, 205, 1, J::WrongAnswer, start + 46 * 60),
        sub(9, 205, 1, J::WrongAnswer, start + 5 * 60),
    ];
    let rows = compute_acm_scoreboard(
        at(start),
        at(start + 60 * 60),
        &[1, 2].map(rank_problem),
        &[102, 205].map(user),
        &attempts,
        &HashSet::new(),
    );

    assert_eq!(
        rows.iter().map(|row| row.user_id).collect::<Vec<_>>(),
        [205, 102].map(user)
    );
    for row in &rows {
        assert_eq!(row.solved_count, 2);
        assert_eq!(row.total_penalty_mins, 50);
    }
    let earlier = &rows[0];
    let later = &rows[1];
    assert_eq!(earlier.last_ac_at, Some(at(start + 20 * 60)));
    assert_eq!(later.last_ac_at, Some(at(start + 40 * 60)));
    let first_problem = &earlier.problems[0];
    assert_eq!(first_problem.solved_submission_id, Some(first_ac.id));
    assert_eq!(first_problem.solved_time_mins, Some(10));
    assert_eq!(first_problem.wrong_tries, 1);
    assert!(first_problem.is_first_blood);
    assert!(!later.problems[0].is_first_blood);
}

#[test]
fn icpc_scoreboard_breaks_ties_using_sub_minute_last_ac_timestamps() {
    let start = 1_000;
    let earlier_ac = start + 15 * 60 + 10;
    let later_ac = start + 15 * 60 + 50;
    let rows = compute_acm_scoreboard(
        at(start),
        at(start + 60 * 60),
        &[rank_problem(1)],
        &[102, 205].map(user),
        &[
            rank_submission(1, 102, 1, JudgeStatus::Accepted, later_ac),
            rank_submission(2, 205, 1, JudgeStatus::Accepted, earlier_ac),
        ],
        &HashSet::new(),
    );

    assert_eq!(
        rows.iter().map(|row| row.user_id).collect::<Vec<_>>(),
        [205, 102].map(user)
    );
    for (row, accepted_at) in rows.iter().zip([earlier_ac, later_ac]) {
        assert_eq!(row.solved_count, 1);
        assert_eq!(row.total_penalty_mins, 15);
        assert_eq!(row.problems[0].solved_time_mins, Some(15));
        assert_eq!(row.last_ac_at, Some(at(accepted_at)));
    }
}

#[test]
fn icpc_scoreboard_ranks_zero_solved_rows_by_user_id_and_ignores_compile_errors() {
    let rows = compute_acm_scoreboard(
        at(0),
        at(60 * 60),
        &[rank_problem(1)],
        &[30, 40, 20, 10].map(user),
        &[
            rank_submission(1, 30, 1, JudgeStatus::CompileError, 60),
            rank_submission(2, 10, 1, JudgeStatus::CompileError, 120),
            rank_submission(3, 40, 1, JudgeStatus::Accepted, 180),
        ],
        &HashSet::new(),
    );

    assert_eq!(
        rows.iter().map(|row| row.user_id).collect::<Vec<_>>(),
        [40, 10, 20, 30].map(user)
    );
    assert_eq!(rows[0].solved_count, 1);
    for row in &rows[1..] {
        assert_eq!(row.solved_count, 0);
        assert_eq!(row.total_penalty_mins, 0);
        assert_eq!(row.last_ac_at, None);
        assert!(!row.problems[0].is_solved);
        assert_eq!(row.problems[0].wrong_tries, 0);
    }
}

struct TempDirectory(PathBuf);

impl TempDirectory {
    fn new() -> std::io::Result<Self> {
        let directory =
            std::env::temp_dir().join(format!("rhenium-contest-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&directory)?;
        Ok(Self(directory))
    }
}

impl Drop for TempDirectory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[tokio::test]
async fn contest_upload_checks_filename_and_cleans_uuid_file(
) -> Result<(), Box<dyn std::error::Error>> {
    let directory = TempDirectory::new()?;
    let storage = StoragePaths::new(directory.0.clone())?;
    let png = b"\x89PNG\r\n\x1a\n";
    assert!(store_contest_image(&storage, "../escape.png", None, png)
        .await
        .is_err());
    assert!(
        store_contest_image(&storage, "picture.jpg", Some("image/jpeg"), png)
            .await
            .is_err()
    );
    let image = store_contest_image(&storage, "picture.png", Some("image/png"), png).await?;
    let stem = image
        .filename
        .strip_suffix(".png")
        .ok_or("expected PNG filename")?;
    uuid::Uuid::parse_str(stem)?;
    let path = storage
        .upload_dir(UploadCategory::Contest)
        .join(&image.filename);
    assert_eq!(
        image.url,
        format!("/api/uploads/contest/{}", image.filename)
    );
    assert_eq!(tokio::fs::read(&path).await?, png);
    remove_contest_image(&storage, &image.filename).await;
    assert!(!tokio::fs::try_exists(path).await?);
    Ok(())
}

#[derive(Clone)]
struct RouterState {
    pool: PgPool,
    storage: StoragePaths,
}

impl FromRef<RouterState> for PgPool {
    fn from_ref(state: &RouterState) -> Self {
        state.pool.clone()
    }
}

impl FromRef<RouterState> for StoragePaths {
    fn from_ref(state: &RouterState) -> Self {
        state.storage.clone()
    }
}

impl FromRef<RouterState> for CacheClient {
    fn from_ref(_: &RouterState) -> Self {
        // Any request reaching a cache extractor has bypassed the guard under test.
        std::panic::resume_unwind(Box::new("guard reached the cache extractor"))
    }
}

fn clarification_image_request(
    contest: i64,
    actor: AuthSession,
    bytes: &[u8],
) -> Result<Request<Body>, axum::http::Error> {
    let mut body = b"--image-boundary\r\nContent-Disposition: form-data; name=\"file\"; filename=\"image.png\"\r\nContent-Type: image/png\r\n\r\n".to_vec();
    body.extend_from_slice(bytes);
    body.extend_from_slice(b"\r\n--image-boundary--\r\n");
    Request::post(format!("/api/contests/{contest}/clarifications/images"))
        .header(CONTENT_TYPE, "multipart/form-data; boundary=image-boundary")
        .extension(actor)
        .body(Body::from(body))
}

#[sqlx::test(migrations = "../../../db/migrations")]
#[ignore = "requires isolated PostgreSQL via DATABASE_URL"]
async fn clarification_upload_enforces_access_validates_images_and_cleans_up_on_recheck(
    pool: PgPool,
) -> Result<(), Box<dyn std::error::Error>> {
    sqlx::raw_sql(
        "INSERT INTO user_account (id, username, nickname, password_hash)
         VALUES (1, 'participant', 'Participant', 'fixture'),
                (2, 'unenrolled', 'Unenrolled', 'fixture'),
                (3, 'staff', 'Staff', 'fixture');
         INSERT INTO contest (id, creator_id, title, start_time, end_time, is_visible)
         VALUES (10, 3, 'Running', NOW() - INTERVAL '1 hour', NOW() + INTERVAL '1 hour', TRUE),
                (11, 3, 'Upcoming', NOW() + INTERVAL '1 hour', NOW() + INTERVAL '2 hours', TRUE),
                (12, 3, 'Ended', NOW() - INTERVAL '2 hours', NOW() - INTERVAL '1 hour', TRUE),
                (13, 3, 'Hidden', NOW() - INTERVAL '1 hour', NOW() + INTERVAL '1 hour', FALSE);
         INSERT INTO contest_user (contest_id, user_id) VALUES (10, 1), (11, 1), (12, 1), (13, 1);
         INSERT INTO contest_collaborator (contest_id, user_id) VALUES (12, 3), (13, 3);",
    )
    .execute(&pool)
    .await?;

    // A complete grayscale, one-pixel PNG.
    let png = b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR\x00\x00\x00\x01\x00\x00\x00\x01\x08\x00\x00\x00\x00\x3a\x7e\x9b\x55\
                \x00\x00\x00\x0aIDAT\x78\x9c\x63\xa8\x07\x00\x00\x81\x00\x80\xd3\x94\x53\x4a\x00\x00\x00\x00IEND\xae\x42\x60\x82";
    let directory = TempDirectory::new()?;
    let storage = StoragePaths::with_max_image_bytes(directory.0.clone(), png.len())?;
    let upload_dir = storage.upload_dir(UploadCategory::Contest);
    let app = Router::new()
        .nest("/api", upload_authenticated_routes())
        .with_state(RouterState {
            pool: pool.clone(),
            storage,
        });

    for (contest, actor) in [(10, 1), (12, 3), (13, 3)] {
        let response = app
            .clone()
            .oneshot(clarification_image_request(
                contest,
                session(actor, &[], &[]),
                png,
            )?)
            .await?;
        assert_eq!(response.status(), StatusCode::CREATED);
        let body: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 4096).await?)?;
        let image = &body["data"];
        let filename = image["filename"].as_str().ok_or("missing filename")?;
        uuid::Uuid::parse_str(filename.strip_suffix(".png").ok_or("wrong extension")?)?;
        assert_eq!(image["url"], format!("/api/uploads/contest/{filename}"));
        assert_eq!(image["content_type"], "image/png");
        assert_eq!(image["size_bytes"], png.len());
        assert_eq!(tokio::fs::read(upload_dir.join(filename)).await?, png);
    }

    let mut oversized = png.to_vec();
    oversized.push(0);
    for (contest, actor, bytes, code) in [
        (10, 2, &png[..], ErrorCode::ContestAccessDenied),
        (11, 1, &png[..], ErrorCode::ContestNotStarted),
        (12, 1, &png[..], ErrorCode::ContestEnded),
        (13, 1, &png[..], ErrorCode::ContestNotFound),
        (99, 1, &png[..], ErrorCode::ContestNotFound),
        (10, 1, &b"not a png"[..], ErrorCode::ValidationFailed),
        (10, 1, &oversized[..], ErrorCode::ValidationFailed),
    ] {
        let response = app
            .clone()
            .oneshot(clarification_image_request(
                contest,
                session(actor, &[], &[]),
                bytes,
            )?)
            .await?;
        assert_eq!(response.status(), code.default_http_status());
        let body: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 4096).await?)?;
        assert_eq!(body["code"], serde_json::json!(code));
        assert_eq!(std::fs::read_dir(&upload_dir)?.count(), 3);
    }

    // The precheck sees the enrolled participant while the locked recheck waits for commit.
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT id FROM contest WHERE id = 10 FOR UPDATE")
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM contest_user WHERE contest_id = 10 AND user_id = 1")
        .execute(&mut *tx)
        .await?;
    let request = clarification_image_request(10, session(1, &[], &[]), png)?;
    let upload = tokio::spawn(app.oneshot(request));
    tokio::time::timeout(Duration::from_secs(5), async {
        while std::fs::read_dir(&upload_dir)?.count() < 4 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        Ok::<_, std::io::Error>(())
    })
    .await??;
    tx.commit().await?;
    let response = tokio::time::timeout(Duration::from_secs(5), upload).await???;
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    let body: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 4096).await?)?;
    assert_eq!(
        body["code"],
        serde_json::json!(ErrorCode::ContestAccessDenied)
    );
    assert_eq!(std::fs::read_dir(&upload_dir)?.count(), 3);
    Ok(())
}

#[tokio::test]
async fn real_route_factories_reject_unauthenticated_forbidden_and_delete_requests(
) -> Result<(), Box<dyn std::error::Error>> {
    let directory = TempDirectory::new()?;
    let state = RouterState {
        pool: PgPoolOptions::new()
            .connect_lazy("postgres://127.0.0.1/rhenium_contest_router_test")?,
        storage: StoragePaths::new(directory.0.clone())?,
    };
    let app = Router::new()
        .nest(
            "/api",
            contest_optional_routes()
                .merge(contest_authenticated_routes())
                .merge(upload_authenticated_routes()),
        )
        .nest("/api/admin", admin_routes())
        .with_state(state);
    let ordinary = session(1, &[], &[]);
    let sysadmin = session(2, &[rhenium_auth::role::SYSADMIN], &[]);
    let similar = session(3, &[], &["contest:updatex"]);
    for (method, uri, actor, status) in [
        (
            Method::GET,
            "/api/contests?joined=true",
            None,
            StatusCode::UNAUTHORIZED,
        ),
        (
            Method::POST,
            "/api/contests/1/join",
            None,
            StatusCode::UNAUTHORIZED,
        ),
        (
            Method::GET,
            "/api/contests/1/clarifications",
            None,
            StatusCode::UNAUTHORIZED,
        ),
        (
            Method::GET,
            "/api/admin/contests/1",
            None,
            StatusCode::UNAUTHORIZED,
        ),
        (
            Method::POST,
            "/api/admin/contests",
            Some(&ordinary),
            StatusCode::FORBIDDEN,
        ),
        (
            Method::PUT,
            "/api/admin/contests/1",
            Some(&ordinary),
            StatusCode::FORBIDDEN,
        ),
        (
            Method::POST,
            "/api/admin/contests/1/participants",
            Some(&ordinary),
            StatusCode::FORBIDDEN,
        ),
        (
            Method::POST,
            "/api/admin/contests/1/announcements",
            Some(&ordinary),
            StatusCode::FORBIDDEN,
        ),
        (
            Method::GET,
            "/api/admin/contests/1/statistics",
            Some(&ordinary),
            StatusCode::FORBIDDEN,
        ),
        (
            Method::POST,
            "/api/admin/uploads/contest",
            None,
            StatusCode::UNAUTHORIZED,
        ),
        (
            Method::POST,
            "/api/admin/uploads/contest",
            Some(&similar),
            StatusCode::FORBIDDEN,
        ),
        (
            Method::DELETE,
            "/api/admin/contests/1",
            Some(&sysadmin),
            StatusCode::METHOD_NOT_ALLOWED,
        ),
    ] {
        let mut request = Request::builder()
            .method(method)
            .uri(uri)
            .body(Body::empty())?;
        if let Some(actor) = actor {
            request.extensions_mut().insert(actor.clone());
        }
        assert_eq!(
            app.clone().oneshot(request).await?.status(),
            status,
            "{uri}"
        );
    }

    for (actor, status, code) in [
        (None, StatusCode::UNAUTHORIZED, ErrorCode::AuthUnauthorized),
        (
            Some(&ordinary),
            StatusCode::FORBIDDEN,
            ErrorCode::PermForbidden,
        ),
        (
            Some(&similar),
            StatusCode::FORBIDDEN,
            ErrorCode::PermForbidden,
        ),
    ] {
        let mut request = Request::post("/api/admin/contests/1/participants/batch-remove")
            .header(CONTENT_TYPE, "application/json")
            .body(Body::from(r#"{"user_ids":[]}"#))?;
        if let Some(actor) = actor {
            request.extensions_mut().insert(actor.clone());
        }
        let response = app.clone().oneshot(request).await?;
        assert_eq!(response.status(), status);
        let body: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 4096).await?)?;
        assert_eq!(body["code"], serde_json::json!(code));
    }
    Ok(())
}
