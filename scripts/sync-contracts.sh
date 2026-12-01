#!/usr/bin/env bash
set -uo pipefail

# ==============================================================================
# Rhenium 前后端契约同步脚本（写入模式）
# - 以 Rust 后端为唯一事实来源，重新导出并覆盖提交进 Git 的契约文件：
#     1) contracts/openapi.json
#     2) contracts/ts/*.ts
#     3) frontend/src/api/generated/schema.d.ts
# - 最后统一输出每步状态汇总表。
# ==============================================================================

usage() {
  cat <<'EOF'
Rhenium 前后端契约同步脚本（会覆盖写入工作区契约文件）

用法：
  ./scripts/sync-contracts.sh [--help]

执行步骤（共 3 步汇总）：
  [1/3] 从 rhenium-api 导出 OpenAPI 3.1 文档 -> contracts/openapi.json
  [2/3] 从 Rust Crate 导出 ts-rs 类型定义     -> contracts/ts/
  [3/3] 生成并格式化前端 TypeScript API 类型 -> frontend/src/api/generated/schema.d.ts

提示：
  - 本脚本会直接改写工作区内的生成文件，仅在有意变更接口契约时执行。
  - 若只想检查契约是否漂移而不修改任何文件，请运行 ./scripts/verify-contracts.sh。

环境变量与退出码：
  NO_COLOR=1   关闭终端 ANSI 颜色（非交互终端默认自动关闭）
  退出码       0 = 同步成功 | 1 = 生成失败或缺少 pnpm | 2 = 参数错误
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
cd -- "$ROOT_DIR" || exit 2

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
  local name="$1" desc="$2" cmd="$3"
  shift 3

  local idx=$(( ${#STEP_NAMES[@]} + 1 ))
  local start_ts=$SECONDS
  local code=0

  printf '\n%s%s[%d/%d] %s%s\n' "$BOLD" "$CYAN" "$idx" "$TOTAL_STEPS" "$name" "$RESET"
  printf '  %s说明：%s%s\n' "$DIM" "$RESET" "$desc"
  printf '  %s命令：%s%s\n\n' "$DIM" "$cmd" "$RESET"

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

ensure_rust_builder_image() {
  docker build --target builder -f "$ROOT_DIR/deploy/docker/Dockerfile.api" -t rhenium-rust-builder:dev "$ROOT_DIR"
}

export_openapi_contracts() {
  if command -v cargo >/dev/null 2>&1; then
    cargo run --locked --manifest-path backend/Cargo.toml -p rhenium-api --bin gen_openapi -- --out "$ROOT_DIR/contracts/openapi.json"
  elif command -v docker >/dev/null 2>&1 && docker info >/dev/null 2>&1; then
    printf '  ℹ 宿主机未安装 cargo，自动切换至 Docker builder 容器导出 OpenAPI ...\n'
    ensure_rust_builder_image || return $?
    docker run --rm \
      -v "$ROOT_DIR/contracts:/out" \
      rhenium-rust-builder:dev \
      cargo run --locked --manifest-path /app/backend/Cargo.toml -p rhenium-api --bin gen_openapi -- --out /out/openapi.json
  else
    printf '  %s✗ 未找到 cargo（~/.cargo/bin 也无可执行文件），且 Docker 不可用。%s\n' "$RED" "$RESET" >&2
    return 127
  fi
}

export_tsrs_contracts() {
  if command -v cargo >/dev/null 2>&1; then
    env TS_RS_EXPORT_DIR="$ROOT_DIR/contracts/ts" cargo test --locked --manifest-path backend/Cargo.toml \
      -p rhenium-core -p rhenium-auth -p rhenium-user -p rhenium-problem -p rhenium-contest -p rhenium-submission \
      export_bindings
  elif command -v docker >/dev/null 2>&1 && docker info >/dev/null 2>&1; then
    printf '  ℹ 宿主机未安装 cargo，自动切换至 Docker builder 容器导出 ts-rs ...\n'
    ensure_rust_builder_image || return $?
    docker run --rm \
      -e TS_RS_EXPORT_DIR=/out \
      -v "$ROOT_DIR/contracts/ts:/out" \
      rhenium-rust-builder:dev \
      cargo test --locked --manifest-path /app/backend/Cargo.toml \
        -p rhenium-core -p rhenium-auth -p rhenium-user -p rhenium-problem -p rhenium-contest -p rhenium-submission \
        export_bindings
  else
    printf '  %s✗ 未找到 cargo，且 Docker 不可用。%s\n' "$RED" "$RESET" >&2
    return 127
  fi
}

gen_frontend_schema() {
  if [[ -x "$ROOT_DIR/frontend/node_modules/.bin/openapi-typescript" && -x "$ROOT_DIR/frontend/node_modules/.bin/vp" ]]; then
    (cd "$ROOT_DIR/frontend" && \
      "$ROOT_DIR/frontend/node_modules/.bin/openapi-typescript" ../contracts/openapi.json -o src/api/generated/schema.d.ts && \
      "$ROOT_DIR/frontend/node_modules/.bin/vp" fmt src/api/generated/schema.d.ts)
  elif command -v pnpm >/dev/null 2>&1; then
    (cd "$ROOT_DIR/frontend" && pnpm run gen:api)
  elif command -v docker >/dev/null 2>&1 && docker info >/dev/null 2>&1; then
    printf '  ℹ 宿主机缺少 pnpm / frontend/node_modules，切换至 Docker frontend 容器生成 schema.d.ts ...\n'
    docker compose --env-file "$ROOT_DIR/.env" -f "$ROOT_DIR/deploy/compose.dev.yml" run --rm --no-deps frontend pnpm run gen:api
  else
    printf '  %s✗ 缺少 frontend/node_modules/.bin/{openapi-typescript,vp} 或 pnpm，且 Docker 不可用。%s\n' "$RED" "$RESET" >&2
    return 1
  fi
}

TOTAL_START=$SECONDS
mkdir -p contracts/ts frontend/src/api/generated

printf '%s%sRhenium 前后端契约同步（写入模式）%s\n' "$BOLD" "$CYAN" "$RESET"
printf '  %s仓库根目录:%s %s\n' "$DIM" "$RESET" "$ROOT_DIR"
printf '  %s模式提示:%s   %s本脚本会原地更新 contracts/ 与 frontend/src/api/generated/（只读校验请用 make verify-contracts）%s\n' \
  "$DIM" "$RESET" "$YELLOW" "$RESET"
printf '%s%s%s\n' "$DIM" "$RULE" "$RESET"

# --- [1/3] 导出 OpenAPI -------------------------------------------------------
openapi_ok=1
if ! run_step \
  '导出 OpenAPI 3.1 文档 (contracts/openapi.json)' \
  '运行 rhenium-api 的 gen_openapi 工具更新 contracts/openapi.json。' \
  'cargo run --locked --manifest-path backend/Cargo.toml -p rhenium-api --bin gen_openapi -- --out contracts/openapi.json' \
  export_openapi_contracts; then
  openapi_ok=0
fi

# --- [2/3] 导出 ts-rs 类型 ----------------------------------------------------
run_step \
  '导出 ts-rs 类型绑定 (contracts/ts/)' \
  '将导出目录设为 contracts/ts，运行各后端 Crate 的 export_bindings 单元测试。' \
  'TS_RS_EXPORT_DIR=contracts/ts cargo test --locked --manifest-path backend/Cargo.toml -p ... export_bindings' \
  export_tsrs_contracts || true

# --- [3/3] 生成前端 schema.d.ts -----------------------------------------------
if (( openapi_ok == 1 )); then
  run_step \
    '生成前端强类型 API Schema (schema.d.ts)' \
    '调用 frontend 的 pnpm run gen:api，基于 openapi.json 生成并格式化 schema.d.ts。' \
    '(cd frontend && pnpm run gen:api)' \
    gen_frontend_schema || true
else
  record_step '生成前端强类型 API Schema (schema.d.ts)' 'SKIP' 0 0
fi

# --- 汇总输出 -----------------------------------------------------------------
TOTAL_ELAPSED=$(( SECONDS - TOTAL_START ))
passed=0 failed=0 skipped=0

printf '\n%s%s%s\n' "$DIM" "$RULE" "$RESET"
printf '%s%sAPI 契约同步结果汇总%s\n' "$BOLD" "$CYAN" "$RESET"
printf '%s%s%s\n' "$DIM" "$RULE" "$RESET"
printf '  %s步骤   状态  耗时  退出码   同步任务%s\n' "$DIM" "$RESET"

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
  printf '  %s✗ 契约同步未完整通过，请查看上方失败步骤输出。%s\n' "$RED" "$RESET" >&2
  exit 1
fi

printf '  %s✓ 契约同步全部完成。%s\n' "$GREEN" "$RESET"
printf '  %s建议复核：%sgit diff contracts/ frontend/src/api/generated/ %s&&%s make verify-contracts\n' \
  "$DIM" "$RESET" "$DIM" "$RESET"
