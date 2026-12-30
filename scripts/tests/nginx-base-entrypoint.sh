#!/bin/sh
set -eu

root=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
entrypoint=$root/deploy/nginx/16-rhenium-base.sh
work=$(mktemp -d)
template=$work/html-template
target=$work/html
trap 'rm -rf "$work"' 0
trap 'exit 1' HUP INT TERM

fail() {
    printf '%s\n' "$*" >&2
    exit 1
}

mkdir -p "$template/assets"
cat > "$template/index.html" <<'EOF'
<!doctype html>
<html>
  <head>
    <script type="module" src="/__RHENIUM_BASE__/assets/index.js"></script>
    <link rel="stylesheet" href="/__RHENIUM_BASE__/assets/index.css">
    <script nomodule data-src="/__RHENIUM_BASE__/assets/index-legacy.js"></script>
  </head>
</html>
EOF
cat > "$template/assets/index.js" <<'EOF'
const BASE="/__RHENIUM_BASE__/";
const PREFIX="/__RHENIUM_BASE__";
const LOGO="/__RHENIUM_BASE__/assets/logo.png";
EOF
cat > "$template/assets/index.css" <<'EOF'
@font-face{src:url(/__RHENIUM_BASE__/assets/fa.woff2)}
EOF
printf '\211PNG\r\n\032\n/__RHENIUM_BASE__/' > "$template/assets/logo.png"

run_case() {
    RHENIUM_HTML_TEMPLATE_DIR=$template \
        RHENIUM_HTML_TARGET_DIR=$target \
        APP_BASE_PATH=$1 \
        "$entrypoint"
}

# 1. Default (unset APP_BASE_PATH -> /app)
RHENIUM_HTML_TEMPLATE_DIR=$template RHENIUM_HTML_TARGET_DIR=$target env -u APP_BASE_PATH "$entrypoint"
dir_mode=$(stat -c '%a' "$target")
[ "$dir_mode" = "755" ] || fail "expected target dir mode 755 for non-root nginx workers, got $dir_mode"
file_mode=$(stat -c '%a' "$target/index.html")
case "$file_mode" in
    *4|*5|*6|*7) ;;
    *) fail "expected world-readable index.html for nginx workers, got $file_mode" ;;
esac
grep -qF 'src="/app/assets/index.js"' "$target/index.html" || fail 'default /app index.html mismatch'
grep -qF 'const BASE="/app/";' "$target/assets/index.js" || fail 'default /app js BASE mismatch'
grep -qF 'const PREFIX="/app";' "$target/assets/index.js" || fail 'default /app js PREFIX mismatch'
grep -qF 'url(/app/assets/fa.woff2)' "$target/assets/index.css" || fail 'default /app css mismatch'
cmp "$template/assets/logo.png" "$target/assets/logo.png" || fail 'binary asset was modified'

# 2. Trailing slash /app/ normalizes identically to /app
run_case '/app/'
grep -qF 'src="/app/assets/index.js"' "$target/index.html" || fail '/app/ index.html mismatch'
grep -qF 'const BASE="/app/";' "$target/assets/index.js" || fail '/app/ js mismatch'

# 3. Root mount /
run_case '/'
grep -qF 'src="/assets/index.js"' "$target/index.html" || fail '/ index.html mismatch'
grep -qF 'const BASE="/";' "$target/assets/index.js" || fail '/ js BASE mismatch'
grep -qF 'const PREFIX="";' "$target/assets/index.js" || fail '/ js PREFIX mismatch'
grep -qF 'url(/assets/fa.woff2)' "$target/assets/index.css" || fail '/ css mismatch'

# 4. Nested mount /oj/rhenium
run_case ' /oj/rhenium '
grep -qF 'src="/oj/rhenium/assets/index.js"' "$target/index.html" || fail 'nested index.html mismatch'
grep -qF 'const BASE="/oj/rhenium/";' "$target/assets/index.js" || fail 'nested js mismatch'

# 5. Invalid paths must fail without overwriting existing target
cp "$target/index.html" "$work/saved-index.html"
for bad in 'app' '//app' '/app//sub' '/app/../etc' '/app/.' '/app space' '/app|evil' '/app&evil' '/__RHENIUM_BASE__' 'https://evil.com'; do
    if run_case "$bad" > "$work/err.log" 2>&1; then
        fail "Invalid APP_BASE_PATH was accepted: $bad"
    fi
    cmp "$target/index.html" "$work/saved-index.html" || fail "Invalid input modified target: $bad"
done

printf 'nginx-base-entrypoint tests passed\n'
