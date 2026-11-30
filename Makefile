.PHONY: dev-infra dev-infra-down sync-contracts build-backend build-frontend build check dev-api dev-judger dev-web docker-build

dev-infra:
	docker compose -f deploy/compose.infra.yml up -d

dev-infra-down:
	docker compose -f deploy/compose.infra.yml down

sync-contracts:
	./scripts/sync-contracts.sh

build-backend:
	cargo build --release --manifest-path backend/Cargo.toml -p rhenium-api -p rhenium-judger

build-frontend:
	cd frontend && pnpm run check && pnpm run build

build: build-backend sync-contracts build-frontend

check:
	cargo clippy --manifest-path backend/Cargo.toml --workspace --all-targets -- -D warnings
	cargo test --manifest-path backend/Cargo.toml --workspace
	./scripts/sync-contracts.sh
	cd frontend && pnpm run check && pnpm run test

dev-api:
	cargo run --manifest-path backend/Cargo.toml -p rhenium-api

dev-judger:
	cargo run --manifest-path backend/Cargo.toml -p rhenium-judger

dev-web:
	cd frontend && pnpm run dev

docker-build:
	docker compose -f deploy/compose.prod.yml build
