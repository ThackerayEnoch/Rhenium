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
  guide               打印全脚本大白话讲解（讲述各项用途与检查内容）
  update              一键更新全部业务（契约 -> 重编 API/Judger -> 重启前端/Nginx）
  update-api          重编译并重启 rhenium-api 容器
  update-judger       重编译并重启 rhenium-judger 容器
  contracts-sync      API 契约生成并校验（写入生成契约 -> git 预览 -> 只读复核）
  restart-frontend    重启 frontend 前端开发容器
  reinstall-frontend  重新安装前端依赖并重建启动 frontend 容器
  restart-nginx       重启 Nginx 反向代理容器
  logs-api            查看 rhenium-api 容器日志
  logs-judger         查看 rhenium-judger 容器日志
  logs-frontend       查看 frontend 容器日志
  logs                同屏查看 api + judger + frontend 聚合日志
  flow                全栈全面检查流（OpenSpec + Rust 8 项体检 + 契约 + 前端全套）
  check               日常离线快检（Clippy + cargo test + 契约校验 + 前端 check/test）
  contracts           API 契约只读校验（verify-contracts.sh，不修改工作区）
  fmt                 Rust 原地格式化并复查格式
  openspec            OpenSpec 严格合规校验（validate --all --strict + --archived）
  build               全栈构建检查（make build）
  infra-only-up       仅启动 4 个基础设施容器（Postgres/Redis/RabbitMQ/go-judge，不建库）
  infra-only-down     仅停用 4 个基础设施容器（保留数据卷）
  stack-up            启动整个业务（8 容器全栈，不重复建库灌数）
  stack-down          停用整个业务（安全停用全栈容器，保留数据卷）
  infra-up            一键构建并启动开发全栈（8 容器）+ 建库灌数（infra-up.sh）
  infra-down          安全停用开发全栈容器（保留数据卷，infra-down.sh）
  infra-purge         彻底卸载开发全栈容器与全部持久卷（infra-down.sh --purge）
  db-init             在运行中的 Postgres 容器内幂等建表并注入种子数据
  menu                进入交互式菜单
  -h, --help          显示本帮助信息并退出

环境变量与退出码：
  NO_COLOR=1      关闭终端 ANSI 颜色（非交互终端默认自动关闭）
  退出码          0 = 执行成功 | 1 = 存在失败项 | 2 = 参数或环境错误
EOF
}

ROOT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)" || exit 2
BACKEND_DIR="$ROOT_DIR/backend"
MANIFEST="$BACKEND_DIR/Cargo.toml"
cd -- "$ROOT_DIR" || exit 2
source "$ROOT_DIR/scripts/lib/db-migrate.sh"
source "$ROOT_DIR/scripts/lib/tool-path.sh"
source "$ROOT_DIR/scripts/lib/env-token.sh"
rhenium_init_tool_path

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

