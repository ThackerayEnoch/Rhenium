#!/usr/bin/env bash
set -uo pipefail

# ==============================================================================
# Rhenium 开发检查与常用工具箱
# - 无参数运行：按使用频率分层展示交互式菜单，一条命令选择执行内容（0 号看通俗讲解）。
# - 带参数运行：支持直接执行预设流程（flow / check / guide / contracts-sync 等）。
# ==============================================================================

usage() {
  cat <<'EOF'
Rhenium 开发检查与常用工具箱

用法：
  ./scripts/rhenium.sh [命令]

不带参数直接运行：
  按「高频日常 -> 中频专项 -> 低频运维」打开交互菜单，输入 0 看通俗讲解，输入 q 退出。

可用快捷子命令：
  guide           打印全脚本大白话讲解（讲述各项检查内容与用途）
  flow            全栈全面检查流（OpenSpec + Rust 8 项全面体检 + 契约校验 + 前端 check/test/build）
  check           日常离线快检（Clippy + cargo test + 契约校验 + 前端 check/test）
  contracts-sync  API 契约生成并校验（写入生成契约 -> 查看 git 变更 -> 只读复核一致性）
  contracts       API 契约只读校验（verify-contracts.sh，不修改工作区）
  fmt             Rust 原地格式化并复查格式
  openspec        OpenSpec 严格合规校验（validate --all --strict + --archived）
  build           全栈构建检查（make build）
  infra-up        一键构建并启动开发全栈（8 容器：Nginx/前端/双后端/底座）+ 建库（infra-up.sh）
  infra-down      安全停用开发全栈容器（保留数据卷，infra-down.sh）
  infra-purge     彻底卸载开发全栈容器与全部持久卷（infra-down.sh --purge）
  db-init         在运行中的 Postgres 容器内幂等建表并注入种子数据
  menu            进入交互式菜单
  -h, --help      显示本帮助信息并退出

环境变量与退出码：
  NO_COLOR=1      关闭终端 ANSI 颜色（非交互终端默认自动关闭）
  退出码          0 = 执行成功 | 1 = 存在失败项 | 2 = 参数或环境错误
EOF
}

ROOT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)" || exit 2
BACKEND_DIR="$ROOT_DIR/backend"
MANIFEST="$BACKEND_DIR/Cargo.toml"
cd -- "$ROOT_DIR" || exit 2

BOLD='' DIM='' GREEN='' RED='' YELLOW='' CYAN='' RESET=''
if [[ -t 1 && -z "${NO_COLOR:-}" && "${TERM:-dumb}" != dumb ]]; then
  BOLD=$'\e[1m'
  DIM=$'\e[2m'
  GREEN=$'\e[32m'
  RED=$'\e[31m'
  YELLOW=$'\e[33m'
  CYAN=$'\e[36m'
  RESET=$'\e[0m'
fi

readonly RULE='────────────────────────────────────────────────────────────────────────'

# --- 基础排版与工具解析 -------------------------------------------------------

format_duration() {
  local secs="$1"
  if (( secs >= 60 )); then
    printf '%dm%02ds' "$(( secs / 60 ))" "$(( secs % 60 ))"
  else
    printf '%ds' "$secs"
  fi
}

run_openspec() {
  if [[ -x "$ROOT_DIR/node_modules/.bin/openspec" ]]; then
    "$ROOT_DIR/node_modules/.bin/openspec" "$@"
  elif command -v pnpm >/dev/null 2>&1; then
    pnpm exec openspec "$@"
  else
    printf '  未找到 OpenSpec CLI（需 ./node_modules/.bin/openspec 或 pnpm）\n' >&2
    return 2
  fi
}

run_vp() {
  if [[ -x "$ROOT_DIR/frontend/node_modules/.bin/vp" ]]; then
    (cd "$ROOT_DIR/frontend" && "$ROOT_DIR/frontend/node_modules/.bin/vp" "$@")
  elif command -v pnpm >/dev/null 2>&1; then
    (cd "$ROOT_DIR/frontend" && pnpm exec vp "$@")
  else
    printf '  未找到 Vite+ CLI（需 frontend/node_modules/.bin/vp 或 pnpm）\n' >&2
    return 2
  fi
}

# --- 通用步骤执行与汇总引擎 ---------------------------------------------------

declare -a FLOW_NAMES=()
declare -a FLOW_CODES=()
declare -a FLOW_DURATIONS=()
FLOW_TOTAL_STEPS=0
FLOW_START_TS=0

