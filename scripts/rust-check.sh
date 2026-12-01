#!/usr/bin/env bash
set -uo pipefail

# ==============================================================================
# Rhenium Rust 后端质量与依赖审计脚本
# - 默认原地执行 rustfmt 格式化，随后运行全套检查；传入 --check 时全流程只读。
# - 中途单项失败不中断其余检查，最后统一输出分组明细与汇总状态。
# ==============================================================================

readonly TOTAL_STEPS=8

usage() {
  cat <<'EOF'
Rhenium Rust 后端质量与依赖审计脚本

用法：
  ./scripts/rust-check.sh [--check | --help]

模式选项：
  (默认)       先按 backend/rustfmt.toml 原地格式化源码并复查，再执行其余 7 项检测
  --check      全流程只读：仅检查格式是否达标（不改写源码），并执行其余 7 项检测
  -h, --help   显示本帮助信息并退出

检测清单（共 8 项，单项失败不中断后续检查）：
  1. Rust 代码格式        cargo fmt (写入+复查 / --check 只读)
  2. Clippy 静态分析      --workspace --all-targets --all-features --locked -- -D warnings
  3. Workspace 编译检查   cargo check --workspace --all-targets --locked
  4. 单元测试 (Nextest)   cargo nextest run --profile ci --workspace --locked
  5. 刷新安全公告库       cargo deny fetch db (需联网，离线环境可能失败)
  6. 依赖策略检查         cargo deny check advisories bans sources (不含 licenses)
  7. RustSec 漏洞扫描     cargo audit --file backend/Cargo.lock
  8. 冗余依赖扫描         cargo machete backend (仅作人工复核线索，不自动删除)

环境变量与退出码：
  NO_COLOR=1   关闭终端 ANSI 颜色（非交互终端默认自动关闭）
  退出码       0 = 全部通过 | 1 = 至少一项失败 | 2 = 参数或环境路径错误
EOF
}

# --- 1. 参数解析 --------------------------------------------------------------

if (( $# > 1 )); then
  printf '参数过多（最多支持 1 个选项）。使用 --help 查看用法。\n' >&2
  exit 2
fi

case "${1:-}" in
  '')        format_mode='write' ;;
  --check)   format_mode='check' ;;
  -h|--help) usage; exit 0 ;;
  *)
    printf '未知参数：%s。使用 --help 查看用法。\n' "$1" >&2
    exit 2
    ;;
esac

# --- 2. 路径定位与终端样式 ----------------------------------------------------

ROOT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)" || exit 2
BACKEND_DIR="$ROOT_DIR/backend"

for _tool_bin in "$HOME/.cargo/bin" "$HOME/.local/share/pnpm/bin" "$HOME/.local/share/pnpm" "$HOME/.local/bin"; do
  if [[ -d "$_tool_bin" && ":$PATH:" != *":$_tool_bin:"* ]]; then
    PATH="$_tool_bin:$PATH"
  fi
done
export PATH
MANIFEST="$BACKEND_DIR/Cargo.toml"

if [[ ! -f "$MANIFEST" ]]; then
  printf '未找到 Rust Workspace 清单：%s\n' "$MANIFEST" >&2
  exit 2
fi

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

# --- 3. 排版辅助与执行器 ------------------------------------------------------

declare -a CHECK_NAMES=()
declare -a CHECK_CODES=()
declare -a CHECK_DURATIONS=()

readonly RULE='────────────────────────────────────────────────────────────────────────'

format_duration() {
  local secs="$1"
  if (( secs >= 60 )); then
    printf '%dm%02ds' "$(( secs / 60 ))" "$(( secs % 60 ))"
  else
    printf '%ds' "$secs"
  fi
}

print_banner() {
  printf '%s%sRhenium Rust 后端质量检测（共 %d 项）%s\n' "$BOLD" "$CYAN" "$TOTAL_STEPS" "$RESET"
  printf '  %sWorkspace:%s %s\n' "$DIM" "$RESET" "$MANIFEST"
  if [[ "$format_mode" == 'write' ]]; then
    printf '  %s模式:%s      %s自动格式化 + 全量校验（会原地更新 .rs 格式，只读请加 --check）%s\n' \
      "$DIM" "$RESET" "$YELLOW" "$RESET"
  else
    printf '  %s模式:%s      %s只读校验（--check，不改写任何源码）%s\n' \
      "$DIM" "$RESET" "$CYAN" "$RESET"
  fi
  printf '%s%s%s\n' "$DIM" "$RULE" "$RESET"
}

print_step_badge() {
  local name="$1" code="$2" duration="$3"
  local dur_str
  dur_str="$(format_duration "$duration")"
  if (( code == 0 )); then
    printf '  %s✓ PASS%s  %s %s(%s)%s\n' "$GREEN" "$RESET" "$name" "$DIM" "$dur_str" "$RESET"
  else
    printf '  %s✗ FAIL%s  %s %s(退出码 %d, %s)%s\n' "$RED" "$RESET" "$name" "$DIM" "$code" "$dur_str" "$RESET"
  fi
}

