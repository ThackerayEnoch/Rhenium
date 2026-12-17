#[utoipa::path(get, operation_id = "testcase_list", path = "/api/admin/problems/{id}/testcases", tag = "problem", security(("bearer_auth" = []), ("cookie_auth" = [])), params(("id" = i64, Path)), responses((status = 200, body = ApiResponse<Vec<dto::TestcaseDto>>)))]
pub async fn list(
    State(pool): State<PgPool>,
    State(storage): State<StoragePaths>,
    Path(id): Path<i64>,
    CurrentUser(actor): CurrentUser,
) -> AppResult<Json<ApiResponse<Vec<dto::TestcaseDto>>>> {
    require_case_owner(&pool, id, &actor).await?;
    let mut rows = sqlx::query_as::<_, dto::TestcaseDto>("SELECT id,problem_id,input_file,output_file,sort_order,is_enabled,created_at,updated_at FROM problem_case WHERE problem_id=$1 ORDER BY sort_order,id").bind(id).fetch_all(&pool).await.map_err(AppError::internal)?;
    let directory = storage.problem_testcase_dir(
        ProblemId::try_from(id)
            .map_err(|_| AppError::biz(ErrorCode::ProblemNotFound, "题目不存在"))?,
    );
    for row in &mut rows {
        populate_file_sizes(&directory, row).await?;
    }
    Ok(Json(ApiResponse::ok(rows)))
}
#[utoipa::path(get, path = "/api/admin/problems/{id}/testcases/{case_id}", tag = "problem", security(("bearer_auth" = []), ("cookie_auth" = [])), params(("id" = i64, Path), ("case_id" = i64, Path)), responses((status = 200, body = ApiResponse<dto::TestcasePreviewDto>)))]
pub async fn preview(
    State(pool): State<PgPool>,
    State(storage): State<StoragePaths>,
    Path((problem_id, case_id)): Path<(i64, i64)>,
    CurrentUser(actor): CurrentUser,
) -> AppResult<Json<ApiResponse<dto::TestcasePreviewDto>>> {
    require_case_owner(&pool, problem_id, &actor).await?;
    let row = testcase_row(&pool, problem_id, case_id).await?;
    let directory = storage.problem_testcase_dir(
        ProblemId::try_from(problem_id)
            .map_err(|_| AppError::biz(ErrorCode::ProblemNotFound, "题目不存在"))?,
    );
    let input = read_preview(&directory, &row.input_file).await?;
    let output = read_preview(&directory, &row.output_file).await?;
    Ok(Json(ApiResponse::ok(dto::TestcasePreviewDto {
        id: row.id,
        input_content: input.0,
        output_content: output.0,
        input_size_bytes: input.1,
        output_size_bytes: output.1,
        input_truncated: input.2,
        output_truncated: output.2,
    })))
}
#[utoipa::path(get, path = "/api/admin/problems/{id}/testcases/{case_id}/download", tag = "problem", security(("bearer_auth" = []), ("cookie_auth" = [])), params(("id" = i64, Path), ("case_id" = i64, Path), dto::DownloadQuery), responses((status = 200, body = Vec<u8>, content_type = "application/octet-stream")))]
pub async fn download(
    State(pool): State<PgPool>,
    State(storage): State<StoragePaths>,
    Path((problem_id, case_id)): Path<(i64, i64)>,
    CurrentUser(actor): CurrentUser,
    axum::extract::Query(query): axum::extract::Query<dto::DownloadQuery>,
) -> AppResult<Response> {
    require_case_owner(&pool, problem_id, &actor).await?;
    let row = testcase_row(&pool, problem_id, case_id).await?;
    let filename = match query.side.as_str() {
        "in" => &row.input_file,
        "out" => &row.output_file,
        _ => {
            return Err(AppError::biz(
                ErrorCode::BadRequest,
                "side must be in or out",
            ))
        }
    };
    let directory = storage.problem_testcase_dir(
        ProblemId::try_from(problem_id)
            .map_err(|_| AppError::biz(ErrorCode::ProblemNotFound, "题目不存在"))?,
    );
    let path = rhenium_infra::storage::resolve_existing_file_within(&directory, filename)
        .map_err(|_| AppError::biz(ErrorCode::ProblemTestcaseMissing, "测试点文件不存在"))?;
    let file = tokio::fs::File::open(path)
        .await
        .map_err(testcase_file_error)?;
    let mut response = Response::new(Body::from_stream(tokio_util::io::ReaderStream::new(file)));
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/octet-stream"),
    );
    response.headers_mut().insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&format!("attachment; filename=\"{filename}\""))
            .map_err(AppError::internal)?,
    );
    response.headers_mut().insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    Ok(response)
}
#[utoipa::path(get, path = "/api/admin/problems/{id}/testcases/export", tag = "problem", security(("bearer_auth" = []), ("cookie_auth" = [])), params(("id" = i64, Path)), responses((status = 200, body = Vec<u8>, content_type = "application/zip")))]
pub async fn export(
    State(pool): State<PgPool>,
    State(storage): State<StoragePaths>,
    Path(problem_id): Path<i64>,
    CurrentUser(actor): CurrentUser,
) -> AppResult<Response> {
    require_case_owner(&pool, problem_id, &actor).await?;
    let rows = sqlx::query_as::<_, dto::TestcaseDto>("SELECT id,problem_id,input_file,output_file,sort_order,is_enabled,created_at,updated_at FROM problem_case WHERE problem_id=$1 ORDER BY sort_order,id")
        .bind(problem_id).fetch_all(&pool).await.map_err(AppError::internal)?;
    if rows.is_empty() {
        return Err(AppError::biz(
            ErrorCode::ProblemTestcaseMissing,
            "测试数据不存在",
        ));
    }
    let directory = storage.problem_testcase_dir(
        ProblemId::try_from(problem_id)
            .map_err(|_| AppError::biz(ErrorCode::ProblemNotFound, "题目不存在"))?,
    );
    let filenames = rows
        .into_iter()
        .flat_map(|row| [row.input_file, row.output_file]);
    let bytes = tokio::task::spawn_blocking(move || service::export_zip(&directory, filenames))
        .await
        .map_err(AppError::internal)??;
    let mut response = Response::new(Body::from(bytes));
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/zip"),
    );
    response.headers_mut().insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&format!(
            "attachment; filename=\"problem_{problem_id}_testcases.zip\""
        ))
        .map_err(AppError::internal)?,
    );
    response.headers_mut().insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    Ok(response)
}
use super::service_helpers::*;
use super::*;
