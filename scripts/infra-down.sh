#!/usr/bin/env bash
set -uo pipefail

# ==============================================================================
# Rhenium 开发级 Docker 全栈 / 基础设施停止与卸载脚本
# - 默认模式：停止并移除全部开发容器（8 服务或 --infra-only 4 服务）与网络，保留持久化卷。
# - --purge 模式：连同全部持久化数据卷一并删除（彻底卸载，默认要求交互确认）。
# ==============================================================================

usage() {
  cat <<'EOF'
Rhenium 开发级 Docker 全栈停止与卸载脚本

用法：
  ./scripts/infra-down.sh [--purge] [--yes] [--infra-only] [--help]

选项：
  (默认)         安全停止并移除全部开发容器与网络（保留数据库/缓存/队列/共享数据卷）
  --infra-only   仅针对 deploy/compose.infra.yml（4 个基础设施容器）执行停用或清理
  --purge        彻底卸载：删除容器、网络并清空全部开发持久化数据卷
  -y, --yes      配合 --purge 跳过二次确认（自动化清理时使用）
  -h, --help     显示本帮助信息并退出

环境变量与退出码：
  NO_COLOR=1     关闭终端 ANSI 颜色（非交互终端默认自动关闭）
  退出码         0 = 执行完成（含用户主动取消） | 1 = 执行失败 | 2 = 参数错误
EOF
}

purge=0
auto_yes=0
infra_only=0
while (( $# > 0 )); do
  case "$1" in
    --purge)      purge=1 ;;
    --infra-only) infra_only=1 ;;
    -y|--yes)     auto_yes=1 ;;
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

readonly TOTAL_STEPS=2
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

check_docker() {
  command -v docker >/dev/null 2>&1 || { printf '  未找到 docker 命令。\n' >&2; return 1; }
  docker compose version >/dev/null 2>&1 || { printf '  当前 docker 不支持 compose v2 插件。\n' >&2; return 1; }
  docker info >/dev/null 2>&1 || { printf '  Docker 守护进程未运行。\n' >&2; return 1; }
  printf '  ✓ Docker 与 Compose v2 就绪\n'
}

compose_down() {
  local -a args=(-f "$COMPOSE_FILE")
  if [[ -f "$ENV_FILE" ]]; then
    args=(--env-file "$ENV_FILE" "${args[@]}")
  fi
  if (( purge == 1 )); then
    docker compose "${args[@]}" down -v --remove-orphans
  else
    docker compose "${args[@]}" down --remove-orphans
  fi
}

stack_label='开发全栈'
if (( infra_only == 1 )); then
  stack_label='开发基础设施（--infra-only）'
fi
printf '%s%sRhenium Docker %s%s%s\n' \
  "$BOLD" "$CYAN" "$stack_label" "$( (( purge == 1 )) && printf '彻底卸载（含删卷）' || printf '安全停用（保留数据卷）' )" "$RESET"
printf '  %s编排文件:%s %s\n' "$DIM" "$RESET" "$COMPOSE_FILE"
printf '%s%s%s\n' "$DIM" "$RULE" "$RESET"

if (( purge == 1 && auto_yes == 0 )); then
  if (( infra_only == 1 )); then
    printf '%s⚠ 危险操作：--purge 将永久删除 rhenium_pg_data / rhenium_redis_data / rhenium_rabbitmq_data 数据卷！%s\n' "$YELLOW" "$RESET"
  else
    printf '%s⚠ 危险操作：--purge 将永久删除 rhenium_pg_data / rhenium_redis_data / rhenium_rabbitmq_data / rhenium_frontend_node_modules 全部数据卷（宿主机 HOST_DATA_DIR 目录不受影响）！%s\n' "$YELLOW" "$RESET"
  fi
  printf '确认继续彻底卸载吗？[y/N]: '
  ans=''
  read -r ans || exit 0
  case "$ans" in
    y|Y|yes|YES) ;;
    *) printf '已取消彻底卸载，未改动容器或数据卷。\n'; exit 0 ;;
  esac
fi

TOTAL_START=$SECONDS

docker_ok=1
if ! run_step '检查 Docker 环境' '确认 docker 与 Compose v2 可用。' check_docker; then
  docker_ok=0
fi

if (( docker_ok == 1 )); then
  if (( purge == 1 )); then
    run_step '卸载容器、网络并清空数据卷' '执行 docker compose down -v --remove-orphans。' compose_down || true
  else
    run_step '停止容器并移除网络（保留数据卷）' '执行 docker compose down --remove-orphans。' compose_down || true
  fi
else
  record_step '停止/卸载开发容器' 'SKIP' 0 0
fi

TOTAL_ELAPSED=$(( SECONDS - TOTAL_START ))
passed=0 failed=0 skipped=0

printf '\n%s%s%s\n' "$DIM" "$RULE" "$RESET"
printf '%s%s开发基础设施清理汇总%s\n' "$BOLD" "$CYAN" "$RESET"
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
  printf '  %s✗ 操作未完整成功，请查看上方输出。%s\n' "$RED" "$RESET" >&2
  exit 1
fi

if (( purge == 1 )); then
  printf '  %s✓ 开发基础设施容器与数据卷已彻底卸载。%s\n' "$GREEN" "$RESET"
else
  printf '  %s✓ 开发基础设施已停用（数据库与缓存卷已保留，下次启动秒恢复）。%s\n' "$GREEN" "$RESET"
fi
