.PHONY: dev-infra dev-infra-only dev-infra-down dev-infra-purge db-init sync-contracts verify-contracts fmt fmt-check rust-check rust-check-write build-backend build-frontend build check check-flow menu dev-api dev-judger dev-web docker-build openspec-status openspec-list openspec-doctor openspec-validate openspec-archived openspec-check

dev-infra:
	./scripts/infra-up.sh

dev-infra-only:
	./scripts/infra-up.sh --infra-only

dev-infra-down:
	./scripts/infra-down.sh

dev-infra-purge:
	./scripts/infra-down.sh --purge

db-init:
	./scripts/rhenium.sh db-init

sync-contracts:
	./scripts/sync-contracts.sh

verify-contracts:
	./scripts/verify-contracts.sh

openspec-status:
	pnpm exec openspec status

openspec-list:
	pnpm exec openspec list

openspec-doctor:
	pnpm exec openspec doctor

openspec-validate:
	pnpm exec openspec validate --all --strict

openspec-archived:
	pnpm exec openspec validate --archived

openspec-check: openspec-validate openspec-archived

fmt:
	./scripts/rhenium.sh fmt

fmt-check:
	cargo fmt --manifest-path backend/Cargo.toml --all -- --check

rust-check:
	./scripts/rust-check.sh --check

rust-check-write:
	./scripts/rust-check.sh

build-backend:
	cargo build --release --locked --manifest-path backend/Cargo.toml -p rhenium-api -p rhenium-judger

build-frontend:
	cd frontend && pnpm run check && pnpm run build

build: build-backend verify-contracts build-frontend

check:
	cargo clippy --manifest-path backend/Cargo.toml --workspace --all-targets --locked -- -D warnings
	cargo test --manifest-path backend/Cargo.toml --workspace --locked
	./scripts/verify-contracts.sh
	cd frontend && pnpm run check && pnpm run test

check-flow:
	./scripts/rhenium.sh flow

menu:
	./scripts/rhenium.sh

dev-api:
	cargo run --manifest-path backend/Cargo.toml -p rhenium-api --bin rhenium-api

dev-judger:
	cargo run --manifest-path backend/Cargo.toml -p rhenium-judger

dev-web:
	cd frontend && pnpm run dev

# Unverified in CI without Docker daemon; builds deploy/compose.prod.yml targets using deploy/docker/Dockerfile.*.
docker-build:
	docker compose -f deploy/compose.prod.yml build
