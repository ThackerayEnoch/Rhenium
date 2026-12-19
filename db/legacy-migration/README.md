# Legacy Data Migration (`db/legacy-migration/`)

本目录用于存放从旧版 **MariaDB / MySQL（UJNOJ / HOJ）** 无损高速迁移到 **Rhenium PostgreSQL 16+** 的迁移脚本与旧库结构基线。

## 文件说明

- `database_structrue.sql`：旧库结构基线（MariaDB 10.11）。
- `migrate_mysql_to_pg.py`：基于 `pymysql` 服务端流式游标（`SSCursor`）+ `psycopg` v3 `COPY FROM STDIN` + 多线程并行的无损数据库迁移脚本。
- `migrate_data_dir.sh`：旧数据目录（测试点与图片文件夹）无损复制迁移脚本（优先 `rsync -a`，自动校验文件数）。
- `rewrite_media_urls.py` / `rewrite_media_urls.sql`：PostgreSQL 图片 URL 批量改写脚本（支持 `--dry-run` 预览与 `--legacy-origin` 去旧域名）。
- `convert_problem_examples.py`：PostgreSQL `problem.examples` 存量样例格式原地转换脚本（将旧版 `{"0": "..."}` 索引 JSON 拆包为标准 `[{"input": "...", "output": "..."}]`，幂等、支持 `--dry-run`）。
- `convert_problem_html_to_md.py`：PostgreSQL 旧版 HTML 题面转 Markdown 脚本（默认处理 `problem.id <= 2501` 的 `description`、`input_desc`、`output_desc`、`hint`，支持 `--dry-run`、幂等）。
- `requirements.txt`：Python 脚本依赖（`pymysql`、`psycopg[binary]`）。

## 快速使用

1. 先用 [DB_init.sql](../DB_init.sql) 初始化目标 PostgreSQL 16+ 空库。
2. 安装依赖：
   ```bash
   pip install -r db/legacy-migration/requirements.txt
   ```
3. 执行全量迁移（支持 `--truncate` 重跑、可调 `--workers` 并发数）：
   ```bash
   python3 db/legacy-migration/migrate_mysql_to_pg.py \
     --mysql-host 127.0.0.1 --mysql-port 3306 \
     --mysql-user root --mysql-password YOUR_PASS --mysql-db online_judge \
     --pg-dsn "postgresql://rhenium:rhenium@127.0.0.1:5432/rhenium" \
     --source-tz "+08:00" \
     --workers 4 \
     --truncate
   ```
4. 迁移测试点与图片文件目录（默认复制模式，不改动旧目录）：
   ```bash
   # 先 dry-run 预览
   bash db/legacy-migration/migrate_data_dir.sh \
     --source-dir "/home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/oj" \
     --target-dir "/data/rhenium" \
     --dry-run

   # 确认后正式复制（如需容器权限可加 --chown 1000:1000）
   bash db/legacy-migration/migrate_data_dir.sh \
     --source-dir "/home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/oj" \
     --target-dir "/data/rhenium"
   ```
5. 同步改写 PostgreSQL 中的旧图片 URL（`/api/p/problem/upload/`、`/api/c/contest/upload/`、`/api/u/issue/upload/` → `/api/uploads/{problem,contest,issue}/`）：
   ```bash
   # 先 dry-run 预览受影响行数（如有旧绝对域名前缀可加 --legacy-origin https://old.domain）
   python3 db/legacy-migration/rewrite_media_urls.py \
     --pg-dsn "postgresql://rhenium:rhenium@127.0.0.1:5432/rhenium" \
     --dry-run

   # 正式提交改写（或直接 psql -f db/legacy-migration/rewrite_media_urls.sql）
   python3 db/legacy-migration/rewrite_media_urls.py \
     --pg-dsn "postgresql://rhenium:rhenium@127.0.0.1:5432/rhenium"
   ```
