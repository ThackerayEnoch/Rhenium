#[utoipa::path(post, path = "/api/admin/problems/{id}/testcases/upload", tag = "problem", security(("bearer_auth" = []), ("cookie_auth" = [])), params(("id" = i64, Path), dto::UploadQuery), request_body(content = dto::TestcaseZipUploadForm, content_type = "multipart/form-data"), responses((status = 200, body = ApiResponse<Vec<dto::TestcaseDto>>)))]
pub async fn upload_zip(
    State(pool): State<PgPool>,
    State(storage): State<StoragePaths>,
    Path(problem_id): Path<i64>,
    CurrentUser(actor): CurrentUser,
    Extension(context): Extension<RequestContext>,
    Query(query): Query<dto::UploadQuery>,
    mut multipart: Multipart,
) -> AppResult<Json<ApiResponse<Vec<dto::TestcaseDto>>>> {
    if !matches!(query.mode.as_str(), "replace" | "append") {
        return Err(AppError::biz(
            ErrorCode::ProblemTestcaseInvalid,
            "无效导入模式",
        ));
    }
    let problem = ProblemId::try_from(problem_id)
        .map_err(|_| AppError::biz(ErrorCode::ProblemNotFound, "题目不存在"))?;
    require_case_owner(&pool, problem_id, &actor).await?;
    let mut archive_bytes = None;
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|_| AppError::biz(ErrorCode::ProblemTestcaseInvalid, "无效测试数据包"))?
    {
        if field.name() == Some("file") {
            let mut field = field;
            let mut bytes = Vec::new();
            while let Some(chunk) = field
                .chunk()
                .await
                .map_err(|_| AppError::biz(ErrorCode::ProblemTestcaseInvalid, "无效测试数据包"))?
            {
                if bytes.len().saturating_add(chunk.len()) > storage.max_testcase_archive_bytes() {
                    return Err(AppError::biz(
                        ErrorCode::ProblemTestcaseInvalid,
                        "测试数据包超过大小限制",
                    ));
                }
                bytes.extend_from_slice(&chunk);
            }
            archive_bytes = Some(bytes);
            break;
        }
    }
    let archive_bytes = archive_bytes
        .ok_or_else(|| AppError::biz(ErrorCode::ProblemTestcaseInvalid, "缺少 file 字段"))?;
    let max_bytes = storage.max_testcase_uncompressed_bytes();
    let files = tokio::task::spawn_blocking(move || {
        service::extract_zip(std::io::Cursor::new(archive_bytes), max_bytes)
    })
    .await
    .map_err(AppError::internal)??;
    let mut pairs: Vec<_> = files
        .keys()
        .filter_map(|filename| {
            filename
                .strip_suffix(".in")
                .map(|stem| (stem, filename.clone(), format!("{stem}.out")))
        })
        .collect();
    pairs.sort_by(|(a, _, _), (b, _, _)| service::natural_cmp(a, b));
    let (inputs, outputs): (Vec<_>, Vec<_>) = pairs
        .into_iter()
        .map(|(_, input, output)| (input, output))
        .unzip();
    let directory = storage.problem_testcase_dir(problem);
    let mut tx = pool.begin().await.map_err(AppError::internal)?;
    lock_problem(&mut tx, problem_id).await?;
    require_locked_case_owner(&mut tx, problem_id, &actor).await?;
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
    let result = async {
        for (filename, bytes) in files {
            write_named_file(&stage, &filename, &bytes).await?;
        }
        let old = sqlx::query_as::<_, dto::TestcaseDto>(
            "SELECT id,problem_id,input_file,output_file,sort_order,is_enabled
             FROM problem_case WHERE problem_id=$1 ORDER BY sort_order,id",
        )
        .bind(problem_id).fetch_all(&mut *tx).await.map_err(AppError::internal)?;
        let filenames: std::collections::BTreeSet<&str> = old.iter()
            .flat_map(|row| [row.input_file.as_str(), row.output_file.as_str()])
            .collect();
        let mut start = 0;
        if query.mode == "append" {
            if inputs.iter().chain(&outputs).any(|name| filenames.contains(name.as_str())) {
                return Err(AppError::biz(ErrorCode::ProblemTestcaseInvalid, "测试点文件名与现有数据冲突"));
            }
            start = old.iter().map(|row| row.sort_order).max().unwrap_or(-1).saturating_add(1);
        } else {
            sqlx::query("DELETE FROM problem_case WHERE problem_id=$1")
                .bind(problem_id).execute(&mut *tx).await.map_err(AppError::internal)?;
        }
        let orders: Vec<_> = (0..inputs.len()).map(|offset| {
            start.saturating_add(i32::try_from(offset).unwrap_or(i32::MAX))
        }).collect();
        let mut rows = sqlx::query_as::<_, dto::TestcaseDto>(
            "INSERT INTO problem_case(problem_id,input_file,output_file,sort_order,is_enabled)
             SELECT $1,input_file,output_file,sort_order,TRUE
             FROM unnest($2::text[],$3::text[],$4::integer[]) AS entries(input_file,output_file,sort_order)
             RETURNING id,problem_id,input_file,output_file,sort_order,is_enabled,created_at,updated_at",
        )
        .bind(problem_id).bind(&inputs).bind(&outputs).bind(orders)
        .fetch_all(&mut *tx).await.map_err(AppError::internal)?;
        rows.sort_by_key(|row| (row.sort_order, row.id));
        bump_problem_version(&mut tx, problem_id).await?;
        crate::shared::record_admin_operation(
            &mut tx, actor.user_id, "IMPORT", "problem", Some(problem_id), "批量导入测试点",
            Some(&serde_json::json!({"mode":query.mode,"count":rows.len()})), &context,
        ).await?;
        let publish = async {
            for filename in inputs.iter().chain(&outputs) {
                changes.install(&stage, &directory, filename).await?;
            }
            Ok::<_, AppError>(())
        }.await;
        if let Err(error) = publish {
            changes.rollback().await;
            return Err(error);
        }
        tx.commit().await.map_err(AppError::internal)?;
        Ok::<_, AppError>((rows, old))
    }.await;
    if result.is_err() {
        changes.rollback().await;
    } else {
        changes.disarm();
    }
    let _ = tokio::fs::remove_dir_all(&stage).await;
    let (rows, old) = result?;
    if query.mode == "replace" {
        let stale: Vec<_> = old
            .into_iter()
            .flat_map(|row| [row.input_file, row.output_file])
            .collect();
        remove_unreferenced(&pool, &directory, problem_id, &stale).await;
    }
    let mut rows = rows;
    for row in &mut rows {
        populate_file_sizes(&directory, row).await?;
    }
    Ok(Json(ApiResponse::ok(rows)))
}