flow_init() {
  local total="$1" title="$2" subtitle="$3"
  FLOW_NAMES=()
  FLOW_CODES=()
  FLOW_DURATIONS=()
  FLOW_TOTAL_STEPS="$total"
  FLOW_START_TS=$SECONDS

  printf '\n%s%s%s（共 %d 项）%s\n' "$BOLD" "$CYAN" "$title" "$FLOW_TOTAL_STEPS" "$RESET"
  printf '  %s仓库根目录:%s %s\n' "$DIM" "$RESET" "$ROOT_DIR"
  printf '  %s说明:%s       %s\n' "$DIM" "$RESET" "$subtitle"
  printf '%s%s%s\n' "$DIM" "$RULE" "$RESET"
}

flow_step() {
  local name="$1" desc="$2" cmd_preview="$3"
  shift 3

  local step_num=$(( ${#FLOW_NAMES[@]} + 1 ))
  local start_ts=$SECONDS
  local code=0

  printf '\n%s%s[%2d/%d] %s%s\n' "$BOLD" "$CYAN" "$step_num" "$FLOW_TOTAL_STEPS" "$name" "$RESET"
  printf '  %s说明：%s%s\n' "$DIM" "$RESET" "$desc"
  printf '  %s命令：%s%s\n\n' "$DIM" "$cmd_preview" "$RESET"

  "$@" || code=$?

  local elapsed=$(( SECONDS - start_ts ))
  FLOW_NAMES+=("$name")
  FLOW_CODES+=("$code")
  FLOW_DURATIONS+=("$elapsed")

  printf '\n'
  if (( code == 0 )); then
    printf '  %s✓ PASS%s  %s (%s)\n' "$GREEN" "$RESET" "$name" "$(format_duration "$elapsed")"
  else
    printf '  %s✗ FAIL%s  %s (退出码 %d, %s)\n' "$RED" "$RESET" "$name" "$code" "$(format_duration "$elapsed")"
  fi
  return "$code"
}

flow_summary() {
  local summary_title="$1"
  local total_elapsed=$(( SECONDS - FLOW_START_TS ))
  local passed=0 failed=0

  printf '\n%s%s%s\n' "$DIM" "$RULE" "$RESET"
  printf '%s%s%s%s\n' "$BOLD" "$CYAN" "$summary_title" "$RESET"
  printf '%s%s%s\n' "$DIM" "$RULE" "$RESET"
  printf '  %s步骤     状态  耗时  退出码   检查/任务项%s\n' "$DIM" "$RESET"

  for i in "${!FLOW_NAMES[@]}"; do
    local idx=$(( i + 1 ))
    local name="${FLOW_NAMES[i]}"
    local code="${FLOW_CODES[i]}"
    local dur_str
    dur_str="$(format_duration "${FLOW_DURATIONS[i]}")"

    if (( code == 0 )); then
      passed=$(( passed + 1 ))
      printf '  [%2d/%d]  %sPASS%s  %-4s  %-7s  |  %s\n' \
        "$idx" "$FLOW_TOTAL_STEPS" "$GREEN" "$RESET" "$dur_str" '-' "$name"
    else
      failed=$(( failed + 1 ))
      printf '  [%2d/%d]  %sFAIL%s  %-4s  %-7s  |  %s\n' \
        "$idx" "$FLOW_TOTAL_STEPS" "$RED" "$RESET" "$dur_str" "exit $code" "$name"
    fi
  done

  printf '%s%s%s\n' "$DIM" "$RULE" "$RESET"
  printf '  总计 %d 项：%s%d 通过%s，%s%d 失败%s，总耗时 %s\n' \
    "${#FLOW_NAMES[@]}" "$GREEN" "$passed" "$RESET" "$RED" "$failed" "$RESET" "$(format_duration "$total_elapsed")"

  if (( failed != 0 )); then
    printf '  %s✗ 存在未通过项，请查看上方对应 [序号/%d] 的工具输出排查。%s\n' \
      "$RED" "$FLOW_TOTAL_STEPS" "$RESET"
    return 1
  fi
  printf '  %s✓ 全部 %d 项完成且通过。%s\n' "$GREEN" "$FLOW_TOTAL_STEPS" "$RESET"
  return 0
}

# --- 1) 全栈全面检查流（14 步只读）------------------------------------------

run_comprehensive_check_flow() {
  flow_init 14 'Rhenium 全栈全面检查流（只读不改源码）' \
    '覆盖 OpenSpec、Rust 全量 8 项体检、API 契约与前端全套验证；单项失败不中断，最终统一汇总。'

  flow_step \
    'OpenSpec 活动项严格校验' \
    '校验所有活动 Specs 与 Changes 的格式和规则。' \
    'openspec validate --all --strict' \
    run_openspec validate --all --strict || true

  flow_step \
    'OpenSpec 归档任务校验' \
    '确认已归档 Changes 的任务清单全部完成。' \
    'openspec validate --archived' \
    run_openspec validate --archived || true

  flow_step \
    'Rust 格式只读检查' \
    '对照 backend/rustfmt.toml 检查工作区格式差异，不会修改源码。' \
    'cargo fmt --manifest-path backend/Cargo.toml --all -- --check' \
    cargo fmt --manifest-path "$MANIFEST" --all -- --check || true

  flow_step \
    'Clippy 静态分析' \
    '全 Workspace、全 Target 与全 Feature 严格检查（-D warnings）。' \
    'cargo clippy --manifest-path backend/Cargo.toml --workspace --all-targets --all-features --locked -- -D warnings' \
    cargo clippy --manifest-path "$MANIFEST" --workspace --all-targets --all-features --locked -- -D warnings || true

  flow_step \
    'Workspace 编译检查' \
    '严格按 backend/Cargo.lock 验证全量类型与编译兼容性。' \
    'cargo check --manifest-path backend/Cargo.toml --workspace --all-targets --locked' \
    cargo check --manifest-path "$MANIFEST" --workspace --all-targets --locked || true

  flow_step \
    '单元测试 (Nextest CI)' \
    '按 backend/.config/nextest.toml 的 ci 配置运行后端全部测试（禁重试）。' \
    'cargo nextest run --manifest-path backend/Cargo.toml --profile ci --workspace --locked' \
    cargo nextest run --manifest-path "$MANIFEST" --profile ci --workspace --locked || true

  flow_step \
    '刷新安全公告库 (cargo-deny)' \
    '刷新本机 RustSec 公告缓存（需联网，离线环境预期失败）。' \
    'cargo deny --manifest-path backend/Cargo.toml fetch db' \
    cargo deny --manifest-path "$MANIFEST" fetch db || true

  flow_step \
    '依赖策略检查 (cargo-deny)' \
    '依据 backend/deny.toml 校验公告、禁用项与来源（跳过 licenses）。' \
    'cargo deny --manifest-path backend/Cargo.toml --locked check --hide-inclusion-graph advisories bans sources' \
    cargo deny --manifest-path "$MANIFEST" --locked check --hide-inclusion-graph advisories bans sources || true

  flow_step \
    'RustSec 漏洞扫描 (cargo-audit)' \
    '对照 RustSec 公告库扫描 backend/Cargo.lock 中的已知 CVE 漏洞。' \
    'cargo audit --file backend/Cargo.lock' \
    cargo audit --file "$BACKEND_DIR/Cargo.lock" || true

  flow_step \
    '疑似冗余依赖扫描 (cargo-machete)' \
    '检出 Cargo.toml 中暂未在源码引用的依赖（仅作人工复核线索）。' \
    'cargo machete backend' \
    cargo machete "$BACKEND_DIR" || true

  flow_step \
    'API 契约一致性只读校验' \
    '导出至临时目录比对 openapi.json、contracts/ts 与 schema.d.ts（只读）。' \
    './scripts/verify-contracts.sh' \
    "$ROOT_DIR/scripts/verify-contracts.sh" || true

  flow_step \
    '前端综合检查 (vp check)' \
    '运行前端格式化、Oxlint 与 TypeScript 类型检查。' \
    '(cd frontend && vp check)' \
    run_vp check || true

  flow_step \
    '前端单元测试 (vp test)' \
    '非监听模式执行 Vitest 测试套件。' \
    '(cd frontend && vp test --run)' \
    run_vp test --run || true

  flow_step \
    '前端生产构建 (vp build)' \
    '验证前端 SPA 能否完整打包输出至 dist/。' \
    '(cd frontend && vp build)' \
    run_vp build || true

  flow_summary '全栈全面检查流结果汇总'
}

# --- 2) 日常离线快检（5 步汇总）---------------------------------------------

run_quick_check_flow() {
  flow_init 5 'Rhenium 日常离线快检（等价 make check）' \
    '跳过耗时打包与联网漏洞库扫描，快速校验 Clippy、Rust 测试、API 契约及前端检查/单测。'

  flow_step \
    'Rust Clippy 静态分析' \
    '检查全 Workspace 与全部 Target（-D warnings）。' \
    'cargo clippy --manifest-path backend/Cargo.toml --workspace --all-targets --locked -- -D warnings' \
    cargo clippy --manifest-path "$MANIFEST" --workspace --all-targets --locked -- -D warnings || true

  flow_step \
    'Rust 单元测试 (cargo test)' \
    '按 Cargo.lock 锁定依赖运行全部后端测试。' \
    'cargo test --manifest-path backend/Cargo.toml --workspace --locked' \
    cargo test --manifest-path "$MANIFEST" --workspace --locked || true

  flow_step \
    'API 契约只读校验' \
    '导出至临时目录比对 openapi.json、contracts/ts 与 schema.d.ts。' \
    './scripts/verify-contracts.sh' \
    "$ROOT_DIR/scripts/verify-contracts.sh" || true

  flow_step \
    '前端综合检查 (vp check)' \
    '检查前端代码格式、Lint 与 TypeScript 类型。' \
    '(cd frontend && vp check)' \
    run_vp check || true

  flow_step \
    '前端单元测试 (vp test)' \
    '非监听模式运行 Vitest 单测。' \
    '(cd frontend && vp test --run)' \
    run_vp test --run || true

  flow_summary '日常离线快检结果汇总'
}

# --- 3) API 契约生成与校验流程 ------------------------------------------------

show_contracts_diff_scope() {
  git status -s -- contracts/ frontend/src/api/generated/ && \
    git diff --stat -- contracts/ frontend/src/api/generated/
}

run_contracts_generate_and_verify() {
  local require_confirm="${1:-yes}"

  if [[ "$require_confirm" == 'yes' ]]; then
    printf '%s⚠ 将从 Rust 后端重新生成并覆盖 contracts/openapi.json、contracts/ts/ 与 frontend/src/api/generated/schema.d.ts。%s\n' \
      "$YELLOW" "$RESET"
    printf '确认继续生成并校验吗？[y/N]: '
    local ans=''
    read -r ans || return 1
    case "$ans" in
      y|Y|yes|YES) ;;
      *) printf '已取消 API 契约生成。\n'; return 0 ;;
    esac
  fi

  flow_init 3 'API 契约生成与校验流程' \
    '同步生成契约文件 -> 查看工作区变更范围 -> 只读回检确认前后端一致。'

  flow_step \
    '生成并写入 API 契约产物' \
    '运行 sync-contracts.sh 更新 openapi.json、contracts/ts 与 schema.d.ts。' \
    './scripts/sync-contracts.sh' \
    "$ROOT_DIR/scripts/sync-contracts.sh" || true

  flow_step \
    '查看契约文件变更范围' \
    '展示 contracts/ 与 frontend/src/api/generated/ 的 git 状态和变更统计。' \
    'git status -s && git diff --stat' \
    show_contracts_diff_scope || true

  flow_step \
    '只读复核契约一致性' \
    '用 verify-contracts.sh 复查生成产物是否稳定无漂移。' \
    './scripts/verify-contracts.sh' \
    "$ROOT_DIR/scripts/verify-contracts.sh" || true

  flow_summary 'API 契约生成与校验结果汇总'
}

# --- 5/6/7/8 专项流程（均带汇总表）--------------------------------------------

run_rust_fmt_fix() {
  flow_init 2 'Rust 代码自动格式化与复查' \
    '按 backend/rustfmt.toml 原地整理源码格式，再执行 --check 复核。'

  flow_step \
    '执行 cargo fmt 原地格式化' \
    '更新 Workspace 下所有 Rust 源文件的排版。' \
    'cargo fmt --manifest-path backend/Cargo.toml --all' \
    cargo fmt --manifest-path "$MANIFEST" --all || true

  flow_step \
    '复查 Rust 代码格式' \
    '确认整个 Workspace 已无格式差异。' \
    'cargo fmt --manifest-path backend/Cargo.toml --all -- --check' \
    cargo fmt --manifest-path "$MANIFEST" --all -- --check || true

  flow_summary 'Rust 自动格式化结果汇总'
}

run_openspec_overview() {
  flow_init 3 'OpenSpec 状态总览' \
    '检查 OpenSpec 目录健康度、当前活动变更进度与列表（只读）。'

  flow_step 'OpenSpec 环境诊断' '检查 OpenSpec 根目录配置与关联状态。' 'openspec doctor' \
    run_openspec doctor || true
  flow_step 'OpenSpec 变更状态' '查看当前活动 Change 产物进度。' 'openspec status' \
    run_openspec status || true
  flow_step 'OpenSpec 活动列表' '列出所有未归档 Change。' 'openspec list' \
    run_openspec list || true

  flow_summary 'OpenSpec 状态总览汇总'
}

run_openspec_validate_both() {
  flow_init 2 'OpenSpec 严格合规校验' \
    '同时校验活动 Specs/Changes 与已归档 Changes 的任务完成情况（只读）。'

  flow_step 'OpenSpec 活动项严格校验' '严格检查所有活动 Specs 与 Changes。' 'openspec validate --all --strict' \
    run_openspec validate --all --strict || true
  flow_step 'OpenSpec 归档任务校验' '校验已归档 Changes 的任务清单是否全部勾选。' 'openspec validate --archived' \
    run_openspec validate --archived || true

  flow_summary 'OpenSpec 严格校验结果汇总'
}

run_build_flow() {
  flow_init 4 'Rhenium 全栈构建检查（等价 make build）' \
    '编译后端 Release 二进制 -> 只读校验契约 -> 检查前端并打包 dist/。'

  flow_step \
    '后端 Release 编译' \
    '构建 rhenium-api 与 rhenium-judger 的 Release 产物。' \
    'cargo build --release --locked --manifest-path backend/Cargo.toml -p rhenium-api -p rhenium-judger' \
    cargo build --release --locked --manifest-path "$MANIFEST" -p rhenium-api -p rhenium-judger || true

  flow_step \
    'API 契约只读校验' \
    '确认生成契约与当前后端一致。' \
    './scripts/verify-contracts.sh' \
    "$ROOT_DIR/scripts/verify-contracts.sh" || true

  flow_step \
    '前端综合检查 (vp check)' \
    '打包前执行格式、Lint 与 TypeScript 检查。' \
    '(cd frontend && vp check)' \
    run_vp check || true

  flow_step \
    '前端生产打包 (vp build)' \
    '构建 frontend/dist/ 生产静态产物。' \
    '(cd frontend && vp build)' \
    run_vp build || true

  flow_summary '全栈构建检查结果汇总'
}

run_db_migrate_seed() {
  local compose_file="$ROOT_DIR/deploy/compose.dev.yml"
  local env_file="$ROOT_DIR/.env"
  local pg_user='rhenium'
  local pg_db='rhenium'

  if ! command -v docker >/dev/null 2>&1 || ! docker info >/dev/null 2>&1; then
    printf '%s✗ Docker 不可用或守护进程未启动，无法执行容器内数据库初始化。%s\n' "$RED" "$RESET" >&2
    return 2
  fi

  if [[ ! -f "$env_file" && -f "$ROOT_DIR/.env.example" ]]; then
    cp "$ROOT_DIR/.env.example" "$env_file"
  fi
  if [[ -f "$env_file" ]]; then
    set -a
    # shellcheck disable=SC1090
    source "$env_file"
    set +a
    pg_user="${POSTGRES_USER:-rhenium}"
    pg_db="${POSTGRES_DB:-rhenium}"
  fi

  local running=''
  running="$(docker compose --env-file "$env_file" -f "$compose_file" ps --services --filter 'status=running' 2>/dev/null || true)"
  if ! printf '%s\n' "$running" | grep -qx 'postgres'; then
    printf '%s✗ postgres 开发容器尚未运行，请先执行 9) 一键启动开发基础设施。%s\n' "$RED" "$RESET" >&2
    return 1
  fi

  flow_init 2 '容器内幂等初始化数据库' \
    '通过 postgres 容器内 psql 完成首次建表与幂等种子注入，无需宿主机安装 sqlx/psql。'

  init_schema_if_empty() {
    local exists=''
    exists="$(docker compose --env-file "$env_file" -f "$compose_file" exec -T postgres \
      psql -v ON_ERROR_STOP=1 -U "$pg_user" -d "$pg_db" -tAc "SELECT to_regclass('public.user_account');")" || return $?
    exists="$(printf '%s' "$exists" | tr -d '[:space:]')"
    if [[ -z "$exists" ]]; then
      docker compose --env-file "$env_file" -f "$compose_file" exec -T postgres \
        psql -v ON_ERROR_STOP=1 -U "$pg_user" -d "$pg_db" < "$ROOT_DIR/db/migrations/0001_init.sql"
    else
      printf '  ℹ 表 user_account 已存在，跳过 0001_init.sql 建表（保留已有数据）。\n'
    fi
  }

  inject_seed() {
    docker compose --env-file "$env_file" -f "$compose_file" exec -T postgres \
      psql -v ON_ERROR_STOP=1 -U "$pg_user" -d "$pg_db" < "$ROOT_DIR/db/seed/001_init_rbac_languages.sql"
  }

  flow_step '检测并初始化核心表结构' '空库导入 db/migrations/0001_init.sql，已有库保留数据。' \
    'docker compose exec -T postgres psql < db/migrations/0001_init.sql' init_schema_if_empty || true
  flow_step '注入幂等初始化种子数据' '导入角色、系统配置与默认语言（ON CONFLICT DO NOTHING）。' \
    'docker compose exec -T postgres psql < db/seed/001_init_rbac_languages.sql' inject_seed || true

  flow_summary '数据库初始化结果汇总'
}

# --- 脚本通俗讲解（0 号菜单 / guide 子命令）-----------------------------------

print_script_guide() {
  printf '\n%s========================================================================%s\n' "$CYAN" "$RESET"
  printf '%s%s  Rhenium 工具箱大白话讲解（各项查什么、用来干嘛）%s\n' "$BOLD" "$CYAN" "$RESET"
  printf '%s========================================================================%s\n' "$CYAN" "$RESET"

  printf '\n%s一句话选法：%s\n' "$BOLD" "$RESET"
  printf '  - 改完代码准备提交前，跑 %s[1]%s 把全栈安检全部过一遍；\n' "$CYAN" "$RESET"
  printf '  - 断网/赶时间只想快速自测代码逻辑，跑 %s[2]%s；\n' "$CYAN" "$RESET"
  printf '  - 只要动了后端接口路径、请求参数、返回字段或错误码，跑 %s[3]%s 同步给前端。\n' "$CYAN" "$RESET"

  printf '\n%s【高频 · 日常开发检查与契约】%s\n' "$BOLD" "$RESET"
  printf '  %s1) 全栈全面检查流%s  [只看不改]\n' "$CYAN" "$RESET"
  printf '     用来给整套项目做一次“全身大体检”，一共 14 步：\n'
  printf '     - 查需求规范（1-2步）：OpenSpec 规格和已归档任务写法合不合规、任务有没有勾完。\n'
  printf '     - 查后端代码（3-6步）：Rust 代码格式齐不齐、Clippy 有没有隐患写法、能不能编译、单元测试过不过。\n'
  printf '     - 查后端依赖（7-10步）：更新并扫描 RustSec 已知安全漏洞（需联网）、禁用包/来源风险、疑似多余依赖。\n'
  printf '     - 查接口对齐（11步）：确认后端代码和已提交的 OpenAPI / TS 类型文件完全一致。\n'
  printf '     - 查前端代码（12-14步）：检查代码格式、语法/TS类型错误、前端单元测试、以及能否成功打包。\n'
  printf '  %s2) 日常离线快检%s    [只看不改]\n' "$CYAN" "$RESET"
  printf '     相当于简化版体检，去掉了耗时的打包和需联网的安全库扫描，只查 Clippy、Rust 测试、\n'
  printf '     契约比对和前端检查/单测。平常写完一小段代码随时跑，最快几秒钟就能出结果。\n'
  printf '  %s3) API 契约生成与校验%s  [会更新契约文件]\n' "$CYAN" "$RESET"
  printf '     本项目的接口定义以 Rust 后端为准。改完接口后跑它，会自动重新生成 openapi.json、\n'
  printf '     contracts/ts/ 和前端的 schema.d.ts，再顺手帮你展示改了哪些文件并校验一次一致性。\n'
  printf '  %s4) API 契约只读校验%s  [只看不改]\n' "$CYAN" "$RESET"
  printf '     专门抓“后端接口改了但忘了同步契约给前端”的问题。只生成到临时目录比对，绝不乱改你仓库里的文件。\n'
  printf '  %s5) Rust 自动格式化%s   [会修改 .rs 格式]\n' "$CYAN" "$RESET"
  printf '     按项目统一的缩进、换行宽度自动帮你把所有 Rust 代码排版整理好，顺便复查确认格式全部达标。\n'

  printf '\n%s【中频 · 规范校验、构建与本地底座】%s\n' "$BOLD" "$RESET"
  printf '  %s6) OpenSpec 严格校验%s  [只看不改]\n' "$CYAN" "$RESET"
  printf '     如果你写了新的 OpenSpec 需求/变更提案，用它检查格式对不对、归档的 Change 任务是不是都打勾了。\n'
  printf '  %s7) OpenSpec 状态总览%s  [只看不改]\n' "$CYAN" "$RESET"
  printf '     查看当前 OpenSpec 环境正不正常、有哪些进行中的需求变更，方便开工前看进度。\n'
  printf '  %s8) 全栈构建检查%s      [生成构建产物]\n' "$CYAN" "$RESET"
  printf '     真刀真枪以 Release 模式编译 API 和判题服务，并做前端正式打包（注意这一项不跑前端单测）。\n'
  printf '  %s9) 一键启动开发全栈+建库%s [启动 8 容器 + 等待健康 + 首次自动建表灌数]\n' "$CYAN" "$RESET"
  printf '     构建并拉起 Nginx + 前端(Vite+ 热更新) + rhenium-api + rhenium-judger + Postgres +\n'
  printf '     Redis + RabbitMQ + go-judge 共 8 个容器（默认绑定 127.0.0.1），等待就绪后自动建表灌种子。\n'
  printf '  %s10) 安全停用开发全栈%s  [保留数据卷]\n' "$CYAN" "$RESET"
  printf '     关闭并移除全部开发容器和网络，但保留数据库/Redis/RabbitMQ/共享文件等持久卷，下次秒恢复。\n'
  printf '  %s11) 彻底卸载开发全栈%s  [会清数据卷，需确认]\n' "$CYAN" "$RESET"
  printf '     停止并删除全部开发容器、网络和持久化数据卷（含共享上传卷/容器依赖卷），适合彻底重置环境。\n'

  printf '\n%s【低频 · 环境初始化与数据库运维】%s\n' "$BOLD" "$RESET"
  printf '  %s12) 初始化本地依赖%s   [首次用]\n' "$CYAN" "$RESET"
  printf '     新拉代码或新电脑用：检查 cargo/rustc/pnpm 齐不齐、自动复制 .env 配置文件并安装前端依赖。\n'
  printf '  %s13) 容器内数据库建表与种子%s [无需本机装 psql/sqlx]\n' "$CYAN" "$RESET"
  printf '     直接连接运行中的 Postgres 容器：空库时执行 0001_init.sql 建表，并幂等导入默认角色、配置与语言数据。\n'

  printf '\n%s小贴士：%s\n' "$DIM" "$RESET"
  printf '  - 想在终端之外保存一份文字版讲解，可执行：./scripts/rhenium.sh guide > scripts-guide.md\n'
  printf '%s========================================================================%s\n' "$CYAN" "$RESET"
}

# --- 按使用频率分层的交互菜单 -------------------------------------------------

print_menu() {
  printf '\n%s========================================================================%s\n' "$CYAN" "$RESET"
  printf '%s%s  Rhenium 开发检查与常用工具箱%s\n' "$BOLD" "$CYAN" "$RESET"
  printf '%s========================================================================%s\n' "$CYAN" "$RESET"
  printf '  %s仓库目录:%s %s\n\n' "$DIM" "$RESET" "$ROOT_DIR"

  printf '  %s【高频 · 日常开发检查与契约】%s\n' "$BOLD" "$RESET"
  printf '    %s1)%s 全栈全面检查流   (OpenSpec + Rust 8 项全面体检 + 契约 + 前端全套，14 步只读)\n' "$CYAN" "$RESET"
  printf '    %s2)%s 日常离线快检     (make check: Clippy + cargo test + 契约校验 + 前端 check/test)\n' "$CYAN" "$RESET"
  printf '    %s3)%s API 契约生成与校验 (sync 生成更新 -> git diff 预览 -> verify 只读复核)\n' "$CYAN" "$RESET"
  printf '    %s4)%s API 契约只读校验  (./scripts/verify-contracts.sh 不改动工作区)\n' "$CYAN" "$RESET"
  printf '    %s5)%s Rust 自动格式化   (cargo fmt 原地格式化源码并复查)\n' "$CYAN" "$RESET"

  printf '\n  %s【中频 · 规范校验、构建与本地底座】%s\n' "$BOLD" "$RESET"
  printf '    %s6)%s OpenSpec 严格校验 (validate --all --strict + --archived)\n' "$CYAN" "$RESET"
  printf '    %s7)%s OpenSpec 状态总览 (doctor + status + list)\n' "$CYAN" "$RESET"
  printf '    %s8)%s 全栈构建检查     (make build: Release 后端 + 契约校验 + 前端 build)\n' "$CYAN" "$RESET"
  printf '    %s9)%s 一键启动开发全栈 (Nginx+前端+双后端+4底座 8 容器 + 建库灌数)\n' "$CYAN" "$RESET"
  printf '   %s10)%s 安全停用开发全栈 (停用全栈容器，保留数据库/缓存/共享文件卷)\n' "$CYAN" "$RESET"
  printf '   %s11)%s 彻底卸载开发全栈 (删除全栈容器、网络及全部数据卷，带二次确认)\n' "$CYAN" "$RESET"

  printf '\n  %s【低频 · 环境初始化与数据库运维】%s\n' "$BOLD" "$RESET"
  printf '   %s12)%s 初始化本地依赖   (./scripts/bootstrap-dev.sh)\n' "$CYAN" "$RESET"
  printf '   %s13)%s 数据库建表与种子 (容器内 psql 幂等初始化，无需本机装 sqlx)\n' "$CYAN" "$RESET"

  printf '\n  %s【说明与退出】%s\n' "$BOLD" "$RESET"
  printf '    %s0)%s 生成脚本讲解     (大白话说明 1-13 项各查了什么、分别用来干嘛)\n' "$CYAN" "$RESET"
  printf '    %sq)%s 退出工具箱\n' "$DIM" "$RESET"
  printf '%s%s%s\n' "$DIM" "$RULE" "$RESET"
}

dispatch_menu_choice() {
  local choice="$1"
  case "$choice" in
    0)  print_script_guide ;;
    1)  run_comprehensive_check_flow ;;
    2)  run_quick_check_flow ;;
    3)  run_contracts_generate_and_verify yes ;;
    4)  "$ROOT_DIR/scripts/verify-contracts.sh" ;;
    5)  run_rust_fmt_fix ;;
    6)  run_openspec_validate_both ;;
    7)  run_openspec_overview ;;
    8)  run_build_flow ;;
    9)  "$ROOT_DIR/scripts/infra-up.sh" ;;
    10) "$ROOT_DIR/scripts/infra-down.sh" ;;
    11) "$ROOT_DIR/scripts/infra-down.sh" --purge ;;
    12) "$ROOT_DIR/scripts/bootstrap-dev.sh" ;;
    13) run_db_migrate_seed ;;
    q|Q|exit) return 99 ;;
    *)
      printf '%s无效选项：%s（请输入 0-13，或 q 退出）%s\n' "$RED" "$choice" "$RESET"
      return 2
      ;;
  esac
}