run_cargo() {
  rhenium_require_cargo || return $?
  cargo "$@"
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
    run_cargo fmt --manifest-path "$MANIFEST" --all -- --check || true

  flow_step \
    'Clippy 静态分析' \
    '全 Workspace、全 Target 与全 Feature 严格检查（-D warnings）。' \
    'cargo clippy --manifest-path backend/Cargo.toml --workspace --all-targets --all-features --locked -- -D warnings' \
    run_cargo clippy --manifest-path "$MANIFEST" --workspace --all-targets --all-features --locked -- -D warnings || true

  flow_step \
    'Workspace 编译检查' \
    '严格按 backend/Cargo.lock 验证全量类型与编译兼容性。' \
    'cargo check --manifest-path backend/Cargo.toml --workspace --all-targets --locked' \
    run_cargo check --manifest-path "$MANIFEST" --workspace --all-targets --locked || true

  flow_step \
    '单元测试 (Nextest CI)' \
    '按 backend/.config/nextest.toml 的 ci 配置运行后端全部测试（禁重试）。' \
    'cargo nextest run --manifest-path backend/Cargo.toml --profile ci --workspace --locked' \
    run_cargo nextest run --manifest-path "$MANIFEST" --profile ci --workspace --locked || true

  flow_step \
    '刷新安全公告库 (cargo-deny)' \
    '刷新本机 RustSec 公告缓存（需联网，离线环境预期失败）。' \
    'cargo deny --manifest-path backend/Cargo.toml fetch db' \
    run_cargo deny --manifest-path "$MANIFEST" fetch db || true

  flow_step \
    '依赖策略检查 (cargo-deny)' \
    '依据 backend/deny.toml 全量校验公告、禁用项、许可证与来源。' \
    'cargo deny --manifest-path backend/Cargo.toml --locked check --hide-inclusion-graph all' \
    run_cargo deny --manifest-path "$MANIFEST" --locked check --hide-inclusion-graph all || true

  flow_step \
    'RustSec 漏洞扫描 (cargo-audit)' \
    '对照 RustSec 公告库扫描 backend/Cargo.lock 中的已知 CVE 漏洞。' \
    'cargo audit --file backend/Cargo.lock' \
    run_cargo audit --file "$BACKEND_DIR/Cargo.lock" || true

  flow_step \
    '疑似冗余依赖扫描 (cargo-machete)' \
    '检出 Cargo.toml 中暂未在源码引用的依赖（仅作人工复核线索）。' \
    'cargo machete backend' \
    run_cargo machete "$BACKEND_DIR" || true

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
    run_cargo clippy --manifest-path "$MANIFEST" --workspace --all-targets --locked -- -D warnings || true

  flow_step \
    'Rust 单元测试 (cargo test)' \
    '按 Cargo.lock 锁定依赖运行全部后端测试。' \
    'cargo test --manifest-path backend/Cargo.toml --workspace --locked' \
    run_cargo test --manifest-path "$MANIFEST" --workspace --locked || true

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
    run_cargo fmt --manifest-path "$MANIFEST" --all || true

  flow_step \
    '复查 Rust 代码格式' \
    '确认整个 Workspace 已无格式差异。' \
    'cargo fmt --manifest-path backend/Cargo.toml --all -- --check' \
    run_cargo fmt --manifest-path "$MANIFEST" --all -- --check || true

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
    run_cargo build --release --locked --manifest-path "$MANIFEST" -p rhenium-api -p rhenium-judger || true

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

readonly DEV_COMPOSE_FILE="$ROOT_DIR/deploy/compose.dev.yml"
readonly DEV_ENV_FILE="$ROOT_DIR/.env"

ensure_dev_compose_ready() {
  if ! command -v docker >/dev/null 2>&1; then
    printf '%s✗ 未找到 docker 命令。%s\n' "$RED" "$RESET" >&2
    return 2
  fi
  if ! docker compose version >/dev/null 2>&1; then
    printf '%s✗ 当前 docker 不支持 Compose v2 插件。%s\n' "$RED" "$RESET" >&2
    return 2
  fi
  if ! docker info >/dev/null 2>&1; then
    printf '%s✗ Docker 守护进程未运行，请先启动 Docker 后重试。%s\n' "$RED" "$RESET" >&2
    return 2
  fi
  rhenium_ensure_judger_internal_token "$DEV_ENV_FILE" "$ROOT_DIR/.env.example"
}

dev_compose() {
  docker compose --env-file "$DEV_ENV_FILE" -f "$DEV_COMPOSE_FILE" "$@"
}

restart_or_start_service() {
  local svc="$1"
  local cid=''
  cid="$(dev_compose ps -q "$svc" 2>/dev/null || true)"
  if [[ -n "$cid" ]]; then
    dev_compose restart "$svc"
  else
    dev_compose up -d --no-deps "$svc"
  fi
}

rebuild_and_start_service() {
  local svc="$1"
  dev_compose up -d --build --wait "$svc"
}

run_single_service_refresh() {
  local title="$1" desc="$2" cmd_preview="$3" fn="$4"
  shift 4

  ensure_dev_compose_ready || return $?
  flow_init 1 "$title" '直接作用于 compose.dev.yml 开发全栈容器（保留数据库与持久化数据卷）。'
  flow_step "$title" "$desc" "$cmd_preview" "$fn" "$@" || true
  flow_summary "${title}结果汇总"
}

run_reinstall_frontend() {
  ensure_dev_compose_ready || return $?
  flow_init 3 '重新安装前端依赖并重建启动' \
    '按最新 package.json 与 pnpm-lock.yaml 刷新 rhenium_frontend_node_modules 卷并重启 frontend。'

  flow_step \
    '重建 frontend 开发镜像' \
    '确保容器内系统包与 Node/pnpm 工具链对齐最新 Dockerfile.frontend-dev。' \
    'docker compose -f deploy/compose.dev.yml build frontend' \
    dev_compose build frontend || true

  flow_step \
    '安装前端依赖 (刷新 node_modules 卷)' \
    '在一次性容器中执行 pnpm install --frozen-lockfile 更新依赖持久卷。' \
    'docker compose -f deploy/compose.dev.yml run --rm --no-deps frontend pnpm install --frozen-lockfile' \
    dev_compose run --rm --no-deps frontend pnpm install --frozen-lockfile || true

  flow_step \
    '重建并启动 frontend 容器' \
    '使用刷新后的依赖卷重启 Vite+ 热更新开发服务器。' \
    'docker compose -f deploy/compose.dev.yml up -d --force-recreate --no-deps frontend' \
    dev_compose up -d --force-recreate --no-deps frontend || true

  flow_summary '重新安装前端依赖结果汇总'
}

run_update_all_business() {
  ensure_dev_compose_ready || return $?
  flow_init 5 '一键更新全部业务（契约 -> 后端双服务 -> 前端 -> Nginx）' \
    '同步 API 契约并依次重编重启 rhenium-api / rhenium-judger，再重启 frontend 与 Nginx（保留数据卷）。'

  flow_step \
    '更新并同步 API 契约' \
    '以 Rust 后端为准重新生成 openapi.json、contracts/ts/ 与 schema.d.ts（失败不阻断后续容器构建）。' \
    './scripts/sync-contracts.sh' \
    "$ROOT_DIR/scripts/sync-contracts.sh" || true

  flow_step \
    '重编译并启动 rhenium-api' \
    '顺序重编 API 镜像并等待健康检查通过，避免双 Rust 服务同时编译争抢内存。' \
    'docker compose -f deploy/compose.dev.yml up -d --build --wait rhenium-api' \
    rebuild_and_start_service rhenium-api || true

  flow_step \
    '重编译并启动 rhenium-judger' \
    '重编 Judger 镜像并等待健康检查通过。' \
    'docker compose -f deploy/compose.dev.yml up -d --build --wait rhenium-judger' \
    rebuild_and_start_service rhenium-judger || true

  flow_step \
    '重启前端容器 (frontend)' \
    '重启 Vite+ 开发容器以刷新配置与新生成的契约类型状态。' \
    'docker compose -f deploy/compose.dev.yml restart frontend' \
    restart_or_start_service frontend || true

  flow_step \
    '重启 Nginx 反向代理 (nginx)' \
    '重启 Nginx 以同步最新 dev.conf 路由与上游容器解析。' \
    'docker compose -f deploy/compose.dev.yml restart nginx' \
    restart_or_start_service nginx || true

  flow_summary '一键更新全部业务结果汇总'
}

run_view_logs() {
  local title="$1"
  shift

  ensure_dev_compose_ready || return $?

  local cids=''
  cids="$(dev_compose ps -q "$@" 2>/dev/null || true)"
  if [[ -z "$cids" ]]; then
    printf '%s✗ 未检测到 %s 容器（可能尚未启动），请先执行 21) 启动整个业务。%s\n' \
      "$RED" "$*" "$RESET" >&2
    return 1
  fi

  printf '\n%s%s[%s] 最近 100 行日志%s\n' "$BOLD" "$CYAN" "$title" "$RESET"
  printf '%s%s%s\n' "$DIM" "$RULE" "$RESET"
  dev_compose logs --tail=100 "$@" || return $?

  if [[ -t 0 ]]; then
    printf '\n%s是否进入实时滚动跟踪 (-f)？按 Ctrl+C 可随时退回菜单 [y/N]: %s' "$CYAN" "$RESET"
    local follow_ans=''
    read -r follow_ans || return 0
    case "$follow_ans" in
      y|Y|yes|YES)
        printf '%s正在实时跟踪 %s 日志（按 Ctrl+C 停止跟踪）...%s\n\n' "$DIM" "$*" "$RESET"
        local log_rc=0
        trap ':' INT
        dev_compose logs --tail=20 -f "$@" || log_rc=$?
        trap - INT
        if (( log_rc == 130 )); then
          log_rc=0
          printf '\n%sℹ 已停止实时日志跟踪。%s\n' "$YELLOW" "$RESET"
        fi
        return "$log_rc"
        ;;
    esac
  fi
}