#[utoipa::path(put, path = "/api/admin/problems/{id}/testcases/{case_id}/files", tag = "problem", security(("bearer_auth" = []), ("cookie_auth" = [])), params(("id" = i64, Path), ("case_id" = i64, Path)), request_body(content = dto::TestcaseReplaceFilesForm, content_type = "multipart/form-data"), responses((status = 200, body = ApiResponse<dto::TestcaseDto>)))]
pub async fn replace_files(
    State(pool): State<PgPool>,
    State(storage): State<StoragePaths>,
    Path((problem_id, case_id)): Path<(i64, i64)>,
    CurrentUser(actor): CurrentUser,
    Extension(context): Extension<RequestContext>,
    mut multipart: Multipart,
) -> AppResult<Json<ApiResponse<dto::TestcaseDto>>> {
    let problem = ProblemId::try_from(problem_id)
        .map_err(|_| AppError::biz(ErrorCode::ProblemNotFound, "题目不存在"))?;
    require_case_owner(&pool, problem_id, &actor).await?;
    testcase_row(&pool, problem_id, case_id).await?;
    let mut contents = Vec::new();
    let mut total = 0usize;
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|_| AppError::biz(ErrorCode::ProblemTestcaseInvalid, "无效测试数据"))?
    {
        let side = match field.name() {
            Some("input_file") => ".in",
            Some("output_file") => ".out",
            _ => continue,
        };
        if contents.iter().any(|(previous, _)| *previous == side) {
            return Err(AppError::biz(
                ErrorCode::ProblemTestcaseInvalid,
                "重复的测试数据字段",
            ));
        }
        let mut field = field;
        let mut bytes = Vec::new();
        while let Some(chunk) = field
            .chunk()
            .await
            .map_err(|_| AppError::biz(ErrorCode::ProblemTestcaseInvalid, "无效测试数据"))?
        {
            total = total.checked_add(chunk.len()).ok_or_else(|| {
                AppError::biz(ErrorCode::ProblemTestcaseInvalid, "测试数据超过大小限制")
            })?;
            if total > storage.max_testcase_archive_bytes() {
                return Err(AppError::biz(
                    ErrorCode::ProblemTestcaseInvalid,
                    "测试数据超过大小限制",
                ));
            }
            bytes.extend_from_slice(&chunk);
        }
        contents.push((side, bytes));
    }
    if contents.is_empty() {
        return Err(AppError::biz(
            ErrorCode::ProblemTestcaseInvalid,
            "缺少测试数据",
        ));
    }
    let directory = storage.problem_testcase_dir(problem);
    let mut tx = pool.begin().await.map_err(AppError::internal)?;
    lock_problem(&mut tx, problem_id).await?;
    require_locked_case_owner(&mut tx, problem_id, &actor).await?;
    let old = testcase_row(&mut *tx, problem_id, case_id).await?;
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
    let result = async {
        let row = sqlx::query_as::<_, dto::TestcaseDto>(
            "UPDATE problem_case SET updated_at=NOW() WHERE problem_id=$1 AND id=$2
             RETURNING id,problem_id,input_file,output_file,sort_order,is_enabled,created_at,updated_at",
        )
        .bind(problem_id)
        .bind(case_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(AppError::internal)?;
        bump_problem_version(&mut tx, problem_id).await?;
        crate::shared::record_admin_operation(
            &mut tx,
            actor.user_id,
            "UPDATE",
            "problem_case",
            Some(case_id),
            "替换测试点文件",
            None,
            &context,
        )
        .await?;
        let publish = async {
            for (side, bytes) in contents {
                let filename = if side == ".in" {
                    &old.input_file
                } else {
                    &old.output_file
                };
                service::validate_testcase_filename(filename, side)?;
                write_named_file(&stage, filename, &bytes).await?;
                changes.install(&stage, &directory, filename).await?;
            }
            Ok::<_, AppError>(())
        }
        .await;
        if let Err(error) = publish {
            changes.rollback().await;
            return Err(error);
        }
        tx.commit().await.map_err(AppError::internal)?;
        Ok::<_, AppError>(row)
    }
    .await;
    if result.is_err() {
        changes.rollback().await;
    } else {
        changes.disarm();
    }
    let _ = tokio::fs::remove_dir_all(stage).await;
    let mut row = result?;
    populate_file_sizes(&directory, &mut row).await?;
    Ok(Json(ApiResponse::ok(row)))
}

use super::service_helpers::*;
use super::*;
