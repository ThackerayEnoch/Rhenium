#!/usr/bin/env bash
set -uo pipefail

# ==============================================================================
# Rhenium 开发级 Docker 全栈 / 基础设施一键启动与数据库初始化脚本
# - 检查 Docker / Docker Compose 可用性并准备 .env
# - 默认启动 8 个开发容器：Postgres 16 / Redis 7 / RabbitMQ 3.13 / go-judge /
#   rhenium-judger / rhenium-api / frontend (Vite+ HMR) / Nginx 统一入口
# - 支持 --infra-only 仅拉起 4 个基础设施容器（Postgres/Redis/RabbitMQ/go-judge）
# - 通过 Postgres 容器内 psql 幂等初始化表结构与种子数据（零宿主机客户端依赖）
# ==============================================================================

usage() {
  cat <<'EOF'
Rhenium 开发级 Docker 全栈一键启动与初始化脚本

用法：
  ./scripts/infra-up.sh [--skip-db] [--infra-only] [--help]

选项：
  (默认)         构建并启动全部 8 个开发容器（基础设施 + 两个后端 + 前端 + Nginx）
                 等待就绪后幂等初始化数据库表与种子
  --infra-only   仅启动 4 个基础容器（Postgres / Redis / RabbitMQ / go-judge），不启业务服务
  --skip-db      仅启动并等待容器就绪，不执行数据库建表与种子导入
  -h, --help     显示本帮助信息并退出

环境变量与退出码：
  NO_COLOR=1     关闭终端 ANSI 颜色（非交互终端默认自动关闭）
  退出码         0 = 启动与初始化完成 | 1 = 启动或初始化失败 | 2 = 参数错误
EOF
}

skip_db=0
infra_only=0
while (( $# > 0 )); do
  case "$1" in
    --skip-db)    skip_db=1 ;;
    --infra-only) infra_only=1 ;;
    -h|--help)    usage; exit 0 ;;
    *)
      printf '未知参数：%s。使用 --help 查看用法。\n' "$1" >&2
      exit 2
      ;;
  esac
  shift
done

ROOT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)" || exit 2
cd -- "$ROOT_DIR" || exit 2

if (( infra_only == 1 )); then
  COMPOSE_FILE="$ROOT_DIR/deploy/compose.infra.yml"
else
  COMPOSE_FILE="$ROOT_DIR/deploy/compose.dev.yml"
fi
ENV_FILE="$ROOT_DIR/.env"
MIGRATION_SQL="$ROOT_DIR/db/migrations/0001_init.sql"
SEED_SQL="$ROOT_DIR/db/seed/001_init_rbac_languages.sql"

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

readonly TOTAL_STEPS=4
readonly RULE='────────────────────────────────────────────────────────────────────────'

declare -a STEP_NAMES=()
declare -a STEP_STATES=()
declare -a STEP_CODES=()
declare -a STEP_DURATIONS=()

format_duration() {
  local secs="$1"
  if (( secs >= 60 )); then
    printf '%dm%02ds' "$(( secs / 60 ))" "$(( secs % 60 ))"
  else
    printf '%ds' "$secs"
  fi
}

record_step() {
  STEP_NAMES+=("$1")
  STEP_STATES+=("$2")
  STEP_CODES+=("$3")
  STEP_DURATIONS+=("$4")
}

