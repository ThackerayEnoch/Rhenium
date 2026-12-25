# Legacy Data Migration

从旧版 MariaDB / MySQL（UJNOJ / HOJ）迁移到 Rhenium PostgreSQL 16+。文件迁移先生成重命名清单，数据库导入随后一次完成题面转换、媒体链接改写和测试点排序。

## 新库迁移

1. 需要后续增量升级的新库，统一从 [DB_init.sql](../DB_init.sql) 或空库上的 [`scripts/rhenium.sh db-init`](../../scripts/rhenium.sh) 初始化。两者均将版本 1–14 记入 `public.schema_migrations`，并加载 RBAC 与语言种子。也可使用 [`scripts/lib/db-migrate.sh`](../../scripts/lib/db-migrate.sh) 的 `db_migrate_run` 对空库执行有序迁移，再加载种子。

   [schema.sql](../schema.sql) 加 [001_init_rbac_languages.sql](../seed/001_init_rbac_languages.sql) 仅用于结构参考和独立初始化，不创建迁移账本。用这两个文件初始化后，不可再直接执行 `rhenium.sh db-init`。迁移器只认领 `0001`，随后执行 `0002` 时因 `submission.judge_version` 已存在而报错。

   已有数据的 PostgreSQL 库不要重建或使用 `--truncate`，也不要仅凭某一列存在就补记全部迁移版本。本次汇总不修复存量库的迁移账本。

2. 安装 Python 依赖（PyMySQL 和 psycopg）。

   ```bash
   python3 -m pip install -r db/legacy-migration/requirements.txt
   ```

3. 复制测试点和图片并生成重命名清单。可先加 `--dry-run` 预览。挂载给以 UID/GID `10001:10001` 运行的容器时，可加 `--chown 10001:10001`。

   ```bash
   bash db/legacy-migration/migrate_data_dir.sh \
     --source-dir "/path/to/legacy-oj" \
     --target-dir "/data/rhenium"
   ```

4. 导入数据库，传入文件迁移生成的两份 JSON 清单。通过环境变量 `MYSQL_PASSWORD` 和 `PG_DSN` 提供连接凭据。

   ```bash
   python3 db/legacy-migration/migrate_mysql_to_pg.py \
     --mysql-host 127.0.0.1 --mysql-port 3306 \
     --mysql-user root --mysql-db online_judge \
     --source-tz "+08:00" --workers 4 \
     --media-rename-map "/data/rhenium/tmp/media_rename_map.json" \
     --testcase-rename-map "/data/rhenium/tmp/testcase_rename_map.json"
   ```

   旧链接包含站点域名时，可重复添加 `--legacy-origin https://old.example.com`，剥离指定域名。

## 导入规则

- 预检校验迁移 `0001`–`0014` 所需的表和列、`public.problem.chk_problem_visibility` 约束及全部 12 个已启用的规范语言；缺少 `0009` 的 `system_config` 默认键、`0013` 的 `legacy_hustoj_user_binding` / `auth.policy.allow_legacy_login` 或 `0014` 的 `(teacher, user:update)` / `(admin, role:assign)` 授权时会输出警告。若目标库 `legacy_hustoj_user_binding` 已存在绑定记录，导入将直接中止以防数据污染。
- 依据 `0011`，仅当旧版 `problem.auth = 1` 时设为公开（`visibility = 1`），其他值（含 `NULL`）均设为隐藏（`visibility = 2`）。
- 规范语言为 C++ 11、C++ 17、C++ 20 及各自的 With O2 版本，C 11、C 11 With O2、Python 3、Java 17、Rust、Go。旧名 `C++` / `C++ With O2` 分别映射为 `C++ 11` / `C++ 11 With O2`，C++ 14 别名归入相应的 C++ 17 版本，`C` / `C With O2` 映射为 `C 11` / `C 11 With O2`。SPJ 采用六个规范 C++ 名称，未识别的历史 SPJ 值保留。独有的历史提交语言以禁用状态补录。
- `problem_case` 以 `pid, id` 顺序流式读取，每次缓冲一道题。按题目 ID 应用输入和输出文件的重命名，再按输入文件去掉 `.in` 的 stem 自然排序（如 `1.in`、`01.in`、`2.in`、`10.in`），同 stem 按完整输入名、输出名和测试点 ID 依次比较。每题的 `sort_order` 从 0 连续编号，原有启用状态和主键保留。
- 题目样例统一为 `[{"input": "...", "output": "..."}]`。默认将 `problem.id <= 2501` 的题面正文、输入描述、输出描述和提示中的旧 HTML 转为 Markdown，并在摘要中记录转换字段数。用 `--html-max-id` 调整边界，或用 `--skip-html-to-md` 跳过转换。
- 默认改写题面、比赛描述、比赛公告、答疑消息、站内公告、工单描述和评论、用户头像中的旧媒体路径，将 `/api/p/problem/upload/`、`/api/c/contest/upload/`、`/api/u/issue/upload/` 分别改为 `/api/uploads/problem/`、`/api/uploads/contest/`、`/api/uploads/issue/`。先在原始题面中按链接边界改写媒体路径，再对适用题号执行 HTML 转 Markdown；转换后不再二次改名。`--media-rename-map` 按类别和完整原文件名匹配，每个链接只应用一次重命名，保留查询串和锚点。`--skip-media-rewrite` 跳过媒体改写，测试点重命名清单仍生效。
- MySQL 大表通过服务端流式游标读取，PostgreSQL 用 `COPY FROM STDIN` 并行导入。导入保留主键和密码哈希，处理重复邮箱及零值日期，拆分旧比赛答疑树，重算用户和题目统计，推进缓存纪元，重置序列并执行 `ANALYZE`。
- `database_structrue.sql` 保存旧库结构基线。旧组、站内信、Remote Judge、冗余排名与统计、旧 RBAC 权限表不导入。如需迁入 `log_error`，使用 `--include-legacy-errors`。

## 已迁移库的独立工具

- [convert_problem_examples.py](convert_problem_examples.py) 将已导入的旧版索引 JSON 样例拆为标准样例数组，支持 `--dry-run`。
- [convert_problem_html_to_md.py](convert_problem_html_to_md.py) 原地转换旧 HTML 题面，默认截至题号 2501，支持 `--dry-run`。
- [rewrite_media_urls.py](rewrite_media_urls.py) 和 [rewrite_media_urls.sql](rewrite_media_urls.sql) 改写已导入的旧媒体链接。Python 版本支持重复指定 `--legacy-origin`、两份重命名清单和 `--dry-run`，并推进缓存纪元。
- [repair_language_history.py](repair_language_history.py) 从旧 MySQL 只读核对已合并的历史语言，支持预览、回滚清单，并报告来源缺失或歧义。
- [test_language_migration.py](test_language_migration.py) 包含离线迁移与修复测试，以及需要独立数据库夹具的语言历史集成测试。

```bash
PYTHONDONTWRITEBYTECODE=1 python3 -B -m unittest discover -s db/legacy-migration -p "test_*.py" -v
```