6. 如 PostgreSQL 中已存在旧版迁移脚本导入的 `problem.examples`（`[{"input": "{\"0\":\"...\"}", "output": "{\"0\":\"...\"}"}]`），可运行原地转换脚本无损拆包（新版 `migrate_mysql_to_pg.py` 已在迁移时直接自动拆包）：
   ```bash
   # 先 dry-run 预览转换效果
   python3 db/legacy-migration/convert_problem_examples.py \
     --pg-dsn "postgresql://rhenium:rhenium@127.0.0.1:5432/rhenium" \
     --dry-run

   # 确认后单事务正式提交
   python3 db/legacy-migration/convert_problem_examples.py \
     --pg-dsn "postgresql://rhenium:rhenium@127.0.0.1:5432/rhenium"
   ```
7. 将旧版 HTML 格式题面（`id <= 2501` 的 `description`、`input_desc`、`output_desc`、`hint`）转换为 Markdown（兼容 Rhenium `markdown-it` + KaTeX，无额外依赖，幂等）：
   ```bash
   # 先 dry-run 预览受影响题目与转换前后对比
   python3 db/legacy-migration/convert_problem_html_to_md.py \
     --pg-dsn "postgresql://rhenium:rhenium@127.0.0.1:5432/rhenium" \
     --dry-run

   # 确认后单事务正式提交
   python3 db/legacy-migration/convert_problem_html_to_md.py \
     --pg-dsn "postgresql://rhenium:rhenium@127.0.0.1:5432/rhenium"
   ```

## 无损迁移与性能优化要点

- **零内存爆炸**：MySQL 侧全部采用 `SSCursor` 流式读取，100 万+ 行的 `judge`（`submission`）与 50 万行的 `user_solved_problem` 保持常量内存占用。
- **批量高速写入**：PostgreSQL 侧全程使用 `COPY ... FROM STDIN` + `synchronous_commit = off` + 多表并行搬运，大表优先调度减少长尾耗时。
- **密码与主键原样保留**：`user_info.password` 原样写入 `user_account.password_hash`（兼容 `{bcrypt}` / `{md5}` / 32 位裸 MD5）；所有实体主键 ID 原样保留，迁移结束后自动重置全部 `IDENTITY` 序列并执行 `ANALYZE`。
- **脏数据无损兜底**：
  - `user_info` 重复邮箱保留最小 ID 行的 `email`，其余行置空并将原邮箱归档到 `profile.legacy_duplicate_email`；扩展字段（`school`/`course`→`major`/`realname`→`real_name`/`signature`/`title_name`/`title_color`）全部写入 `profile JSONB`。
  - `problem.input_examples` / `output_examples` 自动识别旧版索引 JSON 对象（`{"0": "...", "1": "..."}`）、`<input>`/`<output>` 标签或纯文本，转换为 `problem.examples` JSONB 数组。
  - `problem_case.status` 按旧语义（`0=可用, 1=不可用`）准确翻转映射为 `is_enabled`。
  - `contest_problem` 遇到同比赛重复 `display_id` 自动顺延重排，避免触发 `uk_contest_problem_seq` 唯一约束冲突。
  - `contest_clarification` 自关联树无损拆分为 `contest_clarification_thread` 与 `contest_clarification_message`。
  - `language` 保留 Rhenium 种子语言（确保 `go-judge` 编译命令可用），自动映射别名并为历史独有语言自动补录（`is_enabled = FALSE`），保证 `submission` / `problem_language` / `contest_language` 零丢行。
  - 文本字段自动清洗 PostgreSQL 不允许的 `\x00` 字节，MySQL 零值日期（`0000-00-00 00:00:00`）安全兜底。
  - `user_statistics` 与 `problem_statistics` 迁移后在库内按 `submission` 与 `user_solved_problem` 事实表一次性精准重算。
- **按一期需求主动裁剪的旧表**：`group`、`group_user`、`contest_group`、`mail_message`、`remote_judge_account`、`contest_record`、`contest_solved_problem`、`log_db_metrics`、`judge_server`、`user_record`、`perm`、`role_perm`（RBAC 权限使用 Rhenium 种子）；旧 `log_error` 默认跳过，如需迁入 `system_error_log` 可加 `--include-legacy-errors`。
