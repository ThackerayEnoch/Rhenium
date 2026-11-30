# Rhenium Full-Stack Monorepo Task Runner
set dotenv-load := true

default:
    @just --list

# 1. Start local infrastructure containers (Postgres, Redis, RabbitMQ, go-judge)
dev-infra:
    docker compose -f deploy/compose.infra.yml up -d

dev-infra-down:
    docker compose -f deploy/compose.infra.yml down

# 2. Run PostgreSQL migrations & idempotent seed scripts
db-migrate:
    sqlx migrate run --source backend/migrations

db-seed:
    psql "$DATABASE_URL" -f db/seed/001_init_rbac_languages.sql

db-up: db-migrate db-seed

# 3. Sync OpenAPI & TypeScript contracts from Rust backend to frontend
sync-contracts:
    ./scripts/sync-contracts.sh

# 4. Run native dev processes
dev-api:
    cargo run --manifest-path backend/Cargo.toml -p rhenium-api

dev-judger:
    cargo run --manifest-path backend/Cargo.toml -p rhenium-judger

dev-web:
    cd frontend && pnpm run dev

# 5. One-command full-stack build (Rust release binaries -> contracts sync -> Frontend check & build)
build-backend:
    cargo build --release --manifest-path backend/Cargo.toml -p rhenium-api -p rhenium-judger

build-frontend:
    cd frontend && pnpm run check && pnpm run build

build: build-backend sync-contracts build-frontend

# 6. Full-stack verification (Clippy + Rust tests + contract sync + Vite+ check/test)
check:
    cargo clippy --manifest-path backend/Cargo.toml --workspace --all-targets -- -D warnings
    cargo test --manifest-path backend/Cargo.toml --workspace
    ./scripts/sync-contracts.sh
    cd frontend && pnpm run check && pnpm run test

# 7. Build production Docker images (Nginx + rhenium-api + rhenium-judger)
docker-build:
    docker compose -f deploy/compose.prod.yml build
