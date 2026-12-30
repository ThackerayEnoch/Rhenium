#!/bin/sh
set -eu

template_dir=${RHENIUM_HTML_TEMPLATE_DIR:-/usr/share/nginx/html-template}
target_dir=${RHENIUM_HTML_TARGET_DIR:-/usr/share/nginx/html}
sentinel=${RHENIUM_BASE_SENTINEL:-/__RHENIUM_BASE__}
raw_base=${APP_BASE_PATH:-/app}

# Trim leading/trailing ASCII whitespace.
trimmed=$(printf '%s' "$raw_base" | LC_ALL=C awk '
    {
        sub(/^[[:space:]]+/, "")
        sub(/[[:space:]]+$/, "")
        printf "%s", $0
    }
')

if [ -z "$trimmed" ] || [ "$trimmed" = "/" ]; then
    prefix=""
    base_url="/"
else
    case "$trimmed" in
        /*) ;;
        *)
            printf '%s\n' "Invalid APP_BASE_PATH (must start with /): $raw_base" >&2
            exit 1
            ;;
    esac

    # Strip at most one trailing slash; reject duplicate slashes (e.g. //app or /app//).
    case "$trimmed" in
        */) prefix=${trimmed%/} ;;
        *)  prefix=$trimmed ;;
    esac

    if [ -z "$prefix" ]; then
        printf '%s\n' "Invalid APP_BASE_PATH: $raw_base" >&2
        exit 1
    fi

    if ! printf '%s\n' "$prefix" | LC_ALL=C awk '
        BEGIN { ok = 0 }
        {
            if ($0 !~ /^(\/[A-Za-z0-9._-]+)+$/) exit 1
            n = split(substr($0, 2), parts, "/")
            for (i = 1; i <= n; i++) {
                if (parts[i] == "." || parts[i] == "..") exit 1
            }
            ok = 1
        }
        END { exit(ok ? 0 : 1) }
    '; then
        printf '%s\n' "Invalid APP_BASE_PATH (only /segment paths with [A-Za-z0-9._-] allowed): $raw_base" >&2
        exit 1
    fi

    if [ "$prefix" = "$sentinel" ]; then
        printf '%s\n' "Invalid APP_BASE_PATH (conflicts with internal sentinel): $raw_base" >&2
        exit 1
    fi

    base_url="${prefix}/"
fi

if [ ! -d "$template_dir" ]; then
    printf '%s\n' "Missing frontend template directory: $template_dir" >&2
    exit 1
fi

target_parent=$(dirname "$target_dir")
mkdir -p "$target_parent"
stage=$(mktemp -d "${target_dir%/}.stage.XXXXXXXX")
backup=""
cleanup() {
    rm -rf "$stage"
    if [ -n "$backup" ] && [ -d "$backup" ] && [ ! -e "$target_dir" ]; then
        mv "$backup" "$target_dir" 2>/dev/null || true
    elif [ -n "$backup" ]; then
        rm -rf "$backup"
    fi
}
trap cleanup 0
trap 'exit 1' HUP INT TERM

cp -R "${template_dir%/}/." "$stage/"

find "$stage" -type f \( -name '*.html' -o -name '*.js' -o -name '*.css' \) | while IFS= read -r file; do
    if grep -qF "$sentinel" "$file"; then
        tmp="${file}.tmp"
        sed -e "s|${sentinel}/|${base_url}|g" -e "s|${sentinel}|${prefix}|g" "$file" > "$tmp"
        mv -f "$tmp" "$file"
    fi
done

# mktemp -d creates 0700 directories; ensure the non-root nginx worker user can traverse and read.
chmod 0755 "$stage"
chmod -R a+rX "$stage"

if [ -e "$target_dir" ]; then
    backup="${target_dir%/}.old.$$"
    rm -rf "$backup"
    mv "$target_dir" "$backup"
fi
mv "$stage" "$target_dir"
if [ -n "$backup" ]; then
    rm -rf "$backup"
    backup=""
fi
