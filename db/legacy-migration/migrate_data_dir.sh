#!/usr/bin/env bash
# Lossless, idempotent data directory migration from legacy DOJ (`oj/`)
# to Rhenium `DATA_DIR` (default: /data/rhenium).
#
# Directory mapping:
#   <SRC>/judge/testcase/  ->  <DST>/judge/testcase/   (all problem_* files incl. legacy info)
#   <SRC>/upload/problem/  ->  <DST>/upload/problem/
#   <SRC>/upload/contest/  ->  <DST>/upload/contest/
#   <SRC>/issue/file/      ->  <DST>/upload/issue/
#
# Also initializes empty Rhenium base dirs:
#   <DST>/upload/site, <DST>/upload/avatar, <DST>/tmp

set -euo pipefail

SOURCE_DIR="/home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/oj"
TARGET_DIR="/data/rhenium"
DRY_RUN=0
CHOWN_SPEC=""

usage() {
    cat <<'EOF'
Usage: migrate_data_dir.sh [OPTIONS]

Options:
  --source-dir DIR   Legacy oj data root (default: /home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/oj)
  --target-dir DIR   Rhenium DATA_DIR target (default: /data/rhenium)
  --chown USER:GROUP Optional ownership applied to TARGET_DIR after copy (e.g. 1000:1000)
  --dry-run          Preview copy plan without writing files
  -h, --help         Show this help
EOF
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --source-dir)
            SOURCE_DIR="${2:?missing value for --source-dir}"
            shift 2
            ;;
        --target-dir)
            TARGET_DIR="${2:?missing value for --target-dir}"
            shift 2
            ;;
        --chown)
            CHOWN_SPEC="${2:?missing value for --chown}"
            shift 2
            ;;
        --dry-run)
            DRY_RUN=1
            shift
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            echo "Unknown option: $1" >&2
            usage >&2
            exit 2
            ;;
    esac
done

SOURCE_DIR="${SOURCE_DIR%/}"
TARGET_DIR="${TARGET_DIR%/}"

if [[ ! -d "$SOURCE_DIR" ]]; then
    echo "ERROR: Source directory does not exist: $SOURCE_DIR" >&2
    exit 1
fi

if [[ "$TARGET_DIR" != /* ]]; then
    echo "ERROR: --target-dir must be an absolute path: $TARGET_DIR" >&2
    exit 1
fi

HAS_RSYNC=0
if command -v rsync >/dev/null 2>&1; then
    HAS_RSYNC=1
fi

echo "=== Rhenium Data Directory Migration ==="
echo "Source : $SOURCE_DIR"
echo "Target : $TARGET_DIR"
echo "Mode   : $([[ $DRY_RUN -eq 1 ]] && echo 'DRY-RUN' || echo 'COPY (non-destructive)')"
echo "Engine : $([[ $HAS_RSYNC -eq 1 ]] && echo 'rsync -a' || echo 'cp -a')"
echo

BASE_DIRS=(
    "$TARGET_DIR/judge/testcase"
    "$TARGET_DIR/upload/site"
    "$TARGET_DIR/upload/problem"
    "$TARGET_DIR/upload/contest"
    "$TARGET_DIR/upload/issue"
    "$TARGET_DIR/upload/avatar"
    "$TARGET_DIR/tmp"
)

if [[ $DRY_RUN -eq 0 ]]; then
    mkdir -p "${BASE_DIRS[@]}"
else
    echo "[dry-run] Would ensure base directories:"
    printf '  - %s\n' "${BASE_DIRS[@]}"
    echo
fi

# Format: "src_rel:dst_rel:label"
MAPPINGS=(
    "judge/testcase:judge/testcase:Testcases (problem_*)"
    "upload/problem:upload/problem:Problem images"
    "upload/contest:upload/contest:Contest images"
    "issue/file:upload/issue:Issue images"
)

copy_tree() {
    local src="$1"
    local dst="$2"
    local label="$3"

    if [[ ! -d "$src" ]]; then
        echo "[SKIP] $label: source not found ($src)"
        return 0
    fi

    echo "[COPY] $label"
    echo "       $src/  ->  $dst/"

    if [[ $HAS_RSYNC -eq 1 ]]; then
        local args=(-a --human-readable)
        if [[ $DRY_RUN -eq 1 ]]; then
            args+=(--dry-run --stats)
        else
            args+=(--stats)
        fi
        rsync "${args[@]}" "$src/" "$dst/"
    else
        if [[ $DRY_RUN -eq 1 ]]; then
            local fcount
            fcount=$(find "$src" -type f | wc -l)
            echo "       [dry-run] Would copy $fcount files via cp -a"
        else
            cp -a "$src/." "$dst/"
        fi
    fi
    echo
}

for entry in "${MAPPINGS[@]}"; do
    IFS=':' read -r src_rel dst_rel label <<< "$entry"
    copy_tree "$SOURCE_DIR/$src_rel" "$TARGET_DIR/$dst_rel" "$label"
done

if [[ -n "$CHOWN_SPEC" ]]; then
    if [[ $DRY_RUN -eq 1 ]]; then
        echo "[dry-run] Would run: chown -R $CHOWN_SPEC $TARGET_DIR"
    else
        echo "[CHOWN] chown -R $CHOWN_SPEC $TARGET_DIR"
        chown -R "$CHOWN_SPEC" "$TARGET_DIR"
    fi
fi

# Post-copy lossless verification (file count comparison)
if [[ $DRY_RUN -eq 0 ]]; then
    echo "=== Post-Copy Verification ==="
    printf "%-24s %12s %12s %s\n" "Category" "SourceFiles" "TargetFiles" "Status"
    printf "%-24s %12s %12s %s\n" "------------------------" "------------" "------------" "------"
    verify_failed=0
    for entry in "${MAPPINGS[@]}"; do
        IFS=':' read -r src_rel dst_rel label <<< "$entry"
        src="$SOURCE_DIR/$src_rel"
        dst="$TARGET_DIR/$dst_rel"
        if [[ ! -d "$src" ]]; then
            continue
        fi
        src_files=$(find "$src" -type f | wc -l)
        dst_files=$(find "$dst" -type f | wc -l)
        if [[ "$dst_files" -ge "$src_files" ]]; then
            status="OK"
        else
            status="MISMATCH"
            verify_failed=1
        fi
        printf "%-24s %12d %12d %s\n" "$label" "$src_files" "$dst_files" "$status"
    done
    echo
    if [[ $verify_failed -ne 0 ]]; then
        echo "ERROR: File count verification failed!" >&2
        exit 1
    fi
    echo "Done. Next step: run db/legacy-migration/rewrite_media_urls.py (or rewrite_media_urls.sql) against PostgreSQL."
fi
