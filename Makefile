SHELL := /bin/bash

DB_USER ?= granate
DB_PASSWORD ?= granate
DB_NAME ?= granate_test
DB_PORT ?= 5433

DATABASE_URL ?= postgres://$(DB_USER):$(DB_PASSWORD)@localhost:$(DB_PORT)/$(DB_NAME)
TEST_DATABASE_URL ?= $(DATABASE_URL)
export DATABASE_URL
export TEST_DATABASE_URL

.PHONY: help db db-down migrate prepare fmt fmt-check clippy check test build run clean

help:
	@grep -E '^[a-z-]+:.*##' $(MAKEFILE_LIST) | awk -F':.*## ' '{printf "  %-12s %s\n", $$1, $$2}'

db: ## postgres 18 untuk development dan tes
	docker compose up -d db
	@until docker compose exec -T db pg_isready -U $(DB_USER) -d $(DB_NAME) >/dev/null 2>&1; do sleep 0.5; done

db-down: ## matikan database
	docker compose down

migrate: ## jalankan migrasi sqlx
	cargo sqlx migrate run

prepare: ## refresh cache .sqlx (wajib setelah ubah query)
	cargo sqlx prepare -- --all-targets

fmt: ## format kode
	cargo fmt --all

fmt-check: ## cek format tanpa mengubah
	cargo fmt --all -- --check

clippy: ## lint
	cargo clippy --all-targets -- -D warnings

check: ## kompilasi tanpa koneksi database
	SQLX_OFFLINE=true cargo check --all-targets

test: ## jalankan tes (butuh TEST_DATABASE_URL)
	SQLX_OFFLINE=true cargo test -- --test-threads=1

build: ## build binary
	cargo build --release

run: ## jalankan server
	cargo run

clean: ## bersihkan artefak build
	cargo clean