run_step() {
  local name="$1" desc="$2"
  shift 2

  local idx=$(( ${#STEP_NAMES[@]} + 1 ))
  local start_ts=$SECONDS
  local code=0

  printf '\n%s%s[%d/%d] %s%s\n' "$BOLD" "$CYAN" "$idx" "$TOTAL_STEPS" "$name" "$RESET"
  printf '  %s说明：%s%s\n\n' "$DIM" "$RESET" "$desc"

  "$@" || code=$?
  local elapsed=$(( SECONDS - start_ts ))

  if (( code == 0 )); then
    record_step "$name" 'PASS' 0 "$elapsed"
    printf '\n  %s✓ PASS%s  %s (%s)\n' "$GREEN" "$RESET" "$name" "$(format_duration "$elapsed")"
  else
    record_step "$name" 'FAIL' "$code" "$elapsed"
    printf '\n  %s✗ FAIL%s  %s (退出码 %d, %s)\n' "$RED" "$RESET" "$name" "$code" "$(format_duration "$elapsed")"
  fi
  return "$code"
}

check_docker_ready() {
  command -v docker >/dev/null 2>&1 || { printf '  未找到 docker 命令。\n' >&2; return 1; }
  docker compose version >/dev/null 2>&1 || { printf '  当前 docker 不支持 compose v2 插件。\n' >&2; return 1; }
  docker info >/dev/null 2>&1 || { printf '  Docker 守护进程未运行，请先启动 Docker 服务。\n' >&2; return 1; }
  printf '  ✓ Docker 与 Compose v2 就绪\n'
}

prepare_env() {
  if [[ ! -f "$ENV_FILE" ]]; then
    cp "$ROOT_DIR/.env.example" "$ENV_FILE"
    printf '  ✓ 已从 .env.example 生成 %s\n' "$ENV_FILE"
  else
    printf '  ℹ 保留现有 .env：%s\n' "$ENV_FILE"
  fi
}

compose_up_wait() {
  if (( infra_only == 1 )); then
    docker compose --env-file "$ENV_FILE" -f "$COMPOSE_FILE" up -d --wait
  else
    docker compose --env-file "$ENV_FILE" -f "$COMPOSE_FILE" up -d --build --wait
  fi
}

init_db_in_container() {
  set -a
  # shellcheck disable=SC1090
  source "$ENV_FILE"
  set +a

  local pg_user="${POSTGRES_USER:-rhenium}"
  local pg_db="${POSTGRES_DB:-rhenium}"

  local exists=''
  exists="$(docker compose --env-file "$ENV_FILE" -f "$COMPOSE_FILE" exec -T postgres \
    psql -v ON_ERROR_STOP=1 -U "$pg_user" -d "$pg_db" -tAc "SELECT to_regclass('public.user_account');")"
  exists="$(printf '%s' "$exists" | tr -d '[:space:]')"

  if [[ -z "$exists" ]]; then
    printf '  -> 检测到空库，导入初始建表脚本 db/migrations/0001_init.sql ...\n'
    docker compose --env-file "$ENV_FILE" -f "$COMPOSE_FILE" exec -T postgres \
      psql -v ON_ERROR_STOP=1 -U "$pg_user" -d "$pg_db" < "$MIGRATION_SQL"
  else
    printf '  ℹ 检测到表 user_account 已存在，跳过 0001_init.sql 建表（保留已有数据）。\n'
  fi

  printf '  -> 注入幂等初始化种子 db/seed/001_init_rbac_languages.sql ...\n'
  docker compose --env-file "$ENV_FILE" -f "$COMPOSE_FILE" exec -T postgres \
    psql -v ON_ERROR_STOP=1 -U "$pg_user" -d "$pg_db" < "$SEED_SQL"
}

TOTAL_START=$SECONDS

if (( infra_only == 1 )); then
  printf '%s%sRhenium 开发级 Docker 基础设施一键启动（--infra-only）%s\n' "$BOLD" "$CYAN" "$RESET"
else
  printf '%s%sRhenium 开发级 Docker 全栈一键启动（8 服务）%s\n' "$BOLD" "$CYAN" "$RESET"
fi
printf '  %s编排文件:%s %s\n' "$DIM" "$RESET" "$COMPOSE_FILE"
printf '%s%s%s\n' "$DIM" "$RULE" "$RESET"

docker_ok=1
if ! run_step '检查 Docker 环境' '确认 docker CLI、Compose v2 与后台守护进程可用。' check_docker_ready; then
  docker_ok=0
fi

env_ok=1
if ! run_step '准备本地 .env 配置' '缺失时从 .env.example 复制，已有 .env 不会被覆盖。' prepare_env; then
  env_ok=0
fi

up_ok=0
if (( docker_ok == 1 && env_ok == 1 )); then
  up_desc='构建并拉起 Nginx + 前端 + 两个后端 + Postgres/Redis/RabbitMQ/go-judge，并等待健康检查通过。'
  if (( infra_only == 1 )); then
    up_desc='启动 Postgres / Redis / RabbitMQ / go-judge 并等待健康检查通过。'
  fi
  if run_step '构建/拉起并等待开发容器就绪' "$up_desc" compose_up_wait; then
    up_ok=1
  fi
else
  record_step '构建/拉起并等待开发容器就绪' 'SKIP' 0 0
fi

if (( skip_db == 1 )); then
  record_step '容器内幂等初始化数据库' 'SKIP' 0 0
elif (( up_ok == 1 )); then
  run_step '容器内幂等初始化数据库' '通过 postgres 容器内 psql 首次建表并重灌 RBAC/配置/语言种子（无需宿主机装 psql/sqlx）。' init_db_in_container || true
else
  record_step '容器内幂等初始化数据库' 'SKIP' 0 0
fi

# --- 汇总输出 -----------------------------------------------------------------
TOTAL_ELAPSED=$(( SECONDS - TOTAL_START ))
passed=0 failed=0 skipped=0

printf '\n%s%s%s\n' "$DIM" "$RULE" "$RESET"
printf '%s%s开发基础设施启动汇总%s\n' "$BOLD" "$CYAN" "$RESET"
printf '%s%s%s\n' "$DIM" "$RULE" "$RESET"
printf '  %s步骤   状态  耗时  退出码   任务项%s\n' "$DIM" "$RESET"

for i in "${!STEP_NAMES[@]}"; do
  idx=$(( i + 1 ))
  name="${STEP_NAMES[i]}"
  state="${STEP_STATES[i]}"
  code="${STEP_CODES[i]}"
  dur_str="$(format_duration "${STEP_DURATIONS[i]}")"

  case "$state" in
    PASS)
      passed=$(( passed + 1 ))
      printf '  [%d/%d]  %sPASS%s  %-4s  %-7s  |  %s\n' \
        "$idx" "$TOTAL_STEPS" "$GREEN" "$RESET" "$dur_str" '-' "$name"
      ;;
    FAIL)
      failed=$(( failed + 1 ))
      printf '  [%d/%d]  %sFAIL%s  %-4s  %-7s  |  %s\n' \
        "$idx" "$TOTAL_STEPS" "$RED" "$RESET" "$dur_str" "exit $code" "$name"
      ;;
    SKIP)
      skipped=$(( skipped + 1 ))
      printf '  [%d/%d]  %sSKIP%s  %-4s  %-7s  |  %s\n' \
        "$idx" "$TOTAL_STEPS" "$YELLOW" "$RESET" "$dur_str" '-' "$name"
      ;;
  esac