run_start_full_stack() {
  ensure_dev_compose_ready || return $?
  flow_init 1 '启动整个业务（开发全栈 8 容器）' \
    '拉起 4 底座 + API + Judger + 前端 + Nginx（不重复建库灌数、不强制重编镜像）。'
  flow_step \
    '拉起并等待全栈 8 容器就绪' \
    '复用已有镜像与数据卷（首次运行若缺少镜像会自动构建）。' \
    'docker compose -f deploy/compose.dev.yml up -d --wait' \
    dev_compose up -d --wait || true
  flow_summary '启动整个业务结果汇总'
}

run_db_migrate_seed() {
  ensure_dev_compose_ready || return $?

  local pg_user='rhenium'
  local pg_db='rhenium'
  if [[ -f "$DEV_ENV_FILE" ]]; then
    set -a
    # shellcheck disable=SC1090
    source "$DEV_ENV_FILE"
    set +a
    pg_user="${POSTGRES_USER:-rhenium}"
    pg_db="${POSTGRES_DB:-rhenium}"
  fi

  local running=''
  running="$(dev_compose ps --services --filter 'status=running' 2>/dev/null || true)"
  if ! printf '%s\n' "$running" | grep -qx 'postgres'; then
    printf '%s✗ postgres 开发容器尚未运行，请先执行 19) 启动基础设施 或 21) 启动整个业务。%s\n' "$RED" "$RESET" >&2
    return 1
  fi

  flow_init 1 '容器内幂等初始化数据库' \
    '通过 postgres 容器内 psql 完成首次建表与幂等种子注入，无需宿主机安装 sqlx/psql。'

  migrate_and_seed() {
    local -a compose=(docker compose --env-file "$DEV_ENV_FILE" -f "$DEV_COMPOSE_FILE" exec -T postgres psql)
    db_migrate_run "$ROOT_DIR/db/migrations" "${compose[@]}" -- -U "$pg_user" -d "$pg_db" || return $?
    local -a compose_args_seed=(docker compose --env-file "$DEV_ENV_FILE" -f "$DEV_COMPOSE_FILE" exec -T postgres psql -v ON_ERROR_STOP=1 -1 -U "$pg_user" -d "$pg_db")
    "${compose_args_seed[@]}" < "$ROOT_DIR/db/seed/001_init_rbac_languages.sql"
  }

  flow_step '检测并初始化核心表结构' '按版本顺序应用数据库迁移，并为每个成功版本写入账本。' \
    'scripts/lib/db-migrate.sh + docker compose exec postgres psql' migrate_and_seed || true
  flow_summary '数据库初始化结果汇总'
}