run_interactive_menu() {
  local choice='' rc=0
  while true; do
    print_menu
    printf '请选择要执行的操作 [0-13, q 退出]: '
    if ! read -r choice; then
      printf '\n'
      break
    fi

    rc=0
    dispatch_menu_choice "$choice" || rc=$?
    if (( rc == 99 )); then
      printf '已退出 Rhenium 工具箱。\n'
      break
    fi

    if (( rc == 0 )); then
      printf '\n%s✓ 所选任务执行完成（退出码 0）。%s\n' "$GREEN" "$RESET"
    else
      printf '\n%s✗ 所选任务退出状态：%d。%s\n' "$RED" "$rc" "$RESET"
    fi

    if [[ -t 0 ]]; then
      printf '\n按回车返回菜单（输入 q 后回车退出）: '
      local next=''
      read -r next || break
      case "$next" in
        q|Q) break ;;
      esac
    fi
  done
}

# --- 入口路由 -----------------------------------------------------------------

if (( $# > 1 )); then
  printf '参数过多。使用 --help 查看用法。\n' >&2
  exit 2
fi

case "${1:-menu}" in
  menu)           run_interactive_menu ;;
  guide)          print_script_guide ;;
  flow)           run_comprehensive_check_flow ;;
  check)          run_quick_check_flow ;;
  contracts-sync) run_contracts_generate_and_verify no ;;
  contracts)      "$ROOT_DIR/scripts/verify-contracts.sh" ;;
  fmt)            run_rust_fmt_fix ;;
  openspec)       run_openspec_validate_both ;;
  build)          run_build_flow ;;
  infra-up)       "$ROOT_DIR/scripts/infra-up.sh" ;;
  infra-down)     "$ROOT_DIR/scripts/infra-down.sh" ;;
  infra-purge)    "$ROOT_DIR/scripts/infra-down.sh" --purge ;;
  db-init)        run_db_migrate_seed ;;
  -h|--help)      usage; exit 0 ;;
  *)
    printf '未知命令：%s。使用 --help 查看用法。\n' "$1" >&2
    exit 2
    ;;
esac
