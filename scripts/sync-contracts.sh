#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

mkdir -p contracts/ts frontend/src/api/generated

echo "[1/3] Exporting OpenAPI schema from rhenium-api..."
cargo run --manifest-path backend/Cargo.toml -p rhenium-api --bin gen_openapi -- --out "$ROOT_DIR/contracts/openapi.json"

echo "[2/3] Exporting ts-rs TypeScript bindings..."
TS_RS_EXPORT_DIR="$ROOT_DIR/contracts/ts" \
  cargo test --manifest-path backend/Cargo.toml \
  -p rhenium-core -p rhenium-auth -p rhenium-user -p rhenium-problem -p rhenium-contest -p rhenium-submission \
  export_bindings

echo "[3/3] Generating frontend API schema types..."
command -v pnpm >/dev/null || { echo "Missing required tool: pnpm"; exit 1; }
(cd frontend && pnpm run gen:api)

echo "Contracts synced successfully."