# --- 脚本通俗讲解（0 号菜单 / guide 子命令）-----------------------------------

print_script_guide() {
  printf '\n%s========================================================================%s\n' "$CYAN" "$RESET"
  printf '%s%s  Rhenium 工具箱大白话讲解（各项干什么、什么时候用）%s\n' "$BOLD" "$CYAN" "$RESET"
  printf '%s========================================================================%s\n' "$CYAN" "$RESET"

  printf '\n%s一句话选法：%s\n' "$BOLD" "$RESET"
  printf '  - 平时开机只启底座（本地直跑前后端）：跑 %s[19]/[20]%s 开关 4 个基础设施容器；\n' "$CYAN" "$RESET"
  printf '  - 平时开关整套 Docker 业务（8 容器，不重复建库）：跑 %s[21]/[22]%s；首次空库初始化才跑 %s[25]%s；\n' "$CYAN" "$RESET" "$CYAN" "$RESET"
  printf '  - 改完后端接口/业务想直接进容器看效果：懒人跑 %s[1]%s，精准只改单个服务跑 %s[2]/[3]/[4]%s；\n' "$CYAN" "$RESET"
  printf '  - 改前端页面平时会自动热更新，改了 Vite 配置或新装了包才用 %s[5]/[6]%s，改 Nginx 跑 %s[7]%s；\n' "$CYAN" "$RESET"
  printf '  - 服务报错或看启动日志：跑 %s[8]-[11]%s；提交代码前做离线快检/全量安检跑 %s[12]/[13]%s。\n' "$CYAN" "$RESET"

  printf '\n%s【高频 · 业务容器日常更新与契约】%s\n' "$BOLD" "$RESET"
  printf '  %s1) 一键更新全部业务%s  [更新契约 + 重编双后端 + 重启前端 & Nginx]\n' "$CYAN" "$RESET"
  printf '     改完一整套需求后无脑点它：先更新前后端 API 契约，再按顺序重编译启动 API 与 Judger，\n'
  printf '     最后重启 frontend 与 Nginx，保留全部数据库和 Redis 数据不丢。\n'
  printf '  %s2) 重编译启动 API%s     [重编 rhenium-api]\n' "$CYAN" "$RESET"
  printf '     只改了 API 接口业务时用它：重新编译 rhenium-api 镜像并重启，直到健康检查通过。\n'
  printf '  %s3) 重编译启动 Judger%s  [重编 rhenium-judger]\n' "$CYAN" "$RESET"
  printf '     只改了判题服务或沙箱交互代码时用它：重新编译 rhenium-judger 镜像并重启等待就绪。\n'
  printf '  %s4) 更新 API 契约%s      [会更新契约文件]\n' "$CYAN" "$RESET"
  printf '     本项目的接口定义以 Rust 后端为准。改完接口路径/参数/返回后跑它，会重新生成 openapi.json、\n'
  printf '     contracts/ts/ 和前端 schema.d.ts，展示变更 diff 并校验一次一致性。\n'
  printf '  %s5) 重启前端容器%s      [restart frontend]\n' "$CYAN" "$RESET"
  printf '     平时前端源码改完即热更新；如果改了 vite.config.ts 或前端开发服务卡住，用它重启即可。\n'
  printf '  %s6) 重新安装前端%s      [重刷 node_modules 卷 + 重建容器]\n' "$CYAN" "$RESET"
  printf '     改了 package.json / pnpm-lock.yaml 新增依赖，或容器依赖损坏时，用它刷新持久卷并重启。\n'
  printf '  %s7) 重启 Nginx%s        [restart nginx]\n' "$CYAN" "$RESET"
  printf '     修改了 deploy/nginx/dev.conf 反向代理规则后，用它重启 Nginx 生效。\n'

  printf '\n%s【高频 · 业务容器日志查看】%s\n' "$BOLD" "$RESET"
  printf '  %s8) 查看 API 日志 / 9) 查看 Judger 日志 / 10) 查看前端日志 / 11) 三服务聚合日志%s\n' "$CYAN" "$RESET"
  printf '     先直接打印最近 100 行日志方便快速排错；接着会询问是否进入实时滚动跟踪(-f)，\n'
  printf '     在实时跟踪模式下按 Ctrl+C 即可退回本菜单（不会关闭工具箱）。\n'

  printf '\n%s【中频 · 代码质量、构建与 OpenSpec 检查】%s\n' "$BOLD" "$RESET"
  printf '  %s12) 日常离线快检%s     [只看不改]：Clippy + cargo test + 契约校验 + 前端 check/test。\n' "$CYAN" "$RESET"
  printf '  %s13) 全栈全面检查流%s   [只看不改]：14 步大体检（含 OpenSpec、Rust 8 项安全依赖审计、前端全套）。\n' "$CYAN" "$RESET"
  printf '  %s14) API 契约只读校验%s [只看不改]：检查“后端改了但忘了同步契约给前端”，绝不改仓库文件。\n' "$CYAN" "$RESET"
  printf '  %s15) Rust 自动格式化%s  [会改 .rs]：一键整理全仓库 Rust 缩进与排版并复查。\n' "$CYAN" "$RESET"
  printf '  %s16) 全栈构建检查%s     [本地编产物]：宿主机跑 Release 后端 + 契约 + 前端 build。\n' "$CYAN" "$RESET"
  printf '  %s17) OpenSpec 严格校验 / 18) OpenSpec 状态总览%s：检查需求规格格式或看变更进度。\n' "$CYAN" "$RESET"

  printf '\n%s【低频 · Docker 容器开关与本地初始化】%s\n' "$BOLD" "$RESET"
  printf '  %s19) 启动基础设施%s    ：仅拉起 Postgres / Redis / RabbitMQ / go-judge 4 底座，不跑建库灌数。\n' "$CYAN" "$RESET"
  printf '  %s20) 停用基础设施%s    ：安全停用 4 底座容器，保留数据库/缓存数据卷。\n' "$CYAN" "$RESET"
  printf '  %s21) 启动整个业务%s    ：拉起开发全栈 8 容器（4 底座 + API + Judger + 前端 + Nginx），不重复建库。\n' "$CYAN" "$RESET"
  printf '  %s22) 停用整个业务%s    ：安全停用全栈容器与网络，保留全部数据卷与宿主机 HOST_DATA_DIR。\n' "$CYAN" "$RESET"
  printf '  %s23) 彻底卸载全栈%s    ：删除全部容器、网络与持久化数据卷（需确认，宿主机 HOST_DATA_DIR 不受影响）。\n' "$CYAN" "$RESET"
  printf '  %s24) 初始化本地依赖%s  ：宿主机首次配置检查 + 复制 .env + 安装前端依赖。\n' "$CYAN" "$RESET"
  printf '  %s25) 数据库建表与种子%s：连接运行中的 Postgres 容器幂等建表与导入默认配置/语言种子（按需手动跑）。\n' "$CYAN" "$RESET"

  printf '\n%s小贴士：%s\n' "$DIM" "$RESET"
  printf '  - 想在终端之外保存一份文字版讲解，可执行：./scripts/rhenium.sh guide > scripts-guide.md\n'
  printf '%s========================================================================%s\n' "$CYAN" "$RESET"
}

