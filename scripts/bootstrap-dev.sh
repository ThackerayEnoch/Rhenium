#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

echo "[1/4] Checking toolchains..."
for bin in cargo rustc pnpm; do
  command -v "$bin" >/dev/null || { echo "Missing required tool: $bin"; exit 1; }
done

if [ ! -f ".env" ]; then
  echo "[2/4] Creating .env from .env.example..."
  cp .env.example .env
else
  echo "[2/4] .env already exists, keeping existing values."
fi

echo "[3/4] Installing frontend dependencies..."
(cd frontend && pnpm install)

echo "[4/4] Done! Next steps:"
echo "  1) Start backing services: make dev-infra"
echo "  2) Sync contracts:         make sync-contracts"
echo "  3) Start dev processes:    make dev-api / make dev-judger / make dev-web"
