#!/usr/bin/env bash
set -uo pipefail

# ==============================================================================
# Rhenium 本地开发环境初始化脚本
# - 检查基础工具链 (cargo / rustc / pnpm)
# - 初始化 .env 并补齐本地 Judger 内部令牌
# - 安装 frontend 依赖，最后统一输出步骤汇总与后续启动指引
# ==============================================================================

usage() {
  cat <<'EOF'
Rhenium 本地开发环境初始化脚本

用法：
  ./scripts/bootstrap-dev.sh [--help]

执行步骤：
  [1/3] 检查本机必需工具链（cargo、rustc、pnpm）
  [2/3] 初始化 .env 并检查 Judger 内部令牌
  [3/3] 安装前端依赖（cd frontend && pnpm install）

环境变量与退出码：
  NO_COLOR=1   关闭终端 ANSI 颜色（非交互终端默认自动关闭）
  退出码       0 = 初始化完成 | 1 = 工具检查或安装失败 | 2 = 参数错误
EOF
}

if (( $# > 1 )); then
  printf '参数过多。使用 --help 查看用法。\n' >&2
  exit 2
fi

case "${1:-}" in
  '')        ;;
  -h|--help) usage; exit 0 ;;
  *)
    printf '未知参数：%s。使用 --help 查看用法。\n' "$1" >&2
    exit 2
    ;;
esac

ROOT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)" || exit 2
source "$ROOT_DIR/scripts/lib/env-token.sh"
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

readonly TOTAL_STEPS=3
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
    printf '  %s✓ PASS%s  %s (%s)\n' "$GREEN" "$RESET" "$name" "$(format_duration "$elapsed")"
  else
    record_step "$name" 'FAIL' "$code" "$elapsed"
    printf '  %s✗ FAIL%s  %s (退出码 %d, %s)\n' "$RED" "$RESET" "$name" "$code" "$(format_duration "$elapsed")"
  fi
  return "$code"
}

check_toolchains() {
  for bin in cargo rustc pnpm; do
    if ! command -v "$bin" >/dev/null 2>&1; then
      printf '  %s✗ 缺少必需工具：%s%s\n' "$RED" "$bin" "$RESET" >&2
      return 1
    fi
    printf '  %s✓ 已就绪%s  %s (%s)\n' "$GREEN" "$RESET" "$bin" "$(command -v "$bin")"
  done
}

init_env_file() {
  local existed=1
  [[ -f "$ROOT_DIR/.env" ]] || existed=0
  rhenium_ensure_judger_internal_token "$ROOT_DIR/.env" "$ROOT_DIR/.env.example" || return 1
  if (( existed == 0 )); then
    printf '  %s✓ 已创建%s  .env（来源：.env.example）\n' "$GREEN" "$RESET"
  else
    printf '  %sℹ 已检查%s  保留现有 .env 配置\n' "$YELLOW" "$RESET"
  fi
}

install_frontend_deps() {
  (cd frontend && pnpm install)
}

TOTAL_START=$SECONDS

printf '%s%sRhenium 本地开发环境初始化%s\n' "$BOLD" "$CYAN" "$RESET"
printf '  %s仓库根目录:%s %s\n' "$DIM" "$RESET" "$ROOT_DIR"
printf '%s%s%s\n' "$DIM" "$RULE" "$RESET"

tools_ok=1
if ! run_step '检查必需工具链 (cargo / rustc / pnpm)' '确认基础构建命令均已安装并位于 PATH。' check_toolchains; then
  tools_ok=0
fi

run_step '检查本地 .env 环境配置' '按需从模板创建 .env 并补齐 Judger 内部令牌。' init_env_file || true

if (( tools_ok == 1 )); then
  run_step '安装前端依赖 (frontend)' '在 frontend/ 下执行 pnpm install。' install_frontend_deps || true
else
  record_step '安装前端依赖 (frontend)' 'SKIP' 0 0
fi

# --- 汇总输出 -----------------------------------------------------------------
TOTAL_ELAPSED=$(( SECONDS - TOTAL_START ))
passed=0 failed=0 skipped=0

printf '\n%s%s%s\n' "$DIM" "$RULE" "$RESET"
printf '%s%s开发环境初始化汇总%s\n' "$BOLD" "$CYAN" "$RESET"
printf '%s%s%s\n' "$DIM" "$RULE" "$RESET"
printf '  %s步骤   状态  耗时  退出码   初始化任务%s\n' "$DIM" "$RESET"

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

if (( failed != 0 || skipped != 0 )); then
  printf '  %s✗ 初始化未完整通过，请按上方提示补齐环境后重试。%s\n' "$RED" "$RESET" >&2
  exit 1
fi

printf '  %s✓ 初始化完成，常用下一步：%s\n' "$GREEN" "$RESET"
printf '    %s1)%s 启动开发底座:  %smake dev-infra%s\n' "$CYAN" "$RESET" "$BOLD" "$RESET"
printf '    %s2)%s 校验 API 契约: %smake verify-contracts%s / %smake sync-contracts%s\n' \
  "$CYAN" "$RESET" "$BOLD" "$RESET" "$BOLD" "$RESET"
printf '    %s3)%s 启动开发服务:  %smake dev-api%s / %smake dev-judger%s / %smake dev-web%s\n' \
  "$CYAN" "$RESET" "$BOLD" "$RESET" "$BOLD" "$RESET" "$BOLD" "$RESET"
printf '    %s4)%s 打开工具箱:    %s./scripts/rhenium.sh%s\n' "$CYAN" "$RESET" "$BOLD" "$RESET"