# --- 按使用频率与业务流分层的交互菜单 -----------------------------------------

print_menu() {
  printf '\n%s========================================================================%s\n' "$CYAN" "$RESET"
  printf '%s%s  Rhenium 开发与容器运维工具箱%s\n' "$BOLD" "$CYAN" "$RESET"
  printf '%s========================================================================%s\n' "$CYAN" "$RESET"
  printf '  %s仓库目录:%s %s\n\n' "$DIM" "$RESET" "$ROOT_DIR"

  printf '  %s【高频 · 业务容器更新与契约】（改代码后进容器看效果）%s\n' "$BOLD" "$RESET"
  printf '    %s1)%s 一键更新全部业务 (更新契约 -> 重编 API & Judger -> 重启前端 & Nginx)\n' "$CYAN" "$RESET"
  printf '    %s2)%s 重编译启动 API   (up -d --build --wait rhenium-api)\n' "$CYAN" "$RESET"
  printf '    %s3)%s 重编译启动 Judger(up -d --build --wait rhenium-judger)\n' "$CYAN" "$RESET"
  printf '    %s4)%s 更新 API 契约    (sync 生成更新 -> git diff 预览 -> verify 只读复核)\n' "$CYAN" "$RESET"
  printf '    %s5)%s 重启前端容器     (restart frontend，Vite 配置变动后使用)\n' "$CYAN" "$RESET"
  printf '    %s6)%s 重新安装前端     (重建镜像 + 刷新 node_modules 卷 + 重建启动 frontend)\n' "$CYAN" "$RESET"
  printf '    %s7)%s 重启 Nginx       (restart nginx，路由 dev.conf 变动后使用)\n' "$CYAN" "$RESET"

  printf '\n  %s【高频 · 业务容器日志】（先看最近 100 行，可选 -f 实时跟踪）%s\n' "$BOLD" "$RESET"
  printf '    %s8)%s 查看 API 日志    (rhenium-api)\n' "$CYAN" "$RESET"
  printf '    %s9)%s 查看 Judger 日志 (rhenium-judger)\n' "$CYAN" "$RESET"
  printf '   %s10)%s 查看前端日志     (frontend)\n' "$CYAN" "$RESET"
  printf '   %s11)%s 三服务聚合日志   (rhenium-api + rhenium-judger + frontend 同屏查看)\n' "$CYAN" "$RESET"

  printf '\n  %s【中频 · 代码质量、构建与 OpenSpec 检查】%s\n' "$BOLD" "$RESET"
  printf '   %s12)%s 日常离线快检     (make check: Clippy + cargo test + 契约 + 前端 check/test)\n' "$CYAN" "$RESET"
  printf '   %s13)%s 全栈全面检查流   (OpenSpec + Rust 8 项全面体检 + 契约 + 前端全套，14 步)\n' "$CYAN" "$RESET"
  printf '   %s14)%s API 契约只读校验 (./scripts/verify-contracts.sh 不改动工作区)\n' "$CYAN" "$RESET"
  printf '   %s15)%s Rust 自动格式化  (cargo fmt 原地格式化源码并复查)\n' "$CYAN" "$RESET"
  printf '   %s16)%s 全栈构建检查     (make build: Release 后端 + 契约校验 + 前端 build)\n' "$CYAN" "$RESET"
  printf '   %s17)%s OpenSpec 严格校验(validate --all --strict + --archived)\n' "$CYAN" "$RESET"
  printf '   %s18)%s OpenSpec 状态总览(doctor + status + list)\n' "$CYAN" "$RESET"

  printf '\n  %s【低频 · Docker 容器开关与本地初始化】%s\n' "$BOLD" "$RESET"
  printf '   %s19)%s 启动基础设施     (仅启 Postgres+Redis+RabbitMQ+go-judge 4 底座，不建库)\n' "$CYAN" "$RESET"
  printf '   %s20)%s 停用基础设施     (停用 4 底座容器，保留数据库/缓存卷)\n' "$CYAN" "$RESET"
  printf '   %s21)%s 启动整个业务     (启全栈 8 容器：4底座+双后端+前端+Nginx，不重复建库)\n' "$CYAN" "$RESET"
  printf '   %s22)%s 停用整个业务     (安全停用全栈容器，保留数据卷与宿主机数据目录)\n' "$CYAN" "$RESET"
  printf '   %s23)%s 彻底卸载全栈     (删除全栈容器、网络及数据卷，带二次确认)\n' "$CYAN" "$RESET"
  printf '   %s24)%s 初始化本地依赖   (./scripts/bootstrap-dev.sh)\n' "$CYAN" "$RESET"
  printf '   %s25)%s 数据库建表与种子 (容器内 psql 幂等初始化，按需单独运行)\n' "$CYAN" "$RESET"

  printf '\n  %s【说明与退出】%s\n' "$BOLD" "$RESET"
  printf '    %s0)%s 生成脚本讲解     (大白话说明 1-25 项各干什么、什么时候用)\n' "$CYAN" "$RESET"
  printf '    %sq)%s 退出工具箱\n' "$DIM" "$RESET"
  printf '%s%s%s\n' "$DIM" "$RULE" "$RESET"
}