run_check() {
  local name="$1" description="$2" cmd_preview="$3"
  shift 3

  local step_num=$(( ${#CHECK_NAMES[@]} + 1 ))
  local start_ts=$SECONDS
  local code=0

  printf '\n%s%s[%d/%d] %s%s\n' "$BOLD" "$CYAN" "$step_num" "$TOTAL_STEPS" "$name" "$RESET"
  printf '  %s说明：%s%s\n' "$DIM" "$RESET" "$description"
  printf '  %s命令：%s%s\n\n' "$DIM" "$cmd_preview" "$RESET"

  "$@" || code=$?

  local elapsed=$(( SECONDS - start_ts ))
  CHECK_NAMES+=("$name")
  CHECK_CODES+=("$code")
  CHECK_DURATIONS+=("$elapsed")

  printf '\n'
  print_step_badge "$name" "$code" "$elapsed"
}

check_format() {
  cargo fmt --manifest-path "$MANIFEST" --all -- --check
}

write_format() {
  cargo fmt --manifest-path "$MANIFEST" --all && check_format
}

# --- 4. 分阶段执行检查 --------------------------------------------------------

TOTAL_START=$SECONDS
print_banner

if [[ "$format_mode" == 'write' ]]; then
  run_check \
    'Rust 代码格式化' \
    '按 backend/rustfmt.toml 原地格式化源码，随后复查工作区是否全部达标。' \
    'cargo fmt --manifest-path backend/Cargo.toml --all && --check' \
    write_format
else
  run_check \
    'Rust 格式只读检查' \
    '对照 backend/rustfmt.toml 检查工作区格式差异，不会修改任何源码文件。' \
    'cargo fmt --manifest-path backend/Cargo.toml --all -- --check' \
    check_format
fi

run_check \
  'Clippy 静态分析' \
  '对全部 Target 与 Feature 启用严格静态检查，任何编译/Clippy 警告均视为失败。' \
  'cargo clippy --manifest-path backend/Cargo.toml --workspace --all-targets --all-features --locked -- -D warnings' \
  cargo clippy --manifest-path "$MANIFEST" --workspace --all-targets --all-features --locked -- -D warnings

run_check \
  'Workspace 编译检查' \
  '严格按 backend/Cargo.lock 校验所有 Crate、Bin、Test 与 Example 的类型和编译兼容性。' \
  'cargo check --manifest-path backend/Cargo.toml --workspace --all-targets --locked' \
  cargo check --manifest-path "$MANIFEST" --workspace --all-targets --locked

run_check \
  '单元测试 (Nextest CI)' \
  '加载 backend/.config/nextest.toml 的 ci 配置运行全部后端测试（禁止自动重试）。' \
  'cargo nextest run --manifest-path backend/Cargo.toml --profile ci --workspace --locked' \
  cargo nextest run --manifest-path "$MANIFEST" --profile ci --workspace --locked

run_check \
  '刷新安全公告库 (cargo-deny)' \
  '拉取/更新本机 RustSec 公告数据库缓存（需要联网，离线环境预计失败）。' \
  'cargo deny --manifest-path backend/Cargo.toml fetch db' \
  cargo deny --manifest-path "$MANIFEST" fetch db

run_check \
  '依赖策略检查 (cargo-deny)' \
  '依据 backend/deny.toml 校验漏洞公告、禁用项与依赖来源（按当前基线跳过 licenses）。' \
  'cargo deny --manifest-path backend/Cargo.toml --locked check --hide-inclusion-graph advisories bans sources' \
  cargo deny --manifest-path "$MANIFEST" --locked check --hide-inclusion-graph advisories bans sources

run_check \
  'RustSec 漏洞扫描 (cargo-audit)' \
  '对照 RustSec 公告库扫描 backend/Cargo.lock 中是否存在已知 CVE 安全漏洞。' \
  'cargo audit --file backend/Cargo.lock' \
  cargo audit --file "$BACKEND_DIR/Cargo.lock"

run_check \
  '疑似冗余依赖扫描 (cargo-machete)' \
  '识别 Cargo.toml 中暂未在源码引用的依赖；阶段性预留依赖须人工复核，勿盲目删除。' \
  'cargo machete backend' \
  cargo machete "$BACKEND_DIR"

# --- 5. 汇总报告 --------------------------------------------------------------

TOTAL_ELAPSED=$(( SECONDS - TOTAL_START ))
passed=0
failed=0

printf '\n%s%s%s\n' "$DIM" "$RULE" "$RESET"
printf '%s%s检测结果汇总%s\n' "$BOLD" "$CYAN" "$RESET"
printf '%s%s%s\n' "$DIM" "$RULE" "$RESET"
printf '  %s步骤   状态  耗时  退出码   检测项目%s\n' "$DIM" "$RESET"

for i in "${!CHECK_NAMES[@]}"; do
  idx=$(( i + 1 ))
  name="${CHECK_NAMES[i]}"
  code="${CHECK_CODES[i]}"
  dur_str="$(format_duration "${CHECK_DURATIONS[i]}")"

  if (( code == 0 )); then
    passed=$(( passed + 1 ))
    printf '  [%d/%d]  %sPASS%s  %-4s  %-7s  |  %s\n' \
      "$idx" "$TOTAL_STEPS" "$GREEN" "$RESET" "$dur_str" '-' "$name"
  else
    failed=$(( failed + 1 ))
    exit_label="exit $code"
    printf '  [%d/%d]  %sFAIL%s  %-4s  %-7s  |  %s\n' \
      "$idx" "$TOTAL_STEPS" "$RED" "$RESET" "$dur_str" "$exit_label" "$name"
  fi
done

printf '%s%s%s\n' "$DIM" "$RULE" "$RESET"
printf '  总计 %d 项：%s%d 通过%s，%s%d 失败%s，总耗时 %s\n' \
  "${#CHECK_NAMES[@]}" "$GREEN" "$passed" "$RESET" "$RED" "$failed" "$RESET" "$(format_duration "$TOTAL_ELAPSED")"

if (( failed != 0 )); then
  printf '  %s✗ 结论：存在未通过项，请对照上方对应 [序号/%d] 的工具输出排查。%s\n' \
    "$RED" "$TOTAL_STEPS" "$RESET"
  exit 1
fi

printf '  %s✓ 结论：全部 %d 项 Rust 检查通过。%s\n' "$GREEN" "$TOTAL_STEPS" "$RESET"
