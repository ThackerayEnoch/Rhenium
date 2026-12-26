#!/usr/bin/env bash
set -euo pipefail

# ==============================================================================
# Rhenium Docker Hub 镜像构建与推送脚本
# - 支持交互式选择单个 / 多个 / 全部服务，也支持命令行参数直接执行
# - 支持自定义命名空间（用户名/组织名或私仓前缀）、标签、双打 latest 与跨架构 buildx
# - 支持 --dry-run 预演命令与 --skip-build 跳过构建直接推送
# ==============================================================================

usage() {
  cat <<'EOF'
Rhenium Docker 镜像构建与推送脚本

用法：
  ./scripts/docker-push.sh [选项] [服务名...]

可选服务名（可传入多个，不传则进入交互式菜单）：
  api        rhenium-api      (deploy/docker/Dockerfile.api)
  judger     rhenium-judger   (deploy/docker/Dockerfile.judger)
  go-judge   rhenium-go-judge (deploy/docker/Dockerfile.go-judge)
  web        rhenium-web      (deploy/docker/Dockerfile.web)
  all        以上全部 4 个服务

选项：
  -u, --namespace <name>   Docker Hub 用户名/组织名，或镜像仓库前缀（默认自动读取当前 docker 登录用户或 DOCKER_NAMESPACE）
  -t, --tag <tag>          主镜像标签（默认读 IMAGE_TAG，否则交互输入或使用 latest）
      --no-latest          主标签不是 latest 时，不额外附带 :latest 标签
      --platform <plat>    指定目标平台（如 linux/amd64 或 linux/amd64,linux/arm64），自动使用 docker buildx
      --skip-build         跳过构建，直接推送本地已有镜像（与 --platform 互斥）
      --dry-run            仅打印将执行的 Docker 命令，不实际构建或推送
  -y, --yes                跳过最终确认提示直接执行
  -h, --help               显示此帮助信息

环境变量：
  DOCKER_NAMESPACE / DOCKERHUB_USERNAME   默认命名空间
  IMAGE_TAG                               默认标签
  DOCKER_PLATFORM                         默认目标平台
  NO_COLOR=1                              关闭终端颜色

示例：
  ./scripts/docker-push.sh                                   # 交互式选择服务并推送
  ./scripts/docker-push.sh -u myuser -t v1.0.0 web           # 仅构建并推送前端 web
  ./scripts/docker-push.sh -u myuser -t v1.0.0 api judger    # 同时构建并推送 api 与 judger
  ./scripts/docker-push.sh -u myuser -t v1.0.0 all           # 构建并推送全部 4 个服务
  ./scripts/docker-push.sh -u myuser -t v1.0.0 --platform linux/amd64 all
  ./scripts/docker-push.sh --dry-run -u myuser -t v1.0.0 all # 仅预览命令
EOF
}

ROOT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)" || exit 2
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
readonly ALL_SERVICES=(api judger go-judge web)

service_image_name() {
  case "$1" in
    api)      printf 'rhenium-api' ;;
    judger)   printf 'rhenium-judger' ;;
    go-judge) printf 'rhenium-go-judge' ;;
    web)      printf 'rhenium-web' ;;
    *)        return 1 ;;
  esac
}

service_dockerfile() {
  case "$1" in
    api)      printf 'deploy/docker/Dockerfile.api' ;;
    judger)   printf 'deploy/docker/Dockerfile.judger' ;;
    go-judge) printf 'deploy/docker/Dockerfile.go-judge' ;;
    web)      printf 'deploy/docker/Dockerfile.web' ;;
    *)        return 1 ;;
  esac
}

service_desc() {
  case "$1" in
    api)      printf 'Rust 业务 API 服务' ;;
    judger)   printf 'Rust 无状态判题节点' ;;
    go-judge) printf 'go-judge 多语言沙箱' ;;
    web)      printf 'Nginx + 前端静态站点' ;;
    *)        return 1 ;;
  esac
}

format_duration() {
  local secs="$1"
  if (( secs >= 60 )); then
    printf '%dm%02ds' "$(( secs / 60 ))" "$(( secs % 60 ))"
  else
    printf '%ds' "$secs"
  fi
}

print_cmd() {
  local out='' arg
  for arg in "$@"; do
    out+="$(printf '%q ' "$arg")"
  done
  printf '%s$ %s%s\n' "$DIM" "${out% }" "$RESET"
}

