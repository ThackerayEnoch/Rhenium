#!/usr/bin/env bash
set -uo pipefail

# ==============================================================================
# Rhenium 前后端契约一致性校验脚本（只读模式）
# - 所有产物先导出到临时目录，再逐项与仓库已提交文件比对。
# - 全程绝不改写 contracts/ 或 frontend/src/api/generated/ 下的任何文件，最后输出汇总表。
# ==============================================================================

usage() {
  cat <<'EOF'
Rhenium 前后端契约一致性校验脚本（只读，不修改工作区）

用法：
  ./scripts/verify-contracts.sh [--help]

校验流程（共 6 项汇总）：
  1. 导出临时 OpenAPI 3.1 文档
  2. 导出临时 ts-rs 类型绑定
  3. 生成并格式化临时前端 schema.d.ts
  4. 比对 contracts/openapi.json
  5. 比对 contracts/ts/
  6. 比对 frontend/src/api/generated/schema.d.ts

前置要求：
  需已安装前端依赖（frontend/node_modules/.bin/openapi-typescript 与 vp）。

环境变量与退出码：
  NO_COLOR=1   关闭终端 ANSI 颜色（非交互终端默认自动关闭）
  退出码       0 = 完全一致 | 1 = 存在契约漂移或生成失败 | 2 = 参数错误或缺少前端工具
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
TMP_DIR="$(mktemp -d "${TMPDIR:-/tmp}/rhenium-contracts.XXXXXX")" || exit 2
trap 'rm -rf "$TMP_DIR"' EXIT

for _tool_bin in "$HOME/.cargo/bin" "$HOME/.local/share/pnpm/bin" "$HOME/.local/share/pnpm" "$HOME/.local/bin"; do
  if [[ -d "$_tool_bin" && ":$PATH:" != *":$_tool_bin:"* ]]; then
    PATH="$_tool_bin:$PATH"
  fi
done
export PATH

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

readonly TOTAL_STEPS=6
readonly RULE='────────────────────────────────────────────────────────────────────────'

declare -a STEP_NAMES=()
declare -a STEP_STATES=() # PASS | FAIL | SKIP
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

require_file() {
  if [[ ! -x "$1" ]]; then
    printf '  %s✗ 缺少可执行文件：%s%s\n' "$RED" "$1" "$RESET" >&2
    printf '  提示：请先执行 cd frontend && pnpm install\n' >&2
    exit 2
  fi
}

record_step() {
  local name="$1" state="$2" code="$3" dur="$4"
  STEP_NAMES+=("$name")
  STEP_STATES+=("$state")
  STEP_CODES+=("$code")
  STEP_DURATIONS+=("$dur")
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

TOTAL_START=$SECONDS

printf '%s%sRhenium 前后端契约一致性校验（只读模式）%s\n' "$BOLD" "$CYAN" "$RESET"
printf '  %s仓库根目录:%s   %s\n' "$DIM" "$RESET" "$ROOT_DIR"
printf '  %s临时导出目录:%s %s（校验结束后自动清理）\n' "$DIM" "$RESET" "$TMP_DIR"
printf '%s%s%s\n' "$DIM" "$RULE" "$RESET"

ensure_rust_builder_image() {
  docker build --target builder -f "$ROOT_DIR/deploy/docker/Dockerfile.api" -t rhenium-rust-builder:dev "$ROOT_DIR"
}

export_tmp_openapi() {
  if command -v cargo >/dev/null 2>&1; then
    cargo run --locked --manifest-path "$ROOT_DIR/backend/Cargo.toml" \
      -p rhenium-api --bin gen_openapi -- --out "$TMP_DIR/openapi.json"
  elif command -v docker >/dev/null 2>&1 && docker info >/dev/null 2>&1; then
    printf '  ℹ 宿主机未安装 cargo，自动切换至 Docker builder 容器导出临时 OpenAPI ...\n'
    ensure_rust_builder_image || return $?
    docker run --rm \
      -v "$TMP_DIR:/out" \
      rhenium-rust-builder:dev \
      cargo run --locked --manifest-path /app/backend/Cargo.toml \
        -p rhenium-api --bin gen_openapi -- --out /out/openapi.json
  else
    printf '  %s✗ 未找到 cargo（~/.cargo/bin 也无可执行文件），且 Docker 不可用。%s\n' "$RED" "$RESET" >&2
    return 127
  fi
}

export_tmp_tsrs() {
  mkdir -p "$TMP_DIR/ts"
  if command -v cargo >/dev/null 2>&1; then
    env TS_RS_EXPORT_DIR="$TMP_DIR/ts" cargo test --locked \
      --manifest-path "$ROOT_DIR/backend/Cargo.toml" \
      -p rhenium-core -p rhenium-auth -p rhenium-user -p rhenium-problem \
      -p rhenium-contest -p rhenium-submission export_bindings
  elif command -v docker >/dev/null 2>&1 && docker info >/dev/null 2>&1; then
    printf '  ℹ 宿主机未安装 cargo，自动切换至 Docker builder 容器导出临时 ts-rs ...\n'
    ensure_rust_builder_image || return $?
    docker run --rm \
      -e TS_RS_EXPORT_DIR=/out \
      -v "$TMP_DIR/ts:/out" \
      rhenium-rust-builder:dev \
      cargo test --locked --manifest-path /app/backend/Cargo.toml \
        -p rhenium-core -p rhenium-auth -p rhenium-user -p rhenium-problem \
        -p rhenium-contest -p rhenium-submission export_bindings
  else
    printf '  %s✗ 未找到 cargo，且 Docker 不可用。%s\n' "$RED" "$RESET" >&2
    return 127
  fi
}

require_file "$ROOT_DIR/frontend/node_modules/.bin/openapi-typescript"
require_file "$ROOT_DIR/frontend/node_modules/.bin/vp"

# --- [1] 临时导出 OpenAPI -----------------------------------------------------
openapi_ok=1
if ! run_step \
  '导出临时 OpenAPI 3.1 文档' \
  '运行 gen_openapi 到临时文件，避免改动 contracts/openapi.json。' \
  export_tmp_openapi; then
  openapi_ok=0
fi

# --- [2] 临时导出 ts-rs 绑定 --------------------------------------------------
tsrs_ok=1
if ! run_step \
  '导出临时 ts-rs 类型绑定' \
  '通过 TS_RS_EXPORT_DIR 重定向导出路径至临时目录。' \
  export_tmp_tsrs; then
  tsrs_ok=0
fi

# --- [3] 临时生成前端 schema.d.ts ---------------------------------------------
schema_ok=1
if (( openapi_ok == 1 )); then
  gen_tmp_schema() {
    "$ROOT_DIR/frontend/node_modules/.bin/openapi-typescript" \
      "$TMP_DIR/openapi.json" -o "$TMP_DIR/schema.d.ts" && \
    (cd "$ROOT_DIR/frontend" && "$ROOT_DIR/frontend/node_modules/.bin/vp" fmt "$TMP_DIR/schema.d.ts")
  }
  if ! run_step \
    '生成并格式化临时 schema.d.ts' \
    '在临时目录执行 openapi-typescript 与 vp fmt，保持项目格式化规则一致。' \
    gen_tmp_schema; then
    schema_ok=0
  fi
else
  schema_ok=0
  record_step '生成并格式化临时 schema.d.ts' 'SKIP' 0 0
fi

# --- [4-6] 逐项比对工作区已提交契约 -------------------------------------------
if (( openapi_ok == 1 )); then
  run_step '比对 contracts/openapi.json' '检查 OpenAPI 3.1 文档是否与后端完全一致。' \
    diff -u "$ROOT_DIR/contracts/openapi.json" "$TMP_DIR/openapi.json" || true
else
  record_step '比对 contracts/openapi.json' 'SKIP' 0 0
fi

if (( tsrs_ok == 1 )); then
  run_step '比对 contracts/ts/' '检测 ts-rs 绑定文件的修改、缺失或多余未追踪文件。' \
    diff -ruN "$ROOT_DIR/contracts/ts" "$TMP_DIR/ts" || true
else
  record_step '比对 contracts/ts/' 'SKIP' 0 0
fi

if (( schema_ok == 1 )); then
  run_step '比对 frontend/src/api/generated/schema.d.ts' '检查前端生成的 OpenAPI TS 类型是否一致。' \
    diff -u "$ROOT_DIR/frontend/src/api/generated/schema.d.ts" "$TMP_DIR/schema.d.ts" || true
else
  record_step '比对 frontend/src/api/generated/schema.d.ts' 'SKIP' 0 0
fi

# --- 汇总输出 -----------------------------------------------------------------
TOTAL_ELAPSED=$(( SECONDS - TOTAL_START ))
passed=0 failed=0 skipped=0

printf '\n%s%s%s\n' "$DIM" "$RULE" "$RESET"
printf '%s%s契约只读校验结果汇总%s\n' "$BOLD" "$CYAN" "$RESET"
printf '%s%s%s\n' "$DIM" "$RULE" "$RESET"
printf '  %s步骤   状态  耗时  退出码   校验项%s\n' "$DIM" "$RESET"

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
  printf '  %s✗ 校验未通过：前后端契约存在漂移或导出失败（工作区文件未被改写）。%s\n' "$RED" "$RESET" >&2
  printf '  提示：若本次是有意修改接口或类型，请运行 make sync-contracts 并检查 git diff。\n' >&2
  exit 1
fi

printf '  %s✓ 校验通过：契约全部一致，未改写任何工作区文件。%s\n' "$GREEN" "$RESET"