dispatch_menu_choice() {
  local choice="$1"
  case "$choice" in
    0)  print_script_guide ;;
    1)  run_update_all_business ;;
    2)  run_single_service_refresh '重编译并启动 API' '重编译 rhenium-api 镜像并等待健康检查通过。' 'docker compose -f deploy/compose.dev.yml up -d --build --wait rhenium-api' rebuild_and_start_service rhenium-api ;;
    3)  run_single_service_refresh '重编译并启动 Judger' '重编译 rhenium-judger 镜像并等待健康检查通过。' 'docker compose -f deploy/compose.dev.yml up -d --build --wait rhenium-judger' rebuild_and_start_service rhenium-judger ;;
    4)  run_contracts_generate_and_verify yes ;;
    5)  run_single_service_refresh '重启前端容器' '重启 frontend (Vite+) 容器使配置变更生效。' 'docker compose -f deploy/compose.dev.yml restart frontend' restart_or_start_service frontend ;;
    6)  run_reinstall_frontend ;;
    7)  run_single_service_refresh '重启 Nginx 容器' '重启 nginx 容器使代理规则变更生效。' 'docker compose -f deploy/compose.dev.yml restart nginx' restart_or_start_service nginx ;;
    8)  run_view_logs 'rhenium-api' rhenium-api ;;
    9)  run_view_logs 'rhenium-judger' rhenium-judger ;;
    10) run_view_logs 'frontend' frontend ;;
    11) run_view_logs 'api + judger + frontend' rhenium-api rhenium-judger frontend ;;
    12) run_quick_check_flow ;;
    13) run_comprehensive_check_flow ;;
    14) "$ROOT_DIR/scripts/verify-contracts.sh" ;;
    15) run_rust_fmt_fix ;;
    16) run_build_flow ;;
    17) run_openspec_validate_both ;;
    18) run_openspec_overview ;;
    19) "$ROOT_DIR/scripts/infra-up.sh" --infra-only --skip-db ;;
    20) "$ROOT_DIR/scripts/infra-down.sh" --infra-only ;;
    21) run_start_full_stack ;;
    22) "$ROOT_DIR/scripts/infra-down.sh" ;;
    23) "$ROOT_DIR/scripts/infra-down.sh" --purge ;;
    24) "$ROOT_DIR/scripts/bootstrap-dev.sh" ;;
    25) run_db_migrate_seed ;;
    q|Q|exit) return 99 ;;
    *)
      printf '%s无效选项：%s（请输入 0-25，或 q 退出）%s\n' "$RED" "$choice" "$RESET"
      return 2
      ;;
  esac
}