NAMESPACE="${DOCKER_NAMESPACE:-${DOCKERHUB_USERNAME:-}}"
TAG="${IMAGE_TAG:-}"
PLATFORM="${DOCKER_PLATFORM:-}"
ALSO_LATEST=1
SKIP_BUILD=0
DRY_RUN=0
AUTO_YES=0
declare -a RAW_SERVICES=()

while (( $# > 0 )); do
  case "$1" in
    -u|--namespace)
      if (( $# < 2 )); then
        printf '%s错误：%s 需要一个参数。%s\n' "$RED" "$1" "$RESET" >&2
        exit 2
      fi
      NAMESPACE="$2"
      shift 2
      ;;
    -t|--tag)
      if (( $# < 2 )); then
        printf '%s错误：%s 需要一个参数。%s\n' "$RED" "$1" "$RESET" >&2
        exit 2
      fi
      TAG="$2"
      shift 2
      ;;
    --platform)
      if (( $# < 2 )); then
        printf '%s错误：--platform 需要一个参数（如 linux/amd64）。%s\n' "$RED" "$RESET" >&2
        exit 2
      fi
      PLATFORM="$2"
      shift 2
      ;;
    --no-latest)
      ALSO_LATEST=0
      shift
      ;;
    --skip-build)
      SKIP_BUILD=1
      shift
      ;;
    --dry-run)
      DRY_RUN=1
      shift
      ;;
    -y|--yes)
      AUTO_YES=1
      shift
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    --)
      shift
      while (( $# > 0 )); do
        RAW_SERVICES+=("$1")
        shift
      done
      ;;
    -*)
      printf '%s未知选项：%s。使用 --help 查看用法。%s\n' "$RED" "$1" "$RESET" >&2
      exit 2
      ;;
    *)
      RAW_SERVICES+=("$1")
      shift
      ;;
  esac
done

if (( SKIP_BUILD == 1 )) && [[ -n "$PLATFORM" ]]; then
  printf '%s错误：--skip-build 与 --platform 不能同时使用。%s\n' "$RED" "$RESET" >&2
  exit 2
fi

declare -a SELECTED_SERVICES=()

add_service() {
  local svc="$1" existing
  if [[ "$svc" == "all" ]]; then
    for existing in "${ALL_SERVICES[@]}"; do
      add_service "$existing"
    done
    return 0
  fi
  if ! service_image_name "$svc" >/dev/null 2>&1; then
    printf '%s错误：不支持的服务名 "%s"（可选：api, judger, go-judge, web, all）。%s\n' "$RED" "$svc" "$RESET" >&2
    exit 2
  fi
  for existing in "${SELECTED_SERVICES[@]:-}"; do
    [[ "$existing" == "$svc" ]] && return 0
  done
  SELECTED_SERVICES+=("$svc")
}

