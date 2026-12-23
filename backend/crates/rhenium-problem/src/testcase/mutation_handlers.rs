#[utoipa::path(post, operation_id = "testcase_create", path = "/api/admin/problems/{id}/testcases", tag = "problem", security(("bearer_auth" = []), ("cookie_auth" = [])), params(("id" = i64, Path)), request_body = dto::TestcaseWrite, responses((status = 201, body = ApiResponse<dto::TestcaseDto>)))]
pub async fn create(
    State(pool): State<PgPool>,
    State(storage): State<StoragePaths>,
    Path(problem_id): Path<i64>,
    CurrentUser(actor): CurrentUser,
    Extension(context): Extension<RequestContext>,
    Json(request): Json<dto::TestcaseWrite>,
) -> AppResult<(axum::http::StatusCode, Json<ApiResponse<dto::TestcaseDto>>)> {
    let problem_id = ProblemId::try_from(problem_id)
        .map_err(|_| AppError::biz(ErrorCode::ProblemNotFound, "题目不存在"))?;
    if request.input_content.len() > service::TESTCASE_INLINE_MAX_BYTES
        || request.output_content.len() > service::TESTCASE_INLINE_MAX_BYTES
    {
        return Err(AppError::biz(
            ErrorCode::ValidationFailed,
            "测试数据超过大小限制",
        ));
    }
    let stem = uuid::Uuid::new_v4().simple().to_string();
    if request.input_file.is_some() != request.output_file.is_some() {
        return Err(AppError::biz(
            ErrorCode::ProblemTestcaseInvalid,
            "输入和输出文件名必须同时指定",
        ));
    }
    let input_name = request.input_file.unwrap_or_else(|| format!("{stem}.in"));
    let output_name = request.output_file.unwrap_or_else(|| format!("{stem}.out"));
    service::validate_testcase_filename(&input_name, ".in")?;
    service::validate_testcase_filename(&output_name, ".out")?;
    if input_name.strip_suffix(".in") != output_name.strip_suffix(".out") {
        return Err(AppError::biz(
            ErrorCode::ProblemTestcaseInvalid,
            "输入和输出文件名必须使用相同编号",
        ));
    }
    let problem_id_value = i64::from(problem_id);
    crate::problem::cached_owner(&actor, problem_id, true).await?;
    let mut tx = pool.begin().await.map_err(AppError::internal)?;
    lock_problem(&mut tx, problem_id_value).await?;
    require_locked_case_owner(&mut tx, problem_id_value, &actor).await?;
    let directory = storage.problem_testcase_dir(problem_id);
    tokio::fs::create_dir_all(&directory)
        .await
        .map_err(AppError::internal)?;
    let referenced: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM problem_case WHERE problem_id=$1 AND
         (input_file IN ($2,$3) OR output_file IN ($2,$3)))",
    )
    .bind(problem_id)
    .bind(&input_name)
    .bind(&output_name)
    .fetch_one(&mut *tx)
    .await
    .map_err(AppError::internal)?;
    let input_path = rhenium_infra::storage::resolve_safe_write_path(&directory, &input_name)?;
    let output_path = rhenium_infra::storage::resolve_safe_write_path(&directory, &output_name)?;
    if referenced
        || tokio::fs::try_exists(&input_path)
            .await
            .map_err(AppError::internal)?
        || tokio::fs::try_exists(&output_path)
            .await
            .map_err(AppError::internal)?
    {
        return Err(AppError::biz(
            ErrorCode::ProblemTestcaseInvalid,
            "测试文件名已存在",
        ));
    }
    tokio::fs::create_dir_all(storage.tmp_dir())
        .await
        .map_err(AppError::internal)?;
    let stage = storage
        .tmp_dir()
        .join(format!("tc_{}", uuid::Uuid::new_v4()));
    tokio::fs::create_dir(&stage)
        .await
        .map_err(AppError::internal)?;
    let mut changes = StagedFileChanges::new(stage.clone());
    write_named_file(&stage, &input_name, request.input_content.as_bytes()).await?;
    write_named_file(&stage, &output_name, request.output_content.as_bytes()).await?;
    let result = async {
        changes.install(&stage, &directory, &input_name).await?;
        changes.install(&stage, &directory, &output_name).await?;
        let row = sqlx::query_as::<_, dto::TestcaseDto>("INSERT INTO problem_case(problem_id,input_file,output_file,sort_order,is_enabled) VALUES($1,$2,$3,$4,$5) RETURNING id,problem_id,input_file,output_file,sort_order,is_enabled,created_at,updated_at")
            .bind(problem_id).bind(&input_name).bind(&output_name).bind(request.sort_order).bind(request.is_enabled).fetch_one(&mut *tx).await.map_err(AppError::internal)?;
        bump_problem_version(&mut tx, problem_id_value).await?;
        crate::shared::record_admin_operation(&mut tx, actor.user_id, "CREATE", "problem_case", Some(row.id), "新增测试点", None, &context).await?;
        tx.commit().await.map_err(AppError::internal)?;
        Ok::<_, AppError>(row)
    }.await;
    if result.is_err() {
        changes.rollback().await;
    } else {
        changes.disarm();
    }
    let _ = tokio::fs::remove_dir_all(&stage).await;
    match result {
        Ok(mut row) => {
            populate_file_sizes(&directory, &mut row).await?;
            Ok((axum::http::StatusCode::CREATED, Json(ApiResponse::ok(row))))
        }
        Err(error) => Err(error),
    }
}
#[utoipa::path(put, operation_id = "testcase_update", path = "/api/admin/problems/{id}/testcases/{case_id}", tag = "problem", security(("bearer_auth" = []), ("cookie_auth" = [])), params(("id" = i64, Path), ("case_id" = i64, Path)), request_body = dto::TestcaseUpdate, responses((status = 200, body = ApiResponse<dto::TestcaseDto>)))]
pub async fn update(
    State(pool): State<PgPool>,
    State(storage): State<StoragePaths>,
    Path((problem_id, case_id)): Path<(i64, i64)>,
    CurrentUser(actor): CurrentUser,
    Extension(context): Extension<RequestContext>,
    Json(request): Json<dto::TestcaseUpdate>,
) -> AppResult<Json<ApiResponse<dto::TestcaseDto>>> {
    for content in [&request.input_content, &request.output_content]
        .into_iter()
        .flatten()
    {
        if content.len() > service::TESTCASE_INLINE_MAX_BYTES {
            return Err(AppError::biz(
                ErrorCode::ValidationFailed,
                "测试数据超过大小限制",
            ));
        }
    }
    if request.input_content.is_none()
        && request.output_content.is_none()
        && request.sort_order.is_none()
        && request.is_enabled.is_none()
    {
        return Err(AppError::biz(
            ErrorCode::ProblemTestcaseInvalid,
            "无效测试数据",
        ));
    }
    let typed_problem_id = ProblemId::try_from(problem_id)
        .map_err(|_| AppError::biz(ErrorCode::ProblemNotFound, "题目不存在"))?;
    crate::problem::cached_owner(&actor, typed_problem_id, true).await?;
    let mut tx = pool.begin().await.map_err(AppError::internal)?;
    lock_problem(&mut tx, problem_id).await?;
    require_locked_case_owner(&mut tx, problem_id, &actor).await?;
    let old = testcase_row(&mut *tx, problem_id, case_id).await?;
    let directory = storage.problem_testcase_dir(typed_problem_id);
    tokio::fs::create_dir_all(&directory)
        .await
        .map_err(AppError::internal)?;
    tokio::fs::create_dir_all(storage.tmp_dir())
        .await
        .map_err(AppError::internal)?;
    let stage = storage
        .tmp_dir()
        .join(format!("tc_{}", uuid::Uuid::new_v4()));
    tokio::fs::create_dir(&stage)
        .await
        .map_err(AppError::internal)?;
    let mut changes = StagedFileChanges::new(stage.clone());
    if let Some(content) = request.input_content.as_deref() {
        write_named_file(&stage, &old.input_file, content.as_bytes()).await?;
    }
    if let Some(content) = request.output_content.as_deref() {
        write_named_file(&stage, &old.output_file, content.as_bytes()).await?;
    }
    let result = async {
        let row = sqlx::query_as::<_, dto::TestcaseDto>("UPDATE problem_case SET sort_order=COALESCE($1,sort_order),is_enabled=COALESCE($2,is_enabled),updated_at=NOW() WHERE problem_id=$3 AND id=$4 RETURNING id,problem_id,input_file,output_file,sort_order,is_enabled,created_at,updated_at")
            .bind(request.sort_order).bind(request.is_enabled).bind(problem_id).bind(case_id).fetch_optional(&mut *tx).await.map_err(AppError::internal)?
            .ok_or_else(|| AppError::biz(ErrorCode::ProblemTestcaseMissing, "测试点不存在"))?;
        bump_problem_version(&mut tx, problem_id).await?;
        crate::shared::record_admin_operation(&mut tx, actor.user_id, "UPDATE", "problem_case", Some(case_id), "更新测试点", None, &context).await?;
        let publish = async {
            if request.input_content.is_some() {
                changes.install(&stage, &directory, &old.input_file).await?;
            }
            if request.output_content.is_some() {
                changes.install(&stage, &directory, &old.output_file).await?;
            }
            Ok::<_, AppError>(())
        }.await;
        if let Err(error) = publish {
            changes.rollback().await;
            return Err(error);
        }
        tx.commit().await.map_err(AppError::internal)?;
        Ok::<_, AppError>(row)
    }.await;
    if result.is_err() {
        changes.rollback().await;
    } else {
        changes.disarm();
    }
    let _ = tokio::fs::remove_dir_all(&stage).await;
    let mut row = result?;
    populate_file_sizes(&directory, &mut row).await?;
    Ok(Json(ApiResponse::ok(row)))
}
#[utoipa::path(
    put, operation_id = "testcase_reorder", path = "/api/admin/problems/{id}/testcases/reorder",
    tag = "problem", security(("bearer_auth" = []), ("cookie_auth" = [])),
    params(("id" = i64, Path)), request_body = dto::TestcaseReorderRequest,
    responses(
        (status = 200, body = ApiResponse<Vec<dto::TestcaseDto>>),
        (status = 400, description = "Invalid testcase permutation or file path", body = crate::shared::EmptyResponse),
        (status = 401, description = "Authentication required", body = crate::shared::EmptyResponse),
        (status = 403, description = "Testcase management forbidden", body = crate::shared::EmptyResponse),
        (status = 404, description = "Problem or testcase file not found", body = crate::shared::EmptyResponse),
        (status = 422, description = "Invalid reorder request body"),
        (status = 500, description = "Internal error", body = crate::shared::EmptyResponse)
    )
)]
pub async fn reorder(
    State(pool): State<PgPool>,
    State(storage): State<StoragePaths>,
    Path(problem_id): Path<i64>,
    CurrentUser(actor): CurrentUser,
    Extension(context): Extension<RequestContext>,
    Json(request): Json<dto::TestcaseReorderRequest>,
) -> AppResult<Json<ApiResponse<Vec<dto::TestcaseDto>>>> {
    let problem_id = ProblemId::try_from(problem_id)
        .map_err(|_| AppError::biz(ErrorCode::ProblemNotFound, "题目不存在"))?;
    let directory = storage.problem_testcase_dir(problem_id);
    let rows = reorder_cases(
        &pool,
        &directory,
        problem_id,
        &actor,
        &context,
        &request.case_ids,
    )
    .await?;
    Ok(Json(ApiResponse::ok(rows)))
}