run_interactive_menu() {
  local choice='' rc=0
  while true; do
    print_menu
    printf '请选择要执行的操作 [0-25, q 退出]: '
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
  menu)               run_interactive_menu ;;
  guide)              print_script_guide ;;
  update)             run_update_all_business ;;
  update-api)         run_single_service_refresh '重编译并启动 API' '重编译 rhenium-api 镜像并等待健康检查通过。' 'docker compose -f deploy/compose.dev.yml up -d --build --wait rhenium-api' rebuild_and_start_service rhenium-api ;;
  update-judger)      run_single_service_refresh '重编译并启动 Judger' '重编译 rhenium-judger 镜像并等待健康检查通过。' 'docker compose -f deploy/compose.dev.yml up -d --build --wait rhenium-judger' rebuild_and_start_service rhenium-judger ;;
  restart-frontend)   run_single_service_refresh '重启前端容器' '重启 frontend (Vite+) 容器使配置变更生效。' 'docker compose -f deploy/compose.dev.yml restart frontend' restart_or_start_service frontend ;;
  reinstall-frontend) run_reinstall_frontend ;;
  restart-nginx)      run_single_service_refresh '重启 Nginx 容器' '重启 nginx 容器使代理规则变更生效。' 'docker compose -f deploy/compose.dev.yml restart nginx' restart_or_start_service nginx ;;
  logs-api)           run_view_logs 'rhenium-api' rhenium-api ;;
  logs-judger)        run_view_logs 'rhenium-judger' rhenium-judger ;;
  logs-frontend)      run_view_logs 'frontend' frontend ;;
  logs)               run_view_logs 'api + judger + frontend' rhenium-api rhenium-judger frontend ;;
  flow)               run_comprehensive_check_flow ;;
  check)              run_quick_check_flow ;;
  contracts-sync)     run_contracts_generate_and_verify no ;;
  contracts)          "$ROOT_DIR/scripts/verify-contracts.sh" ;;
  fmt)                run_rust_fmt_fix ;;
  openspec)           run_openspec_validate_both ;;
  build)              run_build_flow ;;
  infra-only-up)      "$ROOT_DIR/scripts/infra-up.sh" --infra-only --skip-db ;;
  infra-only-down)    "$ROOT_DIR/scripts/infra-down.sh" --infra-only ;;
  stack-up)           run_start_full_stack ;;
  stack-down)         "$ROOT_DIR/scripts/infra-down.sh" ;;
  infra-up)           "$ROOT_DIR/scripts/infra-up.sh" ;;
  infra-down)         "$ROOT_DIR/scripts/infra-down.sh" ;;
  infra-purge)        "$ROOT_DIR/scripts/infra-down.sh" --purge ;;
  db-init)            run_db_migrate_seed ;;
  -h|--help)          usage; exit 0 ;;
  *)
    printf '未知命令：%s。使用 --help 查看用法。\n' "$1" >&2
    exit 2
    ;;
esac