prompt_services() {
  printf '\n%s%sRhenium Docker 镜像推送%s\n' "$BOLD" "$CYAN" "$RESET"
  printf '%s\n' "$RULE"
  printf '请选择要推送的服务（可多选，用空格或逗号分隔，如 1 4）：\n\n'
  printf '  %s1)%s api       - %s (%s)\n' "$BOLD" "$RESET" "$(service_desc api)" "$(service_dockerfile api)"
  printf '  %s2)%s judger    - %s (%s)\n' "$BOLD" "$RESET" "$(service_desc judger)" "$(service_dockerfile judger)"
  printf '  %s3)%s go-judge  - %s (%s)\n' "$BOLD" "$RESET" "$(service_desc go-judge)" "$(service_dockerfile go-judge)"
  printf '  %s4)%s web       - %s (%s)\n' "$BOLD" "$RESET" "$(service_desc web)" "$(service_dockerfile web)"
  printf '  %s5)%s all       - 推送全部 4 个服务\n' "$BOLD" "$RESET"
  printf '  %s0)%s 退出\n\n' "$BOLD" "$RESET"

  local input normalized token
  while true; do
    read -r -p "请输入编号或服务名 [5]: " input || exit 0
    input="${input:-5}"
    normalized="${input//,/ }"
    SELECTED_SERVICES=()
    local invalid=0
    for token in $normalized; do
      case "$token" in
        0|q|Q|exit)
          printf '已取消。\n'
          exit 0
          ;;
        1|api)            add_service api ;;
        2|judger)         add_service judger ;;
        3|go-judge)       add_service go-judge ;;
        4|web)            add_service web ;;
        5|all)            add_service all ;;
        *)
          printf '%s无效选择：%s，请重新输入。%s\n' "$YELLOW" "$token" "$RESET"
          invalid=1
          break
          ;;
      esac
    done
    if (( invalid == 0 && ${#SELECTED_SERVICES[@]} > 0 )); then
      break
    fi
  done
}

if (( ${#RAW_SERVICES[@]} > 0 )); then
  for svc in "${RAW_SERVICES[@]}"; do
    add_service "$svc"
  done
else
  if [[ ! -t 0 ]]; then
    printf '%s错误：非交互终端必须显式指定服务名（如 all / api / web）。使用 --help 查看用法。%s\n' "$RED" "$RESET" >&2
    exit 2
  fi
  prompt_services
fi

detect_docker_username() {
  if ! command -v docker >/dev/null 2>&1; then
    return 0
  fi
  local user=''
  user="$(docker info --format '{{.Username}}' 2>/dev/null || true)"
  user="${user//[[:space:]]/}"
  if [[ -n "$user" && "$user" != "<no value>" ]]; then
    printf '%s' "${user,,}"
  fi
}

if [[ -z "$NAMESPACE" ]]; then
  detected_user="$(detect_docker_username)"
  if [[ ! -t 0 ]]; then
    if [[ -n "$detected_user" ]]; then
      NAMESPACE="$detected_user"
    else
      printf '%s错误：未检测到已登录的 Docker 用户名，请通过 -u/--namespace 或 DOCKER_NAMESPACE 指定。%s\n' "$RED" "$RESET" >&2
      exit 2
    fi
  elif [[ -n "$detected_user" ]]; then
    read -r -p "请输入 Docker Hub 用户名/组织名 [${detected_user}]: " NAMESPACE || exit 0
    NAMESPACE="${NAMESPACE:-$detected_user}"
    NAMESPACE="${NAMESPACE%/}"
  else
    while [[ -z "$NAMESPACE" ]]; do
      read -r -p "请输入 Docker Hub 用户名/组织名（或仓库前缀）: " NAMESPACE || exit 0
      NAMESPACE="${NAMESPACE%/}"
    done
  fi
else
  NAMESPACE="${NAMESPACE%/}"
fi

if [[ ! "$NAMESPACE" =~ ^[a-z0-9._:-]+(/[a-z0-9._-]+)*$ ]]; then
  printf '%s错误：命名空间格式无效 "%s"（Docker 镜像仓库名需小写字母、数字、._-）。%s\n' "$RED" "$NAMESPACE" "$RESET" >&2
  exit 2
fi

if [[ -z "$TAG" ]]; then
  if [[ -t 0 && ${#RAW_SERVICES[@]} -eq 0 ]]; then
    local_default_tag="latest"
    read -r -p "请输入镜像标签 [${local_default_tag}]: " TAG || exit 0
    TAG="${TAG:-$local_default_tag}"
  else
    TAG="latest"
  fi
fi

if [[ ! "$TAG" =~ ^[A-Za-z0-9_][A-Za-z0-9._-]{0,127}$ ]]; then
  printf '%s错误：镜像标签格式无效 "%s"。%s\n' "$RED" "$TAG" "$RESET" >&2
  exit 2
fi

if (( DRY_RUN == 0 )); then
  if ! command -v docker >/dev/null 2>&1; then
    printf '%s错误：未找到 docker 命令，请先安装 Docker。%s\n' "$RED" "$RESET" >&2
    exit 1
  fi
  if ! docker info >/dev/null 2>&1; then
    printf '%s错误：无法连接到 Docker Daemon，请确认 Docker 服务已启动且当前用户有访问权限。%s\n' "$RED" "$RESET" >&2
    exit 1
  fi
fi

for svc in "${SELECTED_SERVICES[@]}"; do
  df="$(service_dockerfile "$svc")"
  if [[ ! -f "$df" ]]; then
    printf '%s错误：缺少 Dockerfile：%s%s\n' "$RED" "$df" "$RESET" >&2
    exit 1
  fi
done

printf '\n%s%s推送计划确认%s\n' "$BOLD" "$CYAN" "$RESET"
printf '%s\n' "$RULE"
printf '  命名空间 : %s%s%s\n' "$BOLD" "$NAMESPACE" "$RESET"
printf '  主标签   : %s%s%s' "$BOLD" "$TAG" "$RESET"
if [[ "$TAG" != "latest" && "$ALSO_LATEST" -eq 1 ]]; then
  printf ' （同时推送 %slatest%s）\n' "$BOLD" "$RESET"
else
  printf '\n'
fi
if [[ -n "$PLATFORM" ]]; then
  printf '  构建模式 : buildx 跨平台构建并直推 (%s)\n' "$PLATFORM"
elif (( SKIP_BUILD == 1 )); then
  printf '  构建模式 : 跳过构建，仅推送本地镜像\n'
else
  printf '  构建模式 : 本机 docker build + docker push\n'
fi
if (( DRY_RUN == 1 )); then
  printf '  预演模式 : %s开启（仅输出命令，不执行）%s\n' "$YELLOW" "$RESET"
fi
printf '\n  待推送服务（%d 个）：\n' "${#SELECTED_SERVICES[@]}"
for svc in "${SELECTED_SERVICES[@]}"; do
  img="${NAMESPACE}/$(service_image_name "$svc")"
  printf '    - %-8s -> %s:%s' "$svc" "$img" "$TAG"
  if [[ "$TAG" != "latest" && "$ALSO_LATEST" -eq 1 ]]; then
    printf ', %s:latest' "$img"
  fi
  printf '  %s(%s)%s\n' "$DIM" "$(service_dockerfile "$svc")" "$RESET"
done
printf '%s\n' "$RULE"

if (( DRY_RUN == 0 && AUTO_YES == 0 )); then
  if [[ -t 0 ]]; then
    read -r -p "确认开始构建并推送？[y/N]: " confirm || exit 0
    case "$confirm" in
      y|Y|yes|YES) ;;
      *)
        printf '已取消。\n'
        exit 0
        ;;
    esac
  fi
fi

declare -a RESULT_SERVICES=()
declare -a RESULT_STATES=()
declare -a RESULT_DURATIONS=()
OVERALL_FAILED=0

run_cmd() {
  print_cmd "$@"
  if (( DRY_RUN == 1 )); then
    return 0
  fi
  "$@"
}

push_service() {
  local svc="$1"
  local img="${NAMESPACE}/$(service_image_name "$svc")"
  local df
  df="$(service_dockerfile "$svc")"

  local -a tags=("${img}:${TAG}")
  if [[ "$TAG" != "latest" && "$ALSO_LATEST" -eq 1 ]]; then
    tags+=("${img}:latest")
  fi

  local -a tag_args=()
  local t
  for t in "${tags[@]}"; do
    tag_args+=(-t "$t")
  done

  if [[ -n "$PLATFORM" ]]; then
    run_cmd docker buildx build --platform "$PLATFORM" -f "$df" "${tag_args[@]}" --push .
    return $?
  fi

  if (( SKIP_BUILD == 0 )); then
    run_cmd docker build -f "$df" "${tag_args[@]}" . || return $?
  fi

  for t in "${tags[@]}"; do
    run_cmd docker push "$t" || return $?
  done
  return 0
}

total="${#SELECTED_SERVICES[@]}"
index=0
for svc in "${SELECTED_SERVICES[@]}"; do
  index=$(( index + 1 ))
  printf '\n%s[%d/%d] 处理服务：%s (%s)%s\n' "$BOLD" "$index" "$total" "$svc" "$(service_desc "$svc")" "$RESET"
  start_ts="$(date +%s)"
  if push_service "$svc"; then
    state="PASS"
  else
    state="FAIL"
    OVERALL_FAILED=1
  fi
  elapsed=$(( $(date +%s) - start_ts ))
  RESULT_SERVICES+=("$svc")
  RESULT_STATES+=("$state")
  RESULT_DURATIONS+=("$elapsed")
done

printf '\n%s%s执行汇总%s\n' "$BOLD" "$CYAN" "$RESET"
printf '%s\n' "$RULE"
for i in "${!RESULT_SERVICES[@]}"; do
  svc="${RESULT_SERVICES[$i]}"
  state="${RESULT_STATES[$i]}"
  dur="$(format_duration "${RESULT_DURATIONS[$i]}")"
  if [[ "$state" == "PASS" ]]; then
    printf '  %s[PASS]%s %-10s (%s)\n' "$GREEN" "$RESET" "$svc" "$dur"
  else
    printf '  %s[FAIL]%s %-10s (%s)\n' "$RED" "$RESET" "$svc" "$dur"
  fi
done
printf '%s\n' "$RULE"

if (( OVERALL_FAILED != 0 )); then
  printf '%s部分或全部服务推送失败。若报鉴权错误，请先执行 docker login 后重试。%s\n' "$RED" "$RESET" >&2
  exit 1
fi

if (( DRY_RUN == 1 )); then
  printf '%s预演完成，未执行实际构建或推送。%s\n' "$YELLOW" "$RESET"
else
  printf '%s全部选中服务已成功推送。%s\n' "$GREEN" "$RESET"
fi
