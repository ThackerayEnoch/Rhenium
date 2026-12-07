# Convenience aliases; Makefile owns shared quality/build commands.
set dotenv-load := true

default:
    @just --list

dev-infra:
    make dev-infra

dev-infra-only:
    make dev-infra-only

dev-infra-down:
    make dev-infra-down

dev-infra-purge:
    make dev-infra-purge

db-init:
    make db-init

db-migrate:
    sqlx migrate run --source db/migrations

db-seed:
    psql "$DATABASE_URL" -f db/seed/001_init_rbac_languages.sql

db-up: db-migrate db-seed

sync-contracts:
    make sync-contracts

verify-contracts:
    make verify-contracts

openspec-status:
    make openspec-status

openspec-validate:
    make openspec-validate

openspec-archived:
    make openspec-archived

openspec-check:
    make openspec-check

check:
    make check

check-flow:
    make check-flow

fmt:
    make fmt

fmt-check:
    make fmt-check

rust-check:
    make rust-check

rust-check-write:
    make rust-check-write

build:
    make build

menu:
    make menu

dev-api:
    make dev-api

dev-judger:
    make dev-judger

dev-web:
    make dev-web

docker-build:
    make docker-build