done

printf '%s%s%s\n' "$DIM" "$RULE" "$RESET"
printf '  总计 %d 项：%s%d 通过%s，%s%d 失败%s，%s%d 跳过%s，总耗时 %s\n' \
  "$TOTAL_STEPS" "$GREEN" "$passed" "$RESET" "$RED" "$failed" "$RESET" "$YELLOW" "$skipped" "$RESET" "$(format_duration "$TOTAL_ELAPSED")"

if (( failed != 0 )); then
  printf '  %s✗ 基础设施启动未全部完成，请排查上方失败输出。%s\n' "$RED" "$RESET" >&2
  exit 1
fi

bind_host="${DEV_BIND_HOST:-127.0.0.1}"
if [[ -f "$ENV_FILE" ]]; then
  set -a
  # shellcheck disable=SC1090
  source "$ENV_FILE"
  set +a
  bind_host="${DEV_BIND_HOST:-127.0.0.1}"
fi

if (( infra_only == 1 )); then
  printf '  %s✓ 开发基础设施已就绪（默认绑定 %s）：%s\n' "$GREEN" "$bind_host" "$RESET"
else
  http_port="${DEV_HTTP_PORT:-80}"
  printf '  %s✓ Rhenium 开发全栈 8 服务已就绪（默认绑定 %s）：%s\n' "$GREEN" "$bind_host" "$RESET"
  if [[ "$http_port" == "80" ]]; then
    printf '    - Nginx 统一入口  : http://%s  (/ -> 前端, /api -> 后端, /upload -> 共享卷)\n' "$bind_host"
  else
    printf '    - Nginx 统一入口  : http://%s:%s  (/ -> 前端, /api -> 后端, /upload -> 共享卷)\n' "$bind_host" "$http_port"
  fi
  printf '    - Frontend (Vite+): http://%s:5173  (支持源码挂载热更新)\n' "$bind_host"
  printf '    - rhenium-api     : http://%s:8080/health  (OpenAPI: /api-docs/openapi.json)\n' "$bind_host"
  printf '    - rhenium-judger  : http://%s:8090/health\n' "$bind_host"
fi
printf '    - PostgreSQL 16   : %s:5432  (db=%s user=%s)\n' "$bind_host" "${POSTGRES_DB:-rhenium}" "${POSTGRES_USER:-rhenium}"
printf '    - Redis 7         : %s:6379\n' "$bind_host"
printf '    - RabbitMQ 3.13   : AMQP %s:5672 | 管理台 http://%s:15672\n' "$bind_host" "$bind_host"
printf '    - go-judge        : http://%s:5050  %s(开发态 privileged: true，仅限本机联调)%s\n' "$bind_host" "$YELLOW" "$RESET"
printf '  %s提示：%s停用容器请运行 ./scripts/infra-down.sh；彻底清卷卸载请加 --purge。\n' "$DIM" "$RESET"