#[utoipa::path(delete, operation_id = "testcase_remove", path = "/api/admin/problems/{id}/testcases/{case_id}", tag = "problem", security(("bearer_auth" = []), ("cookie_auth" = [])), params(("id" = i64, Path), ("case_id" = i64, Path)), responses((status = 200, body = crate::shared::EmptyResponse)))]
pub async fn remove(
    State(pool): State<PgPool>,
    State(storage): State<StoragePaths>,
    Path((problem_id, case_id)): Path<(i64, i64)>,
    CurrentUser(actor): CurrentUser,
    Extension(context): Extension<RequestContext>,
) -> AppResult<Json<crate::shared::EmptyResponse>> {
    let id = ProblemId::try_from(problem_id)
        .map_err(|_| AppError::biz(ErrorCode::ProblemNotFound, "题目不存在"))?;
    crate::problem::cached_owner(&actor, id, true).await?;
    let mut tx = pool.begin().await.map_err(AppError::internal)?;
    lock_problem(&mut tx, problem_id).await?;
    require_locked_case_owner(&mut tx, problem_id, &actor).await?;
    let row = testcase_row(&mut *tx, problem_id, case_id).await?;
    sqlx::query("DELETE FROM problem_case WHERE problem_id=$1 AND id=$2")
        .bind(problem_id)
        .bind(case_id)
        .execute(&mut *tx)
        .await
        .map_err(AppError::internal)?;
    bump_problem_version(&mut tx, problem_id).await?;
    crate::shared::record_admin_operation(
        &mut tx,
        actor.user_id,
        "DELETE",
        "problem_case",
        Some(case_id),
        "删除测试点",
        None,
        &context,
    )
    .await?;
    tx.commit().await.map_err(AppError::internal)?;
    let directory = storage.problem_testcase_dir(
        ProblemId::try_from(problem_id)
            .map_err(|_| AppError::biz(ErrorCode::ProblemNotFound, "题目不存在"))?,
    );
    remove_unreferenced(
        &pool,
        &directory,
        problem_id,
        &[row.input_file, row.output_file],
    )
    .await;
    Ok(Json(ApiResponse::empty().into()))
}
use super::service_helpers::*;
use super::*;
