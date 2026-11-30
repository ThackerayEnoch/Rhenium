# Legacy Data Migration (`db/legacy-migration/`)

本目录用于存放从旧版 **MySQL / HustOJ** 导出并清洗导入 **Rhenium PostgreSQL 16** 的一次性转换脚本（例如 `pgloader` 配置或 Python 校验脚本）。

迁移要点参考：`docs/backend-reverse-engineering/17-rust-architecture-decision.md` 第五章（保留字、自增序列重置、`TINYINT(1)` → `BOOLEAN`、双密码前缀 `{bcrypt}` / `{md5}` 原样保留）。
